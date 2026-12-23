//! Quick Cleanup: who is filling the Inbox, and which threads would clear
//! them out of it.
//!
//! One read, `inbox_senders`. The interface draws its answer as a list of
//! senders -- "The Weekly, 41 messages, 38 unread" -- each with an archive
//! and a trash button that hand every thread the row names to the ordinary
//! `archive` and `trash` commands, undo and all. So nothing here writes,
//! and nothing here needs a confirmation of its own: the moves go through
//! the same doors a person's own selection does. The counting itself is
//! [`jatayu_core::mail::cleanup::inbox_senders`], tested there; what is
//! here is the window, which accounts, who "you" are, and which threads are
//! still in each Inbox -- and of those, which are the kind asked for.
//!
//! The second read, `sender_mail`, answers "Remove all from a sender": every
//! thread from one address in one account, in every folder but Trash and
//! Spam, split into the ones to move and the ones kept because the person
//! wrote in them or starred them. It asks the search index first and
//! confirms every candidate against the thread's own messages -- the index
//! files a message under one mailbox only, and its `from:` clause can match
//! a display name or a partial address, so neither is the answer by itself.
//! When the index is not ready, it falls back to reading the account's stored
//! messages. Nothing here writes either: the interface hands the named
//! threads to the ordinary trash and unsubscribe commands.
//!
//! # Narrowing it down
//!
//! Three filters, each optional and all of them together: an inbox tab
//! (`category`), one of the person's own sorted categories (`sortedAs`), and
//! words to find in a sender's name or address (`query`). The first two
//! pick *threads*, not senders, because one sender often sends several
//! kinds of mail -- a shop's receipts and its promotions -- and clearing out
//! the promotions must leave the receipts where they are. A sender's row
//! then counts, and its buttons move, only their threads of that kind. The
//! third picks senders, and is applied before `limit` rather than after it,
//! so the one sender somebody types the name of is found however far down
//! the ranking they are.
//!
//! # Older than
//!
//! `olderThanDays` turns the window round: everything still in the Inbox
//! from before that many days ago, so somebody can clear out a sender's
//! back catalogue and keep their last month. It too picks *threads*, and by
//! the thread's newest message anywhere, not by each message's own date:
//! the buttons move whole conversations, and a conversation with a reply
//! from last week is not old mail, whatever date its first message carries
//! -- deleting it would delete the reply too. Such a thread is left out
//! whole, and so is everything in it.
//!
//! # Why only what is still in the Inbox
//!
//! Mail somebody already archived is not cluttering anything, and a row built
//! from it would offer to clean up nothing. Counting only what is in the Inbox
//! is also what makes the list honest after it has been used -- a sender whose
//! threads were just archived has nothing left in the Inbox, and simply
//! drops off the next read, rather than lingering with a count that no
//! longer describes anything a button could act on. Snoozed threads are left
//! out on the same terms: the person has already said what happens to them,
//! and the Inbox is not showing them.
//!
//! The same goes for each message. A thread is listed in the Inbox because
//! one of its messages is there, and the rest of it may be archived, in Trash
//! or in Spam, so only the messages filed in the Inbox are counted. Somebody
//! whose only message in a conversation was archived long ago has no row for
//! it: their button would otherwise move the reply that brought it back.
//!
//! The buttons still move a conversation whole, so they can move more than a
//! row counted -- see `jatayu_core::mail::cleanup`'s module docs.
//!
//! # Unsubscribing
//!
//! Each row also says how unsubscribing from that sender would go, and when
//! the person last asked them, so the interface can offer the button only
//! where there is a way out and say "asked on 26 Nov" where it was used. Both
//! come from what the counted messages kept of their `List-Unsubscribe`
//! header. Mail synced before headers were kept has none, so for a row with
//! nothing kept the sender's newest counted message has its header read from
//! its own bytes -- see [`crate::mail::unsubscribe::header_of`] -- for at
//! most [`MAX_HEADER_READS`] rows a call, busiest first. Nothing is written:
//! the unsubscribe itself keeps what it read. The button hands the row's
//! threads and sender to the `unsubscribe` command, which looks again.
//!
//! # What each row says about its sender
//!
//! Whether the person ever read or answered them, whether their domain is one
//! mail rarely comes from, whether they were blocked, and whether all of that
//! adds up to spam: `jatayu_core::mail::cleanup::fill_in`, from who the person
//! deals with and from every message the sender ever sent
//! ([`crate::mail::senders`]). The second reads the whole of every account, so
//! a call only waits for it with `history: true`. Without, a row has it when
//! it was counted in the last few minutes and otherwise says nothing that
//! needs it, so the list can be drawn at once and asked for again after.
//!
//! # Gating
//!
//! The `Mail` scope, and nothing finer -- the same as `mail_activity`, which
//! decrypts the same messages to count the same senders for the Overview,
//! and `list_threads`, whose rows these thread ids are.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::mail::unsubscribe;
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, ThreadId};
use jatayu_core::mail::cleanup::{self, Decided, InboxSender};
use jatayu_core::mail::{
    Category, Mailbox, MailboxRole, Message, UnsubscribeVia, Verdict, mailbox_key, organisation,
};
use jatayu_core::packstore::PackStore;
use jatayu_core::store::mail::ThreadFilter;
use jatayu_core::{Clause, MailQuery, MailSearch, QueryGroup, QueryOp, TextMatch};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use super::mail::SenderRef;
use crate::mail::screener::is_draft;
use crate::mail::senders::{self, Histories};

