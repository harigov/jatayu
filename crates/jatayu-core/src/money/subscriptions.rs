//! Subscriptions: the recurring charges a person can cancel.
//!
//! [`recurring`](super::recurring) finds everything that repeats, a paycheck
//! and the rent included. This module says which of those are subscriptions,
//! remembers what the person said about each, and works out what they come
//! to and what about them is worth saying out loud: a new one, a price that
//! went up, a charge after it was cancelled.
//!
//! What the person said is the only thing stored -- the [`SubscriptionBook`],
//! one sealed record. The list itself is worked out from the transactions
//! every time, so it is right the moment a bank sync lands.

use super::recurring::{self, Cadence, Series};
use super::{CategoryKind, MoneyCategory, Txn};
use crate::id::{BankAccountId, MoneyCategoryId, TxnId};
use jiff::civil::Date;
use jiff::{Span, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What the person said about one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SubscriptionVerdict {
    /// Yes, it is one, and they are keeping it.
    Confirmed,
    /// It is not a subscription. Never offered again.
    Dismissed,
    /// They cancelled it. A charge after that day is worth saying.
    Cancelled,
}

/// One thing said about one subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionMark {
    /// Which one: [`key_of`].
    pub key: String,
    pub verdict: SubscriptionVerdict,
    /// The day it was said; for a cancelled one, the day after which a
    /// charge is unexpected.
    pub on: Date,
    pub updated_at: Timestamp,
}

/// Everything remembered about subscriptions: the vault's one sealed record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct SubscriptionBook {
    pub marks: Vec<SubscriptionMark>,
    /// The ids of [`SubscriptionNews`] already said, newest last, capped at
    /// [`MAX_TOLD`], so nothing is said twice.
    pub told: Vec<String>,
    /// The first look has been taken. Until then everything found is noted
    /// as told and nothing is said, or linking a bank would raise a dozen
    /// notices about subscriptions somebody has had for years.
    pub primed: bool,
}

/// The most marks and told ids kept.
pub const MAX_MARKS: usize = 1_000;
pub const MAX_TOLD: usize = 1_000;

/// How a subscription stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SubscriptionState {
    /// Found, and nobody has said yet.
    Found,
    Confirmed,
    Cancelled,
    /// Dismissed ones are listed too, so one can be brought back.
    Dismissed,
}

/// One subscription, worked out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub key: String,
    /// As shown: the person's name for the payee, else the bank's.
    pub payee: String,
    pub account_id: BankAccountId,
    /// The newest charge, positive minor units.
    pub amount: i64,
    pub currency: String,
    pub cadence: Cadence,
    /// What it comes to in a month and a year at that amount, positive.
    pub monthly: i64,
    pub yearly: i64,
    pub count: u32,
    pub first: Date,
    pub last: Date,
    /// When it is next expected. `None` once it has stopped arriving.
    pub next: Option<Date>,
    pub category: Option<MoneyCategoryId>,
    pub state: SubscriptionState,
    /// The day the person said so. `None` when they have said nothing.
    pub marked_on: Option<Date>,
    /// First charged in the last forty-five days, or only just enough times
    /// to be told apart from an ordinary purchase: three charges or fewer,
    /// the first within [`FOUND_DAYS`]. Never one whose first charge is as
    /// old as its account's transactions are: it may have begun before them.
    pub is_new: bool,
    /// What it was before the last change of price, and the day of the first
    /// charge at the new one. `None` when it never changed.
    pub previous_amount: Option<i64>,
    pub changed_on: Option<Date>,
    /// The first charge after it was cancelled, leaving out one within
    /// [`POSTING_DAYS`] of that day.
    pub charged_after_cancel: Option<Date>,
    /// The newest charge, to open.
    pub latest_txn: TxnId,
}

/// Every subscription, and what the ones still going come to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionReport {
    /// Money's main currency; the totals count only charges in it, and only
    /// ones found or confirmed that are still arriving.
    pub currency: String,
    pub monthly: i64,
    pub yearly: i64,
    /// Still arriving first, dearest a month first; then stopped, cancelled
    /// and dismissed ones.
    pub subscriptions: Vec<Subscription>,
}

