//! Stocks: what a person watches or owns, and the prices they are drawn at.
//!
//! Three things, kept apart because three different hands write them:
//!
//! - [`Stock`] is the person's: a symbol, and -- when they own some -- how
//!   many shares and what they paid. All of them are one sealed record, the
//!   [`StockBook`]; there are tens, they are always read together, and a
//!   database holder learns nothing from it, not even how many there are.
//! - [`StockPrices`] is the refresher's: one sealed row per stock with its
//!   daily closes, written by nobody else, so a price that arrives while
//!   somebody types a share count cannot overwrite it.
//! - [`Portfolio`] and its rows are derived, never stored.
//!
//! # Units
//!
//! Integers throughout, for `money::amount`'s reason. A share count is in
//! millionths ([`SHARES_SCALE`]), because brokers sell fractions. A price is
//! in ten-thousandths of the currency's main unit ([`PRICE_SCALE`]) --
//! dollars, not cents -- because a price can move by less than a cent. A
//! *value* or a *cost* is minor units, like every other amount in Money.
//!
//! # What leaves the machine
//!
//! A symbol, to the price provider, and a company's public number, to the
//! SEC. Never how many shares, never what they cost, never an alert.

use crate::error::{Error, Result};
use crate::id::{BankAccountId, StockId};
use crate::money::amount::minor_exponent;
use crate::money::text::currency_code;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Shares are counted in millionths: `1_500_000` is one and a half shares.
pub const SHARES_SCALE: i64 = 1_000_000;
/// Prices are counted in ten-thousandths of the main unit: `1_234_500` is
/// $123.45.
pub const PRICE_SCALE: i64 = 10_000;
/// The most stocks one vault follows. The free price plan allows eight
/// requests a minute and eight hundred a day; this keeps a day's refresh
/// far inside both.
pub const MAX_STOCKS: usize = 100;
/// How many days of closes a row in a list carries, for its little line.
pub const SPARK_DAYS: usize = 30;

/// The longest symbol and exchange code taken.
const MAX_SYMBOL: usize = 20;
const MAX_EXCHANGE: usize = 10;
/// The longest company name kept: the provider's words, so cut, not refused.
const MAX_STOCK_NAME: usize = 200;
/// The most shares (millionths), cost (minor units) or alert price
/// (ten-thousandths) taken. Far past any real one, and small enough that the
/// sums stay inside an `i64`.
const MAX_NUMBER: i64 = 1_000_000_000_000_000;

/// `record_secrets.owner_kind` for the price provider's API key.
pub const PRICES_KEY_OWNER_KIND: &str = "prices-key";
/// `record_secrets.owner_id` for the same. One per vault.
pub const PRICES_KEY_OWNER_ID: &str = "vault";

