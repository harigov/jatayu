//! What the person did with each sender's mail, over all of it: how much
//! there ever was, how much was read, whether they answered. What Quick
//! cleanup's "Never read" and "Never answered" ask -- see
//! [`jatayu_core::mail::cleanup::SenderHistory`].
//!
//! An Inbox cannot say either, since what was read is usually what was
//! archived. So this reads every message of every account that syncs mail, a
//! page at a time and letting the rest of the app at the vault in between,
//! and keeps the answer for [`CACHE_TTL`]. That is a decrypt per message,
//! seconds on an account of tens of thousands, so nothing waits for it that
//! can be drawn without it, and callers who ask while it runs share the one
//! walk.
//!
//! Counted across accounts, by [`mailbox_key`]: somebody whose mail is read at
//! work is not a sender nobody reads because their mail at home is not.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::id::ThreadId;
use jatayu_core::mail::cleanup::SenderHistory;
use jatayu_core::mail::spam::leaves_a_list;
use jatayu_core::mail::{Familiar, MailboxRole, Message, Screener, mailbox_key};
use jatayu_core::store::mail::ThreadFilter;
use jiff::{SignedDuration, Timestamp};

use crate::error::CommandResult;
use crate::mail::address::{is_own, own_addresses};
use crate::mail::screener::{contact_addresses, is_draft};
use crate::service::{Service, blocking};

/// How long the histories stand before they are counted again. What changed
/// since in the Inbox itself is added by whoever reads them -- see
/// [`jatayu_core::mail::cleanup::fill_in`].
pub const CACHE_TTL: SignedDuration = SignedDuration::from_mins(10);

/// How many of Spam's threads are read per page.
const SPAM_PAGE: u32 = 500;

/// Every sender's history, by [`mailbox_key`].
pub type Histories = HashMap<String, SenderHistory>;

/// The histories last counted, forgotten when the vault locks.
#[derive(Default)]
pub struct HistoryCache {
    kept: Mutex<Kept>,
    /// Held while counting, so callers who ask meanwhile wait for that count
    /// rather than start their own.
    counting: tokio::sync::Mutex<()>,
}

#[derive(Default)]
struct Kept {
    /// Bumped by [`HistoryCache::clear`]: a count begun before a lock must
    /// not be kept after it.
    generation: u64,
    counted: Option<(Timestamp, Arc<Histories>)>,
}

impl HistoryCache {
    /// Forget the histories -- for a vault lock.
    pub fn clear(&self) {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.generation += 1;
        kept.counted = None;
    }

    /// The histories, when they were counted less than [`CACHE_TTL`] ago.
    pub fn fresh(&self, now: Timestamp) -> Option<Arc<Histories>> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let (at, histories) = kept.counted.as_ref()?;
        (*at <= now && now.duration_since(*at) < CACHE_TTL).then(|| histories.clone())
    }

    fn generation(&self) -> u64 {
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).generation
    }

    fn keep(&self, generation: u64, now: Timestamp, histories: Arc<Histories>) {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if kept.generation == generation {
            kept.counted = Some((now, histories));
        }
    }
}

/// Every sender's history, from `cache` when it is fresh.
pub async fn histories(
    service: &Arc<Service>,
    cache: &HistoryCache,
) -> CommandResult<Arc<Histories>> {
    if let Some(fresh) = cache.fresh(service.now()) {
        return Ok(fresh);
    }
    let _counting = cache.counting.lock().await;
    if let Some(fresh) = cache.fresh(service.now()) {
        return Ok(fresh);
    }
    let generation = cache.generation();
    let vault = service.require()?;
    let now = service.now();
    let histories = blocking(move || Ok(Arc::new(count(&vault)?))).await?;
    cache.keep(generation, now, histories.clone());
    Ok(histories)
}

/// Read every message of every account that syncs mail.
fn count(vault: &Vault) -> jatayu_core::Result<Histories> {
    let mut histories = Histories::new();
    if !vault.supports_accounts() {
        return Ok(histories);
    }
    let accounts: Vec<Account> =
        vault.accounts()?.into_iter().filter(|a| a.services.mail).collect();
    // One person: mail to themselves from another of their accounts is
    // nobody's, and an answer from any of them is an answer.
    let own: HashSet<String> =
        accounts.iter().flat_map(own_addresses).map(|a| mailbox_key(&a)).collect();
    for account in &accounts {
        let mut senders: HashMap<String, (SenderHistory, HashSet<ThreadId>)> = HashMap::new();
        let mut wrote_in: HashSet<ThreadId> = HashSet::new();
        vault.each_mail_message(account.id, &mut |message| {
            if is_draft(&message) || message.from.email.is_empty() {
                return;
            }
            if is_own(&message.from.email, &own) {
                if !only_leaves_a_list(&message) {
                    wrote_in.insert(message.thread_id);
                }
                return;
            }
            let one = SenderHistory::of(&message);
            senders
                .entry(mailbox_key(&message.from.email))
                .and_modify(|(history, threads)| {
                    history.add(&one);
                    threads.insert(message.thread_id);
                })
                .or_insert_with(|| (one, HashSet::from([message.thread_id])));
        })?;
        for key in in_spam(vault, account)? {
            if let Some((history, _)) = senders.get_mut(&key) {
                history.in_spam = true;
            }
        }
        for (key, (mut history, threads)) in senders {
            history.answered = threads.iter().any(|thread| wrote_in.contains(thread));
            histories.entry(key).and_modify(|before| before.add(&history)).or_insert(history);
        }
    }
    Ok(histories)
}

/// Whether a message of the person's own only asks to be taken off a list:
/// not an answer to whoever runs it.
fn only_leaves_a_list(message: &Message) -> bool {
    !message.to.is_empty() && message.to.iter().all(|to| leaves_a_list(&to.email))
}

/// Who has mail in `account`'s Spam, as mailbox keys.
fn in_spam(vault: &Vault, account: &Account) -> jatayu_core::Result<HashSet<String>> {
    let mut senders = HashSet::new();
    for mailbox in vault.mailboxes(account.id)? {
        if mailbox.role != MailboxRole::Spam {
            continue;
        }
        let mut cursor: Option<String> = None;
        loop {
            let (page, next) = vault.mail_thread_keys(
                mailbox.id,
                &ThreadFilter::default(),
                cursor.as_deref(),
                SPAM_PAGE,
            )?;
            let threads: Vec<ThreadId> = page.into_iter().map(|(thread, _)| thread).collect();
            let filed = vault.mail_filed_in(mailbox.id, &threads)?;
            senders.extend(filed.iter().map(|m| mailbox_key(&m.from.email)));
            match next {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
    }
    Ok(senders)
}

/// Who and what the person already deals with, from their own accounts, who
/// they have written to, and Contacts.
pub fn familiar(vault: &Vault, screener: &Screener) -> jatayu_core::Result<Familiar> {
    let own: Vec<String> = vault.accounts()?.iter().flat_map(own_addresses).collect();
    let book = vault.mail_contacts().unwrap_or_default();
    Ok(Familiar::new(
        own.iter().map(String::as_str),
        book.contacts.iter().filter(|c| c.sent_to > 0).map(|c| c.address.as_str()),
        contact_addresses(vault),
        &screener.public_domains_added,
        &screener.public_domains_removed,
    ))
}