/// Something about a subscription worth saying once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionNews {
    /// Stable: the same news has the same id at every look.
    pub id: String,
    pub what: SubscriptionNewsKind,
    pub subscription: Subscription,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionNewsKind {
    New,
    PriceUp,
    ChargedAfterCancel,
}

/// Which subscription a charge belongs to: the payee as shown, trimmed,
/// lower-cased and with inner whitespace collapsed, then `|` and the
/// currency. Not the account, so moving a subscription to another card does
/// not make it a new one.
pub fn key_of(payee: &str, currency: &str) -> String {
    let payee = payee.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    format!("{payee}|{}", currency.trim().to_ascii_uppercase())
}

/// How recently a first charge makes a subscription new, and a change of
/// price news.
const RECENT_DAYS: i32 = 45;
/// How long ago one may have begun and still be new if it has been charged
/// three times at most. An unknown payee's monthly charge is only seen to be
/// a subscription at its third, about two months in.
const FOUND_DAYS: i32 = 100;
/// How long after a cancellation a charge may still be one made before it: a
/// bank dates a charge by the day it posts, a few days after it was made.
const POSTING_DAYS: i64 = 5;

/// Categories whose steady charges a person cannot simply cancel: the starter
/// names in [`super::defaults`] and the obvious ones people add.
const NOT_CANCELLABLE: &[&str] = &[
    "rent & mortgage",
    "rent",
    "mortgage",
    "loan payments",
    "loans",
    "insurance",
    "utilities",
    "taxes",
    "childcare",
    "education",
    "tuition",
];

/// Payees that are subscriptions by their name: matched on whole words.
const WELL_KNOWN: &[&str] = &[
    // Video.
    "netflix",
    "hulu",
    "disney plus",
    "disneyplus",
    "hbo max",
    "hbomax",
    "paramount plus",
    "paramountplus",
    "peacock tv",
    "peacocktv",
    "apple tv",
    "prime video",
    "amazon prime",
    "youtube premium",
    "youtubepremium",
    "youtube tv",
    "crunchyroll",
    "sling tv",
    "fubotv",
    "mubi",
    "starz",
    "discovery plus",
    "twitch",
    "patreon",
    // Music, books and games.
    "spotify",
    "apple music",
    "youtube music",
    "tidal",
    "pandora",
    "siriusxm",
    "sirius xm",
    "deezer",
    "audible",
    "kindle unlimited",
    "scribd",
    "xbox",
    "playstation plus",
    "playstationplus",
    "nintendo",
    // Software, storage and security.
    "adobe",
    "microsoft 365",
    "office 365",
    "google one",
    "google storage",
    "google workspace",
    "icloud",
    "apple com bill",
    "dropbox",
    "onedrive",
    "backblaze",
    "github",
    "gitlab",
    "jetbrains",
    "figma",
    "canva",
    "notion",
    "evernote",
    "todoist",
    "slack",
    "zoom us",
    "1password",
    "lastpass",
    "bitwarden",
    "nordvpn",
    "expressvpn",
    "proton",
    "fastmail",
    "squarespace",
    "grammarly",
    // News and reading.
    "new york times",
    "nytimes",
    "washington post",
    "wall street journal",
    "wsj",
    "the economist",
    "financial times",
    "the atlantic",
    "the new yorker",
    "substack",
    "medium com",
    // Fitness, learning and wellbeing.
    "planet fitness",
    "la fitness",
    "24 hour fitness",
    "anytime fitness",
    "equinox",
    "orangetheory",
    "crunch fitness",
    "peloton",
    "classpass",
    "strava",
    "headspace",
    "calm",
    "duolingo",
    "masterclass",
    "linkedin premium",
    // AI tools.
    "openai",
    "chatgpt",
    "anthropic",
    "claude ai",
    "midjourney",
    "perplexity",
    "cursor",
    "elevenlabs",
];

/// Is `payee` one of [`WELL_KNOWN`]?
fn well_known(payee: &str) -> bool {
    let lower = payee.to_lowercase();
    let words: Vec<&str> =
        lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let spaced = format!(" {} ", words.join(" "));
    WELL_KNOWN.iter().any(|name| spaced.contains(&format!(" {name} ")))
}