/// One stock (or fund) somebody watches or owns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stock {
    pub id: StockId,
    /// The ticker, upper case: `AAPL`, `BRK.B`.
    pub symbol: String,
    /// The exchange's MIC (`XNGS`), so a ticker used on two exchanges means
    /// one of them. Empty means the provider's first choice.
    #[serde(default)]
    pub exchange: String,
    /// The company or fund. Empty until the first price arrives, for one the
    /// assistant added by ticker alone.
    #[serde(default)]
    pub name: String,
    /// ISO 4217, upper case. Empty until known, like `name`.
    #[serde(default)]
    pub currency: String,
    /// How many are owned, in millionths. `None` is watched, not owned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shares: Option<i64>,
    /// What they cost altogether, in minor units. `None` when not said, and
    /// then no gain is worked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<i64>,
    /// Since when they have been owned: the first day they count in the net
    /// worth and portfolio lines. `None` is the day the stock was added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_since: Option<Date>,
    /// The account that already counts them -- a linked brokerage, whose
    /// balance includes them. Set, they are left out of net worth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_in: Option<BankAccountId>,
    /// Say so when the price rises to or past this, in ten-thousandths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_above: Option<i64>,
    /// Say so when the price falls to or past this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_below: Option<i64>,
    /// Bring its quarterly results into the Feed.
    #[serde(default)]
    pub follow_earnings: bool,
    /// The company's number at the SEC, which is what its filings are listed
    /// under. Filled in by the refresher; `None` for a fund or a company
    /// that does not file there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cik: Option<u32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Stock {
    pub fn new(symbol: impl Into<String>) -> Self {
        let now = Timestamp::now();
        Self {
            id: StockId::new(),
            symbol: symbol.into(),
            exchange: String::new(),
            name: String::new(),
            currency: String::new(),
            shares: None,
            cost: None,
            held_since: None,
            held_in: None,
            alert_above: None,
            alert_below: None,
            follow_earnings: false,
            cik: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Owned, rather than only watched.
    pub fn is_held(&self) -> bool {
        self.shares.is_some_and(|n| n > 0)
    }

    /// What it is called in a sentence: the company, else the ticker.
    pub fn title(&self) -> &str {
        if self.name.is_empty() { &self.symbol } else { &self.name }
    }
}

/// What a person says about a stock, on the way in: [`Stock`] without what
/// the refresher and the vault fill in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StockInput {
    /// Absent for a new one.
    #[serde(default)]
    pub id: Option<StockId>,
    pub symbol: String,
    #[serde(default)]
    pub exchange: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub shares: Option<i64>,
    #[serde(default)]
    pub cost: Option<i64>,
    #[serde(default)]
    pub held_since: Option<Date>,
    #[serde(default)]
    pub held_in: Option<BankAccountId>,
    #[serde(default)]
    pub alert_above: Option<i64>,
    #[serde(default)]
    pub alert_below: Option<i64>,
    #[serde(default)]
    pub follow_earnings: bool,
}

/// Every stock, in the order they were added: the vault's one sealed record
/// of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct StockBook {
    pub stocks: Vec<Stock>,
    /// An email address the person gave for the SEC, which asks who is
    /// fetching its filings. Sent there and nowhere else: never logged, never
    /// exported. Empty when none was given.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub results_contact: String,
    /// The currency Money's budgets and totals are counted in
    /// ([`crate::money::report::counted_in`]). `None` is the one most
    /// accounts are in. Kept here as the one record of Money's own settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_currency: Option<String>,
}

/// One day's closing price, in ten-thousandths, adjusted for splits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DayPrice {
    pub day: Date,
    pub close: i64,
}

/// What the refresher knows about one stock's price. Machine-owned: written
/// only by the refresher, never by a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StockPrices {
    pub stock_id: StockId,
    /// Oldest first, one a day, at most five years. The last one is the
    /// newest price there is: today's, while the market is open.
    #[serde(default)]
    pub closes: Vec<DayPrice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<Timestamp>,
    /// Why the last fetch failed, in words for a person, with no key and no
    /// address in it. `None` after a success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Failures in a row, for the backoff.
    #[serde(default)]
    pub failures: u32,
    /// When to ask next.
    pub next_at: Timestamp,
    /// The alert already said, so a price sitting past it is said once. Each
    /// is cleared when the price comes back across, or the alert is changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told_above: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told_below: Option<i64>,
}

impl StockPrices {
    /// A stock nobody has priced yet: due now.
    pub fn new(stock_id: StockId) -> Self {
        Self {
            stock_id,
            closes: Vec::new(),
            fetched_at: None,
            last_error: None,
            failures: 0,
            next_at: Timestamp::now(),
            told_above: None,
            told_below: None,
        }
    }

    /// The newest price.
    pub fn last(&self) -> Option<DayPrice> {
        self.closes.last().copied()
    }
}

// ── Derived ──────────────────────────────────────────────────────────────

/// One stock as a list draws it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockRow {
    pub stock: Stock,
    /// The newest price, in ten-thousandths, and the day it is from. `None`
    /// until one has arrived.
    pub price: Option<i64>,
    pub day: Option<Date>,
    /// Against the close before it, in ten-thousandths.
    pub change: Option<i64>,
    /// The same as a share of that close, in percent.
    pub change_percent: Option<f64>,
    /// What the shares are worth, minor units. `None` when watched only.
    pub value: Option<i64>,
    /// `value` less `cost`; `None` when the cost was not said.
    pub gain: Option<i64>,
    /// How much `value` moved with the last day's change.
    pub gain_today: Option<i64>,
    /// The last [`SPARK_DAYS`] closes, oldest first.
    pub spark: Vec<i64>,
    /// The highest and lowest close of the last year.
    pub year_high: Option<i64>,
    pub year_low: Option<i64>,
    pub fetched_at: Option<Timestamp>,
    pub error: Option<String>,
}