/// The longest window `inbox_senders` will count in days: a year. Past
/// that, a caller asks for no window at all -- `days` left out -- which
/// counts every message the Inbox still holds, however old.
///
/// The count decrypts the messages still in the Inbox, not every message in
/// the account. All time is still bounded, by what an
/// Inbox holds rather than by a date: message records only, not bodies --
/// about 100 MB for fifty thousand messages -- and [`MAX_INBOX_THREADS`] on
/// the walk. Somebody clearing out an Inbox that has been filling for five
/// years needs the five years.
const MAX_DAYS: u32 = 365;

/// The furthest back `olderThanDays` may start: ten years. A cutoff past
/// that would leave nothing anybody still has in an Inbox to count.
const MAX_OLDER_THAN_DAYS: u32 = 3_650;

/// How many senders a caller gets when it does not say.
const DEFAULT_LIMIT: u32 = 20;

/// The most senders one call lists: as many as one Inbox's walk can turn
/// up, since every sender needs a thread and the walk reads at most
/// [`MAX_INBOX_THREADS`]. Quick Cleanup asks for all of them, once, and
/// pages and filters them itself. The count costs the same however many
/// rows it answers with, and a list already on hand answers typing at once,
/// where asking again for each word typed would run the whole count again.
const MAX_LIMIT: u32 = MAX_INBOX_THREADS as u32;

/// The longest `query` is taken. A sender's address is at most 254
/// characters; words beyond that could not all be in one.
const MAX_QUERY_CHARS: usize = 254;

/// How many of an Inbox's threads are read per page while collecting which
/// threads are still in it -- ids are all that is kept, so a large page
/// costs a decrypt each and nothing more.
const INBOX_PAGE: u32 = 500;

/// The most threads read from any one Inbox, however far back the window
/// reaches. A backstop for an Inbox of tens of thousands of threads inside
/// the window, not a limit anybody is expected to meet: what stops the walk
/// in practice is reaching threads older than the window, see
/// [`inbox_threads`]. "Older than" leaves the newer threads out in the
/// store, before any is read, so there the walk reads only threads that
/// can count, and the cap is still only for an Inbox of twenty thousand old
/// ones.
const MAX_INBOX_THREADS: usize = 20_000;

