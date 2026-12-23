//! Quick Cleanup's arithmetic: who is filling the Inbox, counted.
//!
//! One pure function, [`inbox_senders`], over messages somebody else has
//! already read -- the same split [`crate::insights`] makes, for the same
//! reason: who a message is from is sealed, so the count is a walk over
//! decrypted records, and the rules of that walk (who is you, what a draft
//! is, which messages are still in the Inbox at all) are tested here without
//! a store.
//!
//! # Why only what is still in the Inbox
//!
//! The list exists to be acted on: pick a sender, archive or trash what they
//! sent. A sender whose mail was already archived is not cluttering anything,
//! and listing them would offer to clean up nothing, so a row counts their
//! messages still in the Inbox and names the conversations those are in. That
//! is also what makes a cleaned-up sender drop off the list on the next read,
//! rather than lingering with a count that no longer means anything.
//!
//! The buttons move those conversations whole, so they can move more than the
//! row counted: what other people said in them, and any part of them already
//! archived. So the row's count says how much of the Inbox is theirs, and the
//! buttons and what they report afterwards count conversations.
//!
//! # What a row says beyond its count
//!
//! Which of several hundred senders to clear out is decided by what the
//! person did with their mail: whether they ever read it, ever answered it,
//! asked to be taken off the list. An Inbox cannot say that, since what was
//! read is usually what was archived, so each row can carry a
//! [`SenderHistory`] counted over every folder. That count reads the whole
//! account, so a caller may draw the rows first and ask for it after; until it
//! is known, nothing here claims it. [`fill_in`] puts the two together and
//! weighs the signs of spam ([`super::spam`]).

use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use serde::Serialize;

use crate::id::{AccountId, MailMessageId, ThreadId};
use crate::insights::Me;
use crate::mail::spam::{Familiar, SpamSign, UNSUBSCRIBE_GRACE, likely_spam, spam_signs};
use crate::mail::{Message, UnsubscribeVia};

/// One sender's mail in every folder, however old: what an Inbox cannot say.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SenderHistory {
    /// Messages they ever sent that are still stored, Trash and Spam included.
    pub received: u32,
    /// How many of `received` were read.
    pub read: u32,
    /// Whether the person wrote in any conversation this sender did.
    pub answered: bool,
    /// Their first message.
    pub first: Timestamp,
    /// Whether any of it is in Spam.
    pub in_spam: bool,
    /// When the person last asked to be taken off their list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribed_at: Option<Timestamp>,
}

impl SenderHistory {
    /// One message's worth, to add others to.
    pub fn of(message: &Message) -> Self {
        Self {
            received: 1,
            read: u32::from(!message.flags.unread()),
            answered: false,
            first: message.date,
            in_spam: false,
            unsubscribed_at: message.unsubscribe.as_ref().and_then(|header| header.asked_at),
        }
    }

    /// What a row alone says, for a sender nothing else is known of.
    pub fn from_row(sender: &InboxSender) -> Self {
        Self {
            received: sender.messages,
            read: sender.messages - sender.unread,
            answered: false,
            first: sender.oldest,
            in_spam: false,
            unsubscribed_at: sender.unsubscribed_at,
        }
    }

    /// `self` with what another count of the same sender's other mail found.
    pub fn add(&mut self, other: &SenderHistory) {
        self.received = self.received.saturating_add(other.received);
        self.read = self.read.saturating_add(other.read);
        self.answered |= other.answered;
        self.first = self.first.min(other.first);
        self.in_spam |= other.in_spam;
        self.unsubscribed_at = self.unsubscribed_at.max(other.unsubscribed_at);
    }
}

