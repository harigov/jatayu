//! [`ContactIndex`]: the in-memory, incrementally-updated wrapper around
//! [`jatayu_core::mail::ContactBook`] that answers `suggest_addresses`.
//!
//! # Why this exists rather than reading the sealed book straight off the
//! vault on every call
//!
//! The book itself is already small and cheap to decrypt -- the whole
//! reason it exists is to be, per the plan's own words, "a small sealed
//! contacts record" rather than a scan of every message. But
//! `suggest_addresses` is typed-while-composing, called on every keystroke
//! of a "To" field, and building a [`frizbee::Matcher`] plus a fresh
//! `Vec<String>` of every contact's display text on each of those calls is
//! wasted work a session-lived cache avoids. [`ContactIndex::load`] reads
//! the book once, when mail's storage opens (see `wiring::open`, the same
//! moment the pack store and search index open); every later
//! `record_sent_to`/`record_received_from` updates the in-memory copy
//! immediately and marks it dirty, and [`ContactIndex::persist_if_dirty`]
//! is what the sync engine and the outbox call to flush that back to the
//! sealed row -- see each call site's own docs for exactly when.
//!
//! # The backfill
//!
//! Counting only as messages arrive has a hole: a message is counted once,
//! the first time sync stores it, and the count lives in memory until a
//! save. A first sync that never got as far as saving -- the app quit, or
//! crashed, part way through a hundred-thousand-message mailbox -- left the
//! book empty, and none of those messages is ever new again to be counted
//! a second time. [`ContactIndex::backfill`] closes it: once per vault, it
//! recounts every message already stored and folds the result in.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use frizbee::{Config, Matcher};
use jatayu_core::Vault;
use jatayu_core::id::MailboxId;
use jatayu_core::mail::contacts::is_unmonitored_address;
use jatayu_core::mail::{Address, ContactBook, MailContact, MailboxRole, Message};
use jiff::Timestamp;

/// How often a sync pass in progress writes what it has learned so far --
/// see [`ContactIndex::persist_if_due`].
const PERSIST_EVERY: Duration = Duration::from_secs(30);

/// See the module docs.
pub struct ContactIndex(Mutex<State>);

struct State {
    book: ContactBook,
    /// Bumped on every change, so a cache of derived sets can tell the book
    /// moved without reading it.
    revision: u64,
    /// Set by every `record_*` call, cleared by
    /// [`ContactIndex::persist_if_dirty`] -- what lets that function skip
    /// writing a row nothing has changed since the last time it did.
    dirty: bool,
    /// When the book was last written, for [`ContactIndex::persist_if_due`].
    persisted_at: Option<Instant>,
}

impl ContactIndex {
    /// Read the sealed book once. `vault.mail_contacts()` failing (a fresh
    /// vault with no row yet, or a decrypt problem) starts this session
    /// with an empty index rather than refusing to open mail at all -- a
    /// contact index is derived and disposable, the same tolerance the
    /// search index and the pack store already have.
    pub fn load(vault: &Vault) -> Self {
        let book = vault.mail_contacts().unwrap_or_default();
        Self(Mutex::new(State { book, revision: 0, dirty: false, persisted_at: None }))
    }

    /// Note that the account itself sent a message naming `address` in
    /// `To` or `Cc`. Called from two places: the sync engine's header
    /// ingest, for a message landing in a `Sent` mailbox, and the outbox
    /// executor, right after a `Send` op succeeds -- see each call site.
    pub fn record_sent_to(&self, address: &str, name: &str) {
        let mut state = self.lock();
        state.book.record_sent_to(address, name);
        state.revision += 1;
        state.dirty = true;
    }

    /// Note that an incoming message's `From` was `address`.
    pub fn record_received_from(&self, address: &str, name: &str) {
        let mut state = self.lock();
        state.book.record_received_from(address, name);
        state.revision += 1;
        state.dirty = true;
    }

    /// Changes since this index was loaded; a cache of sets derived from the
    /// book compares this rather than re-reading it.
    pub fn revision(&self) -> u64 {
        self.lock().revision
    }

    /// Has this vault's owner ever sent a message naming `address`? What
    /// `crate::mail::sync::passes::sync_headers` reads for
    /// `jatayu_core::mail::categorize`'s "a real correspondent" signal, in
    /// memory rather than through a fresh decrypt of the sealed book on
    /// every message a first sync ingests.
    pub fn has_sent_to(&self, address: &str) -> bool {
        self.lock().book.has_sent_to(address)
    }

