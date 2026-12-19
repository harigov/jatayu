//! The tidy pass: categories' archive, Trash and keep-newest settings, and
//! invitations whose moment has passed, applied on an hourly tick -- with
//! what it did logged so it can be undone.
//!
//! The same selection code serves `preview_category`, which counts what the
//! settings would do now without moving anything. Every automatic move is
//! capped per account per pass, and a thread the person starred or wrote in,
//! one with an open follow-up, a snoozed one, and one the Screener holds are
//! never touched.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::id::{AccountId, ThreadId};
use jatayu_core::mail::{
    AttendeeResponse, InviteMethod, MailSorting, MailboxRole, Message, OpKind, Origin,
    SortCategory, Thread, TidyAction, TidyRun,
};
use jatayu_core::store::mail::{SortFilter, ThreadFilter};
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;

use crate::mail::address::{is_own, own_mailboxes};
use crate::service::{Service, blocking};

/// At most this many threads one account is tidied by in one pass.
pub const CAP_PER_ACCOUNT: usize = 500;
/// How long tidy runs are kept for Undo.
pub const RUNS_KEEP_DAYS: i64 = 14;
/// How often one account is tidied.
pub const TIDY_EVERY: SignedDuration = SignedDuration::from_hours(1);
/// The origin rule name every op of this pass carries.
pub const TIDY_RULE: &str = "tidy";
/// The origin rule name a skip-inbox archive carries.
pub const SKIP_INBOX_RULE: &str = "skip-inbox";
/// Threads read per page of a listing.
const PAGE: u32 = 200;
/// The most threads one listing walks before stopping.
const SCAN_CAP: usize = 20_000;

/// What `preview_category` answers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewCounts {
    pub archive: u32,
    pub trash: u32,
    pub keep_newest: u32,
}

/// One tidy run as `tidy_runs` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TidyRunView {
    pub id: String,
    pub at: Timestamp,
    pub account: AccountId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,
    pub action: TidyAction,
    pub count: u32,
    pub undone: bool,
}

impl TidyRunView {
    pub fn of(run: &TidyRun, sorting: &MailSorting) -> Self {
        Self {
            id: run.id.clone(),
            at: run.at,
            account: run.account,
            category: run.category.clone(),
            category_name: run
                .category
                .as_deref()
                .and_then(|id| sorting.by_id(id))
                .map(|c| c.name.clone()),
            action: run.action,
            count: u32::try_from(run.threads.len()).unwrap_or(u32::MAX),
            undone: run.undone,
        }
    }
}

/// The sort filter for one of the person's categories: its id, plus its
/// kind when it is that kind's fallback.
pub(crate) fn sort_filter_for(sorting: &MailSorting, category: &SortCategory) -> SortFilter {
    let is_fallback =
        sorting.fallback_for(category.treat_as).is_some_and(|fallback| fallback.id == category.id);
    SortFilter { category: category.id.clone(), or_kind: is_fallback.then_some(category.treat_as) }
}

fn is_draft(message: &Message) -> bool {
    message.flags.draft || message.labels.iter().any(|label| label == "\\Draft")
}

/// Whether the person wrote in `thread`: any of its non-draft messages is
/// theirs, or any of its messages is filed in the account's Sent mailbox.
fn person_wrote(
    vault: &Vault,
    thread: ThreadId,
    own: &HashSet<String>,
    sent: &HashSet<jatayu_core::id::MailboxId>,
) -> bool {
    if !sent.is_empty()
        && vault
            .mail_thread_filings(&[thread])
            .is_ok_and(|filings| filings.iter().any(|(_, _, mailbox, _)| sent.contains(mailbox)))
    {
        return true;
    }
    vault.thread(thread).is_ok_and(|(_, messages)| {
        messages.iter().any(|m| !is_draft(m) && is_own(&m.from.email, own))
    })
}