/// Every stock, and what the ones owned come to in the main currency.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Portfolio {
    /// Money's main currency; the totals count only stocks priced in it.
    pub currency: String,
    pub value: i64,
    /// What the holdings with a known cost cost, and what those are up or
    /// down. `gain` is `None` when no cost is known.
    pub cost: i64,
    pub gain: Option<i64>,
    pub gain_today: i64,
    /// In the order they were added.
    pub stocks: Vec<StockRow>,
    /// Currencies of holdings left out of the totals, sorted.
    pub other_currencies: Vec<String>,
}

/// What the holdings came to on one day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioPoint {
    pub day: Date,
    pub value: i64,
}

/// What the interface may know about the price provider's key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PricesSetup {
    pub configured: bool,
    /// The key's last four characters. Empty when there is none.
    pub key_hint: String,
}

/// The price provider's key, in a wrapper whose `Debug` does not print it.
#[derive(Clone, PartialEq, Eq)]
pub struct PricesKey(pub String);

impl std::fmt::Debug for PricesKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PricesKey([redacted])")
    }
}

/// What `shares` (millionths) at `price` (ten-thousandths) come to, in minor
/// units of `currency`, rounded half away from zero. `None` when it does not
/// fit, which no real holding does.
pub fn value_of(shares: i64, price: i64, currency: &str) -> Option<i64> {
    // Millionths times ten-thousandths is ten places past the main unit, of
    // which the currency keeps its own none, two or three.
    let scale = 10_i128.pow(10 - minor_exponent(currency));
    let product = i128::from(shares) * i128::from(price);
    let half = if product < 0 { -(scale / 2) } else { scale / 2 };
    i64::try_from((product + half) / scale).ok()
}

/// Refuse a stock that cannot be stored, and tidy one that can: the symbol
/// trimmed and upper-cased, `shares: Some(0)` made `None`, the alerts and the
/// cost checked for sign and size. Pure; the vault calls it on every save.
pub fn validate(stock: &mut Stock) -> Result<()> {
    let invalid = |message: &str| Err(Error::Invalid(message.into()));

    stock.symbol = stock.symbol.trim().to_ascii_uppercase();
    let in_symbol = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b".-:/".contains(&b);
    if !(1..=MAX_SYMBOL).contains(&stock.symbol.len()) || !stock.symbol.bytes().all(in_symbol) {
        return invalid("a stock's symbol is up to 20 letters and numbers, like AAPL or BRK.B");
    }
    stock.exchange = stock.exchange.trim().to_ascii_uppercase();
    if stock.exchange.len() > MAX_EXCHANGE
        || !stock.exchange.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return invalid("that is not an exchange's code");
    }
    stock.name = stock.name.trim().chars().take(MAX_STOCK_NAME).collect();
    let currency = stock.currency.trim();
    if currency.is_empty() {
        stock.currency = String::new();
    } else {
        let Some(code) = currency_code(currency) else {
            return invalid("a currency is a three-letter code, like USD");
        };
        // Prices are kept in the main unit, so an exchange that counts in
        // pence or cents is named by the currency they are hundredths of.
        stock.currency = match code.as_str() {
            "GBX" => "GBP".into(),
            "ZAC" => "ZAR".into(),
            "ILA" => "ILS".into(),
            _ => code,
        };
    }

    if stock.shares == Some(0) {
        stock.shares = None;
    }
    if stock.shares.is_some_and(|n| !(0..=MAX_NUMBER).contains(&n)) {
        return invalid("that is not a number of shares");
    }
    let sane = |n: Option<i64>| n.is_none_or(|n| (1..=MAX_NUMBER).contains(&n));
    if !sane(stock.cost) {
        return invalid("what the shares cost has to be more than nothing");
    }
    if !sane(stock.alert_above) || !sane(stock.alert_below) {
        return invalid("an alert's price has to be more than nothing");
    }
    if let (Some(above), Some(below)) = (stock.alert_above, stock.alert_below)
        && above <= below
    {
        return invalid("the higher alert has to be above the lower one");
    }
    Ok(())
}

