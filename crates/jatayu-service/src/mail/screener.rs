//! The Screener as the service runs it: who is known, which new senders are
//! held, and releasing a held thread when a category or the person says so.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::id::{AccountId, MailboxId, ThreadId};
use jatayu_core::keepintouch::FACT_EMAIL;
use jatayu_core::mail::screener::{JudgeFacts, Judgement, WaitReason, WaitingSender};
use jatayu_core::mail::{
    Category, FadedExemptions, MailSorting, Mailbox, MailboxRole, Message, OpKind, Origin,
    Screener, SenderKey, Verdict, faded_candidates, judge, mailbox_key, organisation,
};
use jiff::{SignedDuration, Timestamp};

use crate::events::{Change, Kind, Op};
use crate::mail::address::{is_own, own_addresses, own_mailboxes};
use crate::service::{Service, blocking};

/// The origin rule every move the Screener makes carries.
pub const SCREENER_RULE: &str = "screener";
/// How long the cached known-sender sets are used before being rebuilt.
pub const FACTS_TTL: SignedDuration = SignedDuration::from_mins(10);
/// How often the weekly faded-sender look runs.
pub const FADED_EVERY: SignedDuration = SignedDuration::from_hours(24 * 7);

/// The known-sender sets [`judge`] needs, read once and cached.
#[derive(Debug, Clone, Default)]
pub struct ScreenerFacts {
    /// Addresses the person has sent mail to, as mailbox keys.
    pub written_addresses: HashSet<String>,
    /// Registrable domains of those addresses.
    pub written_organisations: HashSet<String>,
    /// Addresses on the Contacts shelf, as mailbox keys.
    pub contacts: HashSet<String>,
}

impl ScreenerFacts {
    /// Read the contact book and Contacts shelf from `vault`.
    pub fn build(vault: &Vault, screener: &Screener) -> jatayu_core::Result<Self> {
        let book = vault.mail_contacts().unwrap_or_default();
        let mut written_addresses = HashSet::new();
        let mut written_organisations = HashSet::new();
        for contact in book.contacts {
            if contact.sent_to == 0 {
                continue;
            }
            let key = mailbox_key(&contact.address);
            if written_addresses.insert(key)
                && let Some(org) = organisation(&contact.address, screener)
            {
                written_organisations.insert(org);
            }
        }
        let contacts = contact_addresses(vault);
        Ok(Self { written_addresses, written_organisations, contacts })
    }

    /// [`judge`] for `sender` in `account`.
    #[allow(clippy::too_many_arguments)]
    pub fn judge(
        &self,
        sender: &str,
        account: &Account,
        screener: &Screener,
        wrote_in_thread: bool,
        authenticated: Option<bool>,
        now: Timestamp,
    ) -> Judgement {
        let raw_own = own_addresses(account);
        let own_organisations: HashSet<String> =
            raw_own.iter().filter_map(|address| organisation(address, screener)).collect();
        let own_addresses: HashSet<String> = raw_own.iter().map(|a| mailbox_key(a)).collect();
        let faded_waiting: HashSet<String> = screener
            .waiting
            .iter()
            .filter(|w| w.account == account.id && matches!(&w.reason, WaitReason::Faded(_)))
            .map(|w| mailbox_key(&w.email))
            .collect();
        let facts = JudgeFacts {
            public_domains_added: &screener.public_domains_added,
            public_domains_removed: &screener.public_domains_removed,
            decisions: &screener.decisions,
            own_addresses: &own_addresses,
            own_organisations: &own_organisations,
            written_addresses: &self.written_addresses,
            written_organisations: &self.written_organisations,
            contacts: &self.contacts,
            faded_waiting: &faded_waiting,
            wrote_in_thread,
            authenticated,
            now,
        };
        judge(sender, &facts)
    }
}

/// Every address on the Contacts shelf, as mailbox keys. One contact can
/// have several.
pub fn contact_addresses(vault: &Vault) -> HashSet<String> {
    let mut addresses = HashSet::new();
    for item in vault.contacts().unwrap_or_default() {
        let Some(field) = item.facts.get(FACT_EMAIL) else { continue };
        let split = field.split(|c: char| c.is_whitespace() || c == ',' || c == ';');
        addresses.extend(split.filter(|a| !a.is_empty()).map(mailbox_key));
    }
    addresses
}

