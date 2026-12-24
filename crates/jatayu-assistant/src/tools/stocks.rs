//! Stocks: what somebody follows and owns, through four tools.
//!
//! Two read (the list with its prices and totals, one stock's closes), one
//! adds or changes, one removes. Every number crosses in plain units -- shares
//! as a decimal, a price or an amount as a decimal in the currency's main
//! unit -- and is read back exactly, never through a float: a model told
//! `1500000` would one day say somebody owns a million and a half shares.
//!
//! Nothing here fetches a price. A stock saved here is priced by the service's
//! own loop minutes later, so no tool may answer with a price it does not
//! hold. See [`jatayu_core::money::stocks`].
//!
//! An error never repeats a share count, a cost or an alert it was handed:
//! errors reach logs, and those are the person's alone.

use serde_json::{Map, Value, json};

use super::{
    Args, Hears, Keeps, Tool, ToolContext, day, done, empty_schema, flag, number, schema, text,
};
use jatayu_core::error::{Error, Result};
use jatayu_core::id::StockId;
use jatayu_core::money::stocks::{DayPrice, PRICE_SCALE, SHARES_SCALE, Stock, StockRow, value_of};
use jatayu_core::money::{format_minor, minor_exponent};
use jiff::civil::Date;

/// Decimal places a share count and a price carry.
const SHARES_PLACES: u32 = SHARES_SCALE.ilog10();
const PRICE_PLACES: u32 = PRICE_SCALE.ilog10();

/// Most closes `stock_history` hands over: a shape, not a spreadsheet.
const MAX_POINTS: usize = 60;
/// The days of history asked for when nobody says, and the most.
const DEFAULT_DAYS: u32 = 90;
const MAX_DAYS: u32 = 3_660;

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        hears: Some(Hears::Strangers),
        ..tool!(
            "list_stocks",
            Read,
            Money,
            empty_schema(),
            "The stocks and funds they follow and own, in Money: each with its id, symbol, \
             exchange, name, currency, latest price and the day it is from, the day's change, the \
             year's high and low, price alerts and whether its quarterly results are followed; for \
             one they own, shares, value, what they paid and the gain; and the totals in the main \
             currency. Prices are end-of-day or delayed, and a stock with no price yet has none: \
             never state a price this did not give. For a company they follow results of, the \
             results themselves arrive in the Feed's Company results source.",
            run_list_stocks
        )
    },
    Tool {
        hears: Some(Hears::Strangers),
        ..tool!(
            "stock_history",
            Read,
            Money,
            schema(
                vec![
                    ("stock", text("Its symbol, or its id from list_stocks.")),
                    ("exchange", text("The exchange's MIC, when one symbol is on two.")),
                    ("days", number("How many days back. Defaults to 90, at most 3660.")),
                ],
                &["stock"]
            ),
            "How one followed stock's price has moved: daily closes over the last days, thinned \
             to at most 60 points, with the highest, the lowest and the change from first to \
             last. Only stocks already in list_stocks.",
            run_stock_history
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "save_stock",
            Write,
            Money,
            schema(
                vec![
                    ("symbol", text("The ticker, such as AAPL or BRK.B. Needed to add one.")),
                    ("id", text("A stock already there, from list_stocks, instead of symbol.")),
                    ("exchange", text("The exchange's MIC (XNGS, XLON), if they mean one.")),
                    ("shares", text("How many they own, such as \"12\" or \"0.5\".")),
                    ("total_cost", text("What the shares cost altogether, such as \"1800.50\".")),
                    ("average_price", text("Or what they paid for each, such as \"150.04\".")),
                    (
                        "currency",
                        text(
                            "The currency they paid in, such as USD or GBP (pounds, not pence). \
                             Needed with a cost until the stock has been priced."
                        )
                    ),
                    ("held_since", day("Since when they have owned them.")),
                    ("alert_above", text("Tell them when the price rises to this.")),
                    ("alert_below", text("Tell them when the price falls to this.")),
                    ("follow_results", flag("Bring its quarterly results into the Feed.")),
                ],
                &[]
            ),
            "Follow a stock or fund, record what they own of it, or change either. Named by \
             symbol or id; a symbol already there is changed, not added twice. A field left out \
             keeps what is stored, and so does null; only \"none\" clears one. Shares \
             \"none\" means they only watch it now, and forgets what they paid. A \
             cost is for all the shares, so give it again when the number of shares changes. A \
             new stock is priced within a few minutes: say so, and never guess its price.",
            run_save_stock
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "remove_stock",
            Destructive,
            Money,
            schema(
                vec![
                    ("stock", text("Its symbol, or its id from list_stocks.")),
                    ("exchange", text("The exchange's MIC, when one symbol is on two.")),
                ],
                &["stock"]
            ),
            "Stop following a stock and forget it, with what they own of it, its alerts and its \
             price history. It cannot be undone. To say they sold it but still watch it, use \
             save_stock with shares \"none\".",
            run_remove_stock,
            Some(describe_remove_stock)
        )
    },
];