/// One row of the list.
pub fn row(stock: &Stock, prices: Option<&StockPrices>) -> StockRow {
    let closes: &[DayPrice] = prices.map_or(&[], |p| p.closes.as_slice());
    let last = closes.last().copied();
    let previous = closes.len().checked_sub(2).map(|i| closes[i].close);
    let change = last.zip(previous).map(|(l, p)| l.close.saturating_sub(p));
    let change_percent = change
        .zip(previous)
        .filter(|(_, previous)| *previous != 0)
        .map(|(change, previous)| change as f64 / previous as f64 * 100.0);

    // Without its currency a price cannot be put into minor units.
    let shares = stock.shares.filter(|n| *n > 0 && !stock.currency.is_empty());
    let worth = |price: i64| shares.and_then(|n| value_of(n, price, &stock.currency));
    let value = last.and_then(|l| worth(l.close));
    let gain = value.zip(stock.cost).map(|(value, cost)| value.saturating_sub(cost));
    let gain_today =
        value.zip(previous.and_then(worth)).map(|(now, then)| now.saturating_sub(then));

    let year = last.map(|l| {
        let since = l.day.saturating_sub(1.year());
        closes.iter().filter(move |c| c.day > since).map(|c| c.close)
    });

    StockRow {
        stock: stock.clone(),
        price: last.map(|l| l.close),
        day: last.map(|l| l.day),
        change,
        change_percent,
        value,
        gain,
        gain_today,
        spark: closes[closes.len().saturating_sub(SPARK_DAYS)..].iter().map(|c| c.close).collect(),
        year_high: year.clone().and_then(Iterator::max),
        year_low: year.and_then(Iterator::min),
        fetched_at: prices.and_then(|p| p.fetched_at),
        error: prices.and_then(|p| p.last_error.clone()),
    }
}

/// The whole list, with the totals in `currency`.
pub fn portfolio(currency: &str, stocks: &[(Stock, Option<StockPrices>)]) -> Portfolio {
    let wanted = currency.trim();
    let rows: Vec<StockRow> = stocks.iter().map(|(s, p)| row(s, p.as_ref())).collect();
    let (mut value, mut cost, mut gain, mut gain_today) = (0_i64, 0_i64, None::<i64>, 0_i64);
    let mut others = BTreeSet::new();
    for row in &rows {
        let stock = &row.stock;
        if !stock.is_held() || stock.currency.is_empty() {
            continue;
        }
        if !stock.currency.eq_ignore_ascii_case(wanted) {
            others.insert(stock.currency.clone());
            continue;
        }
        value = value.saturating_add(row.value.unwrap_or(0));
        gain_today = gain_today.saturating_add(row.gain_today.unwrap_or(0));
        // Only a holding with both a value and a cost: a cost with no price
        // yet would read as everything lost.
        if let (Some(paid), Some(up)) = (stock.cost, row.gain) {
            cost = cost.saturating_add(paid);
            gain = Some(gain.unwrap_or(0).saturating_add(up));
        }
    }
    Portfolio {
        currency: currency.to_string(),
        value,
        cost,
        gain,
        gain_today,
        stocks: rows,
        other_currencies: others.into_iter().collect(),
    }
}

