//! What the mail home draws when nothing is open: today's counts, the last
//! fortnight's arrivals, the noisiest senders, what the tidy pass did, a few
//! suggestions, and a short "worth a look" list.
//!
//! Counts and suggestions come from the same reads the rest of Mail uses --
//! follow-ups, invitations, `sort_counts`, the Screener's waiting list, tidy
//! runs and the cached per-sender readings -- so the home never disagrees
//! with the screens it opens. Only the fortnight's chart and the week's
//! noisy senders read messages directly, in one read; the ninety-day walk
//! behind the readings is the cached one.

use std::collections::{HashMap, HashSet};

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::id::{AccountId, MailMessageId, ThreadId};
use jatayu_core::mail::engagement::SenderReading;
use jatayu_core::mail::spam::UNSUBSCRIBE_GRACE;
use jatayu_core::mail::{
    Address, AttendeeResponse, Category, FollowUpKind, InviteMethod, MailSorting, Message, OpKind,
    OpTarget, SortCategory, Thread, UnsubscribeVia,
};
use jatayu_core::packstore::PackStore;
use jatayu_core::store::mail::ThreadFilter;
use jiff::{SignedDuration, Span, Timestamp, tz::TimeZone};
use serde::Serialize;

use crate::domains::mailcleanup;
use crate::error::CommandResult;
use crate::mail::address::{is_own, own_mailboxes};
use crate::mail::unsubscribe;
use crate::service::{Service, blocking};

/// Threads read per page of a listing.
const PAGE: u32 = 200;
/// The most threads one listing walks before stopping.
const SCAN_CAP: u32 = 20_000;
/// How many days the arrival chart shows.
const CHART_DAYS: i64 = 14;
/// How many days the noisy-sender list looks at.
const NOISY_DAYS: i64 = 7;
/// How many days "worth a look" looks back.
const WORTH_LOOK_DAYS: i64 = 3;
/// At most this many noisy senders are named: more than the card shows, so
/// the next takes the place of one acted on without waiting for this again.
const NOISY_SHOWN: usize = 12;
/// At most this many threads are worth a look.
const WORTH_LOOK_SHOWN: usize = 5;
/// At most this many suggestions are offered at once.
const RECOMMENDATIONS_SHOWN: usize = 4;
/// How many recent messages' headers one sender's way out may read.
const UNSUBSCRIBE_READS: usize = 5;
/// Origin ops scanned for the "you archived these by hand" suggestion.
const PERSON_OPS: u32 = 10_000;

/// What `mail_home` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailHome {
    pub counts: HomeCounts,
    pub days: Vec<HomeDay>,
    pub noisy: Vec<NoisySender>,
    pub tidied: TidySummary,
    pub recommendations: Vec<MailRecommendation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worth_a_look: Vec<MailHomeThread>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeCounts {
    pub replies: u32,
    pub nudges: u32,
    pub invites: u32,
    pub screener: u32,
    pub inbox_threads: u32,
    pub inbox_unread: u32,
}