// ---- numbers --------------------------------------------------------------

/// A decimal with no sign as a whole number of `10^-places`, exactly: `None`
/// for anything else, and for more places than there are. Commas are taken
/// only as thousands separators, so "12,5" is refused rather than read as
/// 125.
fn parse_scaled(raw: &str, places: u32) -> Option<i64> {
    let s = raw.trim();
    let s = s.strip_prefix('$').unwrap_or(s);
    let (whole, fraction) = s.split_once('.').unwrap_or((s, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let mut groups = whole.split(',');
    let first = groups.next()?;
    let rest: Vec<&str> = groups.collect();
    if !rest.is_empty()
        && (first.is_empty() || first.len() > 3 || rest.iter().any(|g| g.len() != 3))
    {
        return None;
    }
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let fraction = fraction.trim_end_matches('0');
    let places = places as usize;
    if !digits(first)
        || !rest.iter().all(|g| digits(g))
        || !digits(fraction)
        || fraction.len() > places
    {
        return None;
    }
    let all = format!("{first}{}{fraction:0<places$}", rest.concat());
    if all.is_empty() { Some(0) } else { all.parse().ok() }
}

/// The other way: at least `keep` decimal places, and no zeros past them.
fn format_scaled(value: i64, places: u32, keep: usize) -> String {
    let scale = 10_u64.pow(places);
    let abs = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    let mut fraction = format!("{:0width$}", abs % scale, width = places as usize);
    while fraction.len() > keep && fraction.ends_with('0') {
        fraction.pop();
    }
    if fraction.is_empty() {
        format!("{sign}{}", abs / scale)
    } else {
        format!("{sign}{}.{fraction}", abs / scale)
    }
}

fn price_text(price: i64) -> String {
    format_scaled(price, PRICE_PLACES, 2)
}

fn shares_text(shares: i64) -> String {
    format_scaled(shares, SHARES_PLACES, 0)
}

fn percent(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

// ---- arguments ------------------------------------------------------------

/// What a call said about one field: nothing, to clear it, or what to make it.
/// `null` is nothing, as everywhere in this catalogue: a model pads calls with
/// it, and that must never wipe a holding. Clearing is the word "none".
#[derive(Debug, PartialEq, Eq)]
enum Field<T> {
    Keep,
    Clear,
    Set(T),
}

impl<T> Field<T> {
    fn over(self, stored: Option<T>) -> Option<T> {
        match self {
            Field::Keep => stored,
            Field::Clear => None,
            Field::Set(value) => Some(value),
        }
    }
}

/// One field, from a JSON number or a string. The refusal says what `wants`
/// and never what arrived.
fn field<T>(
    args: &Args<'_>,
    key: &str,
    wants: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<Field<T>> {
    let refused = || args.bad(format!("`{key}` must be {wants}, or \"none\" to clear it"));
    let raw = match args.value.get(key) {
        None | Some(Value::Null) => return Ok(Field::Keep),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(_) => return Err(refused()),
    };
    if raw.is_empty() || raw.eq_ignore_ascii_case("null") {
        return Ok(Field::Keep);
    }
    if raw.eq_ignore_ascii_case("none") {
        return Ok(Field::Clear);
    }
    parse(&raw).map(Field::Set).ok_or_else(refused)
}

// ---- which stock ----------------------------------------------------------

/// The stocks with this symbol; with an exchange, those on it, or failing
/// that the ones whose exchange is not yet known.
fn by_symbol<'s>(stocks: &'s [Stock], symbol: &str, exchange: Option<&str>) -> Vec<&'s Stock> {
    let same: Vec<&Stock> =
        stocks.iter().filter(|s| s.symbol.eq_ignore_ascii_case(symbol.trim())).collect();
    let Some(exchange) = exchange.map(str::trim) else { return same };
    let named: Vec<&Stock> =
        same.iter().copied().filter(|s| s.exchange.eq_ignore_ascii_case(exchange)).collect();
    if named.is_empty() {
        same.into_iter().filter(|s| s.exchange.is_empty()).collect()
    } else {
        named
    }
}

fn symbol_label(stock: &Stock) -> String {
    match stock.exchange.as_str() {
        "" => stock.symbol.clone(),
        exchange => format!("{} on {exchange}", stock.symbol),
    }
}

/// Refuses naming the ones there are, so the next call can be right.
fn not_followed(args: &Args<'_>, raw: &str, stocks: &[Stock]) -> Error {
    if stocks.is_empty() {
        return args
            .bad(format!("there is no stock {raw:?}: they follow none yet. save_stock adds one."));
    }
    let there = stocks.iter().map(symbol_label).collect::<Vec<_>>().join(", ");
    args.bad(format!("there is no stock {raw:?}. The ones they follow are {there}."))
}

fn which_one(args: &Args<'_>, matches: &[&Stock]) -> Error {
    let choices = matches
        .iter()
        .map(|s| format!("{} (id {})", symbol_label(s), s.id))
        .collect::<Vec<_>>()
        .join(", ");
    args.bad(format!("that symbol is more than one stock: {choices}. Ask which, and pass its id."))
}

/// The followed stock `raw` names, by id or by symbol.
pub(super) fn find_stock(ctx: &ToolContext<'_>, args: &Args<'_>, raw: &str) -> Result<Stock> {
    let raw = raw.trim();
    let stocks = ctx.vault.stocks()?;
    if let Ok(id) = raw.parse::<StockId>() {
        return stocks
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| not_followed(args, raw, &stocks));
    }
    let matches = by_symbol(&stocks, raw, args.opt_str("exchange"));
    match matches.as_slice() {
        [] => Err(not_followed(args, raw, &stocks)),
        [one] => Ok((*one).clone()),
        _ => Err(which_one(args, &matches)),
    }
}

// ---- reads ----------------------------------------------------------------

/// The person's half of a stock, and the names it goes by.
fn holding_json(m: &mut Map<String, Value>, stock: &Stock) {
    m.insert("symbol".into(), json!(stock.symbol));
    if !stock.exchange.is_empty() {
        m.insert("exchange".into(), json!(stock.exchange));
    }
    if !stock.name.is_empty() {
        m.insert("name".into(), json!(super::one_line(&stock.name)));
    }
    if !stock.currency.is_empty() {
        m.insert("currency".into(), json!(stock.currency));
    }
    if let Some(shares) = stock.shares {
        m.insert("shares".into(), json!(shares_text(shares)));
    }
    if let Some(cost) = stock.cost {
        m.insert("total_cost".into(), json!(format_minor(cost, &stock.currency)));
    }
    if let Some(since) = stock.held_since {
        m.insert("held_since".into(), json!(since.to_string()));
    }
    if let Some(price) = stock.alert_above {
        m.insert("alert_above".into(), json!(price_text(price)));
    }
    if let Some(price) = stock.alert_below {
        m.insert("alert_below".into(), json!(price_text(price)));
    }
    if stock.follow_earnings {
        m.insert("follow_results".into(), json!(true));
    }
}

fn row_json(row: &StockRow) -> Value {
    let currency = row.stock.currency.as_str();
    let mut m = Map::new();
    m.insert("id".into(), json!(row.stock.id.to_string()));
    holding_json(&mut m, &row.stock);
    if let Some(price) = row.price {
        m.insert("price".into(), json!(price_text(price)));
    }
    if let Some(day) = row.day {
        m.insert("price_day".into(), json!(day.to_string()));
    }
    if let Some(change) = row.change {
        m.insert("change".into(), json!(price_text(change)));
    }
    if let Some(change) = row.change_percent {
        m.insert("change_percent".into(), json!(percent(change)));
    }
    if let Some(high) = row.year_high {
        m.insert("year_high".into(), json!(price_text(high)));
    }
    if let Some(low) = row.year_low {
        m.insert("year_low".into(), json!(price_text(low)));
    }
    if let Some(value) = row.value {
        m.insert("value".into(), json!(format_minor(value, currency)));
    }
    if let Some(gain) = row.gain {
        m.insert("gain".into(), json!(format_minor(gain, currency)));
    }
    if let Some(gain) = row.gain_today {
        m.insert("gain_today".into(), json!(format_minor(gain, currency)));
    }
    if let Some(problem) = &row.error {
        m.insert("problem".into(), json!(problem));
    }
    Value::Object(m)
}

const NO_KEY: &str = "No price key is set, so no prices will arrive until they add one under \
                      Stocks in Money.";

fn run_list_stocks(ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    let portfolio = ctx.vault.portfolio()?;
    let rows: Vec<Value> = portfolio.stocks.iter().map(row_json).collect();
    let mut out = json!({ "count": rows.len(), "stocks": rows });
    if portfolio.stocks.iter().any(|row| row.stock.is_held()) {
        let currency = portfolio.currency.as_str();
        let mut totals = json!({
            "currency": currency,
            "value": format_minor(portfolio.value, currency),
            "total_cost": format_minor(portfolio.cost, currency),
            "gain_today": format_minor(portfolio.gain_today, currency),
        });
        if let Some(gain) = portfolio.gain {
            totals["gain"] = json!(format_minor(gain, currency));
        }
        out["totals"] = totals;
    }
    if !portfolio.other_currencies.is_empty() {
        out["other_currencies"] = json!(portfolio.other_currencies);
    }
    if !portfolio.stocks.is_empty() && !ctx.vault.prices_setup()?.configured {
        out["note"] = json!(NO_KEY);
    }
    Ok(out)
}

/// At most [`MAX_POINTS`] of them, evenly spaced, the first and last kept.
fn thinned(closes: &[DayPrice]) -> Vec<DayPrice> {
    if closes.len() <= MAX_POINTS {
        return closes.to_vec();
    }
    (0..MAX_POINTS).map(|i| closes[i * (closes.len() - 1) / (MAX_POINTS - 1)]).collect()
}

fn point_json(point: &DayPrice) -> Value {
    json!({ "day": point.day.to_string(), "close": price_text(point.close) })
}

fn run_stock_history(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let stock = find_stock(ctx, args, args.str("stock")?)?;
    let days = args.opt_u32("days").unwrap_or(DEFAULT_DAYS).clamp(1, MAX_DAYS);
    let from = ctx.today.checked_sub(jiff::Span::new().days(i64::from(days))).unwrap_or(ctx.today);
    let closes = ctx.vault.stock_history(stock.id, from)?;
    let points: Vec<Value> = thinned(&closes).iter().map(point_json).collect();

    let mut out = json!({
        "id": stock.id.to_string(),
        "symbol": stock.symbol,
        "name": super::one_line(stock.title()),
        "currency": stock.currency,
        "count": points.len(),
        "points": points,
    });
    if let (Some(first), Some(last)) = (closes.first(), closes.last()) {
        let change = last.close.saturating_sub(first.close);
        out["change"] = json!(price_text(change));
        if first.close > 0 {
            out["change_percent"] = json!(percent(change as f64 * 100.0 / first.close as f64));
        }
        // Of every close, not only the ones shown.
        if let Some(high) = closes.iter().max_by_key(|c| c.close) {
            out["high"] = point_json(high);
        }
        if let Some(low) = closes.iter().min_by_key(|c| c.close) {
            out["low"] = point_json(low);
        }
    } else {
        out["note"] = json!("There are no prices for it in this time yet.");
    }
    Ok(out)
}

// ---- writes ---------------------------------------------------------------

/// The stock a `save_stock` call is about, and whether it is new.
fn stock_to_save(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<(Stock, bool)> {
    let stocks = ctx.vault.stocks()?;
    if let Some(id) = args.opt_id::<StockId>("id", "stock")? {
        let stock = stocks
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| not_followed(args, &id.to_string(), &stocks))?;
        if let Some(symbol) = args.opt_str("symbol")
            && !symbol.trim().eq_ignore_ascii_case(&stock.symbol)
        {
            return Err(args.bad(format!(
                "that id is {}. A stock's symbol is not changed: add the other one, and remove \
                 this one if they ask.",
                stock.symbol
            )));
        }
        return Ok((stock, false));
    }
    let symbol = args.str("symbol")?.trim().to_ascii_uppercase();
    let exchange = args.opt_str("exchange").map(|e| e.trim().to_ascii_uppercase());
    let matches = by_symbol(&stocks, &symbol, exchange.as_deref());
    match matches.as_slice() {
        [] => {
            let mut stock = Stock::new(symbol);
            stock.exchange = exchange.unwrap_or_default();
            Ok((stock, true))
        }
        [one] => Ok(((*one).clone(), false)),
        _ => Err(which_one(args, &matches)),
    }
}

/// `currency`, put on a stock that has none; refused when it has another.
fn settle_currency(args: &Args<'_>, stock: &mut Stock) -> Result<()> {
    let Some(raw) = args.opt_str("currency") else { return Ok(()) };
    let code = raw.trim().to_ascii_uppercase();
    if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(args.bad("`currency` must be a three-letter code such as USD"));
    }
    if stock.currency.is_empty() {
        stock.currency = code;
    } else if stock.currency != code {
        return Err(args.bad(format!(
            "{} is priced in {}, so give its cost in that",
            stock.symbol, stock.currency
        )));
    }
    Ok(())
}