/// A stable fingerprint of the Screener's public-domain lists, so a cache of
/// [`ScreenerFacts`] is rebuilt when they change.
pub fn public_domains_fingerprint(screener: &Screener) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    screener.public_domains_added.hash(&mut hasher);
    screener.public_domains_removed.hash(&mut hasher);
    hasher.finish()
}

/// The cached known-sender sets for `vault`, rebuilt when the ContactBook or
/// contacts changed or after [`FACTS_TTL`].
pub fn facts(
    service: &Arc<Service>,
    vault: &Vault,
    screener: &Screener,
    now: Timestamp,
) -> Arc<ScreenerFacts> {
    let revision = service.mail_contacts().map(|c| c.revision()).unwrap_or(0);
    let domains = public_domains_fingerprint(screener);
    if let Some(cached) = service.mail_screener_facts_cached(now, revision, domains) {
        return cached;
    }
    let facts = Arc::new(ScreenerFacts::build(vault, screener).unwrap_or_default());
    service.mail_screener_facts_put(now, revision, domains, facts.clone());
    facts
}

/// Add the Screener's own exemptions -- its decisions and everyone already
/// waiting -- on top of the vault-backed ones.
fn screener_exemptions(screener: &Screener, exemptions: &mut FadedExemptions) {
    for decision in &screener.decisions {
        let key = match &decision.key {
            SenderKey::Address(key) | SenderKey::Organisation(key) => key.clone(),
        };
        match &decision.verdict {
            Verdict::Allow { .. } => {
                exemptions.allowed.insert(key, decision.at);
            }
            Verdict::Keep { until } => {
                exemptions.kept.insert(key, *until);
            }
            Verdict::Block => {
                exemptions.blocked.insert(key);
            }
        }
    }
    for waiting in &screener.waiting {
        exemptions.waiting.insert(mailbox_key(&waiting.email));
    }
}

/// The Screener's weekly look for senders the person has stopped reading.
///
/// Runs at most once a week while the Screener is on: picks up to ten faded
/// senders from the shared reading cache and adds each to `waiting` as
/// `WaitReason::Faded`, then stamps `faded_checked_at`. The read, change and
/// write happen inside one `update_screener`, so a concurrent decision is
/// never overwritten by an older copy of the record.
pub async fn faded_tick(service: &Arc<Service>) {
    let Some(vault) = service.get() else { return };
    if !vault.is_unlocked() || !vault.is_writable() {
        return;
    }
    let now = service.now();
    let screener = match vault.screener() {
        Ok(screener) => screener,
        Err(e) => {
            tracing::warn!(error = %e, "could not read the Screener for its weekly look");
            return;
        }
    };
    if !screener.on {
        return;
    }
    if screener.faded_checked_at.is_some_and(|at| now.duration_since(at) < FADED_EVERY) {
        return;
    }
    let readings = match crate::mail::engagement::readings(service, service.sender_readings()).await
    {
        Ok(readings) => readings,
        Err(e) => {
            tracing::warn!(error = %e, "the faded-sender look could not read mail");
            return;
        }
    };
    let base = match blocking({
        let vault = vault.clone();
        move || Ok(crate::mail::engagement::base_exemptions(&vault)?)
    })
    .await
    {
        Ok(exemptions) => exemptions,
        Err(e) => {
            tracing::warn!(error = %e, "the faded-sender look could not read contacts");
            return;
        }
    };
    let mut current = base.clone();
    screener_exemptions(&screener, &mut current);
    let picks = faded_candidates(&readings, &current, now);
    let write_vault = vault.clone();
    let result = blocking(move || {
        let added = write_vault.update_screener(|screener| {
            if !screener.on
                || screener.faded_checked_at.is_some_and(|at| now.duration_since(at) < FADED_EVERY)
            {
                return 0u32;
            }
            let mut current = base;
            screener_exemptions(screener, &mut current);
            let mut added = 0u32;
            for pick in picks {
                if screener.waiting.len() >= MAX_WAITING {
                    break;
                }
                let key = mailbox_key(&pick.email);
                let org = organisation(&pick.email, screener);
                if current.exempts(&key, org.as_deref(), now) {
                    continue;
                }
                let name = Some(pick.name.clone()).filter(|name| {
                    !name.trim().is_empty() && !name.eq_ignore_ascii_case(&pick.email)
                });
                screener.waiting.push(WaitingSender {
                    account: pick.account,
                    email: pick.email,
                    name,
                    reason: WaitReason::Faded(pick.stats),
                    since: now,
                    let_through: false,
                });
                added += 1;
            }
            screener.faded_checked_at = Some(now);
            added
        })?;
        Ok(added)
    })
    .await;
    match result {
        Ok(added) => {
            if added > 0 {
                service.events().changed(Change::new(Kind::Settings, Op::Updated));
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "the faded-sender look could not run");
        }
    }
}