/// The most messages one call reads the header of from their own bytes, for
/// rows whose counted mail kept none -- see "Unsubscribing" in the module
/// docs. Each is a decrypt of one stored message; past this many, a row just
/// does not offer the button until the sender's newer mail arrives with its
/// header kept.
const MAX_HEADER_READS: usize = 2_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxSendersArgs {
    /// How far back to count, in days, ending now: 1 to `MAX_DAYS`. Absent
    /// or `null` counts everything still in the Inbox, however old.
    #[serde(default)]
    pub days: Option<u32>,
    /// Whose Inboxes to count. Every account with mail switched on when
    /// absent; an id that names no account counts nothing.
    #[serde(default)]
    pub accounts: Option<Vec<AccountId>>,
    /// How many senders to list: `DEFAULT_LIMIT` when absent, and held to
    /// `1..=MAX_LIMIT` either way.
    #[serde(default)]
    pub limit: Option<u32>,
    /// Only threads filed under this inbox tab -- `Thread::category`, what
    /// the tabs themselves list by. Every tab when absent.
    #[serde(default)]
    pub category: Option<Category>,
    /// Only threads a decision model sorted into this one of the person's
    /// own categories, by its id (`SortCategory::id`, Settings → Mail
    /// sorting). An id that names no category counts nothing.
    #[serde(default)]
    pub sorted_as: Option<String>,
    /// Only senders whose address or name holds every word of this -- see
    /// [`InboxSender::matches`]. Blank or absent lists everybody.
    #[serde(default)]
    pub query: Option<String>,
    /// Only threads with nothing newer than this many days, 1 to
    /// `MAX_OLDER_THAN_DAYS` -- see "Older than" in the module docs. With
    /// `days` as well, the window runs from `days` ago to `olderThanDays`
    /// ago, and so must start before it ends.
    #[serde(default)]
    pub older_than_days: Option<u32>,
    /// Wait for every sender's whole history to be counted, when it has not
    /// been lately -- see "What each row says about its sender" in the module
    /// docs. Without, rows have it only if that costs nothing.
    #[serde(default)]
    pub history: Option<bool>,
}

async fn inbox_senders(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: InboxSendersArgs,
) -> CommandResult<Vec<InboxSender>> {
    if let Some(days) = args.days
        && !(1..=MAX_DAYS).contains(&days)
    {
        return Err(CommandError::new(
            codes::INVALID,
            format!(
                "count between 1 and {MAX_DAYS} days back, or leave the days out for all of it"
            ),
        ));
    }
    if let Some(older) = args.older_than_days {
        if !(1..=MAX_OLDER_THAN_DAYS).contains(&older) {
            return Err(CommandError::new(
                codes::INVALID,
                format!("count mail older than 1 to {MAX_OLDER_THAN_DAYS} days"),
            ));
        }
        if args.days.is_some_and(|days| days <= older) {
            return Err(CommandError::new(
                codes::INVALID,
                "nothing is both that recent and that old: the window has to start before it ends",
            ));
        }
    }
    let query = args.query.unwrap_or_default();
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(CommandError::new(
            codes::INVALID,
            format!("look for at most {MAX_QUERY_CHARS} characters of a name or address"),
        ));
    }
    let limit = args.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize;
    let vault = svc.require()?;
    let packs = svc.packs();
    let now = svc.now();
    let histories = if args.history == Some(true) {
        Some(senders::histories(&svc, svc.sender_histories()).await?)
    } else {
        svc.sender_histories().fresh(now)
    };
    let days_ago = |days: u32| now - SignedDuration::from_hours(i64::from(days) * 24);
    let since = args.days.map_or(Timestamp::MIN, days_ago);
    // Which threads count -- see "Narrowing it down" and "Older than" in
    // the module docs.
    let filter = ThreadFilter {
        category: args.category,
        last_before: args.older_than_days.map(days_ago),
        ..Default::default()
    };
    blocking(move || {
        // A backend with no accounts has no mail either -- see
        // `domains::insights`, which asks the same question first.
        if !vault.supports_accounts() {
            return Ok(Vec::new());
        }
        let me = super::insights::me(&vault)?;
        let accounts: Vec<AccountId> = match args.accounts {
            Some(mut ids) => {
                // The same account named twice would count its mail twice.
                ids.sort();
                ids.dedup();
                ids
            }
            None => {
                vault.accounts()?.into_iter().filter(|a| a.services.mail).map(|a| a.id).collect()
            }
        };

        let mut messages = Vec::new();
        for account in accounts {
            // An account that has not synced an Inbox yet has nothing in
            // one to clean up.
            let Some(inbox) = inbox_of(&vault.mailboxes(account)?) else { continue };
            let sorted_as = args.sorted_as.as_deref();
            messages.extend(inbox_messages(&vault, inbox, since, filter.clone(), sorted_as)?);
        }
        let mut senders = cleanup::inbox_senders(&messages, &me, since, usize::MAX);
        senders.retain(|s| s.matches(&query));
        senders.truncate(limit);
        read_unsubscribe(&mut senders, &messages, packs.as_deref());
        describe(&vault, &mut senders, histories.as_deref(), now)?;
        Ok(senders)
    })
    .await
}