/// The charges of a series as runs of one amount: the amount, how many, and
/// the day of the first.
fn price_runs(members: &[&Txn]) -> Vec<(i64, usize, Date)> {
    let mut runs: Vec<(i64, usize, Date)> = Vec::new();
    for txn in members {
        let amount = txn.amount.saturating_abs();
        match runs.last_mut() {
            Some(run) if run.0 == amount => run.1 += 1,
            _ => runs.push((amount, 1, txn.date)),
        }
    }
    runs
}

/// Charged the same to the cent, apart from the odd change of price: only the
/// first and newest price may have been charged once, and some price twice.
fn holds_its_price(runs: &[(i64, usize, Date)]) -> bool {
    let inner = runs.len().saturating_sub(2);
    runs.iter().any(|r| r.1 >= 2) && runs.iter().skip(1).take(inner).all(|r| r.1 >= 2)
}

/// What one charge comes to in a month and in a year, rounded to the nearest
/// minor unit.
fn normalised(amount: i64, cadence: Cadence) -> (i64, i64) {
    let per_year: i128 = match cadence {
        Cadence::Weekly => 52,
        Cadence::Biweekly => 26,
        Cadence::Monthly => 12,
        Cadence::Quarterly => 4,
        Cadence::Yearly => 1,
    };
    let yearly = i128::from(amount) * per_year;
    let clamp = |v: i128| i64::try_from(v).unwrap_or(i64::MAX);
    (clamp((yearly + 6) / 12), clamp(yearly))
}

/// A series that is a subscription by itself, before anything said about it.
fn looks_like_one(series: &Series<'_>, category: Option<&MoneyCategory>) -> bool {
    let name = category.map(|c| c.name.trim().to_lowercase()).unwrap_or_default();
    if name == "subscriptions" {
        return true;
    }
    if series.members.last().is_some_and(|t| well_known(t.shown_payee()) || well_known(&t.payee)) {
        return true;
    }
    let slow = matches!(series.cadence, Cadence::Monthly | Cadence::Quarterly | Cadence::Yearly);
    let often_enough = match series.cadence {
        Cadence::Yearly => 2,
        _ => 3,
    };
    slow && series.members.len() >= often_enough
        && holds_its_price(&price_runs(&series.members))
        && !NOT_CANCELLABLE.contains(&name.as_str())
}

