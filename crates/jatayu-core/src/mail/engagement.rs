//! How much of each sender's mail somebody is reading, and which senders they
//! have stopped reading.
//!
//! Two pure steps, so the rules are tested without a vault: [`sender_readings`]
//! turns a walk of recent messages into one [`SenderReading`] per sender per
//! account, and [`faded_candidates`] picks the senders worth asking about --
//! mail the person gets a lot of and no longer opens.
//!
//! # What "stopped reading" means
//!
//! Three ways a sender has faded, any one enough to ask:
//!
//! - at least ten messages in ninety days, at most a tenth of them opened,
//!   and none answered;
//! - at least six in the last fortnight, at least three times the daily rate
//!   they had before it, and at most a quarter opened;
//! - a newsletter whose latest six messages are all unopened.
//!
//! A notification sender is never faded, and neither is anyone the person has
//! written to, a Keep-in-touch contact, the person's own organisation, anyone
//! with a recent Allow or a running Keep, a blocked sender, or one already
//! waiting in the Screener. At most ten are asked about in a week, the busiest
//! first.

use std::collections::{HashMap, HashSet};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::id::{AccountId, ThreadId};
use crate::mail::Category;

/// How far back the walk looks, in days.
pub const WINDOW_DAYS: u32 = 90;
/// How recent the "spike" window is, in days.
pub const RECENT_DAYS: u32 = 14;
/// The days before [`RECENT_DAYS`] inside the window.
const EARLIER_DAYS: u32 = WINDOW_DAYS - RECENT_DAYS;
/// The fewest messages in the window for the first faded rule.
pub const MIN_QUIET_RECEIVED: u32 = 10;
/// The fewest recent messages for the spike rule.
pub const MIN_SPIKE_RECENT: u32 = 6;
/// The fewest trailing unopened messages for the newsletter rule.
pub const MIN_UNOPENED_ISSUES: u32 = 6;
/// The most senders asked about in one week.
pub const MAX_FADED_PICKS: usize = 10;
/// How long a person's Allow decision keeps a sender from being asked about.
pub const ALLOW_DAYS: i64 = 180;

/// The days a faded sender's [`FadedStats`] and the walk cover.
pub const STATS_DAYS: u32 = WINDOW_DAYS;

/// One message as the sender walk saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalkMessage {
    pub account: AccountId,
    pub thread: ThreadId,
    /// The sender's address as `arrivals::mailbox_key` keys it.
    pub email: String,
    /// The display name the header carried, empty when it had none.
    pub name: String,
    pub date: Timestamp,
    pub seen: bool,
    /// The kind of mail this message was: its category, or `Other` when it had
    /// none.
    pub kind: Category,
    /// Whether the person wrote in `thread` after this message.
    pub wrote_after: bool,
    /// How unsubscribing would go, by the header this message kept.
    pub unsubscribe: Option<super::UnsubscribeVia>,
}

/// One sender's mail in the ninety-day window, counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SenderReading {
    /// The sender key: lower-cased, trimmed and folded by `mailbox_key`.
    pub email: String,
    /// The display name on their newest message that carried one, or the
    /// address when none did.
    pub name: String,
    pub account: AccountId,
    /// Messages they sent in the window.
    pub received: u32,
    /// Of `received`, how many were opened.
    pub opened: u32,
    /// Of `received`, how many had a message of the person's after them in
    /// the same thread.
    pub answered: u32,
    /// Messages dated in the last [`RECENT_DAYS`] days.
    pub last_14_days: u32,
    /// Messages dated before those, still inside the window.
    pub before_14_days: u32,
    /// How many of their newest messages in a row are unopened.
    pub unread_streak: u32,
    /// The kind most of their mail was; a tie goes to the newest message's
    /// kind.
    pub kind: Category,
    /// How unsubscribing would go, by the newest of their messages that kept
    /// a header saying so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsubscribe: Option<super::UnsubscribeVia>,
}

/// Why a sender was picked, in the shape the Screener card needs to say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FadedStats {
    pub received: u32,
    pub opened: u32,
    pub days: u32,
    /// True when the recent fortnight was at least three times the sender's
    /// earlier daily rate.
    pub spike: bool,
    /// How many of their newest messages in a row are unopened.
    pub unopened_issues: u32,
}