    /// Write the book back if anything has changed since the last time
    /// this was called. Called once per sync pass (`passes::sync_once`)
    /// and once per successful send, rather than on every single
    /// `record_*` call -- a first sync ingesting thousands of headers
    /// would otherwise cost thousands of sealed writes for a record that
    /// only ever needs to be as fresh as the next time somebody opens a
    /// compose window.
    pub fn persist_if_dirty(&self, vault: &Vault) {
        let mut state = self.lock();
        if state.dirty {
            let _ = vault.save_mail_contacts(&state.book);
            state.dirty = false;
            state.persisted_at = Some(Instant::now());
        }
    }

    /// [`ContactIndex::persist_if_dirty`], at most every [`PERSIST_EVERY`]
    /// -- what the header pass calls after every batch, so a first sync
    /// stopped half way keeps what it learned up to the last half minute
    /// rather than nothing at all, without sealing the whole book again for
    /// every batch of a fast one.
    pub fn persist_if_due(&self, vault: &Vault) {
        let due = {
            let state = self.lock();
            state.dirty && state.persisted_at.is_none_or(|at| at.elapsed() >= PERSIST_EVERY)
        };
        if due {
            self.persist_if_dirty(vault);
        }
    }

    /// Count every message already stored into the book, once per vault --
    /// see the module docs for the hole this closes. Returns whether it ran.
    ///
    /// The recount is built apart from the live book and folded in with
    /// [`ContactBook::merge_max`], so sync can keep recording new arrivals
    /// in the meantime: a message counted both ways is counted once, and
    /// one only the live book saw is kept.
    ///
    /// Whose message it was is read from the address, not the folder: one
    /// from any of the account's own addresses is mail the person sent, and
    /// names who they write to; anything else names who writes to them.
    /// That holds on Gmail, where nothing is filed in a folder called Sent,
    /// and for mail sent from another client. Drafts are skipped, as the
    /// header pass skips them -- by the `\Draft` flag, and by being filed in
    /// a Drafts folder at all, which is the header pass's own rule and the
    /// one a draft saved without the flag still meets (see [`filed_in`]) --
    /// and spam never arrives here at all ([`Vault::mail_between`] leaves it
    /// out).
    pub fn backfill(&self, vault: &Vault) -> jatayu_core::Result<bool> {
        if self.lock().book.backfilled {
            return Ok(false);
        }
        let mut recount = ContactBook::default();
        for account in vault.accounts()? {
            if !account.services.mail {
                continue;
            }
            let own: Vec<String> = std::iter::once(&account.address)
                .chain(account.identities.iter().map(|i| &i.address))
                .map(|a| a.trim().to_ascii_lowercase())
                .collect();
            let drafts: Vec<MailboxId> = vault
                .mailboxes(account.id)?
                .into_iter()
                .filter(|m| m.role == MailboxRole::Drafts)
                .map(|m| m.id)
                .collect();
            // A year at a time, so a large vault is never decrypted into
            // memory all at once.
            let windows = year_windows(Timestamp::now());
            for pair in windows.windows(2) {
                for message in vault.mail_between(account.id, pair[0], pair[1])? {
                    // Only mail from the account itself can be a draft
                    // naming somebody "written to", so only that pays the
                    // lookup -- once per sent message, once per vault.
                    let from_own =
                        own.iter().any(|o| o.eq_ignore_ascii_case(message.from.email.trim()));
                    if from_own && filed_in(vault, &message, &drafts)? {
                        continue;
                    }
                    count_message(&mut recount, &message, &own);
                }
            }
        }
        let mut state = self.lock();
        state.book.merge_max(recount);
        state.book.backfilled = true;
        state.revision += 1;
        state.dirty = true;
        drop(state);
        self.persist_if_dirty(vault);
        Ok(true)
    }

