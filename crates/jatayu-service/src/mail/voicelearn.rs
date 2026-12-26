//! What writing help's replies are learned from: the replies the person sent,
//! each beside the message it answered and, when there were any, the replies
//! that were suggested for it.
//!
//! This module only gathers evidence. The learning is the one every prompt
//! shares (`crate::learning`, `docs/plans/learned-prompts.md`): it asks
//! [`readers`] whose mail may be read and by which model, [`keep_cases`] for
//! a case of each new reply, and [`material`] for what each case answered.
//! Every drafting prompt then carries what was learned (see
//! [`crate::mail::voice::VoiceContext::learned`]), under the person's own
//! instructions, which win.
//!
//! Gated like everything else that writes mail for them: an account is read
//! only while `MailAiFeature::Writing` is allowed for it against the
//! acknowledgement of the model asked, and nothing is kept while learning
//! from their replies is switched off.
//!
//! The replies offered are kept in [`jatayu_core::mail::VoiceLearning`], which
//! is read, changed and written under [`Service::voice_learning_lock`].

use std::collections::{HashMap, HashSet};

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::id::{AccountId, LearningCaseId, MailMessageId, ThreadId};
use jatayu_core::keepintouch::{FACT_CIRCLE, has_address};
use jatayu_core::learning::{Act, CaseFacts, CaseSource, Learnable, LearningCase, difference};
use jatayu_core::llm::{ModelAccess, ModelTier};
use jatayu_core::mail::{Address, MailAiFeature, MailboxRole, Message, OfferedReplies};
use jatayu_core::store::mail::ThreadFilter;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use crate::error::{CommandError, CommandResult, codes};
use crate::mail::ai::mail_model;
use crate::mail::voice as mailvoice;
use crate::service::Service;

/// The most replies one look keeps a case of, newest first, over every
/// account.
const MAX_CASES: usize = 60;
/// How far back the first look reads, when no reply has been read yet.
const FIRST_LOOK_DAYS: i64 = 60;
/// Pages of the Sent mailbox one look reads at most, newest first -- what
/// `crate::mail::voice` reads to measure a voice.
const SENT_PAGES: u32 = 6;
const SENT_PAGE_SIZE: u32 = 25;
/// Longest the message they answered goes into a case: what kind of message
/// it was, and what it asked, is all a case needs of it.
const THEIRS_CHARS: usize = 800;
/// Longest their own reply goes into a case. Longer than what they answered:
/// their writing is what is being learned.
const REPLY_CHARS: usize = 1_200;

// ---- what was offered --------------------------------------------------------

/// Keep the replies `suggest_replies` just offered, to be compared with what
/// the person sends. Under [`Service::voice_learning_lock`]; never fails the
/// caller (a suggestion is worth more than its record). Does nothing while
/// learning is switched off. Synchronous: call it inside `blocking`.
pub(crate) fn remember_offered(service: &Service, vault: &Vault, offered: OfferedReplies) {
    let _held = service.voice_learning_lock();
    if let Err(e) = keep_offered(vault, offered, service.now()) {
        tracing::debug!(error = %e, "could not keep the replies that were offered");
    }
}

fn keep_offered(vault: &Vault, offered: OfferedReplies, now: Timestamp) -> jatayu_core::Result<()> {
    if vault.learned(Learnable::MailReplies)?.off {
        return Ok(());
    }
    let mut learning = vault.voice_learning()?;
    learning.remember_offered(offered, now);
    vault.save_voice_learning(&learning)
}

// ---- whose mail may be read --------------------------------------------------

/// The accounts whose replies may be learned from, and the model that may read
/// them: the Large one, unless fewer accounts have agreed to it than to the
/// Medium one. Refused as [`readable_accounts`] refuses when neither can.
/// Blocking.
pub(crate) fn readers(vault: &Vault) -> CommandResult<(HashSet<AccountId>, ModelAccess)> {
    let large = readable_accounts(vault, ModelTier::Large);
    match (large, readable_accounts(vault, ModelTier::Medium)) {
        (Ok(large), Ok(medium)) if large.0.len() < medium.0.len() => Ok(medium),
        (Ok(large), _) => Ok(large),
        (Err(_), medium) => medium,
    }
}