/// One sender the weekly look would ask about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FadedPick {
    pub email: String,
    pub name: String,
    pub account: AccountId,
    pub stats: FadedStats,
}

/// Who the weekly look must leave alone, gathered by the caller so that
/// [`faded_candidates`] needs nothing but its arguments.
///
/// Address keys are `mailbox_key`s; organisation keys are registrable domains
/// as [`crate::vouch::sender_domain`] gives them. The two never collide (an
/// address has `@`, a domain does not), so the sets that can name either hold
/// both plainly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FadedExemptions {
    /// Addresses the person has written to.
    pub written_to: HashSet<String>,
    /// Addresses on the Contacts (Keep-in-touch) shelf.
    pub contacts: HashSet<String>,
    /// Registrable domains of the person's own addresses.
    pub own_organisations: HashSet<String>,
    /// Keys with an Allow decision, and when it was made. Only decisions from
    /// the last [`ALLOW_DAYS`] days count.
    pub allowed: HashMap<String, Timestamp>,
    /// Keys with a Keep decision, and when it ends. Only a Keep still running
    /// counts.
    pub kept: HashMap<String, Timestamp>,
    /// Keys with a Block decision.
    pub blocked: HashSet<String>,
    /// Keys already waiting in the Screener.
    pub waiting: HashSet<String>,
}

impl FadedExemptions {
    /// Whether `email_key`, or the sender's `organisation` when it has one, is
    /// exempt at `now`.
    pub fn exempts(&self, email_key: &str, organisation: Option<&str>, now: Timestamp) -> bool {
        let address_only = |set: &HashSet<String>| set.contains(email_key);
        let either = |set: &HashSet<String>| {
            set.contains(email_key) || organisation.is_some_and(|org| set.contains(org))
        };
        let allow_cutoff = now - SignedDuration::from_hours(24 * ALLOW_DAYS);
        let allowed = |set: &HashMap<String, Timestamp>| {
            [Some(email_key), organisation]
                .into_iter()
                .flatten()
                .any(|key| set.get(key).is_some_and(|at| *at >= allow_cutoff))
        };
        let kept = |set: &HashMap<String, Timestamp>| {
            [Some(email_key), organisation]
                .into_iter()
                .flatten()
                .any(|key| set.get(key).is_some_and(|until| *until > now))
        };
        address_only(&self.written_to)
            || address_only(&self.contacts)
            || organisation.is_some_and(|org| self.own_organisations.contains(org))
            || allowed(&self.allowed)
            || kept(&self.kept)
            || either(&self.blocked)
            || either(&self.waiting)
    }
}

fn category_slot(kind: Category) -> usize {
    match kind {
        Category::Priority => 0,
        Category::Important => 1,
        Category::Other => 2,
        Category::Newsletter => 3,
        Category::Promotion => 4,
        Category::Notification => 5,
    }
}

const CATEGORY_SLOTS: [Category; 6] = [
    Category::Priority,
    Category::Important,
    Category::Other,
    Category::Newsletter,
    Category::Promotion,
    Category::Notification,
];

