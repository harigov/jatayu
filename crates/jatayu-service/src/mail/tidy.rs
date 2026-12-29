//! The tidy pass: categories' archive, Trash and keep-newest settings, and
//! invitations whose moment has passed, applied on an hourly tick -- with
//! what it did logged so it can be undone.
//!
//! The same selection code serves `preview_category`, which counts what the
//! settings would do now without moving anything. Every automatic move is
//! capped per account per pass, and a thread the person starred or wrote in
//! (an invitation's own answer aside), one with an open follow-up, a snoozed
//! one, one the Screener holds, and one a run the person undid put back
//! (while that run is kept, [`RUNS_KEEP_DAYS`]) are never touched.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::id::{AccountId, MailboxId, ThreadId};
use jatayu_core::mail::{
    Address, AttendeeResponse, InviteMethod, MailSorting, MailboxRole, Message, OpKind, OpTarget,
    Origin, SortCategory, Thread, TidyAction, TidyRun,
};
use jatayu_core::store::mail::{SortFilter, ThreadFilter};
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;

use crate::mail::activity::{Batch, Did};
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
    /// More than one pass moves in some account: the tidy pass works through
    /// it a few hundred an hour.
    pub spread: bool,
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

/// Whether any of `thread`'s non-draft messages is the person's own. Reads
/// the whole thread, so it is asked only of what would actually move.
fn wrote_in(vault: &Vault, thread: ThreadId, own: &HashSet<String>) -> bool {
    vault.thread(thread).is_ok_and(|(_, messages)| {
        messages.iter().any(|m| !is_draft(m) && is_own(&m.from.email, own))
    })
}

/// Whether the person wrote in `thread`: any of its non-draft messages is
/// theirs, or any of its messages is filed in the account's Sent mailbox.
fn person_wrote(
    vault: &Vault,
    thread: ThreadId,
    own: &HashSet<String>,
    sent: &HashSet<MailboxId>,
) -> bool {
    if !sent.is_empty()
        && vault
            .mail_thread_filings(&[thread])
            .is_ok_and(|filings| filings.iter().any(|(_, _, mailbox, _)| sent.contains(mailbox)))
    {
        return true;
    }
    wrote_in(vault, thread, own)
}

/// [`wrote_in`], read once per thread however often it is asked.
struct Wrote<'a> {
    vault: &'a Vault,
    own: &'a HashSet<String>,
    seen: HashMap<ThreadId, bool>,
}

impl<'a> Wrote<'a> {
    fn new(vault: &'a Vault, own: &'a HashSet<String>) -> Self {
        Self { vault, own, seen: HashMap::new() }
    }

    fn check(&mut self, thread: ThreadId) -> bool {
        let (vault, own) = (self.vault, self.own);
        *self.seen.entry(thread).or_insert_with(|| wrote_in(vault, thread, own))
    }
}

/// The threads in `rows` that the protections a row and its filings answer
/// leave free to move: not starred, without a follow-up, not snoozed, not held
/// by the Screener, and -- when `sent` is given -- with nothing filed in
/// Sent. Whether the person wrote in one needs the whole thread, so that is
/// [`Wrote`]'s, asked later of only what would actually move.
fn unprotected(
    vault: &Vault,
    rows: &HashMap<ThreadId, Thread>,
    sent: Option<&HashSet<MailboxId>>,
    undone: &HashSet<ThreadId>,
) -> jatayu_core::Result<HashSet<ThreadId>> {
    let ids: Vec<ThreadId> = rows.keys().copied().collect();
    let held = vault.screener_held_threads(&ids)?;
    let sent_filed: HashSet<ThreadId> = match sent {
        Some(sent) if !sent.is_empty() => vault
            .mail_thread_filings(&ids)?
            .into_iter()
            .filter(|(_, _, mailbox, _)| sent.contains(mailbox))
            .map(|(thread, _, _, _)| thread)
            .collect(),
        _ => HashSet::new(),
    };
    Ok(rows
        .values()
        .filter(|thread| {
            !(thread.starred
                || thread.follow_up.is_some()
                || thread.snoozed_until.is_some()
                || held.contains(&thread.id)
                || sent_filed.contains(&thread.id)
                || undone.contains(&thread.id))
        })
        .map(|thread| thread.id)
        .collect())
}