/// What to do with one new message at ingest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenAction {
    Pass,
    Hold,
    Trash,
}

/// Whether `message` should be screened at ingest, and how.
///
/// Mail from somebody the person blocked goes to Trash whether or not the
/// Screener is on and whatever kind of mail it is; what the rest of its
/// thread says about that is asked once it is stored, by [`blocked_thread`].
/// `mailbox_known` is false on the fill that brings an account's history in:
/// blocking somebody is about what they send from then on, so there only mail
/// from after the block goes.
///
/// Otherwise only Inbox mail that arrived after the Screener was switched on,
/// from somebody other than the person, whose rules category does not work
/// like Notification. A thread already held stays held.
#[allow(clippy::too_many_arguments)]
pub fn screen_ingest(
    account: &Account,
    screener: &Screener,
    facts: &ScreenerFacts,
    message: &Message,
    rules_category: Option<Category>,
    in_inbox: bool,
    is_new: bool,
    mailbox_known: bool,
    already_held: bool,
    wrote_in_thread: bool,
    now: Timestamp,
) -> ScreenAction {
    let blocked = screener.blocked_since(&message.from.email, now);
    if !(screener.on || blocked.is_some()) || !is_new || !in_inbox {
        return ScreenAction::Pass;
    }
    let own = own_mailboxes(account);
    if is_own(&message.from.email, &own) {
        return ScreenAction::Pass;
    }
    if let Some(at) = blocked {
        let arrived = mailbox_known || message.date >= at;
        let theirs = arrived && !is_draft(message) && !message.flags.deleted;
        return if theirs { ScreenAction::Trash } else { ScreenAction::Pass };
    }
    if already_held {
        return ScreenAction::Hold;
    }
    if let Some(since) = screener.since
        && message.date < since
    {
        return ScreenAction::Pass;
    }
    if matches!(rules_category, Some(Category::Notification)) {
        return ScreenAction::Pass;
    }
    if message.flags.draft || message.flags.deleted {
        return ScreenAction::Pass;
    }
    match facts.judge(
        &message.from.email,
        account,
        screener,
        wrote_in_thread,
        message.authenticated,
        now,
    ) {
        Judgement::Pass => ScreenAction::Pass,
        // A full waiting list holds nobody new: their mail reaches the
        // Inbox rather than a list nobody is getting through.
        Judgement::Hold if waiting_is_full(screener, account.id, &message.from.email) => {
            ScreenAction::Pass
        }
        Judgement::Hold => ScreenAction::Hold,
        Judgement::Trash => ScreenAction::Trash,
    }
}