/// Say of each sender what the person did with their mail -- see "What each
/// row says about its sender" in the module docs.
fn describe(
    vault: &Vault,
    senders: &mut [InboxSender],
    histories: Option<&Histories>,
    now: Timestamp,
) -> jatayu_core::Result<()> {
    let screener = vault.screener()?;
    let familiar = senders::familiar(vault, &screener)?;
    for sender in senders {
        let history = histories.map(|all| {
            all.get(&mailbox_key(&sender.email))
                .cloned()
                // Their first message came since the count: the row's own
                // numbers are all there is.
                .unwrap_or_else(|| cleanup::SenderHistory::from_row(sender))
        });
        let decided = match screener.decided(&sender.email, now).map(|d| &d.verdict) {
            Some(Verdict::Block) => Decided { blocked: true, ..Decided::default() },
            Some(Verdict::Allow { .. } | Verdict::Keep { .. }) => {
                Decided { allowed: true, ..Decided::default() }
            }
            None => Decided::default(),
        };
        let domain = organisation(&sender.email, &screener);
        cleanup::fill_in(sender, history, &familiar, domain, decided);
    }
    Ok(())
}

/// Fill in [`InboxSender::unsubscribe`] for the rows whose counted messages
/// kept no header, from their newest message's own bytes -- see
/// "Unsubscribing" in the module docs. `messages` is what the rows were
/// counted from, so each row's newest message is already in hand and only
/// its bytes are read, at most [`MAX_HEADER_READS`] of them.
fn read_unsubscribe(
    senders: &mut [InboxSender],
    messages: &[Message],
    packs: Option<&dyn PackStore>,
) {
    if packs.is_none() {
        return;
    }
    let by_id: HashMap<MailMessageId, &Message> = messages.iter().map(|m| (m.id, m)).collect();
    let mut reads = 0;
    for sender in senders.iter_mut().filter(|s| s.unsubscribe.is_none()) {
        let Some(&newest) = by_id.get(&sender.newest) else { continue };
        // Only a real read of a message's bytes counts against the budget:
        // one already read this run is answered from memory, and once the
        // budget is spent those are still answered.
        if unsubscribe::reads_bytes(packs, newest) {
            if reads >= MAX_HEADER_READS {
                continue;
            }
            reads += 1;
        }
        sender.unsubscribe = unsubscribe::header_of(packs, newest).and_then(|h| h.via());
    }
}

/// The most threads one sender's `sender_mail` answer names. Quick Cleanup
/// tops out at as many as one Inbox can hold; a decade of a busy sender's
/// archived mail is still bounded here so one press of Remove all cannot
/// grow without limit.
const MAX_SENDER_THREADS: usize = 20_000;

/// How many search hits one page asks the index for while collecting a
/// sender's threads. Results come newest first, so capping the threads found
/// keeps the newest ones.
const SENDER_SEARCH_PAGE: usize = 500;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SenderMailArgs {
    /// The senders to look for, each in one account.
    pub senders: Vec<SenderRef>,
}

/// One sender's mail in one account, as "Remove all from …" sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SenderMail {
    pub account: AccountId,
    /// Lower-cased and trimmed.
    pub email: String,
    /// The display name on their newest message that carried one, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The threads to move to Trash, newest first.
    pub threads: Vec<ThreadId>,
    /// Threads left alone: the person wrote in them, or starred them.
    pub kept: u32,
    /// Those of theirs still in the Inbox and not snoozed, newest first --
    /// the ones the person wrote in or starred included: what archiving, or
    /// marking read, their mail means.
    pub inbox: Vec<ThreadId>,
    /// How unsubscribing from them would go, as `InboxSender` says it, so the
    /// interface can offer it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribe: Option<UnsubscribeVia>,
}