/// One sender, as Quick Cleanup lists them: how much of what is in the Inbox
/// is theirs, and the threads an archive or a trash of "everything from
/// them" would move.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxSender {
    /// Lower-cased and trimmed -- what every message of theirs was grouped
    /// by, so `News@Example.com` and `news@example.com ` are one sender.
    pub email: String,
    /// The display name on their newest message that carried one, or the
    /// address itself when none did -- never empty, so a row always has
    /// something to say.
    pub name: String,
    /// Messages from them, in the window, still in the Inbox.
    pub messages: u32,
    /// How many of `messages` are unread.
    pub unread: u32,
    /// Every thread those messages are in, each once, newest first: the
    /// threads the cleanup action moves.
    pub threads: Vec<ThreadId>,
    /// Every account those messages arrived in, each once, newest first --
    /// a sender who writes to two of your addresses is one row, not two.
    pub accounts: Vec<AccountId>,
    /// Their newest counted message.
    pub latest: Timestamp,
    /// Their oldest counted message.
    pub oldest: Timestamp,
    /// How much space the counted messages take, in bytes.
    pub bytes: u64,
    /// The id of that newest counted message -- where an unsubscribe looks
    /// for their `List-Unsubscribe` header first.
    pub newest: MailMessageId,
    /// How unsubscribing from them would go: read from the newest counted
    /// message that kept a header (see [`crate::mail::ListUnsubscribe`]).
    /// `None` when none did -- including mail synced before headers were
    /// kept, which `jatayu-service` fills in from the message itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribe: Option<UnsubscribeVia>,
    /// When this person last asked to be taken off their list, from any
    /// counted message, or any message at all once `history` is known: so a
    /// row can say so rather than offer it as new.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribed_at: Option<Timestamp>,
    /// Whether their newest message passed the receiving server's checks --
    /// see [`Message::authenticated`]. Told as a [`SpamSign`], not by itself.
    #[serde(skip)]
    pub authenticated: Option<bool>,
    /// What [`fill_in`] adds from here down.
    ///
    /// The organisation's domain, when blocking everybody at it is possible:
    /// not a public mail provider, and not the person's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Whether the person has written to anybody at `domain`, or keeps
    /// somebody there in Contacts: blocking all of it would reach them too.
    pub domain_known: bool,
    /// Whether their domain is one mail rarely comes from -- see
    /// [`super::spam`].
    pub unusual_domain: bool,
    /// Whether the person ever wrote to them, or in a conversation with them,
    /// or keeps them in Contacts.
    pub answered: bool,
    /// Whether they wrote again well after being asked to stop.
    pub ignored_unsubscribe: bool,
    /// Whether the person blocked them, or everybody at their domain. Their
    /// new mail goes to Trash; what was kept from before may still be here.
    pub blocked: bool,
    /// Their mail in every folder. `None` until it has been counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<SenderHistory>,
    /// What gives them away as spam, heaviest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spam_signs: Vec<SpamSign>,
    /// Whether `spam_signs` is enough to pick them out unasked. Never before
    /// `history` is known.
    pub likely_spam: bool,
}

impl InboxSender {
    /// Whether every word of `query` is somewhere in this sender's address
    /// or name, ignoring case -- what Quick Cleanup's filter box narrows the
    /// list by, so "github" finds `notifications@github.com` and "the
    /// weekly" finds The Weekly. Only who they are, never what they wrote:
    /// the box is for finding a sender to clear out, and a word that also
    /// turns up in somebody's message would list them beside the sender
    /// actually meant. A blank `query` matches everybody.
    ///
    /// The interface's `senderMatches` applies the same rule to the rows it
    /// already holds while a fresh answer is on its way.
    pub fn matches(&self, query: &str) -> bool {
        let name = self.name.to_lowercase();
        query
            .split_whitespace()
            .map(str::to_lowercase)
            .all(|word| self.email.contains(&word) || name.contains(&word))
    }
}