    /// Fuzzy-match `prefix` against every contact's name and address, with
    /// how well the match fits first (the start of the address or a name
    /// word, then anywhere in either, then only a fuzzy match), then ranked
    /// by who the person communicates with: contacts they have written to
    /// before receive-only senders, then more total mail, then more written
    /// to, then more heard from, and finally the fuzzy score. So pressing `z`
    /// brings up Zovak before Zebra, "alan" keeps Alan ahead of a frequent
    /// Alina, and a sender who only writes to you cannot outrank a real
    /// correspondent. An empty `prefix` skips matching and answers with the
    /// most frequent contacts, which is what an empty "To" field focused for
    /// the first time should suggest. Automated senders (`noreply@`,
    /// notifications, bounces, and notification-only domains for contacts
    /// never written to) are left out, including ones already in a book
    /// written by an older build.
    pub fn suggest(&self, prefix: &str, limit: usize) -> Vec<Address> {
        let state = self.lock();
        let prefix = prefix.trim();
        let contacts: Vec<&MailContact> = state
            .book
            .contacts
            .iter()
            .filter(|c| !is_unmonitored_address(&c.address, c.sent_to > 0))
            .collect();
        if prefix.is_empty() {
            let mut contacts = contacts;
            contacts.sort_by(|a, b| frequency(a, b));
            return contacts.into_iter().take(limit).cloned().map(address_of).collect();
        }

        let needle = prefix.to_lowercase();
        let tiers: Vec<u8> = contacts.iter().map(|c| match_tier(c, &needle)).collect();
        let haystacks: Vec<String> =
            contacts.iter().map(|c| format!("{} {}", c.name, c.address)).collect();
        let haystack_refs: Vec<&str> = haystacks.iter().map(String::as_str).collect();
        let mut matcher = Matcher::new(prefix, &Config::default());
        let mut matches = matcher.match_list(&haystack_refs);
        matches.sort_by(|a, b| {
            let ia = a.index as usize;
            let ib = b.index as usize;
            tiers[ia]
                .cmp(&tiers[ib])
                .then_with(|| frequency(contacts[ia], contacts[ib]))
                .then_with(|| b.score.cmp(&a.score))
        });
        matches
            .into_iter()
            .take(limit)
            .map(|m| address_of((*contacts[m.index as usize]).clone()))
            .collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Is `message` filed in any of `mailboxes` -- here, the account's Drafts
/// folders, which the header pass never counts whether or not the server
/// flagged the message `\Draft`, so the backfill must not either. Without
/// this the two disagreed: a draft saved without the flag (some clients do)
/// was skipped live but counted by the first unlock's recount, naming its
/// recipient as somebody written to.
///
/// Asked per message, as it is counted, rather than by listing the Drafts
/// folders once up front: the recount runs alongside a live sync, and a
/// list taken before the sync filed a draft would miss it when the draft
/// itself was read a moment later. A message and its folder membership are
/// written together, so a message this walk can see is one whose folders it
/// can see too.
fn filed_in(
    vault: &Vault,
    message: &Message,
    mailboxes: &[MailboxId],
) -> jatayu_core::Result<bool> {
    if mailboxes.is_empty() {
        return Ok(false);
    }
    Ok(vault.mail_message_locations(message.id)?.iter().any(|(m, _)| mailboxes.contains(m)))
}

/// One message's contribution to a recount -- see [`ContactIndex::backfill`].
fn count_message(book: &mut ContactBook, message: &Message, own: &[String]) {
    let is_draft = message.flags.draft || message.labels.iter().any(|l| l == "\\Draft");
    if is_draft {
        return;
    }
    let is_own = |email: &str| own.iter().any(|o| o.eq_ignore_ascii_case(email.trim()));
    if is_own(&message.from.email) {
        for addr in message.to.iter().chain(message.cc.iter()) {
            if !is_own(&addr.email) {
                book.record_sent_to(&addr.email, &addr.name);
            }
        }
    } else {
        book.record_received_from(&message.from.email, &message.from.name);
    }
}

/// `[MIN, 1995)`, a year at a time up to the year after `now`, then the
/// rest of time -- every message lands in exactly one window, whatever its
/// `Date` header claimed.
fn year_windows(now: Timestamp) -> Vec<Timestamp> {
    let utc = jiff::tz::TimeZone::UTC;
    let last = now.to_zoned(utc.clone()).year() + 1;
    let mut edges = vec![Timestamp::MIN];
    for year in 1995..=last {
        if let Ok(at) = jiff::civil::date(year, 1, 1).to_zoned(utc.clone()) {
            edges.push(at.timestamp());
        }
    }
    edges.push(Timestamp::MAX);
    edges
}

/// How closely `contact` matches `needle`, smaller being better: 0 when the
/// address starts with it or a word of the name or address does, 1 when it
/// appears anywhere in those, and 2 for a match only the fuzzy matcher found
/// (letters in order, anywhere). Keeps "alan" from putting a frequent Alina
/// or "mo" from putting a frequent Gmail address above the real prefix match.
fn match_tier(contact: &MailContact, needle: &str) -> u8 {
    let name = contact.name.to_lowercase();
    let address = contact.address.to_lowercase();
    let starts_word = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| !word.is_empty() && word.starts_with(needle))
    };
    if address.starts_with(needle) || starts_word(&name) || starts_word(&address) {
        0
    } else if name.contains(needle) || address.contains(needle) {
        1
    } else {
        2
    }
}