/// Every thread from each sender in their account, in every folder except
/// Trash and Spam: what a "Remove all from …" press would move and what it
/// would leave, without writing anything.
async fn sender_mail(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SenderMailArgs,
) -> CommandResult<Vec<SenderMail>> {
    let vault = svc.require()?;
    let packs = svc.packs();
    let index = svc.mail_index();
    blocking(move || {
        if !vault.supports_accounts() {
            return Ok(Vec::new());
        }
        let mut seen = HashSet::new();
        let mut wanted: Vec<(AccountId, String)> = Vec::new();
        for sender in args.senders {
            let email = sender.email.trim().to_lowercase();
            if seen.insert((sender.account, crate::arrivals::mailbox_key(&email))) {
                wanted.push((sender.account, email));
            }
        }
        // The index first, per sender; whoever it cannot answer for is
        // looked up in one walk of their account's mail, however many of
        // them there are.
        let mut candidates: Vec<Option<Vec<ThreadId>>> = wanted
            .iter()
            .map(|(account, email)| {
                index
                    .as_deref()
                    .filter(|index| !index.rebuild_needed())
                    .and_then(|index| index_threads(index, *account, email))
                    .filter(|ids| !ids.is_empty())
            })
            .collect();
        let mut unanswered: HashMap<AccountId, HashSet<String>> = HashMap::new();
        for ((account, email), found) in wanted.iter().zip(&candidates) {
            if found.is_none() {
                unanswered.entry(*account).or_default().insert(crate::arrivals::mailbox_key(email));
            }
        }
        let mut walked: HashMap<(AccountId, String), Vec<ThreadId>> = HashMap::new();
        for (account, keys) in unanswered {
            for (key, ids) in fallback_threads(&vault, account, &keys)? {
                walked.insert((account, key), ids);
            }
        }
        let mut results = Vec::with_capacity(wanted.len());
        let mut reads = 0usize;
        // What the Inbox lists, by id: a thread already on its way out is
        // still filed there.
        let mut inboxes: HashMap<AccountId, HashSet<ThreadId>> = HashMap::new();
        for ((account, email), found) in wanted.into_iter().zip(candidates.iter_mut()) {
            let ids = match found.take() {
                Some(ids) => ids,
                None => walked
                    .remove(&(account, crate::arrivals::mailbox_key(&email)))
                    .unwrap_or_default(),
            };
            let inbox = match inboxes.entry(account) {
                Entry::Occupied(listed) => listed.into_mut(),
                Entry::Vacant(unread) => {
                    let inbox = inbox_of(&vault.mailboxes(account)?);
                    unread.insert(match inbox {
                        Some(inbox) => {
                            let all = ThreadFilter::default();
                            inbox_threads(&vault, inbox, Timestamp::MIN, all, None)?
                                .into_iter()
                                .collect()
                        }
                        None => HashSet::new(),
                    })
                }
            };
            results.push(sender_mail_for(
                &vault,
                packs.as_deref(),
                account,
                email,
                ids,
                inbox,
                &mut reads,
            )?);
        }
        Ok(results)
    })
    .await
}