/// Every mail account `crate::mail::ai::mail_model` allows writing help for on
/// `tier`'s model, and that model, from the first of them. The model is the
/// vault's, not an account's, so one request carries every allowed account's
/// replies -- each checked against the same settings the request is sent
/// under, never against a second read of them. Refused as `mail_model`
/// refuses when the model itself cannot be used, and as forbidden when it can
/// but no account has agreed to it.
fn readable_accounts(
    vault: &Vault,
    tier: ModelTier,
) -> CommandResult<(HashSet<AccountId>, ModelAccess)> {
    let mut chosen: Option<ModelAccess> = None;
    let mut allowed = HashSet::new();
    let mut unusable: Option<CommandError> = None;
    for account in vault.accounts()?.into_iter().filter(|a| a.services.mail) {
        match mail_model(vault, &account, MailAiFeature::Writing, tier) {
            Ok(access) => {
                let same =
                    chosen.as_ref().is_none_or(|c| c.acknowledgement == access.acknowledgement);
                if chosen.is_none() {
                    chosen = Some(access);
                }
                if same {
                    allowed.insert(account.id);
                }
            }
            Err(e) if e.code == codes::QUICK => unusable = Some(e),
            Err(_) => {}
        }
    }
    match chosen {
        Some(chosen) => Ok((allowed, chosen)),
        None => Err(unusable.unwrap_or_else(|| {
            CommandError::new(
                codes::FORBIDDEN,
                "no account has writing help switched on, so there is no mail of yours to learn \
                 from. Turn it on in Settings \u{2192} AI features \u{2192} Mail.",
            )
        })),
    }
}

// ---- keeping the cases -------------------------------------------------------

/// Keep a case of each reply `accounts` sent since the last look, or in the
/// last [`FIRST_LOOK_DAYS`] the first time: the newest [`MAX_CASES`] of them,
/// and never two of one reply. The offers they are compared with are then let
/// go, under [`Service::voice_learning_lock`]. Does nothing while learning is
/// switched off. Blocking.
pub(crate) fn keep_cases(
    service: &Service,
    vault: &Vault,
    accounts: &HashSet<AccountId>,
    now: Timestamp,
) -> CommandResult<()> {
    let learned = vault.learned(Learnable::MailReplies)?;
    if learned.off {
        return Ok(());
    }
    let first = now - SignedDuration::from_hours(24 * FIRST_LOOK_DAYS);
    let after = learned.read_through.unwrap_or(first);

    let mut own = HashSet::new();
    let mut found: Vec<(AccountId, Case)> = Vec::new();
    // An account whose mail cannot be read is passed over, not the look; its
    // replies are read the next time, so the mark stays where it is.
    let mut every = true;
    for &id in accounts {
        let read = vault.account(id).map_err(CommandError::from).and_then(|account| {
            own.extend(crate::mail::address::own_addresses(&account));
            read_cases(vault, &account, after, MAX_CASES)
        });
        match read {
            Ok(cases) => found.extend(cases.into_iter().map(|case| (id, case))),
            Err(e) => {
                every = false;
                tracing::debug!(account = %id, error = %e, "could not read Sent");
            }
        }
    }
    found.sort_by_key(|(_, case)| std::cmp::Reverse(case.sent));
    found.truncate(MAX_CASES);

    let mut kept: HashSet<MailMessageId> = vault
        .learning_cases(Learnable::MailReplies, None)?
        .iter()
        .filter_map(|case| match case.source {
            Some(CaseSource::Mail { message, .. }) => Some(message),
            _ => None,
        })
        .collect();
    let offers = vault.voice_learning()?;
    let cards = vault.contacts().unwrap_or_default();
    let zone = TimeZone::get(&vault.person_tz()).unwrap_or(TimeZone::UTC);
    let mut used: HashSet<MailMessageId> = HashSet::new();
    for (account, reply) in found.iter().rev() {
        let offer = offers.offered_for(reply.answered);
        if offer.is_some() {
            used.insert(reply.answered);
        }
        if !kept.insert(reply.answered) {
            continue;
        }
        let (act, made) = offer
            .and_then(|o| beside_offered(&o.replies, &reply.reply))
            .unwrap_or((Act::Wrote, String::new()));
        let became = if act == Act::Kept { "" } else { reply.reply.as_str() };
        let group = vault.mail_message(reply.answered).ok().map(|m| {
            let others: HashSet<String> = std::iter::once(&m.from)
                .chain(&m.to)
                .chain(&m.cc)
                .map(|a| a.email.to_lowercase())
                .filter(|email| !own.contains(email))
                .collect();
            others.len() > 1
        });
        let card = cards.iter().find(|card| has_address(card, &reply.sender.email));
        let facts = CaseFacts {
            group,
            contact: card.map(|c| c.id),
            circle: card
                .and_then(|c| c.facts.get(FACT_CIRCLE))
                .map(|circle| circle.trim().to_string())
                .unwrap_or_default(),
            ..CaseFacts::at(&reply.sent.to_zoned(zone.clone()))
        };
        let mut case = LearningCase::new(Learnable::MailReplies, act, reply.sent)
            .made(made)
            .became(became)
            .from(CaseSource::Mail { account: *account, message: reply.answered })
            .facts(facts);
        case.version = learned.version_at(offer.map_or(reply.sent, |o| o.at));
        vault.keep_case(case)?;
    }

    if every && let Some((_, newest)) = found.first() {
        vault.change_learned(Learnable::MailReplies, |l| {
            l.read_through = l.read_through.max(Some(newest.sent));
            Ok(())
        })?;
    }
    // Read again rather than saved from above: a reply may have been offered,
    // or written ahead, since. Held from here, so that none is while this saves.
    let _held = service.voice_learning_lock();
    let mut learning = vault.voice_learning()?;
    let before = learning.offered.len();
    learning.offered.retain(|o| !used.contains(&o.message));
    learning.forget_stale_offers(now);
    if learning.offered.len() != before {
        vault.save_voice_learning(&learning)?;
    }
    Ok(())
}