fn follow_results(args: &Args<'_>, stored: bool) -> Result<bool> {
    match args.value.get("follow_results") {
        None | Some(Value::Null) => Ok(stored),
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("true") => Ok(true),
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("false") => Ok(false),
        Some(_) => Err(args.bad("`follow_results` must be true or false")),
    }
}

fn run_save_stock(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (mut stock, new) = stock_to_save(ctx, args)?;
    settle_currency(args, &mut stock)?;

    let shares = field(args, "shares", "a number of shares such as \"12\" or \"0.5\"", |s| {
        parse_scaled(s, SHARES_PLACES)
    })?;
    // None at all is watched, not owned.
    let shares = match shares {
        Field::Set(0) => Field::Clear,
        other => other,
    };
    let sold = shares == Field::Clear;
    let shares_before = stock.shares;
    stock.shares = shares.over(stock.shares);
    if sold {
        stock.cost = None;
        stock.held_since = None;
        stock.held_in = None;
    }

    let exponent = minor_exponent(&stock.currency);
    let total =
        field(args, "total_cost", "an amount such as \"1800.50\"", |s| parse_scaled(s, exponent))?;
    let average = field(args, "average_price", "a price such as \"150.04\"", |s| {
        parse_scaled(s, PRICE_PLACES)
    })?;
    let cost_said = total != Field::Keep || average != Field::Keep;
    if matches!(total, Field::Set(_)) || matches!(average, Field::Set(_)) {
        let Some(owned) = stock.shares else {
            return Err(args.bad("say how many `shares` they own along with what they cost"));
        };
        if stock.currency.is_empty() {
            return Err(args.bad("say which `currency` they paid in, such as USD"));
        }
        stock.cost = match (total, average) {
            (Field::Set(_), Field::Set(_)) => {
                return Err(args.bad("give only one of `total_cost` or `average_price`"));
            }
            (Field::Set(cost), _) => Some(cost),
            (_, Field::Set(price)) => Some(
                value_of(owned, price, &stock.currency)
                    .ok_or_else(|| args.bad("that holding is too large to record"))?,
            ),
            _ => stock.cost,
        };
    } else if cost_said {
        stock.cost = None;
    }

    stock.held_since =
        field(args, "held_since", "a date like 2026-09-14", |s| s.parse::<Date>().ok())?
            .over(stock.held_since);
    let alert = "a price above zero such as \"350\"";
    let price = |s: &str| parse_scaled(s, PRICE_PLACES).filter(|p| *p > 0);
    stock.alert_above = field(args, "alert_above", alert, price)?.over(stock.alert_above);
    stock.alert_below = field(args, "alert_below", alert, price)?.over(stock.alert_below);
    stock.follow_earnings = follow_results(args, stock.follow_earnings)?;
    stock.updated_at = jiff::Timestamp::now();

    let saved = ctx.vault.save_stock(&stock)?;
    let action = if new { "added" } else { "updated" };
    let mut out = done(action, "stock", &super::one_line(saved.title()), saved.id.to_string())?;
    if let Some(m) = out.as_object_mut() {
        let mut held = Map::new();
        holding_json(&mut held, &saved);
        // `name` is already what `done` calls it.
        held.remove("name");
        m.extend(held);
    }

    let mut notes: Vec<&str> = Vec::new();
    if !new && !cost_said && saved.cost.is_some() && saved.shares != shares_before {
        notes.push("total_cost is as it was; if that is not right for this many, give it again.");
    }
    if ctx.vault.stock_prices(saved.id)?.and_then(|p| p.last()).is_none() {
        if ctx.vault.prices_setup()?.configured {
            notes.push(
                "Its price arrives within a few minutes; state none until list_stocks shows one.",
            );
        } else {
            notes.push(NO_KEY);
        }
    }
    if !notes.is_empty() {
        out["note"] = json!(notes.join(" "));
    }
    Ok(out)
}