/// The threads in `ids` not protected from an automatic move: not starred,
/// without a follow-up, not snoozed, not held by the Screener when it exists,
/// and not written in by the person. Order and duplicates are kept for the
/// caller to settle.
fn allowed_threads(
    vault: &Vault,
    own: &HashSet<String>,
    sent: &HashSet<jatayu_core::id::MailboxId>,
    ids: &[ThreadId],
) -> jatayu_core::Result<HashSet<ThreadId>> {
    let mut unique = Vec::new();
    let mut seen = HashSet::new();
    for &id in ids {
        if seen.insert(id) {
            unique.push(id);
        }
    }
    let held = vault.screener_held_threads(&unique)?;
    let threads: HashMap<ThreadId, Thread> =
        vault.mail_threads(&unique)?.into_iter().map(|t| (t.id, t)).collect();
    let sent_filed: HashSet<ThreadId> = if sent.is_empty() {
        HashSet::new()
    } else {
        vault
            .mail_thread_filings(&unique)?
            .into_iter()
            .filter(|(_, _, mailbox, _)| sent.contains(mailbox))
            .map(|(thread, _, _, _)| thread)
            .collect()
    };
    let mut allowed = HashSet::new();
    for id in unique {
        let Some(thread) = threads.get(&id) else { continue };
        if thread.starred
            || thread.follow_up.is_some()
            || thread.snoozed_until.is_some()
            || sent_filed.contains(&id)
            || held.contains(&id)
        {
            continue;
        }
        let wrote = vault.thread(id).is_ok_and(|(_, messages)| {
            messages.iter().any(|m| !is_draft(m) && is_own(&m.from.email, own))
        });
        if !wrote {
            allowed.insert(id);
        }
    }
    Ok(allowed)
}

/// Every thread id a mailbox lists under `filter`, newest first.
fn listed_ids(
    vault: &Vault,
    mailbox: jatayu_core::id::MailboxId,
    filter: &ThreadFilter,
) -> jatayu_core::Result<Vec<ThreadId>> {
    let mut ids = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = vault.list_threads(mailbox, filter, cursor.as_deref(), PAGE)?;
        ids.extend(page.threads.iter().map(|t| t.id));
        if ids.len() >= SCAN_CAP {
            ids.truncate(SCAN_CAP);
            return Ok(ids);
        }
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(ids),
        }
    }
}

/// The inbox threads whose invitation the tidy pass would archive.
fn invite_ids(
    vault: &Vault,
    inbox: jatayu_core::id::MailboxId,
    now: Timestamp,
    archive_answered: bool,
) -> jatayu_core::Result<Vec<ThreadId>> {
    let filter = ThreadFilter { snoozed: Some(false), ..ThreadFilter::default() };
    let mut ids = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = vault.list_threads(inbox, &filter, cursor.as_deref(), PAGE)?;
        for thread in &page.threads {
            if let Some(invite) = &thread.invite {
                let cancelled = invite.method == InviteMethod::Cancel;
                let ended =
                    now > crate::mail::invites::ends_at(invite) + SignedDuration::from_hours(24);
                let answered = archive_answered
                    && matches!(
                        invite.my_response,
                        Some(
                            AttendeeResponse::Accepted
                                | AttendeeResponse::Tentative
                                | AttendeeResponse::Declined
                        )
                    );
                if cancelled || ended || answered {
                    ids.push(thread.id);
                }
            }
        }
        if ids.len() >= SCAN_CAP {
            ids.truncate(SCAN_CAP);
            return Ok(ids);
        }
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(ids),
        }
    }
}

struct Picks {
    archive_after: Vec<ThreadId>,
    keep: Vec<ThreadId>,
    trash: Vec<ThreadId>,
}

struct PickContext<'a> {
    inbox: Option<jatayu_core::id::MailboxId>,
    mailboxes: &'a [jatayu_core::mail::Mailbox],
    own: &'a HashSet<String>,
    sent: &'a HashSet<jatayu_core::id::MailboxId>,
    sorting: &'a MailSorting,
    now: Timestamp,
}