/// One day of the fortnight's arrivals, split into personal mail (works like
/// Priority or Important) and bulk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeDay {
    /// `YYYY-MM-DD`, in the person's time zone.
    pub date: String,
    pub personal: u32,
    pub bulk: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoisySender {
    pub account: AccountId,
    pub email: String,
    pub name: String,
    pub count: u32,
    pub opened: u32,
    pub unsubscribe: Option<UnsubscribeVia>,
    /// The conversations counted: this week's, still in the Inbox.
    pub threads: Vec<ThreadId>,
    /// They were asked to stop, and this came after they had time to.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ignored_unsubscribe: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TidySummary {
    pub today: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailRecommendation {
    pub id: String,
    pub kind: MailRecommendationKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MailRecommendationKind {
    ArchiveOld { category: String, name: String, count: u32, days: u16 },
    ArchiveAutomatically { category: String, name: String, by_hand: u32, days: u16 },
    Unsubscribe { account: AccountId, email: String, name: Option<String>, unopened: u32 },
    ClearCodes { category: String, count: u32 },
    ArchiveInvites { count: u32 },
    TurnOnScreener,
}

/// One unread thread worth a look: recent, in a category that works like
/// Priority or Important, and not already waiting on the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailHomeThread {
    pub id: ThreadId,
    pub account: AccountId,
    pub subject: String,
    pub from: Address,
    pub date: Timestamp,
}

fn is_draft(message: &Message) -> bool {
    message.flags.draft || message.labels.iter().any(|label| label == "\\Draft")
}

/// The kind of mail `thread` works like: its own category when still in the
/// list, else its message kind, else Other.
fn kind_of(thread: &Thread, sorting: &MailSorting) -> Category {
    thread
        .sorted_as
        .as_ref()
        .and_then(|sorted| sorting.by_id(&sorted.category))
        .map(|category| category.treat_as)
        .or(thread.category)
        .unwrap_or(Category::Other)
}

fn display_name(category: &SortCategory) -> String {
    let name = category.name.trim();
    if name.is_empty() { category.id.clone() } else { name.to_string() }
}

fn count_inbox_older(
    vault: &Vault,
    accounts: &[Account],
    sorting: &MailSorting,
    category: &SortCategory,
    cutoff: Timestamp,
) -> jatayu_core::Result<u32> {
    let filter = ThreadFilter {
        sort: Some(crate::mail::tidy::sort_filter_for(sorting, category)),
        last_before: Some(cutoff),
        snoozed: Some(false),
        ..ThreadFilter::default()
    };
    let mut total = 0u32;
    for account in accounts {
        let Some(inbox) = vault.mail_inbox(account.id)? else { continue };
        let mut cursor: Option<String> = None;
        loop {
            let page = vault.list_threads(inbox, &filter, cursor.as_deref(), PAGE)?;
            total = total.saturating_add(u32::try_from(page.threads.len()).unwrap_or(u32::MAX));
            if total >= SCAN_CAP {
                return Ok(SCAN_CAP);
            }
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
    }
    Ok(total)
}

fn invite_is_archivable(thread: &Thread, archive_answered: bool, now: Timestamp) -> bool {
    let Some(invite) = &thread.invite else { return false };
    let cancelled = invite.method == InviteMethod::Cancel;
    let ended = now > crate::mail::invites::ends_at(invite) + SignedDuration::from_hours(24);
    let answered = matches!(
        invite.my_response,
        Some(AttendeeResponse::Accepted | AttendeeResponse::Tentative | AttendeeResponse::Declined)
    );
    cancelled || ended || (!archive_answered && answered)
}

fn count_archive_invites(
    vault: &Vault,
    accounts: &[Account],
    archive_answered: bool,
    now: Timestamp,
) -> jatayu_core::Result<u32> {
    let filter = ThreadFilter { snoozed: Some(false), ..ThreadFilter::default() };
    let mut total = 0u32;
    for account in accounts {
        let Some(inbox) = vault.mail_inbox(account.id)? else { continue };
        let mut cursor: Option<String> = None;
        loop {
            let page = vault.list_threads(inbox, &filter, cursor.as_deref(), PAGE)?;
            for thread in &page.threads {
                if invite_is_archivable(thread, archive_answered, now) {
                    total = total.saturating_add(1);
                }
            }
            if total >= SCAN_CAP {
                return Ok(SCAN_CAP);
            }
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
    }
    Ok(total)
}

/// How a sender's newest messages say they can be left, if any does.
fn sender_way_out(messages: &[Message], packs: Option<&dyn PackStore>) -> Option<UnsubscribeVia> {
    let mut newest: Vec<&Message> = messages.iter().collect();
    newest.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    if let Some(via) =
        newest.iter().filter_map(|m| m.unsubscribe.as_ref()).find_map(|header| header.via())
    {
        return Some(via);
    }
    for message in newest.iter().take(UNSUBSCRIBE_READS) {
        if let Some(header) = unsubscribe::header_of(packs, message)
            && let Some(via) = header.via()
        {
            return Some(via);
        }
    }
    None
}

struct NoisyRow {
    account: AccountId,
    email: String,
    name: String,
    name_at: Option<Timestamp>,
    count: u32,
    opened: u32,
    ignored_unsubscribe: bool,
    threads: Vec<ThreadId>,
    newest: Vec<Message>,
}

/// What putting a noisy sender's row away is kept under, among the dismissed
/// suggestions.
fn noisy_id(account: AccountId, email: &str) -> String {
    format!("noisy:{account}:{email}")
}

/// When the chart's first day began, in the person's time zone.
fn chart_start(today: jiff::civil::Date, zone: &TimeZone, now: Timestamp) -> Timestamp {
    let oldest = today.checked_sub(Span::new().days(CHART_DAYS - 1)).unwrap_or(today);
    oldest
        .at(0, 0, 0, 0)
        .to_zoned(zone.clone())
        .ok()
        .map(|z| z.timestamp())
        .unwrap_or_else(|| now - SignedDuration::from_hours(24 * CHART_DAYS))
}

/// Each account's messages since the chart began -- read once, for the chart
/// and the week's noisy senders both.
fn fortnight(
    vault: &Vault,
    accounts: &[Account],
    from: Timestamp,
    now: Timestamp,
) -> jatayu_core::Result<HashMap<AccountId, Vec<Message>>> {
    let mut out = HashMap::new();
    for account in accounts {
        out.insert(account.id, vault.mail_between(account.id, from, now)?);
    }
    Ok(out)
}

fn build_days(
    vault: &Vault,
    accounts: &[Account],
    mail: &HashMap<AccountId, Vec<Message>>,
    sorting: &MailSorting,
    today: jiff::civil::Date,
    zone: &TimeZone,
) -> jatayu_core::Result<Vec<HomeDay>> {
    let mut dates = Vec::with_capacity(CHART_DAYS as usize);
    for back in (0..CHART_DAYS).rev() {
        let day = today.checked_sub(Span::new().days(back)).unwrap_or(today);
        dates.push(day.strftime("%Y-%m-%d").to_string());
    }
    let index: HashMap<String, usize> =
        dates.iter().enumerate().map(|(i, d)| (d.clone(), i)).collect();
    let mut days: Vec<HomeDay> =
        dates.into_iter().map(|date| HomeDay { date, personal: 0, bulk: 0 }).collect();

    for account in accounts {
        let Some(inbox) = vault.mail_inbox(account.id)? else { continue };
        let Some(messages) = mail.get(&account.id).filter(|m| !m.is_empty()) else { continue };
        let thread_ids: Vec<ThreadId> =
            messages.iter().map(|m| m.thread_id).collect::<HashSet<_>>().into_iter().collect();
        let in_inbox: HashSet<MailMessageId> = vault
            .mail_thread_filings(&thread_ids)?
            .into_iter()
            .filter(|(_, _, mailbox, _)| *mailbox == inbox)
            .map(|(_, message, _, _)| message)
            .collect();
        let threads: HashMap<ThreadId, Thread> =
            vault.mail_threads(&thread_ids)?.into_iter().map(|t| (t.id, t)).collect();
        let own = own_mailboxes(account);
        for message in messages {
            if !in_inbox.contains(&message.id)
                || is_draft(message)
                || is_own(&message.from.email, &own)
            {
                continue;
            }
            let date = message.date.to_zoned(zone.clone()).date().strftime("%Y-%m-%d").to_string();
            let Some(&at) = index.get(&date) else { continue };
            let kind = threads
                .get(&message.thread_id)
                .map(|thread| kind_of(thread, sorting))
                .unwrap_or(message.category.unwrap_or(Category::Other));
            if matches!(kind, Category::Priority | Category::Important) {
                days[at].personal = days[at].personal.saturating_add(1);
            } else {
                days[at].bulk = days[at].bulk.saturating_add(1);
            }
        }
    }
    Ok(days)
}

/// The week's noisiest senders the person has yet to do something about.
///
/// Only what is still in the Inbox counts, so archiving, binning or marking a
/// sender's mail as spam takes them off, and so does blocking them. Asking
/// one to stop does too: after the few days a list takes to act on it, mail
/// that still comes counts again. A row put away -- [`noisy_id`], dismissed as
/// a suggestion is -- counts only what came after. Whoever is next takes the
/// place of one that goes.
fn build_noisy(
    vault: &Vault,
    accounts: &[Account],
    mail: &HashMap<AccountId, Vec<Message>>,
    packs: Option<&dyn PackStore>,
    now: Timestamp,
) -> jatayu_core::Result<Vec<NoisySender>> {
    let from = now - SignedDuration::from_hours(24 * NOISY_DAYS);
    let screener = vault.screener()?;
    let put_away = vault.mail_home()?;
    // Somebody the person writes to is a correspondent, not noise, however
    // much they send.
    let written_to: HashSet<String> = vault
        .mail_contacts()
        .unwrap_or_default()
        .contacts
        .into_iter()
        .filter(|contact| contact.sent_to > 0)
        .map(|contact| crate::arrivals::mailbox_key(&contact.address))
        .collect();
    let mut grouped: HashMap<(AccountId, String), NoisyRow> = HashMap::new();
    for account in accounts {
        let Some(messages) = mail.get(&account.id).filter(|m| !m.is_empty()) else { continue };
        let Some(inbox) = mailcleanup::inbox_of(&vault.mailboxes(account.id)?) else { continue };
        // The Inbox as it lists: what is on its way out is still filed there
        // until the server has moved it.
        let listed: HashSet<ThreadId> =
            mailcleanup::inbox_threads(vault, inbox, from, ThreadFilter::default(), None)?
                .into_iter()
                .collect();
        if listed.is_empty() {
            continue;
        }
        // The whole fortnight, since a sender may have been asked to stop on
        // mail older than the week.
        let mut asked: HashMap<String, Timestamp> = HashMap::new();
        for message in messages {
            if let Some(at) = message.unsubscribe.as_ref().and_then(|header| header.asked_at) {
                let key = crate::arrivals::mailbox_key(&message.from.email);
                let latest = asked.entry(key).or_insert(at);
                *latest = (*latest).max(at);
            }
        }
        let own = own_mailboxes(account);
        for message in messages {
            if message.date < from
                || !listed.contains(&message.thread_id)
                || is_draft(message)
                || is_own(&message.from.email, &own)
            {
                continue;
            }
            // Personal mail is never noise: only what arrived as bulk counts.
            if matches!(message.category, Some(Category::Priority | Category::Important)) {
                continue;
            }
            let email = crate::arrivals::mailbox_key(&message.from.email);
            if email.is_empty() || written_to.contains(&email) {
                continue;
            }
            let asked = asked.get(&email).copied();
            if asked.is_some_and(|at| message.date <= at + UNSUBSCRIBE_GRACE)
                || put_away
                    .dismissed_at(&noisy_id(account.id, &email), now)
                    .is_some_and(|at| message.date <= at)
                || screener.blocks(&email, now)
            {
                continue;
            }
            let row = grouped.entry((account.id, email.clone())).or_insert_with(|| NoisyRow {
                account: account.id,
                email,
                name: String::new(),
                name_at: None,
                count: 0,
                opened: 0,
                ignored_unsubscribe: asked.is_some(),
                threads: Vec::new(),
                newest: Vec::new(),
            });
            row.count = row.count.saturating_add(1);
            if message.flags.seen {
                row.opened = row.opened.saturating_add(1);
            }
            if !row.threads.contains(&message.thread_id) {
                row.threads.push(message.thread_id);
            }
            let name = message.from.name.trim();
            if !name.is_empty() && row.name_at.is_none_or(|at| message.date >= at) {
                row.name = name.to_string();
                row.name_at = Some(message.date);
            }
            if row.newest.len() < UNSUBSCRIBE_READS {
                row.newest.push(message.clone());
            } else {
                let oldest = row
                    .newest
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, m)| (m.date, m.id))
                    .map(|(i, m)| (i, m.date, m.id));
                if let Some((at, date, id)) = oldest
                    && (message.date, message.id) > (date, id)
                {
                    row.newest[at] = message.clone();
                }
            }
        }
    }
    let mut rows: Vec<NoisyRow> = grouped.into_values().collect();
    for row in &mut rows {
        if row.name.is_empty() {
            row.name = row.email.clone();
        }
    }
    rows.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.email.cmp(&b.email))
            .then_with(|| a.account.cmp(&b.account))
    });
    rows.truncate(NOISY_SHOWN);
    Ok(rows
        .into_iter()
        .map(|row| NoisySender {
            account: row.account,
            email: row.email,
            name: row.name,
            count: row.count,
            opened: row.opened,
            unsubscribe: sender_way_out(&row.newest, packs),
            threads: row.threads,
            ignored_unsubscribe: row.ignored_unsubscribe,
        })
        .collect())
}