/// Every subscription in `txns` as of `today`, totalled in `currency`.
pub fn report(
    txns: &[Txn],
    categories: &[MoneyCategory],
    book: &SubscriptionBook,
    currency: &str,
    today: Date,
) -> SubscriptionReport {
    let by_id: HashMap<MoneyCategoryId, &MoneyCategory> =
        categories.iter().map(|c| (c.id, c)).collect();
    let category_of = |txn: &Txn| txn.category.and_then(|id| by_id.get(&id).copied());
    let money_out = txns.iter().filter(|t| {
        t.amount < 0 && category_of(t).is_none_or(|c| c.kind != CategoryKind::Transfer)
    });

    // How far back each account goes.
    let mut begins: HashMap<BankAccountId, Date> = HashMap::new();
    for txn in txns {
        let begin = begins.entry(txn.account_id).or_insert(txn.date);
        *begin = (*begin).min(txn.date);
    }

    // A payee may have several; each needs a key of its own.
    let mut payees: BTreeMap<String, Vec<(Series<'_>, bool)>> = BTreeMap::new();
    for series in recurring::series_of(money_out, today) {
        let Some(latest) = series.members.last() else {
            continue;
        };
        let base = key_of(latest.shown_payee(), &latest.currency);
        let auto = looks_like_one(&series, category_of(latest));
        payees.entry(base).or_default().push((series, auto));
    }

    let marks: HashMap<&str, &SubscriptionMark> =
        book.marks.iter().map(|m| (m.key.as_str(), m)).collect();
    // Anything begun before this is simply "long running", so that which of
    // two comes first does not change as the window of transactions slides.
    let long_ago = today.checked_sub(Span::new().months(24)).unwrap_or(today);
    let mut used: HashSet<String> = HashSet::new();
    let mut subscriptions = Vec::new();
    for (base, mut siblings) in payees {
        siblings.sort_by_key(|(series, auto)| {
            let first = series.members.first();
            (
                !auto,
                first.map(|t| t.date.max(long_ago)),
                first.map(|t| t.amount.saturating_abs()),
                first.map(|t| t.account_id),
            )
        });
        for (index, (series, auto)) in siblings.into_iter().enumerate() {
            let (Some(first), Some(latest)) = (series.members.first(), series.members.last())
            else {
                continue;
            };
            let own = format!("{base}|{}", first.amount.saturating_abs());
            // The first keeps the plain key, unless it was marked while
            // another stood in front of it.
            let plain = marks.contains_key(base.as_str()) || !marks.contains_key(own.as_str());
            let mut key = if index == 0 && plain { base.clone() } else { own };
            let mut twin = 2;
            while used.contains(&key) {
                key = format!("{base}|{}|{twin}", first.amount.saturating_abs());
                twin += 1;
            }
            let mark = marks.get(key.as_str()).copied();
            if !auto && mark.is_none() {
                continue;
            }
            used.insert(key.clone());

            let state = match mark.map(|m| m.verdict) {
                None => SubscriptionState::Found,
                Some(SubscriptionVerdict::Confirmed) => SubscriptionState::Confirmed,
                Some(SubscriptionVerdict::Cancelled) => SubscriptionState::Cancelled,
                Some(SubscriptionVerdict::Dismissed) => SubscriptionState::Dismissed,
            };
            let charged_after_cancel = mark
                .filter(|m| m.verdict == SubscriptionVerdict::Cancelled)
                .map(|m| m.on.saturating_add(Span::new().days(POSTING_DAYS)))
                .and_then(|settled| series.members.iter().find(|t| t.date > settled))
                .map(|t| t.date);
            let amount = latest.amount.saturating_abs();
            let runs = price_runs(&series.members);
            let change = match runs.as_slice() {
                [.., before, newest] if before.1 >= 2 && holds_its_price(&runs) => {
                    Some((before.0, newest.2))
                }
                _ => None,
            };
            let (monthly, yearly) = normalised(amount, series.cadence);
            let count = u32::try_from(series.members.len()).unwrap_or(u32::MAX);
            // A cancelled one is not expected, until it charges anyway.
            let next = series.next.filter(|_| {
                state != SubscriptionState::Cancelled || charged_after_cancel.is_some()
            });
            subscriptions.push(Subscription {
                key,
                payee: latest.shown_payee().trim().to_string(),
                account_id: latest.account_id,
                amount,
                currency: latest.currency.trim().to_ascii_uppercase(),
                cadence: series.cadence,
                monthly,
                yearly,
                count,
                first: first.date,
                last: latest.date,
                next,
                category: latest.category,
                state,
                marked_on: mark.map(|m| m.on),
                is_new: is_new(first.date, count, today)
                    && begins.get(&first.account_id).is_some_and(|begin| {
                        (first.date - *begin).get_days() > longest_gap(series.cadence)
                    }),
                previous_amount: change.map(|c| c.0),
                changed_on: change.map(|c| c.1),
                charged_after_cancel,
                latest_txn: latest.id,
            });
        }
    }

    subscriptions.sort_by(|a, b| {
        standing(a)
            .cmp(&standing(b))
            .then(b.monthly.cmp(&a.monthly))
            .then_with(|| a.key.cmp(&b.key))
    });
    let currency = currency.trim().to_ascii_uppercase();
    let (mut monthly, mut yearly) = (0_i64, 0_i64);
    for s in subscriptions.iter().filter(|s| standing(s) == 0 && s.currency == currency) {
        monthly = monthly.saturating_add(s.monthly);
        yearly = yearly.saturating_add(s.yearly);
    }
    SubscriptionReport { currency, monthly, yearly, subscriptions }
}

/// Where one is listed: still arriving, stopped, cancelled, dismissed.
fn standing(s: &Subscription) -> u8 {
    match s.state {
        SubscriptionState::Found | SubscriptionState::Confirmed if s.next.is_some() => 0,
        SubscriptionState::Found | SubscriptionState::Confirmed => 1,
        SubscriptionState::Cancelled => 2,
        SubscriptionState::Dismissed => 3,
    }
}

/// The id of the news that `key` is new.
pub(crate) fn new_id(key: &str) -> String {
    format!("new:{key}")
}

/// Has a subscription first charged on `first` only just begun, or only just
/// become one that can be told apart?
fn is_new(first: Date, count: u32, today: Date) -> bool {
    let age = (today - first).get_days();
    age <= RECENT_DAYS || (count <= 3 && age <= FOUND_DAYS)
}

/// The most days between two charges of a cadence, with some to spare.
fn longest_gap(cadence: Cadence) -> i32 {
    match cadence {
        Cadence::Weekly => 10,
        Cadence::Biweekly => 18,
        Cadence::Monthly => 35,
        Cadence::Quarterly => 100,
        Cadence::Yearly => 375,
    }
}

/// Is this still worth saying on `today`? A price that went up long ago is
/// not news, and a report does not carry the day it was made.
pub(crate) fn still_news(news: &SubscriptionNews, today: Date) -> bool {
    news.what != SubscriptionNewsKind::PriceUp
        || news.subscription.changed_on.is_some_and(|day| (today - day).get_days() <= RECENT_DAYS)
}

/// What in `report` has not been said yet, by `book`. The most pressing
/// first: a charge after cancelling, then a price gone up, then new ones.
/// How long ago a price changed is for the caller: see `still_news`.
pub fn news(report: &SubscriptionReport, book: &SubscriptionBook) -> Vec<SubscriptionNews> {
    let told: HashSet<&str> = book.told.iter().map(String::as_str).collect();
    let mut after = Vec::new();
    let mut up = Vec::new();
    let mut new = Vec::new();
    for s in &report.subscriptions {
        let say = |list: &mut Vec<SubscriptionNews>, id: String, what| {
            if !told.contains(id.as_str()) {
                list.push(SubscriptionNews { id, what, subscription: s.clone() });
            }
        };
        // By the day it was cancelled: the charge's own moves when it posts.
        if s.charged_after_cancel.is_some()
            && let Some(day) = s.marked_on
        {
            let id = format!("after:{}:{day}", s.key);
            say(&mut after, id, SubscriptionNewsKind::ChargedAfterCancel);
        }
        let live = matches!(s.state, SubscriptionState::Found | SubscriptionState::Confirmed);
        if live
            && let (Some(before), Some(day)) = (s.previous_amount, s.changed_on)
            && s.amount > before
            && s.next.is_some()
        {
            let id = format!("up:{}:{day}", s.key);
            say(&mut up, id, SubscriptionNewsKind::PriceUp);
        }
        if s.is_new && s.state == SubscriptionState::Found && s.next.is_some() {
            say(&mut new, new_id(&s.key), SubscriptionNewsKind::New);
        }
    }
    after.into_iter().chain(up).chain(new).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Date = Date::constant(2026, 11, 5);

    fn d(y: i16, m: i8, day: i8) -> Date {
        Date::constant(y, m, day)
    }

    fn charge(account: BankAccountId, payee: &str, date: Date, amount: i64) -> Txn {
        let mut t = Txn::new(account, "k", date, amount, "USD");
        t.payee = payee.into();
        t
    }

    /// One charge on the `day` of each of `months` of 2026.
    fn monthly(
        payee: &str,
        day: i8,
        months: std::ops::RangeInclusive<i8>,
        amount: i64,
    ) -> Vec<Txn> {
        let account = BankAccountId::new();
        months.map(|m| charge(account, payee, d(2026, m, day), amount)).collect()
    }

    fn category(name: &str, kind: CategoryKind) -> MoneyCategory {
        MoneyCategory::new(name, "", kind)
    }

    fn filed(mut txns: Vec<Txn>, category: &MoneyCategory) -> Vec<Txn> {
        for t in &mut txns {
            t.category = Some(category.id);
        }
        txns
    }

    /// What is found in `txns`, on accounts that go back to January.
    fn found(txns: &[Txn], categories: &[MoneyCategory]) -> SubscriptionReport {
        let accounts: HashSet<BankAccountId> = txns.iter().map(|t| t.account_id).collect();
        let mut all: Vec<Txn> = accounts
            .into_iter()
            .map(|account| charge(account, "Corner shop", d(2026, 1, 2), -777))
            .collect();
        all.extend_from_slice(txns);
        report(&all, categories, &SubscriptionBook::default(), "USD", TODAY)
    }

    fn marked(key: &str, verdict: SubscriptionVerdict, on: Date) -> SubscriptionBook {
        let mark =
            SubscriptionMark { key: key.into(), verdict, on, updated_at: Timestamp::UNIX_EPOCH };
        SubscriptionBook { marks: vec![mark], ..SubscriptionBook::default() }
    }

    #[test]
    fn a_steady_monthly_charge_is_one_and_adds_up() {
        let report = found(&monthly("Box club", 3, 6..=11, -1200), &[]);
        assert_eq!(report.subscriptions.len(), 1);
        let s = &report.subscriptions[0];
        assert_eq!((s.key.as_str(), s.amount, s.count), ("box club|USD", 1200, 6));
        assert_eq!((s.monthly, s.yearly), (1200, 14400));
        assert_eq!((report.monthly, report.yearly), (1200, 14400));
        assert_eq!((s.first, s.last), (d(2026, 6, 3), d(2026, 11, 3)));
        assert_eq!(s.next, Some(d(2026, 12, 3)));
        assert_eq!((s.previous_amount, s.is_new), (None, false));
    }

    #[test]
    fn the_cadences_normalise_in_whole_cents() {
        assert_eq!(normalised(1000, Cadence::Weekly), (4333, 52_000));
        assert_eq!(normalised(1000, Cadence::Biweekly), (2167, 26_000));
        assert_eq!(normalised(1000, Cadence::Quarterly), (333, 4000));
        assert_eq!(normalised(1000, Cadence::Yearly), (83, 1000));
    }

    #[test]
    fn short_and_long_months_are_still_monthly() {
        let account = BankAccountId::new();
        let txns: Vec<Txn> = [d(2026, 7, 31), d(2026, 8, 31), d(2026, 9, 30), d(2026, 10, 31)]
            .into_iter()
            .map(|day| charge(account, "Box club", day, -500))
            .collect();
        let report = found(&txns, &[]);
        assert_eq!(report.subscriptions[0].cadence, Cadence::Monthly);
        assert_eq!(report.subscriptions[0].next, Some(d(2026, 11, 30)));
    }

    #[test]
    fn two_prices_from_one_payee_are_two_subscriptions() {
        for second_day in [3, 17] {
            let mut txns = monthly("Apple", 3, 5..=10, -299);
            txns.extend(monthly("Apple", second_day, 5..=10, -1099));
            let report = found(&txns, &[]);
            let got: Vec<(&str, i64, Option<i64>)> = report
                .subscriptions
                .iter()
                .map(|s| (s.key.as_str(), s.amount, s.previous_amount))
                .collect();
            assert_eq!(got, [("apple|USD|1099", 1099, None), ("apple|USD", 299, None)]);
        }
    }

    #[test]
    fn a_new_price_is_the_same_subscription_however_far_apart() {
        for later in [8..=10, 10..=10] {
            let mut txns = monthly("Box club", 3, 4..=*later.start() - 1, -1000);
            txns.extend(monthly("Box club", 3, later, -2500));
            let report = found(&txns, &[]);
            assert_eq!(report.subscriptions.len(), 1);
            let s = &report.subscriptions[0];
            assert_eq!((s.amount, s.previous_amount, s.count), (2500, Some(1000), 7));
        }
    }

    #[test]
    fn a_price_rise_is_news_once_and_a_cut_is_not() {
        let mut up = monthly("Netflix", 3, 5..=9, -1549);
        up.extend(monthly("Netflix", 3, 10..=10, -1799));
        let report = found(&up, &[]);
        let book = SubscriptionBook::default();
        let said = news(&report, &book);
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].what, SubscriptionNewsKind::PriceUp);
        assert_eq!(said[0].id, "up:netflix|USD:2026-10-03");
        assert!(still_news(&said[0], TODAY));
        assert!(!still_news(&said[0], d(2026, 12, 1)));
        let told = SubscriptionBook { told: vec![said[0].id.clone()], ..book.clone() };
        assert!(news(&report, &told).is_empty());

        let mut down = monthly("Netflix", 3, 5..=9, -1799);
        down.extend(monthly("Netflix", 3, 10..=10, -1549));
        assert!(news(&found(&down, &[]), &book).is_empty());
    }

    #[test]
    fn an_odd_purchase_at_a_busy_payee_is_not_a_new_price() {
        let mut txns = monthly("Apple", 3, 5..=10, -299);
        for (month, day, amount) in [(6, 12, -4999), (8, 20, -1999), (11, 2, -9900)] {
            txns.push(charge(txns[0].account_id, "Apple", d(2026, month, day), amount));
        }
        let report = found(&txns, &[]);
        assert_eq!(report.subscriptions.len(), 1);
        assert_eq!(report.subscriptions[0].amount, 299);
        assert_eq!(report.subscriptions[0].previous_amount, None);
    }

    #[test]
    fn groceries_and_coffee_are_not_subscriptions() {
        let account = BankAccountId::new();
        let weekly: Vec<Txn> = (0..8)
            .map(|i| charge(account, "Grocer", d(2026, 9, 1) + Span::new().weeks(i), -6000))
            .collect();
        let daily: Vec<Txn> =
            (1..=30).map(|i| charge(account, "Cafe", d(2026, 10, i), -450)).collect();
        assert!(found(&[weekly, daily].concat(), &[]).subscriptions.is_empty());
    }

    #[test]
    fn what_cannot_be_cancelled_and_what_was_moved_are_left_out() {
        let rent = category("Rent & mortgage", CategoryKind::Expense);
        let moved = category("Transfer", CategoryKind::Transfer);
        let mut txns = filed(monthly("Landlord", 1, 5..=11, -200_000), &rent);
        txns.extend(filed(monthly("Savings", 2, 5..=11, -10_000), &moved));
        txns.extend(monthly("Employer", 2, 5..=11, 300_000));
        assert!(found(&txns, &[rent, moved]).subscriptions.is_empty());
    }

    #[test]
    fn a_known_name_or_the_category_needs_only_two_charges() {
        let subs = category("Subscriptions", CategoryKind::Expense);
        let mut txns = monthly("SPOTIFY P1234", 3, 10..=11, -1099);
        txns.extend(filed(monthly("Local paper", 4, 10..=11, -800), &subs));
        txns.extend(monthly("Somebody", 5, 10..=11, -700));
        let report = found(&txns, &[subs]);
        assert_eq!(report.subscriptions.len(), 2);
        assert!(report.subscriptions.iter().all(|s| s.is_new));
        assert_eq!(news(&report, &SubscriptionBook::default()).len(), 2);
        assert!(!well_known("Calmont Hardware"));
        assert!(well_known("APPLE.COM/BILL"));
    }

    #[test]
    fn an_unknown_payee_is_news_at_its_third_equal_charge() {
        let two = monthly("Pottery studio", 3, 9..=10, -4000);
        assert!(found(&two, &[]).subscriptions.is_empty());
        let three = found(&monthly("Pottery studio", 3, 9..=11, -4000), &[]);
        assert!(three.subscriptions[0].is_new);
        assert_eq!(news(&three, &SubscriptionBook::default()).len(), 1);
        let long = found(&monthly("Pottery studio", 3, 7..=11, -4000), &[]);
        assert!(!long.subscriptions[0].is_new);
    }

    #[test]
    fn a_refund_and_a_pending_hold_change_nothing() {
        let mut txns = monthly("Netflix", 3, 7..=10, -1599);
        let account = txns[0].account_id;
        txns.push(charge(account, "Netflix", d(2026, 10, 5), 1599));
        let mut hold = charge(account, "Netflix", d(2026, 11, 3), -100);
        hold.pending = true;
        txns.push(hold);
        let report = found(&txns, &[]);
        let s = &report.subscriptions[0];
        assert_eq!((s.amount, s.count, s.previous_amount), (1599, 4, None));

        let mut waiting = charge(account, "Netflix", d(2026, 11, 3), -1599);
        waiting.pending = true;
        txns.push(waiting);
        assert_eq!(found(&txns, &[]).subscriptions[0].count, 5);
    }

    #[test]
    fn a_stopped_one_has_no_next_date_and_is_not_totalled() {
        let report = found(&monthly("Box club", 3, 2..=5, -1200), &[]);
        assert_eq!(report.subscriptions[0].next, None);
        assert_eq!(report.monthly, 0);
    }

    #[test]
    fn a_mark_wins_and_a_charge_after_cancelling_is_said() {
        let txns = monthly("Box club", 3, 5..=10, -1200);
        let book = marked("box club|USD", SubscriptionVerdict::Dismissed, d(2026, 10, 4));
        let dismissed = report(&txns, &[], &book, "USD", TODAY);
        assert_eq!(dismissed.subscriptions[0].state, SubscriptionState::Dismissed);
        assert_eq!(dismissed.monthly, 0);

        let book = marked("box club|USD", SubscriptionVerdict::Cancelled, d(2026, 8, 10));
        let cancelled = report(&txns, &[], &book, "USD", TODAY);
        assert_eq!(cancelled.subscriptions[0].charged_after_cancel, Some(d(2026, 9, 3)));
        assert_eq!(cancelled.subscriptions[0].marked_on, Some(d(2026, 8, 10)));
        assert_eq!(news(&cancelled, &book)[0].id, "after:box club|USD:2026-08-10");
    }

    #[test]
    fn a_charge_that_posts_just_after_a_cancellation_is_not_held_against_it() {
        let txns = monthly("Box club", 3, 5..=10, -1200);
        let book = marked("box club|USD", SubscriptionVerdict::Cancelled, d(2026, 10, 1));
        let after = |txns: &[Txn]| {
            report(txns, &[], &book, "USD", TODAY).subscriptions[0].charged_after_cancel
        };
        assert_eq!(after(&txns), None);
        let next = charge(txns[0].account_id, "Box club", d(2026, 11, 3), -1200);
        assert_eq!(after(&[txns, vec![next]].concat()), Some(d(2026, 11, 3)));
    }

    #[test]
    fn one_as_old_as_its_accounts_history_is_not_new() {
        let old = monthly("Netflix", 3, 10..=11, -1549);
        let mut txns = vec![charge(old[0].account_id, "Corner shop", d(2026, 9, 20), -777)];
        txns.extend(old);
        let is_new = |txns: &[Txn]| {
            report(txns, &[], &SubscriptionBook::default(), "USD", TODAY).subscriptions[0].is_new
        };
        assert!(!is_new(&txns));
        txns[0].date = d(2026, 8, 20);
        assert!(is_new(&txns));
    }

    #[test]
    fn a_charge_long_after_the_last_still_counts_against_a_cancellation() {
        let mut txns = monthly("Box club", 3, 2..=4, -1200);
        txns.push(charge(txns[0].account_id, "Box club", d(2026, 10, 20), -1200));
        let book = marked("box club|USD", SubscriptionVerdict::Cancelled, d(2026, 4, 10));
        let report = report(&txns, &[], &book, "USD", TODAY);
        assert_eq!(report.subscriptions[0].charged_after_cancel, Some(d(2026, 10, 20)));
    }

    #[test]
    fn totals_count_the_main_currency_only() {
        let mut txns = monthly("Box club", 3, 6..=11, -1200);
        let mut euros = monthly("Hulu", 3, 6..=11, -900);
        for t in &mut euros {
            t.currency = "EUR".into();
        }
        txns.extend(euros);
        let report = found(&txns, &[]);
        assert_eq!(report.subscriptions.len(), 2);
        assert_eq!(report.monthly, 1200);
    }
}