/// What they did with the replies offered: kept one, when what they sent is
/// one of them but for case, spacing and punctuation, and otherwise changed
/// the one fewest sentences from it. `None` when none of them says anything.
fn beside_offered(offered: &[String], sent: &str) -> Option<(Act, String)> {
    let key = |text: &str| -> String {
        text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    let offered: Vec<String> = offered
        .iter()
        .map(|reply| mailvoice::typed_words(reply, "").trim().to_string())
        .filter(|reply| !reply.is_empty())
        .collect();
    if let Some(same) = offered.iter().find(|reply| key(reply) == key(sent)) {
        return Some((Act::Kept, same.clone()));
    }
    let nearest = offered.into_iter().min_by_key(|reply| {
        let (gone, new) = difference(reply, sent);
        gone.len() + new.len()
    })?;
    Some((Act::Changed, nearest))
}

/// The message each of `cases` answered, in its own words and cut short, for
/// the model that reads them. A case whose message cannot be read is left out.
/// Blocking; the caller decides whether the model may read it.
pub(crate) fn material(vault: &Vault, cases: &[LearningCase]) -> HashMap<LearningCaseId, String> {
    cases
        .iter()
        .filter_map(|case| {
            let Some(CaseSource::Mail { message, .. }) = case.source else { return None };
            let text = vault.body(message).ok()?.model_text();
            let words = mailvoice::clamp_chars(&mailvoice::their_words(&text), THEIRS_CHARS);
            (!words.is_empty()).then_some((case.id, words))
        })
        .collect()
}

// ---- reading what they sent --------------------------------------------------

/// One reply of theirs beside the message it answered.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Case {
    /// The message they answered, for the replies offered for it.
    pub answered: MailMessageId,
    /// The thread they replied in, so what a reply promised can point back
    /// to it.
    pub thread: ThreadId,
    /// Who sent it, as a mail reader shows a sender.
    pub from: String,
    pub subject: String,
    /// Its own words, quotes cut, at most [`THEIRS_CHARS`]. Empty when its
    /// body could not be read.
    pub theirs: String,
    /// What they typed: their own words, less the signature, at most
    /// [`REPLY_CHARS`]. Never empty.
    pub reply: String,
    /// When they sent it.
    pub sent: Timestamp,
    /// Who sent the message they answered, as the message gave it.
    pub sender: Address,
    /// When the message they answered arrived.
    pub received: Timestamp,
    /// Words in the message they answered, its own words only, counted before
    /// the text was cut to [`THEIRS_CHARS`].
    pub their_words: u32,
    /// Words they typed, signature and quote cut, counted before the text was
    /// cut to [`REPLY_CHARS`].
    pub your_words: u32,
}