/// Count the walk per sender per account, over the window ending at `now`.
pub fn sender_readings(walk: &[WalkMessage], now: Timestamp) -> Vec<SenderReading> {
    struct Tally {
        name: String,
        name_at: Option<Timestamp>,
        received: u32,
        opened: u32,
        answered: u32,
        last_14_days: u32,
        before_14_days: u32,
        kinds: [u32; 6],
        newest_kind: Option<(Timestamp, Category)>,
        unsubscribe: Option<(Timestamp, super::UnsubscribeVia)>,
        recent: Vec<(Timestamp, ThreadId, bool)>,
    }

    let cutoff = now - SignedDuration::from_hours(24 * i64::from(RECENT_DAYS));
    let mut by_sender: HashMap<(AccountId, String), Tally> = HashMap::new();
    for message in walk {
        let email = message.email.trim().to_ascii_lowercase();
        if email.is_empty() {
            continue;
        }
        let tally = by_sender.entry((message.account, email)).or_insert_with(|| Tally {
            name: String::new(),
            name_at: None,
            received: 0,
            opened: 0,
            answered: 0,
            last_14_days: 0,
            before_14_days: 0,
            kinds: [0; 6],
            newest_kind: None,
            unsubscribe: None,
            recent: Vec::new(),
        });
        tally.received += 1;
        tally.opened += u32::from(message.seen);
        tally.answered += u32::from(message.wrote_after);
        if message.date >= cutoff {
            tally.last_14_days += 1;
        } else {
            tally.before_14_days += 1;
        }
        tally.kinds[category_slot(message.kind)] += 1;
        if tally.newest_kind.is_none_or(|(at, _)| message.date >= at) {
            tally.newest_kind = Some((message.date, message.kind));
        }
        if let Some(via) = message.unsubscribe
            && tally.unsubscribe.is_none_or(|(at, _)| message.date >= at)
        {
            tally.unsubscribe = Some((message.date, via));
        }
        let name = message.name.trim();
        if !name.is_empty() && tally.name_at.is_none_or(|at| message.date >= at) {
            tally.name = name.to_string();
            tally.name_at = Some(message.date);
        }
        tally.recent.push((message.date, message.thread, !message.seen));
    }

    let mut readings: Vec<SenderReading> = by_sender
        .into_iter()
        .map(|((account, email), mut tally)| {
            tally.recent.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            let unread_streak = tally.recent.iter().take_while(|(_, _, unread)| *unread).count();
            let mut best = 0;
            for slot in 1..tally.kinds.len() {
                if tally.kinds[slot] > tally.kinds[best] {
                    best = slot;
                }
            }
            let kind = tally
                .newest_kind
                .map(|(_, kind)| kind)
                .filter(|kind| tally.kinds[category_slot(*kind)] == tally.kinds[best])
                .unwrap_or(CATEGORY_SLOTS[best]);
            let name = if tally.name.is_empty() { email.clone() } else { tally.name };
            SenderReading {
                email,
                name,
                account,
                received: tally.received,
                opened: tally.opened,
                answered: tally.answered,
                last_14_days: tally.last_14_days,
                before_14_days: tally.before_14_days,
                unread_streak: u32::try_from(unread_streak).unwrap_or(u32::MAX),
                kind,
                unsubscribe: tally.unsubscribe.map(|(_, via)| via),
            }
        })
        .collect();
    readings.sort_by(|a, b| a.account.cmp(&b.account).then(a.email.cmp(&b.email)));
    readings
}