/// [`sender_mail`]'s work for one sender.
fn sender_mail_for(
    vault: &Vault,
    packs: Option<&dyn PackStore>,
    account: AccountId,
    email: String,
    candidates: Vec<ThreadId>,
    listed: &HashSet<ThreadId>,
    reads: &mut usize,
) -> CommandResult<SenderMail> {
    let empty = |email: String| SenderMail {
        account,
        email,
        name: None,
        threads: Vec::new(),
        kept: 0,
        inbox: Vec::new(),
        unsubscribe: None,
    };
    let account_record = match vault.account(account) {
        Ok(record) => record,
        Err(jatayu_core::Error::NotFound { .. }) => return Ok(empty(email)),
        Err(e) => return Err(e.into()),
    };
    let own = crate::mail::address::own_mailboxes(&account_record);
    let sender_key = crate::arrivals::mailbox_key(&email);
    let excluded: HashSet<MailboxId> =
        vault.mailboxes(account)?.into_iter().filter(|m| m.role.empties()).map(|m| m.id).collect();

    // Which messages still live somewhere other than Trash or Spam: a thread
    // reached only there has nothing to remove.
    let mut filed_outside = HashSet::new();
    for (_, message, mailbox, _) in vault.mail_thread_filings(&candidates)? {
        if !excluded.contains(&mailbox) {
            filed_outside.insert(message);
        }
    }

    let mut kept = 0u32;
    let mut remove: Vec<(Timestamp, ThreadId)> = Vec::new();
    let mut in_inbox: Vec<(Timestamp, ThreadId)> = Vec::new();
    let mut sender_messages: Vec<Message> = Vec::new();
    for id in candidates {
        let (thread, messages) = match vault.thread(id) {
            Ok(found) => found,
            Err(jatayu_core::Error::NotFound { .. }) => continue,
            Err(e) => return Err(e.into()),
        };
        let theirs: Vec<&Message> = messages
            .iter()
            .filter(|m| {
                !is_draft(m)
                    && crate::arrivals::mailbox_key(&m.from.email) == sender_key
                    && filed_outside.contains(&m.id)
            })
            .collect();
        if theirs.is_empty() {
            continue;
        }
        sender_messages.extend(theirs.into_iter().cloned());
        if listed.contains(&thread.id) {
            in_inbox.push((thread.last_date, thread.id));
        }
        let wrote = messages
            .iter()
            .any(|m| !is_draft(m) && crate::mail::address::is_own(&m.from.email, &own));
        if wrote || thread.starred {
            kept += 1;
        } else {
            remove.push((thread.last_date, thread.id));
        }
    }

    // Newest first, so a capped answer keeps the most recent conversations
    // and the unsubscribe looks at the newest mail first.
    let newest_first = |mut dated: Vec<(Timestamp, ThreadId)>| -> Vec<ThreadId> {
        dated.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        dated.into_iter().take(MAX_SENDER_THREADS).map(|(_, id)| id).collect()
    };
    let threads = newest_first(remove);
    let inbox = newest_first(in_inbox);

    sender_messages.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    let name = sender_messages
        .iter()
        .map(|m| m.from.name.trim())
        .find(|name| !name.is_empty())
        .map(str::to_string);
    let unsubscribe = unsubscribe_via(&sender_messages, packs, reads);

    Ok(SenderMail { account, email, name, threads, kept, inbox, unsubscribe })
}

/// Ask the search index for messages from `email` in `account`. No `in:`
/// clause is used: searching the whole account reaches every folder, and the
/// confirmation step leaves Trash and Spam out.
fn index_threads(index: &dyn MailSearch, account: AccountId, email: &str) -> Option<Vec<ThreadId>> {
    let query = MailQuery {
        any_of: vec![QueryGroup {
            clauses: vec![Clause {
                op: QueryOp::From(TextMatch { text: email.trim().to_lowercase(), phrase: false }),
                negate: false,
            }],
        }],
        accounts: vec![account.to_string()],
        threads: None,
    };
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut cursor = None;
    loop {
        let page = index.search(&query, SENDER_SEARCH_PAGE, cursor).ok()?;
        for hit in page.hits {
            let Ok(id) = hit.thread_key.parse::<ThreadId>() else { continue };
            if seen.insert(id) {
                found.push(id);
                if found.len() >= MAX_SENDER_THREADS {
                    return Some(found);
                }
            }
        }
        match page.next {
            Some(next) => cursor = Some(next),
            None => return Some(found),
        }
    }
}