/// Every reply of theirs in a thread sent after `after`, beside the message
/// it answered: `(answered, reply)`, in thread order. `messages` oldest first,
/// as `Vault::thread` gives them; `own` lowercased. A draft is never a reply,
/// and never what one answered; a conversation they started, or a second
/// message of theirs in a row, answers nothing -- see
/// [`crate::mail::voice::answered`].
pub(crate) fn replies_in<'a>(
    messages: &'a [Message],
    own: &HashSet<String>,
    after: Timestamp,
) -> Vec<(&'a Message, &'a Message)> {
    messages
        .iter()
        .enumerate()
        .filter(|(_, m)| m.date > after && sent_by(m, own))
        .filter_map(|(at, reply)| Some((mailvoice::answered(messages, at, own)?, reply)))
        .collect()
}

/// A message they sent, not a draft of one.
fn sent_by(message: &Message, own: &HashSet<String>) -> bool {
    !message.flags.draft && own.contains(&message.from.email.to_lowercase())
}

/// The case for `reply` to `theirs`, from each one's plain text. `None` when
/// they typed nothing above the quote -- a forward with nothing added, say.
/// A reply of one word is kept: "Yes." is how some people answer.
pub(crate) fn case_from(
    theirs: &Message,
    their_text: &str,
    reply: &Message,
    reply_text: &str,
    signature: &str,
) -> Option<Case> {
    let typed = mailvoice::typed_words(reply_text, signature);
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let their_own = mailvoice::their_words(their_text);
    Some(Case {
        answered: theirs.id,
        thread: reply.thread_id,
        from: crate::mail::address::display_address(&theirs.from),
        subject: theirs.subject.trim().to_string(),
        their_words: their_own.split_whitespace().count() as u32,
        your_words: typed.split_whitespace().count() as u32,
        theirs: mailvoice::clamp_chars(&their_own, THEIRS_CHARS),
        reply: mailvoice::clamp_chars(typed, REPLY_CHARS),
        sent: reply.date,
        sender: theirs.from.clone(),
        received: theirs.date,
    })
}

/// The newest `cap` replies `account` sent after `after`, beside what each
/// answered, for what reads them without learning from them: feedback on how
/// the person writes (see `crate::agent::growth::mail`). Blocking; the caller
/// decides whether the account may be read at all.
pub(crate) fn recent_cases(
    vault: &Vault,
    account: &Account,
    after: Timestamp,
    cap: usize,
) -> CommandResult<Vec<Case>> {
    read_cases(vault, account, after, cap)
}

/// `account`'s newest `cap` replies sent after `after`, read from its
/// Sent mailbox newest first. The list runs in order of each thread's newest
/// message there, so the read stops at the first thread with no reply of
/// theirs after `after`, or none newer than the oldest of the cases already
/// found -- on most days, a handful of threads. Bodies are read only for the
/// cases kept.
fn read_cases(
    vault: &Vault,
    account: &Account,
    after: Timestamp,
    cap: usize,
) -> CommandResult<Vec<Case>> {
    let own = crate::mail::address::own_addresses(account);
    let mailboxes = vault.mailboxes(account.id)?;
    let Some(sent) = mailboxes.into_iter().find(|m| m.role == MailboxRole::Sent) else {
        return Ok(Vec::new());
    };

    let filter = ThreadFilter::default();
    let mut found: Vec<(Message, Message)> = Vec::new();
    let mut cursor: Option<String> = None;
    'pages: for _ in 0..SENT_PAGES {
        let page = vault.list_threads(sent.id, &filter, cursor.as_deref(), SENT_PAGE_SIZE)?;
        for thread in &page.threads {
            let (_thread, messages) = vault.thread(thread.id)?;
            let newest = messages.iter().filter(|m| sent_by(m, &own)).map(|m| m.date).max();
            let Some(newest) = newest else { continue };
            if newest <= after || nothing_newer_left(&found, newest, cap) {
                break 'pages;
            }
            for (theirs, reply) in replies_in(&messages, &own, after) {
                found.push((theirs.clone(), reply.clone()));
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.1.date));
    found.truncate(cap);

    let text = |id: MailMessageId| vault.body(id).ok().map(|b| b.model_text()).unwrap_or_default();
    Ok(found
        .iter()
        .filter_map(|(theirs, reply)| {
            let signature = mailvoice::signature_text(account, &reply.from.email);
            case_from(theirs, &text(theirs.id), reply, &text(reply.id), &signature)
        })
        .collect())
}