/// Where new mail from a blocked sender goes, given the conversation it
/// arrived in, since a move takes a conversation whole. `None` leaves it
/// where it is: somebody else wrote there too, or the person starred it. One
/// the person wrote in themselves is archived rather than binned, so blocking
/// somebody never deletes the person's own words; anything else goes to
/// Trash, or to Spam when that is what the person said the sender's mail is.
///
/// Asked after the message is stored with the rest of its batch, which can
/// hold somebody else's reply to the same conversation.
pub fn blocked_thread(
    vault: &Vault,
    thread: ThreadId,
    own: &HashSet<String>,
    now: Timestamp,
) -> jatayu_core::Result<Option<OpKind>> {
    let screener = vault.screener()?;
    let (thread, messages) = vault.thread(thread)?;
    let (mut wrote, mut spam) = (false, false);
    for message in messages.iter().filter(|m| !is_draft(m)) {
        if is_own(&message.from.email, own) {
            wrote = true;
            continue;
        }
        match screener.decided(&message.from.email, now) {
            Some(decision) if decision.verdict == Verdict::Block => spam |= decision.spam,
            _ => return Ok(None),
        }
    }
    if thread.starred {
        return Ok(None);
    }
    Ok(Some(match (wrote, spam) {
        (true, _) => OpKind::Archive,
        (false, true) => to_spam(&vault.mailboxes(thread.account_id)?),
        (false, false) => OpKind::Trash,
    }))
}

/// Moving a conversation to Spam, in the account whose `mailboxes` these are:
/// its Spam folder, which is also how a mail provider is told what it let
/// through -- or Trash, in an account that has no Spam folder.
pub(crate) fn to_spam(mailboxes: &[Mailbox]) -> OpKind {
    mailboxes
        .iter()
        .find(|m| m.role == MailboxRole::Spam)
        .map_or(OpKind::Trash, |spam| OpKind::Move { to: spam.id })
}

/// Whether `message` is a draft -- by flag, or by Gmail's `\Draft` label.
pub(crate) fn is_draft(message: &Message) -> bool {
    message.flags.draft || message.labels.iter().any(|label| label == "\\Draft")
}

/// The most senders waiting in the Screener at once. The Screener is one
/// sealed record, rewritten whenever somebody joins it.
pub const MAX_WAITING: usize = 1_000;

/// Whether the waiting list has no room for `email`, who is not on it yet.
fn waiting_is_full(screener: &Screener, account: AccountId, email: &str) -> bool {
    if screener.waiting.len() < MAX_WAITING {
        return false;
    }
    let key = mailbox_key(email);
    !screener.waiting.iter().any(|w| w.account == account && mailbox_key(&w.email) == key)
}

/// Record `email` as waiting for a decision, once per address and account.
pub fn ensure_waiting(
    vault: &Vault,
    account: AccountId,
    email: &str,
    name: Option<&str>,
    reason: WaitReason,
    now: Timestamp,
) -> jatayu_core::Result<()> {
    let key = mailbox_key(email);
    vault.update_screener(|screener| {
        screener.forget_blocked_waiting(now);
        if screener.waiting.iter().any(|w| w.account == account && mailbox_key(&w.email) == key) {
            return;
        }
        let name = name.map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
        screener.waiting.push(WaitingSender {
            account,
            email: email.trim().to_lowercase(),
            name,
            reason,
            since: now,
            let_through: false,
        });
    })
}

/// Hold `thread` from the Inbox and add its sender to the waiting list.
#[allow(clippy::too_many_arguments)]
pub fn hold_thread(
    vault: &Vault,
    account: AccountId,
    inbox: MailboxId,
    thread: ThreadId,
    email: &str,
    name: Option<&str>,
    now: Timestamp,
) -> jatayu_core::Result<()> {
    vault.hold_screener_thread(thread, account, inbox, now)?;
    ensure_waiting(vault, account, email, name, WaitReason::New, now)
}

/// Move `thread` to Trash with the Screener's rule origin, not announced.
pub fn trash_thread(vault: &Vault, thread: ThreadId) -> jatayu_core::Result<()> {
    vault.apply_thread_ops(
        &[thread],
        OpKind::Trash,
        Origin::Rule { rule: SCREENER_RULE.into() },
    )?;
    Ok(())
}

/// The newest non-draft sender of a thread that is not the person's own.
pub fn newest_other_sender(messages: &[Message], own: &HashSet<String>) -> Option<String> {
    messages
        .iter()
        .rev()
        .filter(|m| !m.flags.draft && !m.labels.iter().any(|l| l == "\\Draft"))
        .map(|m| m.from.email.trim().to_lowercase())
        .find(|email| email.contains('@') && !is_own(email, own))
}