/// Walk the account's stored messages once for every sender in `keys`
/// (mailbox keys), giving each one's threads newest first. Slower than the
/// index, and what runs when the index has nothing to say -- a fresh or
/// partly filled index cannot be told apart from a sender with no mail. One
/// message at a time, never the whole account in memory; the confirmation
/// step leaves out what is only in Trash or Spam.
fn fallback_threads(
    vault: &Vault,
    account: AccountId,
    keys: &HashSet<String>,
) -> jatayu_core::Result<HashMap<String, Vec<ThreadId>>> {
    let mut newest: HashMap<String, HashMap<ThreadId, (Timestamp, MailMessageId)>> = HashMap::new();
    vault.each_mail_message(account, &mut |message| {
        if is_draft(&message) {
            return;
        }
        let key = crate::arrivals::mailbox_key(&message.from.email);
        if !keys.contains(&key) {
            return;
        }
        let entry = newest
            .entry(key)
            .or_default()
            .entry(message.thread_id)
            .or_insert((message.date, message.id));
        if (message.date, message.id) > *entry {
            *entry = (message.date, message.id);
        }
    })?;
    Ok(newest
        .into_iter()
        .map(|(key, threads)| {
            let mut ids: Vec<(Timestamp, MailMessageId, ThreadId)> =
                threads.into_iter().map(|(id, (date, message))| (date, message, id)).collect();
            ids.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
            (key, ids.into_iter().take(MAX_SENDER_THREADS).map(|(_, _, id)| id).collect())
        })
        .collect())
}

/// How unsubscribing from a sender would go: the newest kept header, or the
/// newest message's own bytes when none kept one -- the same rule
/// [`read_unsubscribe`] applies to Quick Cleanup's rows, sharing its budget.
fn unsubscribe_via(
    messages: &[Message],
    packs: Option<&dyn PackStore>,
    reads: &mut usize,
) -> Option<UnsubscribeVia> {
    if let Some(via) = messages.iter().filter_map(|m| m.unsubscribe.as_ref()).find_map(|h| h.via())
    {
        return Some(via);
    }
    let newest = messages.first()?;
    let packs = packs?;
    if unsubscribe::reads_bytes(Some(packs), newest) {
        if *reads >= MAX_HEADER_READS {
            return None;
        }
        *reads += 1;
    }
    unsubscribe::header_of(Some(packs), newest).and_then(|h| h.via())
}

/// The mailbox that is an account's Inbox: the one synced with
/// [`MailboxRole::Inbox`] -- on Gmail, the `\Inbox` label's row, see
/// `crate::mail::sync::discovery` -- or, on a server that never said which of
/// its folders was which, the one named `INBOX`, the name IMAP reserves for
/// it (and spells without regard to case). The leading backslashes are
/// ignored so a Gmail account synced before `\Inbox` was resolved to its
/// role -- its row still `Other`, named `\Inbox`, or `\\Inbox` from before
/// `unescape_imap_quoted` -- is found too, the same gap the interface's own
/// `promoteGmailInbox` closes for the mailbox list. `None` when there is
/// neither.
///
/// The Feed's newsletter finder asks the same, so the two agree about what
/// an Inbox is.
pub(crate) fn inbox_of(mailboxes: &[Mailbox]) -> Option<MailboxId> {
    let named_inbox =
        |m: &&Mailbox| m.remote_name.trim_start_matches('\\').eq_ignore_ascii_case("INBOX");
    mailboxes
        .iter()
        .find(|m| m.role == MailboxRole::Inbox)
        .or_else(|| mailboxes.iter().find(named_inbox))
        .map(|m| m.id)
}

/// What is in `inbox` to be counted: the messages filed there in the threads
/// [`inbox_threads`] finds, see the module docs. Only these are decrypted,
/// rather than every message in the window across every folder of the account.
/// Also the Feed's way into the newsletters in an Inbox, with `filter` asking
/// for that category.
pub(crate) fn inbox_messages(
    vault: &Vault,
    inbox: MailboxId,
    since: Timestamp,
    filter: ThreadFilter,
    sorted_as: Option<&str>,
) -> jatayu_core::Result<Vec<Message>> {
    let threads = inbox_threads(vault, inbox, since, filter, sorted_as)?;
    vault.mail_filed_in(inbox, &threads)
}