/// Orders `a` before `b` when `a` has been written to and `b` has not, then
/// when more mail has been exchanged with `a` overall, then when more has
/// been written to `a`, then heard from `a` -- the order `sort_by` asks for,
/// where `Less` puts the first argument earlier. So a sender the person
/// never answers cannot outrank a real correspondent merely by writing a
/// great deal.
fn frequency(a: &MailContact, b: &MailContact) -> std::cmp::Ordering {
    let total = |c: &MailContact| u64::from(c.sent_to) + u64::from(c.received_from);
    a.sent_to
        .eq(&0)
        .cmp(&b.sent_to.eq(&0))
        .then_with(|| total(b).cmp(&total(a)))
        .then_with(|| b.sent_to.cmp(&a.sent_to))
        .then_with(|| b.received_from.cmp(&a.received_from))
}

fn address_of(c: jatayu_core::mail::MailContact) -> Address {
    Address { name: c.name, email: c.address }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::VaultConfig;

    fn env() -> (std::sync::Arc<Vault>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let vault = std::sync::Arc::new(
            jatayu_vault::create(dir.path(), VaultConfig { password: None, ..Default::default() })
                .unwrap(),
        );
        (vault, dir)
    }

    #[test]
    fn suggest_ranks_by_how_often_you_communicate_then_by_score() {
        let (vault, _dir) = env();
        let index = ContactIndex::load(&vault);
        index.record_sent_to("alice@example.com", "Alice Anderson");
        index.record_sent_to("alice@example.com", "Alice Anderson");
        index.record_sent_to("alan@example.com", "Alan Smith");
        index.record_received_from("alina@example.com", "Alina Petrova");

        let suggestions = index.suggest("al", 10);
        let emails: Vec<&str> = suggestions.iter().map(|a| a.email.as_str()).collect();
        assert!(emails.contains(&"alice@example.com"));
        assert!(emails.contains(&"alan@example.com"));
        assert!(emails.contains(&"alina@example.com"));
        // Alice, written to twice, outranks Alan, written to once, and both
        // outrank Alina, only heard from once.
        let alice_pos = emails.iter().position(|e| *e == "alice@example.com").unwrap();
        let alan_pos = emails.iter().position(|e| *e == "alan@example.com").unwrap();
        let alina_pos = emails.iter().position(|e| *e == "alina@example.com").unwrap();
        assert!(alice_pos < alan_pos, "{emails:?}");
        assert!(alan_pos < alina_pos, "{emails:?}");
    }

    #[test]
    fn a_frequent_correspondent_comes_before_a_better_spelling() {
        let (vault, _dir) = env();
        let index = ContactIndex::load(&vault);
        index.record_sent_to("zebra@example.com", "Zebra Jones");
        for _ in 0..8 {
            index.record_received_from("zovak@example.com", "Andrei Zovak");
        }
        index.record_sent_to("zovak@example.com", "Andrei Zovak");

        let emails: Vec<String> = index.suggest("z", 10).into_iter().map(|a| a.email).collect();
        assert_eq!(emails.first().map(String::as_str), Some("zovak@example.com"), "{emails:?}");
    }

    #[test]
    fn automated_senders_are_not_suggested_but_stay_recorded() {
        let (vault, _dir) = env();
        let index = ContactIndex::load(&vault);
        index.record_received_from("meetings-noreply@google.com", "Google Meetings");
        index.record_received_from("jane@linear.app", "Jane");
        index.record_sent_to("alice@example.com", "Alice");

        let emails: Vec<String> = index.suggest("m", 10).into_iter().map(|a| a.email).collect();
        assert!(
            !emails.contains(&"meetings-noreply@google.com".to_string()),
            "an automated sender is left out: {emails:?}"
        );
        let linear: Vec<String> = index.suggest("jane", 10).into_iter().map(|a| a.email).collect();
        assert!(
            !linear.contains(&"jane@linear.app".to_string()),
            "a notification-domain address nobody wrote to is left out: {linear:?}"
        );
        // Writing there makes her a real correspondent, suggested like any other.
        index.record_sent_to("jane@linear.app", "Jane");
        assert!(
            index.suggest("jane", 10).iter().any(|a| a.email == "jane@linear.app"),
            "written to, it is suggested"
        );
        assert!(index.has_sent_to("jane@linear.app"));
    }

    #[test]
    fn a_frequent_but_never_written_sender_does_not_outrank_a_correspondent() {
        let (vault, _dir) = env();
        let index = ContactIndex::load(&vault);
        for _ in 0..20 {
            index.record_received_from("auto-confirm@example.com", "Auto Confirm");
        }
        index.record_sent_to("colleague@example.com", "Colleague");

        let emails: Vec<String> = index.suggest("", 10).into_iter().map(|a| a.email).collect();
        assert_eq!(emails.first().map(String::as_str), Some("colleague@example.com"), "{emails:?}");
    }

    #[test]
    fn a_prefix_match_ranks_above_a_frequent_fuzzy_match() {
        let (vault, _dir) = env();
        let index = ContactIndex::load(&vault);
        for _ in 0..20 {
            index.record_received_from("alina@example.com", "Alina Petrova");
        }
        index.record_received_from("alan@example.com", "Alan Smith");

        let emails: Vec<String> = index.suggest("alan", 10).into_iter().map(|a| a.email).collect();
        assert_eq!(emails.first().map(String::as_str), Some("alan@example.com"), "{emails:?}");

        for i in 0..10 {
            index.record_received_from(&format!("bob{i}@gmail.com"), "Bob");
        }
        index.record_received_from("mohan@example.com", "Mohan");
        let emails: Vec<String> = index.suggest("mo", 10).into_iter().map(|a| a.email).collect();
        assert_eq!(emails.first().map(String::as_str), Some("mohan@example.com"), "{emails:?}");
    }

    /// A message for the backfill to count: `from` to `to`, filed in
    /// `mailbox` at `uid`.
    fn stored(
        vault: &Vault,
        account: jatayu_core::id::AccountId,
        mailbox: jatayu_core::id::MailboxId,
        uid: u32,
        from: Address,
        to: Vec<Address>,
    ) {
        use jatayu_core::mail::{CategorySource, MessageFlags};
        use jatayu_core::store::mail::IngestMessage;
        let id = jatayu_core::id::MailMessageId::new();
        let message = Message {
            id,
            account_id: account,
            thread_id: jatayu_core::id::ThreadId::new(),
            message_id_header: format!("<{id}@contacts.example>"),
            date: Timestamp::now(),
            from,
            to,
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: Vec::new(),
            subject: "hi".into(),
            snippet: String::new(),
            flags: MessageFlags::default(),
            labels: Vec::new(),
            has_attachments: false,
            size: 0,
            category: None,
            category_source: CategorySource::Rules,
            pack: jatayu_core::packstore::PackRef {
                account: account.to_string(),
                pack: jatayu_core::id::PackId::new(),
                offset: 0,
                len: 0,
            },
            gmail: None,
            invite: None,
            unsubscribe: None,
            authenticated: None,
        };
        vault.ingest_mail(account, vec![IngestMessage { message, mailbox, uid }]).unwrap();
    }

    /// The flake behind `the_accounts_own_address_and_its_drafts_are_never_recorded_as_a_contact`:
    /// a draft filed in Drafts without the `\Draft` flag was skipped by the
    /// header pass but counted by the recount, naming its recipient as
    /// somebody written to whenever the recount ran after the sync.
    #[test]
    fn backfill_leaves_out_what_is_filed_in_drafts_flag_or_no_flag() {
        use jatayu_core::account::{Account, Provider};
        use jatayu_core::mail::{Mailbox, MailboxRole};

        let (vault, _dir) = env();
        let account = Account::new(Provider::Custom, "me@example.com");
        vault.save_account(&account).unwrap();
        let inbox = Mailbox::new(account.id, "INBOX", MailboxRole::Inbox);
        vault.save_mailbox(&inbox).unwrap();
        let drafts = Mailbox::new(account.id, "Drafts", MailboxRole::Drafts);
        vault.save_mailbox(&drafts).unwrap();
        let me = Address { name: "Me".into(), email: "me@example.com".into() };
        let bob = Address { name: "Bob Stone".into(), email: "bob@example.com".into() };
        let dave = Address { name: "Dave Ng".into(), email: "dave@example.com".into() };
        stored(&vault, account.id, inbox.id, 1, me.clone(), vec![bob.clone()]);
        stored(&vault, account.id, drafts.id, 1, me.clone(), vec![dave.clone()]);

        let index = ContactIndex::load(&vault);
        assert!(index.backfill(&vault).unwrap());
        assert!(index.has_sent_to("bob@example.com"), "real sent mail still counts");
        assert!(
            !index.has_sent_to("dave@example.com"),
            "a draft in Drafts must not name its recipient, flagged or not"
        );
    }

    /// The regression this exists for: mail synced while the book was never
    /// saved -- a first sync stopped half way -- left nothing to suggest,
    /// and none of it would ever be counted again.
    #[test]
    fn backfill_counts_mail_already_stored_once() {
        use jatayu_core::account::{Account, Provider};
        use jatayu_core::mail::{Mailbox, MailboxRole};

        let (vault, _dir) = env();
        let account = Account::new(Provider::Custom, "me@example.com");
        vault.save_account(&account).unwrap();
        let inbox = Mailbox::new(account.id, "INBOX", MailboxRole::Inbox);
        vault.save_mailbox(&inbox).unwrap();
        let me = Address { name: "Me".into(), email: "ME@example.com".into() };
        let bob = Address { name: "Bob Stone".into(), email: "bob@example.com".into() };
        let carol = Address { name: "Carol Diaz".into(), email: "carol@example.com".into() };
        // From the account's own address, filed nowhere called Sent -- the
        // Gmail case -- still names someone written to.
        stored(&vault, account.id, inbox.id, 1, me.clone(), vec![bob.clone(), me.clone()]);
        stored(&vault, account.id, inbox.id, 2, carol.clone(), vec![me.clone()]);

        let index = ContactIndex::load(&vault);
        assert!(index.suggest("bo", 10).is_empty(), "nothing counted yet");
        assert!(index.backfill(&vault).unwrap(), "the first unlock runs it");

        let bobs = index.suggest("bob", 10);
        assert_eq!(bobs.first().map(|a| a.email.as_str()), Some("bob@example.com"));
        assert_eq!(bobs[0].name, "Bob Stone");
        assert!(
            index.has_sent_to("bob@example.com"),
            "mail from the account names who it wrote to"
        );
        assert!(!index.has_sent_to("carol@example.com"), "mail to it names who wrote");
        assert!(index.suggest("carol", 10).iter().any(|a| a.email == "carol@example.com"));
        assert!(
            index.suggest("me@", 10).iter().all(|a| a.email != "me@example.com"),
            "never the account's own address"
        );

        // Saved, and remembered: the next unlock loads it and does not
        // count everything a second time.
        let reloaded = ContactIndex::load(&vault);
        assert!(reloaded.suggest("bob", 10).iter().any(|a| a.email == "bob@example.com"));
        assert!(!reloaded.backfill(&vault).unwrap(), "once per vault");
    }

    #[test]
    fn year_windows_cover_all_of_time_in_order() {
        let edges = year_windows(Timestamp::now());
        assert_eq!(edges.first(), Some(&Timestamp::MIN));
        assert_eq!(edges.last(), Some(&Timestamp::MAX));
        assert!(edges.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn an_empty_prefix_answers_with_the_most_written_to_contacts() {
        let (vault, _dir) = env();
        let index = ContactIndex::load(&vault);
        for _ in 0..50 {
            index.record_received_from("quiet@example.com", "Quiet");
        }
        index.record_sent_to("frequent@example.com", "Frequent");
        index.record_sent_to("frequent@example.com", "Frequent");

        let suggestions = index.suggest("", 10);
        assert_eq!(suggestions[0].email, "frequent@example.com");
    }

    #[test]
    fn persist_if_dirty_only_writes_when_something_changed() {
        let (vault, _dir) = env();
        let index = ContactIndex::load(&vault);
        index.persist_if_dirty(&vault); // nothing recorded yet: must not error
        assert!(vault.mail_contacts().unwrap().contacts.is_empty());

        index.record_sent_to("bob@example.com", "Bob");
        index.persist_if_dirty(&vault);
        let saved = vault.mail_contacts().unwrap();
        assert_eq!(saved.contacts.len(), 1);

        // Loading fresh from the vault sees the persisted contact.
        let reloaded = ContactIndex::load(&vault);
        let suggestions = reloaded.suggest("bob", 10);
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].email, "bob@example.com");
    }
}