/// What the holdings in `currency` came to on each day of `from..=to`: today's
/// share counts at each day's close (the last close before it on a day the
/// market was shut), each holding from the day it was held. `count` leaves
/// some out -- net worth passes "not already in an account".
pub fn history(
    currency: &str,
    stocks: &[(Stock, Option<StockPrices>)],
    from: Date,
    to: Date,
    count: impl Fn(&Stock) -> bool,
) -> Vec<PortfolioPoint> {
    struct Holding<'a> {
        shares: i64,
        since: Date,
        currency: &'a str,
        closes: &'a [DayPrice],
        /// How many of `closes` are on or before the day being worked out.
        seen: usize,
    }

    let wanted = currency.trim();
    let mut holdings: Vec<Holding<'_>> = stocks
        .iter()
        .filter(|(s, _)| s.is_held() && s.currency.eq_ignore_ascii_case(wanted) && count(s))
        .filter_map(|(s, p)| {
            Some(Holding {
                shares: s.shares?,
                since: s.held_since.unwrap_or_else(|| s.created_at.to_zoned(TimeZone::UTC).date()),
                currency: &s.currency,
                closes: &p.as_ref()?.closes,
                seen: 0,
            })
        })
        .collect();

    // Start where there is first something to say, so a range that reaches
    // back for ever is not walked a day at a time for nothing.
    let Some(first) =
        holdings.iter().filter_map(|h| Some(h.closes.first()?.day.max(h.since))).min()
    else {
        return Vec::new();
    };
    let mut day = from.max(first).max(to.saturating_sub(10.years()));
    let mut points = Vec::new();
    while day <= to {
        let mut total = None::<i64>;
        for h in &mut holdings {
            while h.closes.get(h.seen).is_some_and(|c| c.day <= day) {
                h.seen += 1;
            }
            if day < h.since {
                continue;
            }
            let Some(last) = h.seen.checked_sub(1) else { continue };
            if let Some(value) = value_of(h.shares, h.closes[last].close, h.currency) {
                total = Some(total.unwrap_or(0).saturating_add(value));
            }
        }
        if let Some(value) = total {
            points.push(PortfolioPoint { day, value });
        }
        let Ok(next) = day.tomorrow() else { break };
        day = next;
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// A share, and a dollar, in this module's units.
    const ONE: i64 = SHARES_SCALE;
    const USD: i64 = PRICE_SCALE;

    fn held(symbol: &str, shares: i64, cost: Option<i64>, currency: &str) -> Stock {
        let mut stock = Stock::new(symbol);
        stock.currency = currency.into();
        stock.shares = Some(shares);
        stock.cost = cost;
        stock.held_since = Some(date(2026, 1, 1));
        stock
    }

    fn priced(stock: &Stock, closes: &[(Date, i64)]) -> StockPrices {
        let mut prices = StockPrices::new(stock.id);
        prices.closes = closes.iter().map(|&(day, close)| DayPrice { day, close }).collect();
        prices
    }

    #[test]
    fn a_value_is_counted_in_the_currencys_own_minor_unit() {
        // One and a half shares at 123.45.
        assert_eq!(value_of(1_500_000, 1_234_500, "USD"), Some(18_518));
        // Yen have no minor unit, dinars three places.
        assert_eq!(value_of(3 * ONE, 2_500 * USD, "JPY"), Some(7_500));
        assert_eq!(value_of(ONE, 12_345, "JPY"), Some(1));
        assert_eq!(value_of(ONE, 12_345, "KWD"), Some(1_235));
        assert_eq!(value_of(2 * ONE, 3 * USD, "KWD"), Some(6_000));
    }

    #[test]
    fn half_a_unit_rounds_away_from_zero() {
        assert_eq!(value_of(ONE, 50, "USD"), Some(1));
        assert_eq!(value_of(ONE, 49, "USD"), Some(0));
        assert_eq!(value_of(-ONE, 50, "USD"), Some(-1));
        assert_eq!(value_of(ONE, -49, "USD"), Some(0));
        assert_eq!(value_of(i64::MAX, i64::MAX, "USD"), None);
    }

    #[test]
    fn a_stock_is_tidied_or_refused() {
        let mut stock = Stock::new("  brk.b ");
        stock.exchange = " xnys ".into();
        stock.currency = "GBp".into();
        stock.shares = Some(0);
        validate(&mut stock).unwrap();
        assert_eq!(
            (stock.symbol.as_str(), stock.exchange.as_str(), stock.currency.as_str()),
            ("BRK.B", "XNYS", "GBP")
        );
        assert_eq!(stock.shares, None);

        for symbol in ["", "A B", "ABCDEFGHIJKLMNOPQRSTU", "AAPL?"] {
            assert!(validate(&mut Stock::new(symbol)).is_err(), "{symbol:?}");
        }
        let refused = |change: fn(&mut Stock)| {
            let mut stock = Stock::new("AAPL");
            change(&mut stock);
            assert!(validate(&mut stock).is_err(), "{stock:?}");
        };
        refused(|s| s.exchange = "X-NGS".into());
        refused(|s| s.currency = "dollars".into());
        refused(|s| s.shares = Some(-1));
        refused(|s| s.shares = Some(MAX_NUMBER + 1));
        refused(|s| s.cost = Some(0));
        refused(|s| s.alert_below = Some(-5));
        refused(|s| {
            s.alert_above = Some(100);
            s.alert_below = Some(100);
        });
    }

    #[test]
    fn a_row_measures_the_change_from_the_close_before() {
        let stock = held("AAPL", 2 * ONE, Some(15_000), "USD");
        let prices = priced(
            &stock,
            &[
                (date(2025, 1, 2), 500 * USD),
                (date(2026, 3, 2), 100 * USD),
                (date(2026, 3, 3), 110 * USD),
            ],
        );
        let row = row(&stock, Some(&prices));
        assert_eq!((row.price, row.day), (Some(110 * USD), Some(date(2026, 3, 3))));
        assert_eq!(row.change, Some(10 * USD));
        assert_eq!(row.change_percent, Some(10.0));
        assert_eq!((row.value, row.gain, row.gain_today), (Some(22_000), Some(7_000), Some(2_000)));
        // The 500 is more than a year old.
        assert_eq!((row.year_high, row.year_low), (Some(110 * USD), Some(100 * USD)));
        assert_eq!(row.spark.len(), 3);
    }

    #[test]
    fn a_stock_with_no_price_yet_has_no_value_and_no_loss() {
        let stock = held("AAPL", ONE, Some(10_000), "USD");
        let row = row(&stock, None);
        assert_eq!((row.price, row.value, row.gain, row.change), (None, None, None, None));

        let all = portfolio("USD", &[(stock, None)]);
        assert_eq!((all.value, all.cost, all.gain, all.gain_today), (0, 0, None, 0));
    }

    #[test]
    fn totals_count_one_currency_and_name_the_others() {
        let a = held("AAPL", ONE, Some(9_000), "USD");
        let b = held("MSFT", ONE, None, "USD");
        let c = held("7203", ONE, Some(1), "JPY");
        let mut watched = Stock::new("SAP");
        watched.currency = "EUR".into();
        let day = date(2026, 3, 3);
        let stocks: Vec<_> = [a, b, c, watched]
            .into_iter()
            .map(|s| {
                let prices = priced(&s, &[(day, 100 * USD)]);
                (s, Some(prices))
            })
            .collect();
        let all = portfolio("USD", &stocks);
        assert_eq!((all.value, all.cost, all.gain), (20_000, 9_000, Some(1_000)));
        assert_eq!(all.other_currencies, vec!["JPY".to_string()]);
        assert_eq!(all.stocks.len(), 4);
    }

    #[test]
    fn history_carries_the_last_close_and_starts_at_the_first() {
        let mut stock = held("AAPL", ONE, None, "USD");
        let prices =
            priced(&stock, &[(date(2026, 3, 6), 100 * USD), (date(2026, 3, 9), 120 * USD)]);
        let all = |stock: &Stock| {
            history(
                "USD",
                &[(stock.clone(), Some(prices.clone()))],
                date(2026, 3, 1),
                date(2026, 3, 10),
                |_| true,
            )
            .into_iter()
            .map(|p| (p.day.day(), p.value))
            .collect::<Vec<_>>()
        };
        assert_eq!(
            all(&stock),
            vec![(6, 10_000), (7, 10_000), (8, 10_000), (9, 12_000), (10, 12_000)]
        );
        stock.held_since = Some(date(2026, 3, 9));
        assert_eq!(all(&stock), vec![(9, 12_000), (10, 12_000)]);
        let none = history(
            "USD",
            &[(stock.clone(), Some(prices.clone()))],
            date(2026, 3, 1),
            date(2026, 3, 10),
            |_| false,
        );
        assert!(none.is_empty());
    }
}