/// Whether `cap` replies newer than `newest` are already found, so
/// that a thread whose replies are all no newer than it has none to add.
fn nothing_newer_left(found: &[(Message, Message)], newest: Timestamp, cap: usize) -> bool {
    if cap == 0 || found.len() < cap {
        return false;
    }
    let mut dates: Vec<Timestamp> = found.iter().map(|(_, reply)| reply.date).collect();
    dates.sort_unstable_by(|a, b| b.cmp(a));
    newest <= dates[cap - 1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use jatayu_core::account::{MailAi, Provider};
    use jatayu_core::id::{AccountId, MailboxId, PackId, ThreadId};
    use jatayu_core::llm::ModelSettings;
    use jatayu_core::mail::{Address, Body, CategorySource, Mailbox, MessageFlags};
    use jatayu_core::packstore::PackRef;
    use jatayu_core::store::mail::IngestMessage;

    // ---- fixtures -----------------------------------------------------------

    fn at(hours_ago: i64) -> Timestamp {
        Timestamp::from_second(2_000_000_000).unwrap() - SignedDuration::from_hours(hours_ago)
    }

    fn message(from: &str, hours_ago: i64) -> Message {
        Message {
            id: MailMessageId::new(),
            account_id: AccountId::new(),
            thread_id: ThreadId::new(),
            message_id_header: String::new(),
            date: at(hours_ago),
            from: Address::bare(from),
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: Vec::new(),
            subject: "Deck".into(),
            snippet: String::new(),
            flags: MessageFlags::default(),
            labels: Vec::new(),
            has_attachments: false,
            size: 0,
            category: None,
            category_source: CategorySource::Rules,
            invite: None,
            pack: PackRef { account: "a".into(), pack: PackId::new(), offset: 0, len: 1 },
            gmail: None,
            unsubscribe: None,
            authenticated: None,
        }
    }

    fn draft(from: &str, hours_ago: i64) -> Message {
        let mut m = message(from, hours_ago);
        m.flags.draft = true;
        m
    }

    fn own() -> HashSet<String> {
        ["me@example.com".to_string()].into()
    }

    // ---- which messages are cases ---------------------------------------------

    #[test]
    fn a_reply_is_paired_with_what_it_answered() {
        let thread = [message("sam@example.com", 10), message("Me@Example.com", 9)];
        let pairs = replies_in(&thread, &own(), at(100));
        assert_eq!(pairs.len(), 1);
        assert_eq!((pairs[0].0.id, pairs[0].1.id), (thread[0].id, thread[1].id));
    }

    #[test]
    fn a_draft_is_neither_a_reply_nor_what_one_answered() {
        let thread = [
            message("sam@example.com", 10),
            draft("me@example.com", 9),
            draft("sam@example.com", 8),
            message("me@example.com", 7),
        ];
        let pairs = replies_in(&thread, &own(), at(100));
        assert_eq!(pairs.len(), 1, "{pairs:?}");
        assert_eq!((pairs[0].0.id, pairs[0].1.id), (thread[0].id, thread[3].id));
    }

    #[test]
    fn a_conversation_they_started_or_chased_is_no_case() {
        let started = [message("me@example.com", 10)];
        assert!(replies_in(&started, &own(), at(100)).is_empty());

        let chased = [
            message("sam@example.com", 10),
            message("me@example.com", 9),
            message("me@example.com", 8), // "any news?"
            message("sam@example.com", 7),
            message("me@example.com", 6),
        ];
        let pairs = replies_in(&chased, &own(), at(100));
        let ids: Vec<_> = pairs.iter().map(|(t, r)| (t.id, r.id)).collect();
        assert_eq!(ids, vec![(chased[0].id, chased[1].id), (chased[3].id, chased[4].id)]);
    }

    #[test]
    fn only_replies_after_the_cutoff_are_cases() {
        let thread = [
            message("sam@example.com", 50),
            message("me@example.com", 49),
            message("sam@example.com", 10),
            message("me@example.com", 9),
        ];
        let pairs = replies_in(&thread, &own(), at(20));
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].1.id, thread[3].id);
        assert!(replies_in(&thread, &own(), at(9)).is_empty(), "the cutoff itself is not after");
    }

    #[test]
    fn a_case_is_what_they_typed_beside_what_they_got() {
        let mut theirs = message("", 10);
        theirs.from = Address::new("Sam Lee", "sam@example.com");
        let reply = message("me@example.com", 9);
        let case = case_from(
            &theirs,
            "Could you send the deck?\n\nOn Mon, Me <me@example.com> wrote:\n> earlier",
            &reply,
            "Done.\n\nSam W\nNorthwind\n\nOn Tue, Sam wrote:\n> Could you send the deck?",
            "Sam W\nNorthwind",
        )
        .unwrap();
        assert_eq!(case.answered, theirs.id);
        assert_eq!(case.from, "Sam Lee <sam@example.com>");
        assert_eq!(case.theirs, "Could you send the deck?");
        assert_eq!(case.reply, "Done.", "a one-word reply is a style, and kept");
        assert_eq!(case.sent, reply.date);
    }

    #[test]
    fn a_reply_with_nothing_typed_is_no_case() {
        let theirs = message("sam@example.com", 10);
        let reply = message("me@example.com", 9);
        let nothing = "\n\nOn Tue, Sam wrote:\n> Could you send the deck?";
        assert!(case_from(&theirs, "Could you?", &reply, nothing, "").is_none());
    }

    #[test]
    fn what_they_got_is_cut_short_and_what_they_sent_less_so() {
        let theirs = message("sam@example.com", 10);
        let reply = message("me@example.com", 9);
        let long = "word ".repeat(1_000);
        let case = case_from(&theirs, &long, &reply, &long, "").unwrap();
        assert_eq!(case.theirs.chars().count(), THEIRS_CHARS);
        assert_eq!(case.reply.chars().count(), REPLY_CHARS);
    }

    #[test]
    fn enough_newer_replies_end_the_read() {
        let found: Vec<(Message, Message)> = (0..15)
            .map(|n| (message("sam@example.com", 100), message("me@example.com", n as i64)))
            .collect();
        assert!(!nothing_newer_left(&found[..14], at(1_000), 15));
        // The fifteenth newest was sent fourteen hours ago.
        assert!(nothing_newer_left(&found, at(14), 15));
        assert!(!nothing_newer_left(&found, at(13), 15));
    }

    // ---- beside what was offered ----------------------------------------------

    #[test]
    fn a_reply_sent_as_offered_but_for_case_and_punctuation_was_kept() {
        let offered = ["Sounds good!".to_string(), "Not this week.".to_string()];
        assert_eq!(
            beside_offered(&offered, "sounds  good"),
            Some((Act::Kept, "Sounds good!".into()))
        );
    }

    #[test]
    fn a_reply_changed_is_set_beside_the_offer_nearest_it() {
        let offered = [
            "Not by Friday. Which numbers?".to_string(),
            "Yes, will do. I will send them Friday. Anything else?".to_string(),
        ];
        assert_eq!(
            beside_offered(&offered, "Yes, will do. I will send them Friday."),
            Some((Act::Changed, offered[1].clone()))
        );
        assert_eq!(beside_offered(&["  ".to_string()], "Yes."), None);
    }

    // ---- keeping what was offered, with a vault -------------------------------------

    fn env() -> (Arc<Service>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let vault = jatayu_vault::create(
            dir.path(),
            jatayu_core::VaultConfig { password: None, ..Default::default() },
        )
        .unwrap();
        let svc = Arc::new(Service::new());
        svc.set(vault);
        (svc, dir)
    }

    fn offer() -> OfferedReplies {
        OfferedReplies {
            account: AccountId::new(),
            thread: ThreadId::new(),
            message: MailMessageId::new(),
            at: Timestamp::now(),
            replies: vec!["Sounds good.".into()],
        }
    }

    #[test]
    fn what_was_offered_is_kept_while_learning_is_on() {
        let (svc, _dir) = env();
        let vault = svc.get().unwrap();
        let offered = offer();
        remember_offered(&svc, &vault, offered.clone());
        assert_eq!(vault.voice_learning().unwrap().offered, vec![offered]);
    }

    #[test]
    fn nothing_is_kept_while_learning_is_off() {
        let (svc, _dir) = env();
        let vault = svc.get().unwrap();
        vault
            .change_learned(Learnable::MailReplies, |l| {
                l.off = true;
                Ok(())
            })
            .unwrap();
        remember_offered(&svc, &vault, offer());
        assert!(vault.voice_learning().unwrap().offered.is_empty());
    }

    // ---- the cases kept ---------------------------------------------------------

    fn hours_ago(hours: i64) -> Timestamp {
        Timestamp::now() - SignedDuration::from_hours(hours)
    }

    struct Mail {
        vault: Arc<Vault>,
        account: Account,
        inbox: MailboxId,
        sent: MailboxId,
        svc: Arc<Service>,
        _dir: tempfile::TempDir,
    }

    /// A vault whose model is on this machine, and one account that has agreed
    /// to writing help on it.
    fn mail() -> Mail {
        let (svc, dir) = env();
        let vault = svc.get().unwrap();
        let mut models = ModelSettings::default();
        models.medium.connection.base_url = Some("http://127.0.0.1:1/v1".into());
        models.medium.model.model = "scripted".into();
        vault.save_model_settings(&models).unwrap();
        let mut account = Account::new(Provider::Custom, "me@example.com");
        account.services.mail = true;
        account.mail_ai = MailAi { writing: true, ..Default::default() };
        account.assistant_provider_acknowledged = Some(models.acknowledgement_name());
        vault.save_account(&account).unwrap();
        let inbox = Mailbox::new(account.id, "Inbox", MailboxRole::Inbox);
        let sent = Mailbox::new(account.id, "Sent", MailboxRole::Sent);
        vault.save_mailbox(&inbox).unwrap();
        vault.save_mailbox(&sent).unwrap();
        Mail { vault, account, inbox: inbox.id, sent: sent.id, svc, _dir: dir }
    }

    fn store(m: &Mail, mailbox: MailboxId, uid: u32, message: &Message, text: &str) {
        let ingest = IngestMessage { message: message.clone(), mailbox, uid };
        m.vault.ingest_mail(m.account.id, vec![ingest]).unwrap();
        m.vault
            .save_body(&Body {
                message_id: message.id,
                html_sanitised: format!("<p>{text}</p>"),
                text: text.to_string(),
                quoted_ranges: Vec::new(),
                signature_range: None,
                parts: Vec::new(),
                remote_images: Vec::new(),
            })
            .unwrap();
    }

    /// Sam writes `hours` ago and is answered an hour later: what was asked.
    fn answered(m: &Mail, uid: u32, hours: i64, theirs: &str, reply: &str) -> Message {
        let thread = ThreadId::new();
        let in_thread = |from: &str, to: &str, hours: i64| {
            let mut message = message(from, 0);
            message.account_id = m.account.id;
            message.thread_id = thread;
            message.message_id_header = format!("<{}@example.com>", uuid::Uuid::new_v4());
            message.date = hours_ago(hours);
            message.to = vec![Address::bare(to)];
            message.pack.account = m.account.id.to_string();
            message
        };
        let got = in_thread("sam@example.com", "me@example.com", hours);
        store(m, m.inbox, uid, &got, theirs);
        let sent = in_thread("me@example.com", "sam@example.com", hours - 1);
        store(m, m.sent, uid, &sent, reply);
        got
    }

    fn offered_for(m: &Mail, got: &Message, replies: &[&str]) -> OfferedReplies {
        OfferedReplies {
            account: m.account.id,
            thread: got.thread_id,
            message: got.id,
            at: got.date,
            replies: replies.iter().map(|r| r.to_string()).collect(),
        }
    }

    fn cases(m: &Mail) -> Vec<LearningCase> {
        m.vault.learning_cases(Learnable::MailReplies, None).unwrap()
    }

    #[test]
    fn each_reply_is_kept_once_beside_what_was_offered_for_it() {
        let m = mail();
        let same = answered(&m, 1, 30, "Friday?", "sounds good");
        let other = answered(&m, 2, 20, "Lunch?", "Yes, Wednesday. Noon?");
        let alone = answered(&m, 3, 10, "Thanks for the intro.", "Glad it helped.");
        let mut learning = m.vault.voice_learning().unwrap();
        let now = Timestamp::now();
        learning.remember_offered(offered_for(&m, &same, &["Sounds good!", "No."]), now);
        learning.remember_offered(
            offered_for(&m, &other, &["Sorry, I cannot.", "Yes, Wednesday. Where?"]),
            now,
        );
        m.vault.save_voice_learning(&learning).unwrap();

        let (accounts, _) = readers(&m.vault).unwrap();
        keep_cases(&m.svc, &m.vault, &accounts, now).unwrap();

        let kept = cases(&m);
        assert_eq!(kept.len(), 3, "{kept:?}");
        let of = |got: &Message| {
            let source = Some(CaseSource::Mail { account: m.account.id, message: got.id });
            kept.iter().find(|c| c.source == source).unwrap()
        };
        assert_eq!((of(&same).act, of(&same).made.as_str()), (Act::Kept, "Sounds good!"));
        assert_eq!(of(&same).became, "");
        assert_eq!(of(&other).act, Act::Changed);
        assert_eq!(of(&other).made, "Yes, Wednesday. Where?", "the nearest");
        assert_eq!(of(&other).became, "Yes, Wednesday. Noon?");
        assert_eq!((of(&alone).act, of(&alone).made.as_str()), (Act::Wrote, ""));
        assert_eq!(of(&alone).became, "Glad it helped.");
        assert_eq!(of(&alone).facts.group, Some(false));
        assert!(m.vault.voice_learning().unwrap().offered.is_empty(), "compared, and let go");
        let mark = m.vault.learned(Learnable::MailReplies).unwrap().read_through;
        assert_eq!(mark, kept.iter().map(|c| c.at).max());

        let asked = material(&m.vault, &kept);
        assert_eq!(asked[&of(&other).id], "Lunch?");

        // Even read again from the start, a reply is one case.
        m.vault
            .change_learned(Learnable::MailReplies, |l| {
                l.read_through = None;
                Ok(())
            })
            .unwrap();
        keep_cases(&m.svc, &m.vault, &accounts, now).unwrap();
        assert_eq!(cases(&m).len(), 3);
    }

    #[test]
    fn an_account_without_writing_help_is_read_by_nobody() {
        let mut m = mail();
        answered(&m, 1, 10, "Friday?", "Yes.");
        m.account.mail_ai.writing = false;
        m.vault.save_account(&m.account).unwrap();

        let err = readers(&m.vault).expect_err("no account allows it");
        assert_eq!(err.code, codes::FORBIDDEN, "{err}");
        keep_cases(&m.svc, &m.vault, &HashSet::new(), Timestamp::now()).unwrap();
        assert!(cases(&m).is_empty());
    }

    #[test]
    fn nothing_is_read_while_learning_is_off() {
        let m = mail();
        answered(&m, 1, 10, "Friday?", "Yes.");
        m.vault
            .change_learned(Learnable::MailReplies, |l| {
                l.off = true;
                Ok(())
            })
            .unwrap();
        let (accounts, _) = readers(&m.vault).unwrap();
        keep_cases(&m.svc, &m.vault, &accounts, Timestamp::now()).unwrap();
        assert!(cases(&m).is_empty());
        assert!(m.vault.learned(Learnable::MailReplies).unwrap().read_through.is_none());
    }
}