/// Every thread still in `inbox` -- not snoozed, and passing `filter` and
/// `sorted_as` -- with activity there since `since`.
///
/// The tab and the age are asked of the store, from clear columns, so a
/// thread that cannot count is never read; `filter.snoozed` is always
/// replaced with "not snoozed". The sorted category is sealed inside each
/// thread, so it is checked here on the page that comes back.
///
/// Pages newest first and stops at the first page whose last thread's
/// `last_date` is before `since`. That stop is safe because a listed thread's
/// `last_date` is what the list is ordered by, and no Inbox message of its is
/// newer: that date is the newest of what is filed there and what was sent in
/// the thread. So once one row's is before the window, its newest Inbox message
/// is too, and every row after it in the order is older still: no later thread
/// has an Inbox message in the window, and an Inbox message is all that is
/// counted.
/// [`MAX_INBOX_THREADS`] stops the walk regardless.
pub(crate) fn inbox_threads(
    vault: &Vault,
    inbox: MailboxId,
    since: Timestamp,
    filter: ThreadFilter,
    sorted_as: Option<&str>,
) -> jatayu_core::Result<Vec<ThreadId>> {
    let awake = ThreadFilter { snoozed: Some(false), ..filter };
    let mut found = Vec::new();
    let mut cursor: Option<String> = None;
    let mut read = 0usize;
    // With no sorted category to check, nothing sealed is needed: the same
    // walk over ids and the dates they are listed by.
    if sorted_as.is_none() {
        loop {
            let (page, next) =
                vault.mail_thread_keys(inbox, &awake, cursor.as_deref(), INBOX_PAGE)?;
            read += page.len();
            let past_the_window = page.last().is_some_and(|(_, date)| *date < since);
            found.extend(page.iter().map(|(id, _)| *id));
            match next {
                Some(next) if !past_the_window && read < MAX_INBOX_THREADS => cursor = Some(next),
                _ => return Ok(found),
            }
        }
    }
    loop {
        let page = vault.list_threads(inbox, &awake, cursor.as_deref(), INBOX_PAGE)?;
        read += page.threads.len();
        // Judged on the whole page, before the sorted category thins it:
        // the order is by date whatever a thread was sorted into.
        let past_the_window = page.threads.last().is_some_and(|t| t.last_date < since);
        found.extend(
            page.threads
                .iter()
                .filter(|t| {
                    sorted_as.is_none_or(|id| {
                        t.sorted_as.as_ref().is_some_and(|sorted| sorted.category == id)
                    })
                })
                .map(|t| t.id),
        );
        match page.next_cursor {
            Some(next) if !past_the_window && read < MAX_INBOX_THREADS => cursor = Some(next),
            _ => return Ok(found),
        }
    }
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "inbox_senders", scope: Mail, effect: Read,
        args: InboxSendersArgs, returns: "InboxSender[]",
        signature: &[
            ("days", "number | null", false),
            ("accounts", "AccountId[] | null", false),
            ("limit", "number | null", false),
            ("category", "MailCategory | null", false),
            ("sortedAs", "string | null", false),
            ("query", "string | null", false),
            ("olderThanDays", "number | null", false),
            ("history", "boolean | null", false),
        ],
        run: inbox_senders,
    },
    command! {
        name: "sender_mail", scope: Mail, effect: Read,
        args: SenderMailArgs, returns: "SenderMail[]",
        signature: &[("senders", "SenderRef[]", true)],
        run: sender_mail,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn mailbox(name: &str, role: MailboxRole) -> Mailbox {
        Mailbox::new(AccountId::new(), name, role)
    }

    #[test]
    fn the_inbox_is_found_by_role_then_by_the_name_inbox() {
        let by_role = mailbox("Whatever", MailboxRole::Inbox);
        let archive = mailbox("Archive", MailboxRole::Archive);
        assert_eq!(inbox_of(&[archive.clone(), by_role.clone()]), Some(by_role.id));

        // A server that said nothing about roles, and Gmail's escaped name.
        let plain = mailbox("inbox", MailboxRole::Other);
        let gmail = mailbox("\\\\Inbox", MailboxRole::Other);
        assert_eq!(inbox_of(&[archive.clone(), plain.clone()]), Some(plain.id));
        assert_eq!(inbox_of(&[archive.clone(), gmail.clone()]), Some(gmail.id));

        // Role wins over a folder that merely shares the name.
        assert_eq!(inbox_of(&[plain, by_role.clone()]), Some(by_role.id));
        assert_eq!(inbox_of(&[archive]), None);
    }
}