/// The threads one category's settings would act on now.
fn pick_category(
    vault: &Vault,
    ctx: &PickContext<'_>,
    category: &SortCategory,
) -> jatayu_core::Result<Picks> {
    let settings = &category.settings;
    let filter = sort_filter_for(ctx.sorting, category);
    let (inbox, mailboxes, own, sent, now) = (ctx.inbox, ctx.mailboxes, ctx.own, ctx.sent, ctx.now);
    let mut raw_archive = Vec::new();
    let mut raw_keep = Vec::new();
    let mut raw_trash = Vec::new();
    if let Some(inbox) = inbox {
        if let Some(days) = settings.archive_after_days {
            let cutoff = now - SignedDuration::from_hours(24 * i64::from(days));
            raw_archive = listed_ids(
                vault,
                inbox,
                &ThreadFilter {
                    sort: Some(filter.clone()),
                    last_before: Some(cutoff),
                    snoozed: Some(false),
                    ..ThreadFilter::default()
                },
            )?;
        }
        if let Some(keep) = settings.keep_newest {
            let all = listed_ids(
                vault,
                inbox,
                &ThreadFilter {
                    sort: Some(filter.clone()),
                    snoozed: Some(false),
                    ..ThreadFilter::default()
                },
            )?;
            let mut by_sender: BTreeMap<String, Vec<(Timestamp, ThreadId)>> = BTreeMap::new();
            for id in all {
                let Ok((thread, messages)) = vault.thread(id) else { continue };
                let Some(sender) = crate::domains::mail::thread_sender(&messages, own) else {
                    continue;
                };
                by_sender.entry(sender).or_default().push((thread.last_date, id));
            }
            for (_, mut group) in by_sender {
                group.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                for (_, id) in group.into_iter().skip(usize::from(keep)) {
                    raw_keep.push(id);
                }
            }
        }
    }
    if let Some(days) = settings.trash_after_days {
        let cutoff = now - SignedDuration::from_hours(24 * i64::from(days));
        let filter = ThreadFilter {
            sort: Some(filter.clone()),
            last_before: Some(cutoff),
            snoozed: Some(false),
            ..ThreadFilter::default()
        };
        let mut seen = HashSet::new();
        for mailbox in mailboxes {
            if matches!(
                mailbox.role,
                MailboxRole::Trash | MailboxRole::Spam | MailboxRole::Sent | MailboxRole::Drafts
            ) {
                continue;
            }
            for id in listed_ids(vault, mailbox.id, &filter)? {
                if seen.insert(id) {
                    raw_trash.push(id);
                }
            }
        }
    }
    let mut every = Vec::with_capacity(raw_archive.len() + raw_keep.len() + raw_trash.len());
    every.extend(raw_archive.iter().copied());
    every.extend(raw_keep.iter().copied());
    every.extend(raw_trash.iter().copied());
    let allowed = allowed_threads(vault, own, sent, &every)?;
    let mut trash = Vec::new();
    let mut seen = HashSet::new();
    for id in raw_trash {
        if allowed.contains(&id) && seen.insert(id) {
            trash.push(id);
        }
    }
    let trash_set: HashSet<ThreadId> = trash.iter().copied().collect();
    let mut archive_after = Vec::new();
    let mut seen = HashSet::new();
    for id in raw_archive {
        if allowed.contains(&id) && !trash_set.contains(&id) && seen.insert(id) {
            archive_after.push(id);
        }
    }
    let mut keep = Vec::new();
    let mut seen = HashSet::new();
    for id in raw_keep {
        if allowed.contains(&id) && !trash_set.contains(&id) && seen.insert(id) {
            keep.push(id);
        }
    }
    Ok(Picks { archive_after, keep, trash })
}

type Group = (Option<String>, TidyAction, Vec<ThreadId>);