/// Every thread a mailbox lists under `filter`, newest first, at most
/// [`SCAN_CAP`].
fn listed(
    vault: &Vault,
    mailbox: MailboxId,
    filter: &ThreadFilter,
) -> jatayu_core::Result<Vec<Thread>> {
    let mut threads = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = vault.list_threads(mailbox, filter, cursor.as_deref(), PAGE)?;
        threads.extend(page.threads);
        if threads.len() >= SCAN_CAP {
            threads.truncate(SCAN_CAP);
            return Ok(threads);
        }
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(threads),
        }
    }
}

/// The Inbox threads whose invitation the tidy pass would archive.
fn invite_threads(
    vault: &Vault,
    inbox: MailboxId,
    now: Timestamp,
    archive_answered: bool,
) -> jatayu_core::Result<Vec<Thread>> {
    let filter = ThreadFilter { snoozed: Some(false), ..ThreadFilter::default() };
    Ok(listed(vault, inbox, &filter)?
        .into_iter()
        .filter(|thread| {
            let Some(invite) = &thread.invite else { return false };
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
            cancelled || ended || answered
        })
        .collect())
}

/// What one category's settings would act on now, each list newest first,
/// free of the row-level protections but not yet asked whether the person
/// wrote in them -- see [`Wrote`].
struct Picks {
    archive_after: Vec<ThreadId>,
    keep: Vec<ThreadId>,
    trash: Vec<ThreadId>,
    /// Of `trash`, the ones the Inbox lists now.
    trash_in_inbox: HashSet<ThreadId>,
}

struct PickContext<'a> {
    inbox: Option<MailboxId>,
    mailboxes: &'a [jatayu_core::mail::Mailbox],
    own: &'a HashSet<String>,
    sent: &'a HashSet<MailboxId>,
    sorting: &'a MailSorting,
    /// Threads of runs the person undid, still in the log: left alone.
    undone: &'a HashSet<ThreadId>,
    now: Timestamp,
}

/// The mailboxes a Trash-after setting looks through: Gmail's All Mail alone
/// when the account has one, since it holds every message once and each label
/// is only a view of it; otherwise every mailbox but Trash, Spam, Sent and
/// Drafts.
fn trash_scope(mailboxes: &[jatayu_core::mail::Mailbox]) -> Vec<MailboxId> {
    let all: Vec<MailboxId> =
        mailboxes.iter().filter(|m| m.role == MailboxRole::All).map(|m| m.id).collect();
    if !all.is_empty() {
        return all;
    }
    mailboxes
        .iter()
        .filter(|m| {
            !matches!(
                m.role,
                MailboxRole::Trash | MailboxRole::Spam | MailboxRole::Sent | MailboxRole::Drafts
            )
        })
        .map(|m| m.id)
        .collect()
}