/// Who sent the most of `messages`, what is still in the Inbox, since `since`.
///
/// Counts every message in `messages` that is dated at or after `since`, is
/// not a draft and is not from one of `me`'s own addresses; groups them by
/// sender address, compared
/// without case or surrounding space (a message with no sender address at
/// all is skipped -- there is nobody to list it under). The busiest sender
/// comes first, then the one with more unread, then by address so the order
/// is stable; at most `limit` are returned.
///
/// `messages` may come from several accounts and in any order -- see
/// [`InboxSender`] for what each field is drawn from.
pub fn inbox_senders(
    messages: &[Message],
    me: &Me,
    since: Timestamp,
    limit: usize,
) -> Vec<InboxSender> {
    // Newest first, so the first message seen from a sender is their newest
    // -- which is what `latest`, the newest-first `threads` and `accounts`,
    // and (when it has one) `name` all want -- with the id as a tiebreak so
    // two messages in the same second always walk in the same order.
    let mut counted: Vec<&Message> = messages
        .iter()
        .filter(|m| m.date >= since && !m.flags.draft && !me.has_address(&m.from.email))
        .collect();
    counted.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));

    struct Tally {
        sender: InboxSender,
        named: bool,
        threads: HashSet<ThreadId>,
    }
    let mut by_email: HashMap<String, Tally> = HashMap::new();
    for message in counted {
        let email = message.from.email.trim().to_lowercase();
        if email.is_empty() {
            continue;
        }
        let tally = by_email.entry(email.clone()).or_insert_with(|| Tally {
            sender: InboxSender {
                name: email.clone(),
                email,
                messages: 0,
                unread: 0,
                threads: Vec::new(),
                accounts: Vec::new(),
                latest: message.date,
                oldest: message.date,
                bytes: 0,
                newest: message.id,
                unsubscribe: None,
                unsubscribed_at: None,
                authenticated: message.authenticated,
                domain: None,
                domain_known: false,
                unusual_domain: false,
                answered: false,
                ignored_unsubscribe: false,
                blocked: false,
                history: None,
                spam_signs: Vec::new(),
                likely_spam: false,
            },
            named: false,
            threads: HashSet::new(),
        });
        let sender = &mut tally.sender;
        sender.messages += 1;
        sender.unread += u32::from(message.flags.unread());
        // Newest first, so the last one seen is the oldest.
        sender.oldest = message.date;
        sender.bytes = sender.bytes.saturating_add(message.size);
        let name = message.from.name.trim();
        if !tally.named && !name.is_empty() {
            sender.name = name.to_string();
            tally.named = true;
        }
        if tally.threads.insert(message.thread_id) {
            sender.threads.push(message.thread_id);
        }
        if !sender.accounts.contains(&message.account_id) {
            sender.accounts.push(message.account_id);
        }
        if let Some(header) = &message.unsubscribe {
            if sender.unsubscribe.is_none() {
                sender.unsubscribe = header.via();
            }
            if let Some(asked) = header.asked_at {
                sender.unsubscribed_at =
                    Some(sender.unsubscribed_at.map_or(asked, |t| t.max(asked)));
            }
        }
    }

    let mut senders: Vec<InboxSender> = by_email.into_values().map(|t| t.sender).collect();
    senders.sort_by(|a, b| {
        b.messages.cmp(&a.messages).then(b.unread.cmp(&a.unread)).then(a.email.cmp(&b.email))
    });
    senders.truncate(limit);
    senders
}

/// What the person decided about a sender in the Screener.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Decided {
    pub allowed: bool,
    pub blocked: bool,
}