/// Whether the category a filed message landed in still screens new senders.
/// The thread's sorted category when it has one, else its kind's fallback.
pub fn resolved_screens_new_senders(
    sorting: &MailSorting,
    message: &Message,
    sorted_as: Option<&str>,
) -> bool {
    let category = sorted_as
        .and_then(|id| sorting.by_id(id))
        .or_else(|| message.category.and_then(|kind| sorting.fallback_for(kind)));
    category.is_none_or(|category| category.settings.screens_new_senders(category.treat_as))
}

/// Release `thread` after sorting when its category no longer screens new
/// senders, or when it was let through as urgent. With `let_through`, the
/// waiting entry stays with `let_through: true`; otherwise it leaves when
/// that sender has no held thread left.
pub fn release_after_filing(
    vault: &Vault,
    account: AccountId,
    message: &Message,
    own: &HashSet<String>,
    let_through: bool,
    now: Timestamp,
) -> jatayu_core::Result<bool> {
    if !vault.release_screener_thread(message.thread_id)? {
        return Ok(false);
    }
    let key = mailbox_key(&message.from.email);
    let still_held = vault.screener_held(Some(account))?.into_iter().any(|held| {
        vault.thread(held.thread).is_ok_and(|(_, messages)| {
            newest_other_sender(&messages, own).is_some_and(|sender| mailbox_key(&sender) == key)
        })
    });
    vault.update_screener(|screener| {
        if let Some(entry) = screener
            .waiting
            .iter_mut()
            .find(|w| w.account == account && mailbox_key(&w.email) == key)
        {
            if let_through {
                entry.let_through = true;
            } else if !still_held {
                entry.let_through = false;
            }
        }
        if !let_through && !still_held {
            screener.waiting.retain(|w| !(w.account == account && mailbox_key(&w.email) == key));
        }
        if let_through
            && !screener
                .waiting
                .iter()
                .any(|w| w.account == account && mailbox_key(&w.email) == key)
        {
            screener.waiting.push(WaitingSender {
                account,
                email: message.from.email.trim().to_lowercase(),
                name: Some(message.from.name.trim()).filter(|n| !n.is_empty()).map(str::to_string),
                reason: WaitReason::New,
                since: now,
                let_through: true,
            });
        }
    })?;
    Ok(true)
}

/// Remove a sender's waiting entry, whatever the decision was.
pub fn forget_waiting(vault: &Vault, account: AccountId, email: &str) -> jatayu_core::Result<()> {
    let key = mailbox_key(email);
    vault.update_screener(|screener| {
        screener.waiting.retain(|w| !(w.account == account && mailbox_key(&w.email) == key));
    })
}

/// Record a decision for `key` and drop decisions it replaces.
pub fn record_decision(
    vault: &Vault,
    key: jatayu_core::mail::SenderKey,
    verdict: jatayu_core::mail::Verdict,
    now: Timestamp,
) -> jatayu_core::Result<()> {
    vault.update_screener(|screener| {
        if verdict == Verdict::Block {
            return screener.block(&[key], false, now);
        }
        screener.decisions.retain(|d| d.key != key);
        screener.decisions.push(jatayu_core::mail::ScreenDecision {
            key,
            verdict,
            at: now,
            spam: false,
        });
    })
}

/// Held threads in `account` whose newest other sender matches `email` (or,
/// with `organisation_match`, whose sender belongs to that organisation).
pub fn held_matching(
    vault: &Vault,
    account: AccountId,
    email: &str,
    organisation_match: bool,
    screener: &Screener,
) -> jatayu_core::Result<Vec<ThreadId>> {
    let own = own_mailboxes(&vault.account(account)?);
    let key = mailbox_key(email);
    let org = organisation(email, screener);
    let mut out = Vec::new();
    for held in vault.screener_held(Some(account))? {
        let Ok((_, messages)) = vault.thread(held.thread) else { continue };
        let Some(sender) = newest_other_sender(&messages, &own) else { continue };
        let matches = if organisation_match {
            org.is_some() && organisation(&sender, screener) == org
        } else {
            mailbox_key(&sender) == key
        };
        if matches {
            out.push(held.thread);
        }
    }
    Ok(out)
}