fn build_worth_a_look(
    vault: &Vault,
    accounts: &[Account],
    sorting: &MailSorting,
    waiting: &HashSet<ThreadId>,
    now: Timestamp,
) -> jatayu_core::Result<Vec<MailHomeThread>> {
    let cutoff = now - SignedDuration::from_hours(24 * WORTH_LOOK_DAYS);
    let filter =
        ThreadFilter { unread: Some(true), snoozed: Some(false), ..ThreadFilter::default() };
    let mut found: Vec<Thread> = Vec::new();
    for account in accounts {
        let Some(inbox) = vault.mail_inbox(account.id)? else { continue };
        let mut cursor: Option<String> = None;
        let mut mine = 0usize;
        'pages: loop {
            let page = vault.list_threads(inbox, &filter, cursor.as_deref(), PAGE)?;
            for thread in page.threads {
                if thread.last_date < cutoff {
                    break 'pages;
                }
                if waiting.contains(&thread.id) {
                    continue;
                }
                if matches!(kind_of(&thread, sorting), Category::Priority | Category::Important) {
                    found.push(thread);
                    mine += 1;
                    if mine >= WORTH_LOOK_SHOWN {
                        break 'pages;
                    }
                }
            }
            match page.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
    }
    found.sort_by(|a, b| b.last_date.cmp(&a.last_date).then_with(|| a.id.cmp(&b.id)));
    found.truncate(WORTH_LOOK_SHOWN);
    let mut out = Vec::with_capacity(found.len());
    for thread in found {
        let (from, date) = match vault.thread(thread.id) {
            Ok((_, messages)) => match messages.iter().rev().find(|m| !is_draft(m)) {
                Some(message) => (message.from.clone(), message.date),
                None => (
                    thread.participants.first().cloned().unwrap_or_else(|| Address::bare("")),
                    thread.last_date,
                ),
            },
            Err(_) => (
                thread.participants.first().cloned().unwrap_or_else(|| Address::bare("")),
                thread.last_date,
            ),
        };
        out.push(MailHomeThread {
            id: thread.id,
            account: thread.account_id,
            subject: thread.subject.clone(),
            from,
            date,
        });
    }
    Ok(out)
}