/// Fill in what a counted row says about its sender beyond the count.
///
/// `history` is their mail in every folder as last counted, or `None` when
/// that has not been done; the row's own messages are added to what it says
/// where they are newer than that count, so mail read or answered a minute ago
/// is never called unread.
pub fn fill_in(
    sender: &mut InboxSender,
    history: Option<SenderHistory>,
    familiar: &Familiar,
    domain: Option<String>,
    decided: Decided,
) {
    let read_here = sender.messages - sender.unread;
    sender.history = history.map(|counted| SenderHistory {
        received: counted.received.max(sender.messages),
        read: counted.read.max(read_here),
        first: counted.first.min(sender.oldest),
        ..counted
    });
    if let Some(history) = &sender.history {
        sender.unsubscribed_at = sender.unsubscribed_at.max(history.unsubscribed_at);
    }
    sender.answered = familiar.answered(&sender.email)
        || sender.history.as_ref().is_some_and(|history| history.answered);
    sender.ignored_unsubscribe = sender
        .unsubscribed_at
        .is_some_and(|asked| sender.latest.duration_since(asked) > UNSUBSCRIBE_GRACE);
    sender.unusual_domain = familiar.unusual_domain(&sender.email);
    sender.blocked = decided.blocked;
    sender.spam_signs = spam_signs(sender, familiar, domain.as_deref(), decided.allowed);
    sender.likely_spam = sender.history.is_some() && likely_spam(&sender.spam_signs);
    sender.domain = domain.filter(|domain| !familiar.own_organisations.contains(domain));
    sender.domain_known =
        sender.domain.as_ref().is_some_and(|domain| familiar.knows_somebody_at(domain));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{MailMessageId, PackId};
    use crate::mail::{Address, CategorySource, MessageFlags};
    use crate::packstore::PackRef;
    use jiff::SignedDuration;

    fn me() -> Me {
        Me::new(["Me@Example.com", "alias@example.com"], ["Sam"])
    }

    fn since() -> Timestamp {
        Timestamp::from_second(1_790_000_000).unwrap()
    }

    /// `minutes` after [`since`], so every message in these tests is in the
    /// window unless it says otherwise.
    fn at(minutes: i64) -> Timestamp {
        since() + SignedDuration::from_mins(minutes)
    }

    fn mail(account: AccountId, thread: ThreadId, from: Address, date: Timestamp) -> Message {
        Message {
            id: MailMessageId::new(),
            account_id: account,
            thread_id: thread,
            message_id_header: String::new(),
            date,
            from,
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: Vec::new(),
            subject: String::new(),
            snippet: String::new(),
            flags: MessageFlags::default(),
            labels: Vec::new(),
            has_attachments: false,
            size: 0,
            category: None,
            category_source: CategorySource::Rules,
            pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
            gmail: None,
            invite: None,
            unsubscribe: None,
            authenticated: None,
        }
    }

    fn person(name: &str, email: &str) -> Address {
        Address { name: name.into(), email: email.into() }
    }

    /// One message in a thread of its own -- the shape most of these tests
    /// want.
    fn inbox_mail(account: AccountId, from: Address, date: Timestamp) -> Message {
        mail(account, ThreadId::new(), from, date)
    }

    #[test]
    fn the_busiest_sender_comes_first_then_the_most_unread_then_by_address() {
        let account = AccountId::new();
        let mut messages = Vec::new();
        for minute in 0..3 {
            messages.push(inbox_mail(account, person("News", "news@example.com"), at(minute)));
        }
        // Two each from bob and carol: carol has one unread more, so she
        // ranks ahead of bob despite the address order.
        for minute in 0..2 {
            let mut bob = inbox_mail(account, person("Bob", "bob@example.com"), at(minute));
            bob.flags.seen = true;
            messages.push(bob);
            let mut carol = inbox_mail(account, person("Carol", "carol@example.com"), at(minute));
            carol.flags.seen = minute == 0;
            messages.push(carol);
        }
        // Two from dave, both read: level with bob, and after him by address.
        for minute in 0..2 {
            let mut dave = inbox_mail(account, person("Dave", "dave@example.com"), at(minute));
            dave.flags.seen = true;
            messages.push(dave);
        }

        let out = inbox_senders(&messages, &me(), since(), 10);
        let order: Vec<&str> = out.iter().map(|s| s.email.as_str()).collect();
        assert_eq!(
            order,
            ["news@example.com", "carol@example.com", "bob@example.com", "dave@example.com"]
        );
        assert_eq!((out[0].messages, out[0].unread), (3, 3));
        assert_eq!((out[1].messages, out[1].unread), (2, 1));
        assert_eq!((out[2].messages, out[2].unread), (2, 0));

        let top_two = inbox_senders(&messages, &me(), since(), 2);
        assert_eq!(top_two.len(), 2, "truncated to the limit");
        assert_eq!(top_two[1].email, "carol@example.com");
    }

    #[test]
    fn your_own_mail_and_your_drafts_are_never_a_sender() {
        let account = AccountId::new();
        let mine = inbox_mail(account, person("Me", " ALIAS@example.com"), at(1));
        let mut draft = inbox_mail(account, person("Ana", "ana@example.com"), at(2));
        draft.flags.draft = true;
        let real = inbox_mail(account, person("Ana", "ana@example.com"), at(3));

        let out = inbox_senders(&[mine, draft, real], &me(), since(), 10);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].email, "ana@example.com");
        assert_eq!(out[0].messages, 1, "the draft is not counted");
    }

    #[test]
    fn only_the_window_is_counted() {
        let account = AccountId::new();
        let before = inbox_mail(account, person("Ana", "ana@example.com"), at(-1));
        let on_the_line = inbox_mail(account, person("Ana", "ana@example.com"), at(0));

        let messages = [before, on_the_line.clone()];
        let out = inbox_senders(&messages, &me(), since(), 10);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].messages, 1, "the window starts at `since`, inclusive");
        assert_eq!(out[0].threads, vec![on_the_line.thread_id]);
    }

    #[test]
    fn an_address_is_one_sender_whatever_its_case_and_spacing() {
        let (work, home) = (AccountId::new(), AccountId::new());
        let messages = [
            inbox_mail(work, person("News", "News@Example.com"), at(1)),
            inbox_mail(home, person("News", " news@example.com "), at(2)),
            inbox_mail(work, person("Nobody", "  "), at(3)),
        ];

        let out = inbox_senders(&messages, &me(), since(), 10);
        assert_eq!(out.len(), 1, "no address is nobody to list: {out:?}");
        assert_eq!(out[0].email, "news@example.com");
        assert_eq!(out[0].messages, 2);
        assert_eq!(out[0].accounts, vec![home, work], "each account once, newest first");
    }

    #[test]
    fn a_thread_is_named_once_however_many_of_their_messages_are_in_it() {
        let account = AccountId::new();
        let (older, newer) = (ThreadId::new(), ThreadId::new());
        let ana = person("Ana", "ana@example.com");
        let messages = [
            mail(account, older, ana.clone(), at(1)),
            mail(account, older, ana.clone(), at(2)),
            mail(account, newer, ana.clone(), at(3)),
            mail(account, older, ana, at(4)),
        ];

        let out = inbox_senders(&messages, &me(), since(), 10);
        assert_eq!(out[0].messages, 4);
        assert_eq!(out[0].threads, vec![older, newer], "each once, by their newest message");
        assert_eq!(out[0].latest, at(4));
    }

    #[test]
    fn the_name_is_the_newest_one_given_and_the_address_when_none_was() {
        let account = AccountId::new();
        let messages = [
            inbox_mail(account, person("Old Name", "ana@example.com"), at(1)),
            inbox_mail(account, person("Ana Lima", "ana@example.com"), at(2)),
            inbox_mail(account, person("", "ana@example.com"), at(3)),
            inbox_mail(account, person("", "bot@example.com"), at(4)),
        ];

        let out = inbox_senders(&messages, &me(), since(), 10);
        let name_of =
            |email: &str| out.iter().find(|s| s.email == email).map(|s| s.name.clone()).unwrap();
        assert_eq!(name_of("ana@example.com"), "Ana Lima", "newest message that had a name");
        assert_eq!(name_of("bot@example.com"), "bot@example.com", "never empty");
    }

    #[test]
    fn a_query_matches_every_word_against_the_address_or_the_name() {
        let account = AccountId::new();
        let messages = [inbox_mail(
            account,
            person("GitHub Notifications", "Notifications@GitHub.com"),
            at(1),
        )];
        let github = &inbox_senders(&messages, &me(), since(), 10)[0];

        for query in ["github", "GITHUB", "notif hub", " github.com ", "", "   "] {
            assert!(github.matches(query), "{query:?}");
        }
        // "noti" is in both, "instagram" in neither: every word must be found.
        for query in ["instagram", "noti instagram", "github-notifications"] {
            assert!(!github.matches(query), "{query:?}");
        }
    }

    fn filled(sender: &InboxSender, history: Option<SenderHistory>) -> InboxSender {
        let familiar =
            Familiar::new(["me@example.com"], ["ana@acme.com"], HashSet::new(), &[], &[]);
        let mut sender = sender.clone();
        let domain = crate::vouch::sender_domain(&sender.email);
        fill_in(&mut sender, history, &familiar, domain, Decided::default());
        sender
    }

    fn history(received: u32, read: u32) -> SenderHistory {
        SenderHistory {
            received,
            read,
            answered: false,
            first: at(-1_000),
            in_spam: false,
            unsubscribed_at: None,
        }
    }

    #[test]
    fn nobody_is_likely_spam_before_all_of_their_mail_was_counted() {
        let account = AccountId::new();
        let mail = [inbox_mail(account, person("Deals", "win@deals.top"), at(1))];
        let row = &inbox_senders(&mail, &me(), since(), 10)[0];

        let early = filled(row, None);
        assert!(early.unusual_domain, "known from the address alone");
        assert!(!early.likely_spam, "nothing yet says it was never read");

        let never_read = filled(row, Some(history(4, 0)));
        assert_eq!(never_read.spam_signs, [SpamSign::UnusualDomain, SpamSign::NeverRead]);
        assert!(never_read.likely_spam);
        assert_eq!(never_read.domain.as_deref(), Some("deals.top"));
        assert!(!never_read.domain_known);

        assert!(!filled(row, Some(history(4, 1))).likely_spam, "read once, archived since");
        let answered = SenderHistory { answered: true, ..history(4, 0) };
        let answered = filled(row, Some(answered));
        assert!(answered.answered && answered.spam_signs.is_empty(), "{answered:?}");
    }

    #[test]
    fn nobody_at_the_persons_own_organisation_is_likely_spam() {
        let account = AccountId::new();
        let mail = [
            inbox_mail(account, person("Staff news", "news@mail.example.com"), at(2)),
            inbox_mail(account, person("Offers", "offers@acme.com"), at(1)),
        ];
        let rows = inbox_senders(&mail, &me(), since(), 10);
        let row = |email: &str| rows.iter().find(|s| s.email == email).unwrap();
        let unwanted = SenderHistory {
            in_spam: true,
            unsubscribed_at: Some(since() - SignedDuration::from_hours(24 * 9)),
            ..history(4, 0)
        };
        let own = filled(row("news@mail.example.com"), Some(unwanted));
        assert!(own.spam_signs.is_empty() && !own.likely_spam, "{own:?}");
        assert_eq!((own.domain.as_deref(), own.domain_known), (None, false), "never blocked whole");

        // The person wrote to ana@acme.com: a block of acme.com reaches her.
        let offers = filled(row("offers@acme.com"), Some(history(4, 0)));
        assert_eq!((offers.domain.as_deref(), offers.domain_known), (Some("acme.com"), true));
        assert!(!offers.answered);
    }

    #[test]
    fn what_was_read_since_the_count_is_read() {
        let account = AccountId::new();
        let mut seen = inbox_mail(account, person("Deals", "win@deals.top"), at(2));
        seen.flags.seen = true;
        let mail = [seen, inbox_mail(account, person("Deals", "win@deals.top"), at(1))];
        let row = &inbox_senders(&mail, &me(), since(), 10)[0];

        let now = filled(row, Some(history(1, 0)));
        let counted = now.history.as_ref().unwrap();
        assert_eq!((counted.received, counted.read), (2, 1));
        assert!(!now.likely_spam);
    }

    #[test]
    fn writing_well_after_being_asked_to_stop_is_ignoring_it() {
        let account = AccountId::new();
        let mail = [inbox_mail(account, person("Shop", "news@shop.com"), at(0))];
        let row = &inbox_senders(&mail, &me(), since(), 10)[0];
        // Asked from a message long archived, so only the history knows.
        let asked = |days: i64| SenderHistory {
            unsubscribed_at: Some(since() - SignedDuration::from_hours(24 * days)),
            ..history(9, 5)
        };

        let soon = filled(row, Some(asked(2)));
        assert!(soon.unsubscribed_at.is_some() && !soon.ignored_unsubscribe, "on its way already");
        let ignored = filled(row, Some(asked(4)));
        assert!(ignored.ignored_unsubscribe && ignored.likely_spam);
        assert_eq!(ignored.spam_signs, [SpamSign::IgnoredUnsubscribe], "read before, and .com");
    }

    #[test]
    fn a_row_adds_up_its_space_and_knows_its_oldest() {
        let account = AccountId::new();
        let mut big = inbox_mail(account, person("Ana", "ana@acme.com"), at(5));
        big.size = 3_000_000_000;
        let mut old = inbox_mail(account, person("Ana", "ana@acme.com"), at(1));
        old.size = 3_000_000_000;
        let row = &inbox_senders(&[big, old], &me(), since(), 10)[0];
        assert_eq!((row.bytes, row.oldest, row.latest), (6_000_000_000, at(1), at(5)));
        assert!(filled(row, None).answered, "written to, known without the history");
    }
}
