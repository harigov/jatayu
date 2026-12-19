//! Per-sender reading statistics, gathered from a vault for the Screener's
//! weekly look at senders somebody has stopped reading.
//!
//! The rules live in [`jatayu_core::mail::engagement`]; this half is the walk
//! over one account's last ninety days and the cache that keeps the decrypt
//! off every tick. Spam is already left out by [`Vault::mail_between`]; Trash
//! is left out here, by the messages' own filings, and drafts with them. The
//! person's own messages in the same walk say which threads they wrote in
//! after somebody else's message, and the account's own addresses say who
//! "they" are.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, ThreadId};
use jatayu_core::mail::engagement::{
    self, FadedExemptions, SenderReading, WalkMessage, WINDOW_DAYS,
};
use jatayu_core::mail::{Category, MailboxRole, Message};
use jiff::{SignedDuration, Timestamp};

use crate::error::CommandResult;
use crate::mail::address::{is_own, own_mailboxes};
use crate::service::{Service, blocking};

/// How long one account's readings stand before they are walked again.
pub const CACHE_TTL: SignedDuration = SignedDuration::from_hours(6);

/// One account's readings are kept for [`CACHE_TTL`] after they were read.
///
/// The service should hold one of these in `MailRuntime` and clear it when
/// the vault locks; the Screener's weekly look reads through it.
pub struct EngagementCache {
    entries: Mutex<HashMap<AccountId, (Timestamp, Vec<SenderReading>)>>,
}

impl EngagementCache {
    pub fn new() -> Self {
        Self { entries: Mutex::new(HashMap::new()) }
    }

    /// Forget every account's readings -- for a vault lock or a reset.
    pub fn clear(&self) {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn get(&self, account: AccountId, now: Timestamp) -> Option<Vec<SenderReading>> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let (at, readings) = entries.get(&account)?;
        (*at <= now && now.duration_since(*at) < CACHE_TTL).then(|| readings.clone())
    }

    fn put(&self, account: AccountId, now: Timestamp, readings: Vec<SenderReading>) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(account, (now, readings));
    }
}

impl Default for EngagementCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Readings for every account with mail switched on, across all of them.
pub async fn readings(
    service: &Arc<Service>,
    cache: &EngagementCache,
) -> CommandResult<Vec<SenderReading>> {
    let vault = service.require()?;
    if !vault.supports_accounts() {
        return Ok(Vec::new());
    }
    let accounts: Vec<Account> =
        vault.accounts()?.into_iter().filter(|a| a.services.mail).collect();
    let mut all = Vec::new();
    for account in accounts {
        all.extend(readings_for_account(service, cache, &account).await?);
    }
    Ok(all)
}

/// Readings for one account, from the cache when it is fresh.
pub async fn readings_for(
    service: &Arc<Service>,
    cache: &EngagementCache,
    account: AccountId,
) -> CommandResult<Vec<SenderReading>> {
    let vault = service.require()?;
    let record = vault.account(account)?;
    readings_for_account(service, cache, &record).await
}

async fn readings_for_account(
    service: &Arc<Service>,
    cache: &EngagementCache,
    account: &Account,
) -> CommandResult<Vec<SenderReading>> {
    let now = service.now();
    if let Some(cached) = cache.get(account.id, now) {
        return Ok(cached);
    }
    let vault = service.require()?;
    let record = account.clone();
    let readings = blocking(move || {
        let walk = walk_account(&vault, &record, now)?;
        Ok(engagement::sender_readings(&walk, now))
    })
    .await?;
    cache.put(account.id, now, readings.clone());
    Ok(readings)
}

/// The exemptions the vault's own records can fill: addresses written to,
/// Contacts-shelf addresses, and the person's own organisations. The Screener
/// adds its own allowed, kept, blocked and waiting keys on top.
pub fn base_exemptions(vault: &Vault) -> jatayu_core::Result<FadedExemptions> {
    let mut exemptions = FadedExemptions::default();
    for contact in vault.mail_contacts().unwrap_or_default().contacts {
        if contact.sent_to > 0 {
            exemptions.written_to.insert(crate::arrivals::mailbox_key(&contact.address));
        }
    }
    for item in vault.contacts().unwrap_or_default() {
        let Some(field) = item.facts.get(jatayu_core::keepintouch::FACT_EMAIL) else { continue };
        for address in field.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
            if !address.is_empty() {
                exemptions.contacts.insert(crate::arrivals::mailbox_key(address));
            }
        }
    }
    if vault.supports_accounts() {
        for account in vault.accounts()? {
            for address in std::iter::once(&account.address)
                .chain(account.identities.iter().map(|i| &i.address))
            {
                if let Some(organisation) = jatayu_core::vouch::sender_domain(address) {
                    exemptions.own_organisations.insert(organisation);
                }
            }
        }
    }
    Ok(exemptions)
}

fn is_draft(message: &Message) -> bool {
    message.flags.draft || message.labels.iter().any(|label| label == "\\Draft")
}

/// One account's ninety-day walk, with Trash and drafts left out and the
/// person's own messages turned into `wrote_after` on the messages before
/// them.
fn walk_account(
    vault: &Vault,
    account: &Account,
    now: Timestamp,
) -> jatayu_core::Result<Vec<WalkMessage>> {
    let from = now - SignedDuration::from_hours(24 * i64::from(WINDOW_DAYS));
    let messages = vault.mail_between(account.id, from, now)?;
    if messages.is_empty() {
        return Ok(Vec::new());
    }
    let trash: HashSet<MailboxId> = vault
        .mailboxes(account.id)?
        .into_iter()
        .filter(|mailbox| mailbox.role == MailboxRole::Trash)
        .map(|mailbox| mailbox.id)
        .collect();
    let trashed: HashSet<MailMessageId> = if trash.is_empty() {
        HashSet::new()
    } else {
        let threads: Vec<ThreadId> =
            messages.iter().map(|m| m.thread_id).collect::<HashSet<_>>().into_iter().collect();
        vault
            .mail_thread_filings(&threads)?
            .into_iter()
            .filter(|(_, _, mailbox, _)| trash.contains(mailbox))
            .map(|(_, message, _, _)| message)
            .collect()
    };
    let own = own_mailboxes(account);
    let mut own_dates: HashMap<ThreadId, Vec<Timestamp>> = HashMap::new();
    let mut their_messages = Vec::new();
    for message in &messages {
        if trashed.contains(&message.id) || is_draft(message) {
            continue;
        }
        if is_own(&message.from.email, &own) {
            own_dates.entry(message.thread_id).or_default().push(message.date);
            continue;
        }
        let email = crate::arrivals::mailbox_key(&message.from.email);
        if email.is_empty() {
            continue;
        }
        their_messages.push((message, email));
    }
    let mut out = Vec::with_capacity(their_messages.len());
    for (message, email) in their_messages {
        let wrote_after = own_dates
            .get(&message.thread_id)
            .is_some_and(|dates| dates.iter().any(|date| *date > message.date));
        out.push(WalkMessage {
            account: account.id,
            thread: message.thread_id,
            email,
            name: message.from.name.trim().to_string(),
            date: message.date,
            seen: message.flags.seen,
            kind: message.category.unwrap_or(Category::Other),
            wrote_after,
            unsubscribe: message.unsubscribe.as_ref().and_then(|header| header.via()),
        });
    }
    Ok(out)
}