fn build_recommendations(
    vault: &Vault,
    accounts: &[Account],
    sorting: &MailSorting,
    readings: &[SenderReading],
    now: Timestamp,
) -> CommandResult<Vec<MailRecommendation>> {
    let account_ids: HashSet<AccountId> = accounts.iter().map(|a| a.id).collect();
    let mut recommendations: Vec<MailRecommendation> = Vec::new();

    // Archive old mail sitting in a category that works like bulk mail.
    let seven_days = now - SignedDuration::from_hours(24 * 7);
    let mut archive_old: Vec<(u32, String, String)> = Vec::new();
    for category in &sorting.categories {
        if category.settings.archive_after_days.is_some() {
            continue;
        }
        if !matches!(
            category.treat_as,
            Category::Promotion | Category::Newsletter | Category::Notification
        ) {
            continue;
        }
        let count = count_inbox_older(vault, accounts, sorting, category, seven_days)?;
        if count >= 20 {
            archive_old.push((count, category.id.clone(), display_name(category)));
        }
    }
    archive_old.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (count, category, name) in archive_old {
        recommendations.push(MailRecommendation {
            id: format!("archiveOld:{category}"),
            kind: MailRecommendationKind::ArchiveOld { category, name, count, days: 7 },
        });
    }

    // Archiving or trashing one category by hand, several times this week.
    let person_ops = vault.ops_by_origin("person", PERSON_OPS)?;
    let mut hand_threads: HashSet<ThreadId> = HashSet::new();
    for op in person_ops {
        if op.created_at < seven_days || !account_ids.contains(&op.account_id) {
            continue;
        }
        if !matches!(op.kind, OpKind::Archive | OpKind::Trash) {
            continue;
        }
        if let OpTarget::Thread(thread) = op.target {
            hand_threads.insert(thread);
        }
    }
    if !hand_threads.is_empty() {
        let ids: Vec<ThreadId> = hand_threads.into_iter().collect();
        let mut by_category: HashMap<String, u32> = HashMap::new();
        for thread in vault.mail_threads(&ids)? {
            let Some(category) = thread.sorted_as.as_ref().map(|s| s.category.clone()) else {
                continue;
            };
            *by_category.entry(category).or_default() += 1;
        }
        let mut picked: Vec<(u32, String, String)> = by_category
            .into_iter()
            .filter_map(|(id, count)| {
                if count < 4 {
                    return None;
                }
                let category = sorting.by_id(&id)?;
                if category.settings.archive_after_days.is_some() {
                    return None;
                }
                Some((count, category.id.clone(), display_name(category)))
            })
            .collect();
        picked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (count, category, name) in picked {
            recommendations.push(MailRecommendation {
                id: format!("archiveAutomatically:{category}"),
                kind: MailRecommendationKind::ArchiveAutomatically {
                    category,
                    name,
                    by_hand: count,
                    days: 3,
                },
            });
        }
    }

    // A newsletter whose latest six are unopened and who offers a way out,
    // as the cached readings say -- no walk of its own.
    let candidate = readings
        .iter()
        .filter(|r| {
            account_ids.contains(&r.account)
                && r.kind == Category::Newsletter
                && r.unread_streak >= 6
                && r.unsubscribe.is_some()
        })
        .min_by(|a, b| {
            b.unread_streak
                .cmp(&a.unread_streak)
                .then_with(|| b.received.cmp(&a.received))
                .then_with(|| a.email.cmp(&b.email))
                .then_with(|| a.account.cmp(&b.account))
        });
    if let Some(reading) = candidate {
        let name = reading.name.trim();
        let name =
            if name.is_empty() || name == reading.email { None } else { Some(name.to_string()) };
        recommendations.push(MailRecommendation {
            id: format!("unsubscribe:{}:{}", reading.account, reading.email),
            kind: MailRecommendationKind::Unsubscribe {
                account: reading.account,
                email: reading.email.clone(),
                name,
                unopened: reading.unread_streak,
            },
        });
    }

    // Old sign-in codes still sitting in an Inbox.
    if let Some(codes) = sorting.by_id("codes") {
        let day_ago = now - SignedDuration::from_hours(24);
        let count = count_inbox_older(vault, accounts, sorting, codes, day_ago)?;
        if count > 0 {
            recommendations.push(MailRecommendation {
                id: format!("clearCodes:{}", codes.id),
                kind: MailRecommendationKind::ClearCodes { category: codes.id.clone(), count },
            });
        }
    }

    // Invitations the tidy pass cannot archive, or past ones still in the Inbox.
    let archive_answered = sorting.invites.archive_answered;
    let invite_count = count_archive_invites(vault, accounts, archive_answered, now)?;
    if invite_count > 0 {
        recommendations.push(MailRecommendation {
            id: "archiveInvites".into(),
            kind: MailRecommendationKind::ArchiveInvites { count: invite_count },
        });
    }

    // The Screener switched off.
    let screener = vault.screener()?;
    if !screener.on {
        recommendations.push(MailRecommendation {
            id: "turnOnScreener".into(),
            kind: MailRecommendationKind::TurnOnScreener,
        });
    }

    let home_state = vault.mail_home()?;
    let mut out = Vec::new();
    for rec in recommendations {
        if out.len() >= RECOMMENDATIONS_SHOWN {
            break;
        }
        if !home_state.is_dismissed(&rec.id, now) {
            out.push(rec);
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn build(
    vault: &Vault,
    accounts: &[Account],
    follow_ups: &[Thread],
    invites: &[Thread],
    readings: &[SenderReading],
    packs: Option<&dyn PackStore>,
    now: Timestamp,
    today: jiff::civil::Date,
    zone: &TimeZone,
) -> CommandResult<MailHome> {
    let sorting = vault.mail_sorting()?;
    let screener = vault.screener()?;
    let selected: HashSet<AccountId> = accounts.iter().map(|a| a.id).collect();

    let replies = follow_ups
        .iter()
        .filter(|t| {
            selected.contains(&t.account_id)
                && t.follow_up.as_ref().is_some_and(|f| f.kind == FollowUpKind::Reply)
        })
        .count();
    let nudges = follow_ups
        .iter()
        .filter(|t| {
            selected.contains(&t.account_id)
                && t.follow_up.as_ref().is_some_and(|f| f.kind == FollowUpKind::Nudge)
        })
        .count();
    let invite_count = invites.iter().filter(|t| selected.contains(&t.account_id)).count();
    let screener_count = screener.waiting.iter().filter(|w| selected.contains(&w.account)).count();

    let mut inbox_threads = 0u32;
    let mut inbox_unread = 0u32;
    for account in accounts {
        let Some(inbox) = vault.mail_inbox(account.id)? else { continue };
        for row in vault.mail_sort_counts(inbox)? {
            inbox_threads =
                inbox_threads.saturating_add(u32::try_from(row.threads).unwrap_or(u32::MAX));
            inbox_unread =
                inbox_unread.saturating_add(u32::try_from(row.unread).unwrap_or(u32::MAX));
        }
    }

    let counts = HomeCounts {
        replies: u32::try_from(replies).unwrap_or(u32::MAX),
        nudges: u32::try_from(nudges).unwrap_or(u32::MAX),
        invites: u32::try_from(invite_count).unwrap_or(u32::MAX),
        screener: u32::try_from(screener_count).unwrap_or(u32::MAX),
        inbox_threads,
        inbox_unread,
    };

    let mail = fortnight(vault, accounts, chart_start(today, zone, now), now)?;
    let days = build_days(vault, accounts, &mail, &sorting, today, zone)?;
    let noisy = build_noisy(vault, accounts, &mail, packs, now)?;
    drop(mail);

    let day_start = today
        .at(0, 0, 0, 0)
        .to_zoned(zone.clone())
        .ok()
        .map(|z| z.timestamp())
        .unwrap_or_else(|| now - SignedDuration::from_hours(24));
    let runs = vault.tidy_runs(Some(day_start))?;
    let mut tidied_today = 0u32;
    let mut last_run = None;
    for run in &runs {
        if run.undone || !selected.contains(&run.account) {
            continue;
        }
        if last_run.is_none() {
            last_run = Some(run.id.clone());
        }
        tidied_today =
            tidied_today.saturating_add(u32::try_from(run.threads.len()).unwrap_or(u32::MAX));
    }

    let mut waiting: HashSet<ThreadId> = follow_ups
        .iter()
        .filter(|t| {
            selected.contains(&t.account_id)
                && t.follow_up.as_ref().is_some_and(|f| f.kind == FollowUpKind::Reply)
        })
        .map(|t| t.id)
        .collect();
    waiting.extend(invites.iter().filter(|t| selected.contains(&t.account_id)).map(|t| t.id));
    let worth_a_look = build_worth_a_look(vault, accounts, &sorting, &waiting, now)?;

    let recommendations = build_recommendations(vault, accounts, &sorting, readings, now)?;

    Ok(MailHome {
        counts,
        days,
        noisy,
        tidied: TidySummary { today: tidied_today, last_run },
        recommendations,
        worth_a_look,
    })
}

/// Build the mail home over every mail account, or only those `accounts`
/// names.
pub async fn mail_home(
    service: &std::sync::Arc<Service>,
    accounts: Option<Vec<AccountId>>,
) -> CommandResult<MailHome> {
    let vault = service.require()?;
    let now = service.now();
    let today = service.today();
    let zone = service.zone();
    let wanted: Option<HashSet<AccountId>> = accounts.map(|list| list.into_iter().collect());
    let all = vault.accounts()?;
    let accounts: Vec<Account> = all
        .into_iter()
        .filter(|a| a.services.mail && wanted.as_ref().is_none_or(|set| set.contains(&a.id)))
        .collect();
    let selected: HashSet<AccountId> = accounts.iter().map(|a| a.id).collect();

    let follow_ups: Vec<Thread> = crate::mail::followup::follow_ups(service, None)
        .await?
        .into_iter()
        .filter(|t| selected.contains(&t.account_id))
        .collect();
    let invites: Vec<Thread> = crate::mail::invites::invites(service, None)
        .await?
        .into_iter()
        .filter(|t| selected.contains(&t.account_id))
        .collect();
    let readings: Vec<SenderReading> =
        crate::mail::engagement::readings(service, service.sender_readings())
            .await?
            .into_iter()
            .filter(|r| selected.contains(&r.account))
            .collect();
    let packs = service.packs();
    blocking(move || {
        build(
            &vault,
            &accounts,
            &follow_ups,
            &invites,
            &readings,
            packs.as_deref(),
            now,
            today,
            &zone,
        )
    })
    .await
}