/// The threads one category's settings would act on now.
fn pick_category(
    vault: &Vault,
    ctx: &PickContext<'_>,
    category: &SortCategory,
) -> jatayu_core::Result<Picks> {
    let settings = &category.settings;
    let filter = sort_filter_for(ctx.sorting, category);
    let (inbox, own, now) = (ctx.inbox, ctx.own, ctx.now);
    let mut rows: HashMap<ThreadId, Thread> = HashMap::new();
    let mut raw_archive = Vec::new();
    let mut raw_keep = Vec::new();
    let mut raw_trash = Vec::new();
    let mut trash_in_inbox = HashSet::new();
    if let Some(inbox) = inbox {
        if let Some(days) = settings.archive_after_days {
            let cutoff = now - SignedDuration::from_hours(24 * i64::from(days));
            for thread in listed(
                vault,
                inbox,
                &ThreadFilter {
                    sort: Some(filter.clone()),
                    last_before: Some(cutoff),
                    snoozed: Some(false),
                    ..ThreadFilter::default()
                },
            )? {
                raw_archive.push(thread.id);
                rows.insert(thread.id, thread);
            }
        }
        if let Some(keep) = settings.keep_newest {
            let all = listed(
                vault,
                inbox,
                &ThreadFilter {
                    sort: Some(filter.clone()),
                    snoozed: Some(false),
                    ..ThreadFilter::default()
                },
            )?;
            // Who a thread is from, by its row: the first participant is the
            // first message's sender. A thread the person started is theirs,
            // and never moved, so it needs no sender.
            let mut by_sender: BTreeMap<String, Vec<(Timestamp, ThreadId)>> = BTreeMap::new();
            for thread in all {
                let Some(first) = thread.participants.first() else { continue };
                let sender = first.email.trim().to_lowercase();
                if sender.contains('@') && !is_own(&sender, own) {
                    by_sender.entry(sender).or_default().push((thread.last_date, thread.id));
                }
                rows.insert(thread.id, thread);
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
        for mailbox in trash_scope(ctx.mailboxes) {
            for thread in listed(vault, mailbox, &filter)? {
                if seen.insert(thread.id) {
                    raw_trash.push(thread.id);
                    rows.entry(thread.id).or_insert(thread);
                }
            }
        }
        // Which of them the Inbox lists, so an Undo knows what to archive
        // again rather than leave in it.
        if let Some(inbox) = inbox {
            trash_in_inbox = listed(vault, inbox, &filter)?.into_iter().map(|t| t.id).collect();
        }
    }
    let free = unprotected(vault, &rows, Some(ctx.sent), ctx.undone)?;
    let mut trash = Vec::new();
    let mut seen = HashSet::new();
    for id in raw_trash {
        if free.contains(&id) && seen.insert(id) {
            trash.push(id);
        }
    }
    let trash_set: HashSet<ThreadId> = trash.iter().copied().collect();
    let mut archive_after = Vec::new();
    let mut seen = HashSet::new();
    for id in raw_archive {
        if free.contains(&id) && !trash_set.contains(&id) && seen.insert(id) {
            archive_after.push(id);
        }
    }
    let mut keep = Vec::new();
    for id in raw_keep {
        if free.contains(&id) && !trash_set.contains(&id) && seen.insert(id) {
            keep.push(id);
        }
    }
    trash_in_inbox.retain(|id| trash_set.contains(id));
    Ok(Picks { archive_after, keep, trash, trash_in_inbox })
}

type Group = (Option<String>, TidyAction, Vec<ThreadId>);

/// What one pass will do in an account: the groups, and which of the
/// threads it moves to Trash the Inbox lists now.
struct Selection {
    groups: Vec<Group>,
    trash_in_inbox: HashSet<ThreadId>,
}

/// The threads of `account`'s runs that the person undid and the log still
/// keeps: Undo is a "leave these where they are", not for an hour only.
fn undone_threads(
    vault: &Vault,
    account: AccountId,
    now: Timestamp,
) -> jatayu_core::Result<HashSet<ThreadId>> {
    let since = now - SignedDuration::from_hours(24 * RUNS_KEEP_DAYS);
    Ok(vault
        .tidy_runs(Some(since))?
        .into_iter()
        .filter(|run| run.undone && run.account == account)
        .flat_map(|run| run.threads)
        .collect())
}

/// The selection for one account: groups to act on, in a deterministic
/// order, capped at [`CAP_PER_ACCOUNT`]. Whether the person wrote in a thread
/// is asked in that order and only until the cap is reached, so an hourly
/// pass reads a few hundred threads whole, not every match.
fn select_account(
    vault: &Vault,
    account: AccountId,
    sorting: &MailSorting,
    now: Timestamp,
    only: Option<&SortCategory>,
) -> jatayu_core::Result<Selection> {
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
    let undone = undone_threads(vault, account, now)?;
    let mut trash_in_inbox = HashSet::new();
    let mut picks: Vec<(String, Picks)> = Vec::new();
    for category in &categories {
        let settings = &category.settings;
        if settings.archive_after_days.is_none()
            && settings.trash_after_days.is_none()
            && settings.keep_newest.is_none()
        {
            continue;
        }
        let ctx = PickContext {
            inbox,
            mailboxes: &mailboxes,
            own: &own,
            sent: &sent,
            sorting,
            undone: &undone,
            now,
        };
        let mut pick = pick_category(vault, &ctx, category)?;
        trash_in_inbox.extend(pick.trash_in_inbox.drain());
        if !pick.archive_after.is_empty() || !pick.keep.is_empty() || !pick.trash.is_empty() {
            picks.push((category.id.clone(), pick));
        }
    }
    // An invitation is answered with a reply of the person's own, so for
    // these alone a message of theirs, or one filed in Sent, is no reason to
    // leave it: archiving an invitation that has had its moment is the point.
    let invites: Vec<ThreadId> = match (only, inbox) {
        (None, Some(inbox)) => {
            let raw = invite_threads(vault, inbox, now, sorting.invites.archive_answered)?;
            let order: Vec<ThreadId> = raw.iter().map(|t| t.id).collect();
            let rows: HashMap<ThreadId, Thread> = raw.into_iter().map(|t| (t.id, t)).collect();
            let free = unprotected(vault, &rows, None, &undone)?;
            order.into_iter().filter(|id| free.contains(id)).collect()
        }
        _ => Vec::new(),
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
    let mut wrote = Wrote::new(vault, &own);
    let mut remaining = CAP_PER_ACCOUNT;
    let mut capped = Vec::new();
    for (category, action, threads) in groups {
        if remaining == 0 {
            break;
        }
        // Only the invitations' group has no category.
        let invitations = category.is_none();
        let mut kept = Vec::new();
        for thread in threads {
            if remaining == 0 {
                break;
            }
            if !invitations && wrote.check(thread) {
                continue;
            }
            kept.push(thread);
            remaining -= 1;
        }
        if !kept.is_empty() {
            capped.push((category, action, kept));
        }
    }
    Ok(Selection { groups: capped, trash_in_inbox })
}

/// How many threads one account's preview reads whole, to leave out those
/// the person wrote in; past it, a match is counted as it stands.
const PREVIEW_READS: usize = 2_000;

/// What `preview_category` counts across every mail account for `category`:
/// everything its settings match now, not only what the first pass would
/// move. `spread` says an account has more than one pass moves, so the work
/// is done over a few hours.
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
        let undone = undone_threads(vault, account.id, now)?;
        let ctx = PickContext {
            inbox,
            mailboxes: &mailboxes,
            own: &own,
            sent: &sent,
            sorting: &sorting,
            undone: &undone,
            now,
        };
        let pick = pick_category(vault, &ctx, category)?;
        let mut wrote = Wrote::new(vault, &own);
        let mut reads = 0usize;
        let mut moves = |ids: Vec<ThreadId>| -> u32 {
            let mut count = 0u32;
            for id in ids {
                if reads < PREVIEW_READS {
                    reads += 1;
                    if wrote.check(id) {
                        continue;
                    }
                }
                count = count.saturating_add(1);
            }
            count
        };
        let trash = moves(pick.trash);
        let archive = moves(pick.archive_after);
        let keep_newest = moves(pick.keep);
        let total = trash.saturating_add(archive).saturating_add(keep_newest);
        counts.trash = counts.trash.saturating_add(trash);
        counts.archive = counts.archive.saturating_add(archive);
        counts.keep_newest = counts.keep_newest.saturating_add(keep_newest);
        counts.spread |= total as usize > CAP_PER_ACCOUNT;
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

/// Archive, then move to Trash, what `selection` picked, logging each group
/// as a run as soon as its move has landed -- so a move that fails after
/// another succeeded still leaves that one undoable. Answers whether
/// anything moved, and the first error.
fn apply_selection(
    vault: &Vault,
    account: AccountId,
    selection: Selection,
    now: Timestamp,
) -> (bool, Option<String>) {
    let origin = Origin::Rule { rule: TIDY_RULE.into() };
    let mut acted = false;
    let mut failed = None;
    let mut batch = Batch::new(TIDY_RULE);
    for (action, kind) in
        [(TidyAction::Archive, OpKind::Archive), (TidyAction::Trash, OpKind::Trash)]
    {
        let groups: Vec<&Group> = selection.groups.iter().filter(|g| g.1 == action).collect();
        let threads: Vec<ThreadId> = groups.iter().flat_map(|g| g.2.iter().copied()).collect();
        if threads.is_empty() {
            continue;
        }
        let ops = match vault.apply_thread_ops(&threads, kind, origin.clone()) {
            Ok(ops) => ops,
            Err(e) => {
                failed.get_or_insert(e.to_string());
                continue;
            }
        };
        acted = true;
        let did = match action {
            TidyAction::Trash => Did::Trashed,
            _ => Did::Archived,
        };
        for op in &ops {
            let OpTarget::Thread(thread) = op.target else { continue };
            let from = newest_sender(vault, thread).unwrap_or_else(|| Address::new("", ""));
            batch.add(did, thread, &from.email, &from.name);
        }
        for (category, action, threads) in groups {
            let mut run = TidyRun::new(now, account, category.clone(), *action, threads.clone());
            if *action == TidyAction::Trash {
                run.outside_inbox = threads
                    .iter()
                    .copied()
                    .filter(|t| !selection.trash_in_inbox.contains(t))
                    .collect();
            }
            if let Err(e) = vault.save_tidy_run(&run) {
                failed.get_or_insert(e.to_string());
            }
        }
    }
    batch.write(vault, now);
    (acted, failed)
}

/// Who the newest message of `thread` that is no draft is from, to name them
/// in what happened.
fn newest_sender(vault: &Vault, thread: ThreadId) -> Option<Address> {
    let (_, messages) = vault.thread(thread).ok()?;
    messages.into_iter().rev().find(|m| !crate::mail::screener::is_draft(m)).map(|m| m.from)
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
            let _ = vault
                .delete_tidy_runs_before(now - SignedDuration::from_hours(24 * RUNS_KEEP_DAYS));
            let selection = select_account(&vault, account_id, &sorting, now, None)?;
            Ok(apply_selection(&vault, account_id, selection, now))
        })
        .await;
        let (acted, failed) = match result {
            Ok(outcome) => outcome,
            Err(e) => (false, Some(e.message)),
        };
        if acted {
            service.notify_mail_write(account.id);
            service.events().changed(crate::events::Change::new(
                crate::events::Kind::Thread,
                crate::events::Op::Updated,
            ));
        }
        if let Some(error) = failed {
            tracing::warn!(%error, account = %account.id, "the tidy pass could not run");
        }
    }
}