/// The senders the weekly look would ask about, most mail first, at most
/// [`MAX_FADED_PICKS`].
pub fn faded_candidates(
    readings: &[SenderReading],
    exemptions: &FadedExemptions,
    now: Timestamp,
) -> Vec<FadedPick> {
    let mut picked: Vec<FadedPick> = readings
        .iter()
        .filter(|reading| reading.kind != Category::Notification)
        .filter_map(|reading| {
            let organisation = crate::vouch::sender_domain(&reading.email);
            if exemptions.exempts(&reading.email, organisation.as_deref(), now) {
                return None;
            }
            let received = u64::from(reading.received);
            let opened = u64::from(reading.opened);
            let last = u64::from(reading.last_14_days);
            let before = u64::from(reading.before_14_days);
            let quiet = received >= u64::from(MIN_QUIET_RECEIVED)
                && opened * 10 <= received
                && reading.answered == 0;
            // At most a quarter opened overall, and the recent daily rate at
            // least three times the earlier one: last/14 >= 3 * before/76.
            let spike = last >= u64::from(MIN_SPIKE_RECENT)
                && opened * 100 <= received * 25
                && last * u64::from(EARLIER_DAYS) >= before * 3 * u64::from(RECENT_DAYS);
            let unopened_issues = reading.unread_streak;
            let newsletter =
                reading.kind == Category::Newsletter && unopened_issues >= MIN_UNOPENED_ISSUES;
            if !quiet && !spike && !newsletter {
                return None;
            }
            Some(FadedPick {
                email: reading.email.clone(),
                name: reading.name.clone(),
                account: reading.account,
                stats: FadedStats {
                    received: reading.received,
                    opened: reading.opened,
                    days: STATS_DAYS,
                    spike,
                    unopened_issues,
                },
            })
        })
        .collect();
    picked.sort_by(|a, b| {
        b.stats
            .received
            .cmp(&a.stats.received)
            .then(a.email.cmp(&b.email))
            .then(a.account.cmp(&b.account))
    });
    picked.truncate(MAX_FADED_PICKS);
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Timestamp {
        Timestamp::from_second(1_790_000_000).unwrap()
    }

    fn days_ago(days: i64) -> Timestamp {
        now() - SignedDuration::from_hours(24 * days)
    }

    fn walk(account: AccountId, email: &str, date: Timestamp) -> WalkMessage {
        WalkMessage {
            account,
            thread: ThreadId::new(),
            email: email.into(),
            name: "Sender".into(),
            date,
            seen: false,
            kind: Category::Other,
            wrote_after: false,
            unsubscribe: None,
        }
    }

    fn reading(email: &str, received: u32, opened: u32) -> SenderReading {
        SenderReading {
            email: email.into(),
            name: "Sender".into(),
            account: AccountId::new(),
            received,
            opened,
            answered: 0,
            last_14_days: 0,
            before_14_days: received,
            unread_streak: 0,
            kind: Category::Other,
            unsubscribe: None,
        }
    }

    #[test]
    fn a_walk_counts_one_sender_per_account_with_their_newest_name_and_streak() {
        let account = AccountId::new();
        let other = AccountId::new();
        let thread = ThreadId::new();
        let mut walk = vec![
            WalkMessage {
                account,
                thread,
                email: "News@Example.com".into(),
                name: "Old Name".into(),
                date: days_ago(20),
                seen: true,
                kind: Category::Newsletter,
                wrote_after: false,
                unsubscribe: None,
            },
            WalkMessage {
                account,
                thread,
                email: "news@example.com".into(),
                name: "New Name".into(),
                date: days_ago(5),
                seen: false,
                kind: Category::Newsletter,
                wrote_after: true,
                unsubscribe: None,
            },
            WalkMessage {
                account,
                thread: ThreadId::new(),
                email: "news@example.com".into(),
                name: "".into(),
                date: days_ago(2),
                seen: false,
                kind: Category::Newsletter,
                wrote_after: false,
                unsubscribe: None,
            },
            WalkMessage {
                account,
                thread: ThreadId::new(),
                email: "news@example.com".into(),
                name: "".into(),
                date: days_ago(1),
                seen: false,
                kind: Category::Newsletter,
                wrote_after: false,
                unsubscribe: None,
            },
            WalkMessage {
                account: other,
                thread: ThreadId::new(),
                email: "news@example.com".into(),
                name: "".into(),
                date: days_ago(1),
                seen: true,
                kind: Category::Other,
                wrote_after: false,
                unsubscribe: None,
            },
        ];
        // A message just inside the window is counted; one outside is the
        // walker's to leave out, and the core function never sees it.
        walk.push(WalkMessage {
            account,
            thread: ThreadId::new(),
            email: "news@example.com".into(),
            name: "".into(),
            date: days_ago(90),
            seen: true,
            kind: Category::Newsletter,
            wrote_after: false,
            unsubscribe: None,
        });

        let readings = sender_readings(&walk, now());
        assert_eq!(readings.len(), 2, "one reading per account");
        let mine = readings.iter().find(|r| r.account == account).unwrap();
        assert_eq!(mine.email, "news@example.com");
        assert_eq!(mine.name, "New Name", "the newest message with a name wins");
        assert_eq!(mine.received, 5);
        assert_eq!(mine.opened, 2);
        assert_eq!(mine.answered, 1);
        assert_eq!(mine.last_14_days, 3);
        assert_eq!(mine.before_14_days, 2);
        assert_eq!(mine.unread_streak, 3, "three newest are unopened");
        assert_eq!(mine.kind, Category::Newsletter);
        let theirs = readings.iter().find(|r| r.account == other).unwrap();
        assert_eq!(theirs.received, 1);
        assert_eq!(theirs.kind, Category::Other);
    }

    #[test]
    fn an_unopened_streak_stops_at_the_first_message_that_was_opened() {
        let account = AccountId::new();
        let mut walk = Vec::new();
        for (days, seen) in [(1, false), (2, false), (3, true), (4, false)] {
            let mut message = walk_msg(account, "a@example.com", days);
            message.seen = seen;
            walk.push(message);
        }
        let readings = sender_readings(&walk, now());
        assert_eq!(readings[0].unread_streak, 2);
    }

    fn walk_msg(account: AccountId, email: &str, days: i64) -> WalkMessage {
        walk(account, email, days_ago(days))
    }

    #[test]
    fn the_sender_kind_is_the_most_common_and_a_tie_goes_to_the_newest() {
        let account = AccountId::new();
        let mut walk = Vec::new();
        for (days, kind) in [
            (1, Category::Promotion),
            (2, Category::Newsletter),
            (3, Category::Newsletter),
            (4, Category::Promotion),
        ] {
            let mut message = walk_msg(account, "a@example.com", days);
            message.kind = kind;
            walk.push(message);
        }
        let reading = &sender_readings(&walk, now())[0];
        assert_eq!(reading.kind, Category::Promotion, "two each, newest is Promotion");

        let mut more = walk.clone();
        let mut newsletter = walk_msg(account, "a@example.com", 5);
        newsletter.kind = Category::Newsletter;
        more.push(newsletter);
        let reading = &sender_readings(&more, now())[0];
        assert_eq!(reading.kind, Category::Newsletter, "most common wins over newest");
    }

    #[test]
    fn the_quiet_rule_needs_ten_messages_one_in_ten_opened_and_no_reply() {
        let ex = FadedExemptions::default();
        let mut r = reading("news@example.com", 10, 1);
        assert_eq!(faded_candidates(&[r.clone()], &ex, now()).len(), 1, "ten and one in ten");
        assert_eq!(faded_candidates(&[r.clone()], &ex, now())[0].stats.days, STATS_DAYS);

        r.opened = 2;
        assert!(faded_candidates(&[r.clone()], &ex, now()).is_empty(), "more than a tenth opened");

        r.opened = 1;
        r.received = 9;
        r.before_14_days = 9;
        assert!(faded_candidates(&[r.clone()], &ex, now()).is_empty(), "nine is fewer than ten");

        r.received = 10;
        r.before_14_days = 10;
        r.answered = 1;
        assert!(faded_candidates(&[r], &ex, now()).is_empty(), "answered once is not stopped");
    }

    #[test]
    fn the_spike_rule_compares_daily_rates_and_requires_at_most_a_quarter_opened() {
        let ex = FadedExemptions::default();
        let mut r = reading("noisy@example.com", 9, 1);
        r.last_14_days = 6;
        r.before_14_days = 3;
        let picked = faded_candidates(&[r.clone()], &ex, now());
        assert_eq!(picked.len(), 1);
        assert!(picked[0].stats.spike, "six in two weeks against three earlier is a spike");

        // Six in fourteen days is rate 6/14; earlier needs to be at most
        // 6*76/(3*14) = 10.85 in the 76 days before to stay three times it.
        let mut boundary = r.clone();
        boundary.received = 16;
        boundary.opened = 2;
        boundary.before_14_days = 10;
        assert_eq!(faded_candidates(&[boundary], &ex, now()).len(), 1, "ten earlier is still 3x");
        let mut below = r.clone();
        below.received = 17;
        below.opened = 2;
        below.before_14_days = 11;
        assert!(
            faded_candidates(&[below], &ex, now()).is_empty(),
            "eleven earlier makes the spike under three times"
        );

        let mut too_open = r.clone();
        too_open.received = 8;
        too_open.opened = 3;
        too_open.before_14_days = 2;
        assert!(faded_candidates(&[too_open], &ex, now()).is_empty(), "3 of 8 is over 25%");

        let mut too_few = r;
        too_few.received = 5;
        too_few.last_14_days = 5;
        too_few.before_14_days = 0;
        assert!(faded_candidates(&[too_few], &ex, now()).is_empty(), "five recent is too few");
    }

    #[test]
    fn a_newsletter_is_picked_when_its_latest_six_are_unopened() {
        let ex = FadedExemptions::default();
        let mut r = reading("read@example.com", 6, 0);
        r.kind = Category::Newsletter;
        r.unread_streak = 5;
        r.last_14_days = 0;
        assert!(faded_candidates(&[r.clone()], &ex, now()).is_empty(), "five is not six");
        r.unread_streak = 6;
        let picked = faded_candidates(&[r.clone()], &ex, now());
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].stats.unopened_issues, 6);
        assert!(!picked[0].stats.spike);

        let mut other_kind = r;
        other_kind.kind = Category::Promotion;
        assert!(
            faded_candidates(&[other_kind], &ex, now()).is_empty(),
            "only mail that works like Newsletter gets the unopened-issues rule"
        );
    }

    #[test]
    fn a_notification_sender_is_never_faded() {
        let ex = FadedExemptions::default();
        let mut r = reading("alerts@example.com", 30, 0);
        r.kind = Category::Notification;
        r.last_14_days = 30;
        assert!(faded_candidates(&[r], &ex, now()).is_empty());
    }

    #[test]
    fn each_contact_and_decision_exemption_keeps_a_sender_out() {
        let base = {
            let mut r = reading("sender@acme.example", 30, 0);
            r.last_14_days = 30;
            r
        };
        let mut keep_out = Vec::new();

        let mut ex = FadedExemptions::default();
        ex.written_to.insert("sender@acme.example".into());
        keep_out.push(("written to", ex));

        let mut ex = FadedExemptions::default();
        ex.contacts.insert("sender@acme.example".into());
        keep_out.push(("contact", ex));

        let mut ex = FadedExemptions::default();
        ex.own_organisations.insert("acme.example".into());
        keep_out.push(("own organisation", ex));

        let mut ex = FadedExemptions::default();
        ex.allowed
            .insert("sender@acme.example".into(), now() - SignedDuration::from_hours(24 * 10));
        keep_out.push(("recent Allow", ex));

        let mut ex = FadedExemptions::default();
        ex.allowed.insert("acme.example".into(), now() - SignedDuration::from_hours(24 * 10));
        keep_out.push(("Allow on the organisation", ex));

        let mut ex = FadedExemptions::default();
        ex.kept.insert("sender@acme.example".into(), now() + SignedDuration::from_hours(24));
        keep_out.push(("running Keep", ex));

        let mut ex = FadedExemptions::default();
        ex.blocked.insert("sender@acme.example".into());
        keep_out.push(("blocked", ex));

        let mut ex = FadedExemptions::default();
        ex.blocked.insert("acme.example".into());
        keep_out.push(("organisation blocked", ex));

        let mut ex = FadedExemptions::default();
        ex.waiting.insert("sender@acme.example".into());
        keep_out.push(("already waiting", ex));

        for (why, ex) in keep_out {
            assert!(faded_candidates(std::slice::from_ref(&base), &ex, now()).is_empty(), "{why}");
        }
    }

    #[test]
    fn an_allow_or_keep_that_has_run_out_no_longer_exempts() {
        let r = reading("sender@acme.example", 30, 0);
        let mut ex = FadedExemptions::default();
        ex.allowed.insert(
            "sender@acme.example".into(),
            now() - SignedDuration::from_hours(24 * (ALLOW_DAYS + 1)),
        );
        ex.kept.insert("sender@acme.example".into(), now() - SignedDuration::from_hours(1));
        assert_eq!(faded_candidates(&[r], &ex, now()).len(), 1);
    }

    #[test]
    fn at_most_ten_are_picked_with_the_busiest_first() {
        let ex = FadedExemptions::default();
        let readings: Vec<SenderReading> =
            (0..12u32).map(|i| reading(&format!("s{i:02}@example.com"), 10 + i, 0)).collect();
        let picked = faded_candidates(&readings, &ex, now());
        assert_eq!(picked.len(), MAX_FADED_PICKS);
        let counts: Vec<u32> = picked.iter().map(|p| p.stats.received).collect();
        assert_eq!(counts, (12..=21).rev().collect::<Vec<_>>(), "busiest first, cut at ten");
    }
}