/// The selection for one account: groups to act on, in a deterministic
/// order, capped at [`CAP_PER_ACCOUNT`].
fn select_account(
    vault: &Vault,
    account: AccountId,
    sorting: &MailSorting,
    now: Timestamp,
    only: Option<&SortCategory>,
) -> jatayu_core::Result<Vec<Group>> {
    let account_record = vault.account(account)?;
    let own = own_mailboxes(&account_record);
    let mailboxes = vault.mailboxes(account)?;
    let inbox = vault.mail_inbox(account)?;
    let sent: HashSet<_> =
        mailboxes.iter().filter(|m| m.role == MailboxRole::Sent).map(|m| m.id).collect();
    let categories: Vec<SortCategory> = match only {
        Some(category) => vec![category.clone()],
        None => sorting.categories.clone(),
    };
    let mut picks: Vec<(String, Picks)> = Vec::new();
    for category in &categories {
        let settings = &category.settings;
        if settings.archive_after_days.is_none()
            && settings.trash_after_days.is_none()
            && settings.keep_newest.is_none()
        {
            continue;
        }
        let ctx =
            PickContext { inbox, mailboxes: &mailboxes, own: &own, sent: &sent, sorting, now };
        let pick = pick_category(vault, &ctx, category)?;
        if !pick.archive_after.is_empty() || !pick.keep.is_empty() || !pick.trash.is_empty() {
            picks.push((category.id.clone(), pick));
        }
    }
    let invites = if only.is_none() {
        match inbox {
            Some(inbox) => {
                let raw = invite_ids(vault, inbox, now, sorting.invites.archive_answered)?;
                let allowed = allowed_threads(vault, &own, &sent, &raw)?;
                raw.into_iter().filter(|id| allowed.contains(id)).collect()
            }
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let trash_all: HashSet<ThreadId> =
        picks.iter().flat_map(|(_, p)| p.trash.iter().copied()).collect();
    let mut groups: Vec<Group> = Vec::new();
    let mut archived = HashSet::new();
    let mut trashed = HashSet::new();
    for (id, pick) in picks {
        let mut trash = Vec::new();
        for t in pick.trash {
            if trashed.insert(t) {
                trash.push(t);
            }
        }
        if !trash.is_empty() {
            groups.push((Some(id.clone()), TidyAction::Trash, trash));
        }
        let mut archive = Vec::new();
        for t in pick.archive_after.into_iter().chain(pick.keep) {
            if !trash_all.contains(&t) && archived.insert(t) {
                archive.push(t);
            }
        }
        if !archive.is_empty() {
            groups.push((Some(id), TidyAction::Archive, archive));
        }
    }
    let mut invite_archive = Vec::new();
    for t in invites {
        if !trash_all.contains(&t) && archived.insert(t) {
            invite_archive.push(t);
        }
    }
    if !invite_archive.is_empty() {
        groups.push((None, TidyAction::Archive, invite_archive));
    }
    let mut remaining = CAP_PER_ACCOUNT;
    let mut capped = Vec::new();
    for (category, action, mut threads) in groups {
        if remaining == 0 {
            break;
        }
        if threads.len() > remaining {
            threads.truncate(remaining);
        }
        remaining -= threads.len();
        if !threads.is_empty() {
            capped.push((category, action, threads));
        }
    }
    Ok(capped)
}

/// What `preview_category` counts across every mail account for `category`.
pub fn preview_category(
    vault: &Vault,
    category: &SortCategory,
    now: Timestamp,
) -> jatayu_core::Result<PreviewCounts> {
    let sorting = vault.mail_sorting()?;
    let mut counts = PreviewCounts::default();
    for account in vault.accounts()?.into_iter().filter(|a| a.services.mail) {
        let account_record = vault.account(account.id)?;
        let own = own_mailboxes(&account_record);
        let mailboxes = vault.mailboxes(account.id)?;
        let inbox = vault.mail_inbox(account.id)?;
        let sent: HashSet<_> =
            mailboxes.iter().filter(|m| m.role == MailboxRole::Sent).map(|m| m.id).collect();
        let ctx = PickContext {
            inbox,
            mailboxes: &mailboxes,
            own: &own,
            sent: &sent,
            sorting: &sorting,
            now,
        };
        let pick = pick_category(vault, &ctx, category)?;
        let mut remaining = CAP_PER_ACCOUNT;
        let trash_used = pick.trash.len().min(remaining);
        remaining -= trash_used;
        counts.trash = counts.trash.saturating_add(trash_used as u32);
        let trash_set: HashSet<ThreadId> = pick.trash.into_iter().collect();
        let mut seen = HashSet::new();
        let archive_after: Vec<ThreadId> = pick
            .archive_after
            .into_iter()
            .filter(|id| !trash_set.contains(id) && seen.insert(*id))
            .collect();
        let keep: Vec<ThreadId> = pick
            .keep
            .into_iter()
            .filter(|id| !trash_set.contains(id) && seen.insert(*id))
            .collect();
        let archive_used = archive_after.len().min(remaining);
        remaining -= archive_used;
        let keep_used = keep.len().min(remaining);
        counts.archive = counts.archive.saturating_add(archive_used as u32);
        counts.keep_newest = counts.keep_newest.saturating_add(keep_used as u32);
    }
    Ok(counts)
}

/// Whether an account is in the middle of a sync backlog, when the tidy pass
/// should leave it alone.
fn mid_sync(service: &Service, account: AccountId) -> bool {
    use crate::mail::sync::status::Phase;
    service.mail_statuses().is_some_and(|statuses| {
        statuses.all().into_iter().any(|progress| {
            progress.account_id == account
                && matches!(progress.phase, Phase::Headers | Phase::Bodies)
        })
    })
}

/// The hourly tidy tick, called from the scheduler's mail passes.
pub async fn tidy_tick(service: &Arc<Service>) {
    let Some(vault) = service.get() else { return };
    if !vault.is_unlocked() || !vault.is_writable() {
        return;
    }
    let now = service.now();
    let Ok(accounts) = vault.accounts() else { return };
    let Ok(sorting) = vault.mail_sorting() else { return };
    for account in accounts.iter().filter(|a| a.services.mail) {
        if mid_sync(service, account.id) {
            continue;
        }
        if service
            .mail_tidy_looked(account.id)
            .is_some_and(|at| now.duration_since(at) < TIDY_EVERY)
        {
            continue;
        }
        service.set_mail_tidy_looked(account.id, Some(now));
        let vault = vault.clone();
        let sorting = sorting.clone();
        let account_id = account.id;
        let result = blocking(move || {
            let groups = select_account(&vault, account_id, &sorting, now, None)?;
            let _ = vault
                .delete_tidy_runs_before(now - SignedDuration::from_hours(24 * RUNS_KEEP_DAYS));
            if groups.is_empty() {
                return Ok(false);
            }
            let origin = Origin::Rule { rule: TIDY_RULE.into() };
            let archive: Vec<ThreadId> = groups
                .iter()
                .filter(|(_, action, _)| *action == TidyAction::Archive)
                .flat_map(|(_, _, threads)| threads.iter().copied())
                .collect();
            let trash: Vec<ThreadId> = groups
                .iter()
                .filter(|(_, action, _)| *action == TidyAction::Trash)
                .flat_map(|(_, _, threads)| threads.iter().copied())
                .collect();
            if !archive.is_empty() {
                let _ = vault.apply_thread_ops(&archive, OpKind::Archive, origin.clone())?;
            }
            if !trash.is_empty() {
                let _ = vault.apply_thread_ops(&trash, OpKind::Trash, origin)?;
            }
            for (category, action, threads) in groups {
                let run = TidyRun::new(now, account_id, category, action, threads);
                vault.save_tidy_run(&run)?;
            }
            Ok(true)
        })
        .await;
        match result {
            Ok(true) => {
                service.notify_mail_write(account.id);
                service.events().changed(crate::events::Change::new(
                    crate::events::Kind::Thread,
                    crate::events::Op::Updated,
                ));
            }
            Ok(false) => {}
            Err(e) => {
                tracing::warn!(error = %e, account = %account.id, "the tidy pass could not run");
            }
        }
    }
}

/// Archive `thread` after filing when its category skips the Inbox, unless
/// the person starred it or wrote in it, or it has a follow-up.
pub(crate) fn skip_inbox_if_set(
    vault: &Vault,
    account: AccountId,
    thread: ThreadId,
    category: &SortCategory,
) -> jatayu_core::Result<bool> {
    if !category.settings.skip_inbox {
        return Ok(false);
    }
    let Ok((thread_row, _)) = vault.thread(thread) else { return Ok(false) };
    if thread_row.starred || thread_row.follow_up.is_some() || thread_row.snoozed_until.is_some() {
        return Ok(false);
    }
    if vault.is_screener_held(thread).unwrap_or(false) {
        return Ok(false);
    }
    let Ok(account_record) = vault.account(account) else { return Ok(false) };
    let own = own_mailboxes(&account_record);
    let sent: HashSet<_> = vault
        .mailboxes(account)?
        .into_iter()
        .filter(|m| m.role == MailboxRole::Sent)
        .map(|m| m.id)
        .collect();
    if person_wrote(vault, thread, &own, &sent) {
        return Ok(false);
    }
    let ops = vault.apply_thread_ops(
        &[thread],
        OpKind::Archive,
        Origin::Rule { rule: SKIP_INBOX_RULE.into() },
    )?;
    Ok(!ops.is_empty())
}