/// Archive `thread` after filing when its category skips the Inbox and the
/// Inbox holds it, unless the person starred it or wrote in it, or it has a
/// follow-up. A thread already elsewhere -- an old invitation a body
/// backfill sorts, say -- is left alone rather than sent an Archive op.
/// Answers who it was from when it archived, for what happened.
pub(crate) fn skip_inbox_if_set(
    vault: &Vault,
    account: AccountId,
    thread: ThreadId,
    category: &SortCategory,
) -> jatayu_core::Result<Option<Address>> {
    if !category.settings.skip_inbox {
        return Ok(None);
    }
    let Some(inbox) = vault.mail_inbox(account)? else { return Ok(None) };
    let in_inbox = vault
        .mail_thread_filings(&[thread])?
        .into_iter()
        .any(|(_, _, mailbox, _)| mailbox == inbox);
    if !in_inbox {
        return Ok(None);
    }
    let Ok((thread_row, _)) = vault.thread(thread) else { return Ok(None) };
    if thread_row.starred || thread_row.follow_up.is_some() || thread_row.snoozed_until.is_some() {
        return Ok(None);
    }
    if vault.is_screener_held(thread).unwrap_or(false) {
        return Ok(None);
    }
    let Ok(account_record) = vault.account(account) else { return Ok(None) };
    let own = own_mailboxes(&account_record);
    let sent: HashSet<_> = vault
        .mailboxes(account)?
        .into_iter()
        .filter(|m| m.role == MailboxRole::Sent)
        .map(|m| m.id)
        .collect();
    if person_wrote(vault, thread, &own, &sent) {
        return Ok(None);
    }
    let ops = vault.apply_thread_ops(
        &[thread],
        OpKind::Archive,
        Origin::Rule { rule: SKIP_INBOX_RULE.into() },
    )?;
    if ops.is_empty() {
        return Ok(None);
    }
    Ok(Some(newest_sender(vault, thread).unwrap_or_else(|| Address::new("", ""))))
}