fn describe_remove_stock(ctx: &ToolContext<'_>, args: &Args<'_>) -> Option<String> {
    let stock = find_stock(ctx, args, args.opt_str("stock")?).ok()?;
    let mut said = match stock.name.as_str() {
        "" => symbol_label(&stock),
        name => format!("{} ({})", super::one_line(name), symbol_label(&stock)),
    };
    if stock.is_held() {
        said.push_str(", and the record of what they own of it");
    }
    Some(said)
}

fn run_remove_stock(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let stock = find_stock(ctx, args, args.str("stock")?)?;
    ctx.vault.delete_stock(stock.id)?;
    done("removed", "stock", &super::one_line(stock.title()), stock.id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decimal_is_read_exactly_or_not_at_all() {
        assert_eq!(parse_scaled("12", SHARES_PLACES), Some(12_000_000));
        assert_eq!(parse_scaled("0.000001", SHARES_PLACES), Some(1));
        assert_eq!(parse_scaled(".5", SHARES_PLACES), Some(500_000));
        assert_eq!(parse_scaled("$1,234.56", PRICE_PLACES), Some(12_345_600));
        assert_eq!(parse_scaled("1.50000000", PRICE_PLACES), Some(15_000));
        assert_eq!(parse_scaled("1500", 0), Some(1500));
        for bad in ["", ".", "-1", "1e30", "12,5", "1.23456", "ten", "1.2.3"] {
            assert_eq!(parse_scaled(bad, PRICE_PLACES), None, "{bad:?}");
        }
        assert_eq!(parse_scaled("99999999999999999999", 0), None, "too large");
    }

    #[test]
    fn what_is_written_reads_back_as_it_was() {
        assert_eq!(price_text(1_234_500), "123.45");
        assert_eq!(price_text(3_000_000), "300.00");
        assert_eq!(price_text(-12_345), "-1.2345");
        assert_eq!(shares_text(1_500_000), "1.5");
        assert_eq!(shares_text(12_000_000), "12");
        for n in [0, 1, 999_999, 123_456_789] {
            assert_eq!(parse_scaled(&shares_text(n), SHARES_PLACES), Some(n));
            assert_eq!(parse_scaled(&price_text(n), PRICE_PLACES), Some(n));
        }
    }

    #[test]
    fn only_none_clears_a_field_and_a_refusal_repeats_nothing() {
        let v = json!({ "a": null, "b": "none", "c": 2.5, "d": "  ", "e": "about 40000" });
        let args = Args::new("save_stock", &v);
        let read = |key| field(&args, key, "a number", |s| parse_scaled(s, 2));
        assert_eq!(read("a").unwrap(), Field::Keep, "null changes nothing");
        assert_eq!(read("b").unwrap(), Field::Clear);
        assert_eq!(read("c").unwrap(), Field::Set(250));
        assert_eq!(read("d").unwrap(), Field::Keep);
        assert_eq!(read("absent").unwrap(), Field::Keep);
        let err = read("e").unwrap_err().to_string();
        assert!(err.contains("a number") && !err.contains("40000"), "{err}");
    }

    #[test]
    fn thinning_keeps_the_ends_and_no_more_than_sixty() {
        let start = Date::constant(2026, 1, 1);
        let closes: Vec<DayPrice> = (0..365)
            .map(|i| DayPrice { day: start.saturating_add(jiff::Span::new().days(i)), close: i })
            .collect();
        let few = thinned(&closes);
        assert_eq!(few.len(), MAX_POINTS);
        assert_eq!((few[0], few[MAX_POINTS - 1]), (closes[0], closes[364]));
        assert_eq!(thinned(&closes[..10]).len(), 10);
    }
}
