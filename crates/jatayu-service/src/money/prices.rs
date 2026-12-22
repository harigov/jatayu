//! The price provider: Twelve Data, with the person's own free key.
//!
//! Two questions: a symbol's daily closes, and which symbols a few words
//! might mean. The key goes in a header, never in an address, so no error,
//! log or proxy ever holds it. See `docs/plans/money-dashboard.md`.
//!
//! The rules are `plaid`'s: a fixed host, no redirects, https only, every
//! answer size-capped, and nothing here logs a request or an answer. The
//! provider's own words are read to sort a refusal and never passed on,
//! since they may quote the key.

use crate::error::{CommandError, CommandResult, codes};
use crate::http;
use jatayu_core::money::stocks::{DayPrice, PricesKey};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;

/// The one host this module talks to. A constant, not a setting.
pub const HOST: &str = "api.twelvedata.com";

/// The most of one answer that is read. Five years of closes is a few
/// hundred kilobytes.
const MAX_ANSWER_BYTES: usize = 4 * 1024 * 1024;

/// The most matches a search answers with.
const MAX_MATCHES: usize = 10;

/// The largest price kept, in ten-thousandths: what the vault accepts for an
/// alert, and far beyond any share.
const MAX_PRICE: i64 = 1_000_000_000_000_000;

/// A price in the main unit is kept to this many places.
const PLACES: u32 = 4;

const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const UNREADABLE: &str = "The price provider sent an answer that could not be read.";

/// A symbol a search found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolMatch {
    pub symbol: String,
    pub name: String,
    /// The MIC, as `Stock::exchange` keeps it, and the exchange in words.
    pub exchange: String,
    pub exchange_name: String,
    pub country: String,
    pub currency: String,
    /// "Common Stock", "ETF".
    pub kind: String,
}

/// A symbol's daily closes, oldest first, and what the provider says it is
/// priced in -- pence and the like already turned into the main unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    pub currency: String,
    pub exchange: String,
    pub closes: Vec<DayPrice>,
}

/// Why a question was not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceError {
    /// The provider will not have this key.
    BadKey,
    /// Asked too often; ask again after a minute, or tomorrow.
    TooMany { today: bool },
    /// It knows no such symbol, or the free plan does not cover it.
    Unknown(String),
    /// Anything else, in words for a person.
    Failed(String),
}

/// Where the questions go. A shipped build has only [`Api::Real`].
#[derive(Debug, Clone)]
pub(crate) enum Api {
    Real,
    /// A local fake, by base address. Tests only.
    #[cfg(test)]
    Fake(String),
}

impl Api {
    #[cfg(test)]
    pub(crate) fn with_base(base: impl Into<String>) -> Self {
        Self::Fake(base.into())
    }

    fn base(&self) -> String {
        match self {
            Api::Real => format!("https://{HOST}"),
            #[cfg(test)]
            Api::Fake(base) => base.clone(),
        }
    }

    fn https_only(&self) -> bool {
        match self {
            Api::Real => true,
            #[cfg(test)]
            Api::Fake(_) => false,
        }
    }
}

/// The newest `days` daily closes of one symbol. One credit.
pub async fn daily(
    key: &PricesKey,
    symbol: &str,
    exchange: &str,
    days: u32,
) -> Result<Series, PriceError> {
    daily_at(&Api::Real, key, symbol, exchange, days).await
}

/// [`daily`], from `api`.
pub(crate) async fn daily_at(
    api: &Api,
    key: &PricesKey,
    symbol: &str,
    exchange: &str,
    days: u32,
) -> Result<Series, PriceError> {
    let days = days.to_string();
    let mut params = vec![("symbol", symbol), ("interval", "1day"), ("outputsize", days.as_str())];
    if !exchange.is_empty() {
        params.push(("mic_code", exchange));
    }
    series_from(ask(api, "time_series", &params, Some(key)).await?)
}

/// What `query` might mean, best first, at most ten.
pub async fn search(key: Option<&PricesKey>, query: &str) -> CommandResult<Vec<SymbolMatch>> {
    search_at(&Api::Real, key, query).await.map_err(|e| match e {
        PriceError::BadKey => CommandError::new(
            codes::INVALID,
            "The price provider did not accept the key. Check it in Money's settings.",
        ),
        PriceError::TooMany { today: false } => CommandError::new(
            codes::RATE_LIMITED,
            "The price provider was asked too often. Try again in a minute.",
        ),
        PriceError::TooMany { today: true } => CommandError::new(
            codes::RATE_LIMITED,
            "The free price plan is used up for today. Try again tomorrow.",
        ),
        PriceError::Unknown(words) => CommandError::new(codes::NOT_FOUND, words),
        PriceError::Failed(words) => CommandError::new(codes::NETWORK, words),
    })
}

/// [`search`], from `api`.
pub(crate) async fn search_at(
    api: &Api,
    key: Option<&PricesKey>,
    query: &str,
) -> Result<Vec<SymbolMatch>, PriceError> {
    let limit = MAX_MATCHES.to_string();
    let params = [("symbol", query), ("outputsize", limit.as_str())];
    matches_from(ask(api, "symbol_search", &params, key).await?)
}

/// The client for `api`: no redirects, and https only for the provider.
fn client(https_only: bool) -> Result<&'static reqwest::Client, PriceError> {
    static PRODUCTION: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    static FAKE: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    let cell = if https_only { &PRODUCTION } else { &FAKE };
    cell.get_or_init(|| {
        let mut builder = reqwest::Client::builder()
            .timeout(FETCH_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .https_only(https_only)
            .user_agent(http::USER_AGENT);
        if !https_only {
            builder = builder.no_proxy();
        }
        builder.build().ok()
    })
    .as_ref()
    .ok_or_else(|| PriceError::Failed("Prices could not be asked for.".into()))
}

/// One GET, with the key in its header, read and sorted.
async fn ask(
    api: &Api,
    path: &str,
    params: &[(&str, &str)],
    key: Option<&PricesKey>,
) -> Result<Value, PriceError> {
    let unreachable = || PriceError::Failed("Could not reach the price provider.".into());
    let mut url = reqwest::Url::parse(&format!("{}/{path}", api.base()))
        .map_err(|_| PriceError::Failed("Prices could not be asked for.".into()))?;
    url.query_pairs_mut().extend_pairs(params);
    let mut request = client(api.https_only())?.get(url);
    if let Some(key) = key {
        // A key with a line break or the like in it is not one the provider
        // issued, and could not be sent.
        let mut value = reqwest::header::HeaderValue::from_str(&format!("apikey {}", key.0))
            .map_err(|_| PriceError::BadKey)?;
        value.set_sensitive(true);
        request = request.header(reqwest::header::AUTHORIZATION, value);
    }
    let response = request.send().await.map_err(|_| unreachable())?;
    let status = response.status().as_u16();
    let body = http::read_capped(response, MAX_ANSWER_BYTES, || UNREADABLE.to_string())
        .await
        .map_err(|_| unreachable())?;
    judge(status, &body)
}

/// Sort an answer. A refusal can come with HTTP 200, so the body's `status`
/// and `code` are read as well as the HTTP status.
fn judge(status: u16, body: &[u8]) -> Result<Value, PriceError> {
    let value: Option<Value> = serde_json::from_slice(body).ok();
    let code = value.as_ref().and_then(|v| match &v["code"] {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    });
    let code = code.filter(|code| *code >= 400);
    let refused = code.is_some() || value.as_ref().is_some_and(|v| v["status"] == "error");
    if !refused && (200..300).contains(&status) {
        return value.ok_or_else(|| PriceError::Failed(UNREADABLE.into()));
    }
    let message =
        value.as_ref().and_then(|v| v["message"].as_str()).unwrap_or_default().to_ascii_lowercase();
    Err(match code.unwrap_or(u64::from(status)) {
        401 => PriceError::BadKey,
        429 => PriceError::TooMany {
            today: ["for the day", "current day", "daily"].iter().any(|w| message.contains(w)),
        },
        404 => PriceError::Unknown("The price provider does not know this symbol.".into()),
        403 => PriceError::Unknown("The free price plan does not cover this symbol.".into()),
        _ => PriceError::Failed("The price provider could not answer.".into()),
    })
}

#[derive(Deserialize)]
struct SeriesAnswer {
    meta: Meta,
    values: Vec<Bar>,
}

#[derive(Deserialize)]
struct Meta {
    currency: String,
    #[serde(default)]
    mic_code: Option<String>,
}

#[derive(Deserialize)]
struct Bar {
    #[serde(default)]
    datetime: Option<String>,
    #[serde(default)]
    close: Option<String>,
}

#[derive(Deserialize)]
struct SearchAnswer {
    data: Vec<Found>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Found {
    symbol: Option<String>,
    instrument_name: Option<String>,
    exchange: Option<String>,
    mic_code: Option<String>,
    instrument_type: Option<String>,
    country: Option<String>,
    currency: Option<String>,
}

/// The currency to file prices under, and how many places of the quoted
/// number make ten-thousandths of it. Pence, cents and agorot are hundredths,
/// so two places of them are four of the pound. The case matters: `GBp` is
/// pence and `GBP` is pounds.
fn currency_of(quoted: &str) -> Option<(String, u32)> {
    let hundredths = match quoted.trim() {
        "GBp" | "GBx" | "GBX" => Some("GBP"),
        "ZAc" | "ZAX" => Some("ZAR"),
        "ILA" | "ILa" => Some("ILS"),
        _ => None,
    };
    if let Some(main) = hundredths {
        return Some((main.to_string(), PLACES - 2));
    }
    let code = quoted.trim();
    (code.len() == 3 && code.bytes().all(|b| b.is_ascii_alphabetic()))
        .then(|| (code.to_ascii_uppercase(), PLACES))
}

/// A positive decimal as a whole number of `10^-places`, rounded half up,
/// without a float in between. `None` for anything else, zero included.
fn scaled(text: &str, places: u32) -> Option<i64> {
    let text = text.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (whole.is_empty() && fraction.is_empty()) || !digits(whole) || !digits(fraction) {
        return None;
    }
    let mut value: i64 = 0;
    let mut fraction_digits = fraction.bytes();
    for digit in whole.bytes() {
        value = value.checked_mul(10)?.checked_add(i64::from(digit - b'0'))?;
    }
    for _ in 0..places {
        let digit = fraction_digits.next().map_or(0, |b| b - b'0');
        value = value.checked_mul(10)?.checked_add(i64::from(digit))?;
    }
    if fraction_digits.next().is_some_and(|b| b >= b'5') {
        value = value.checked_add(1)?;
    }
    (value > 0 && value <= MAX_PRICE).then_some(value)
}

/// The closes in an answer, oldest first and one a day. A day with no usable
/// close is left out; an answer with none at all is a failure.
fn series_from(answer: Value) -> Result<Series, PriceError> {
    let unreadable = || PriceError::Failed(UNREADABLE.into());
    let answer: SeriesAnswer = serde_json::from_value(answer).map_err(|_| unreadable())?;
    let (currency, places) = currency_of(&answer.meta.currency).ok_or_else(unreadable)?;
    let mut days: BTreeMap<Date, i64> = BTreeMap::new();
    for bar in answer.values {
        let day = bar.datetime.as_deref().and_then(|d| d.get(..10)?.parse::<Date>().ok());
        let close = bar.close.as_deref().and_then(|c| scaled(c, places));
        if let (Some(day), Some(close)) = (day, close) {
            days.insert(day, close);
        }
    }
    if days.is_empty() {
        return Err(PriceError::Failed("The price provider sent no prices.".into()));
    }
    Ok(Series {
        currency,
        exchange: answer.meta.mic_code.unwrap_or_default(),
        closes: days.into_iter().map(|(day, close)| DayPrice { day, close }).collect(),
    })
}

fn matches_from(answer: Value) -> Result<Vec<SymbolMatch>, PriceError> {
    let answer: SearchAnswer =
        serde_json::from_value(answer).map_err(|_| PriceError::Failed(UNREADABLE.into()))?;
    Ok(answer
        .data
        .into_iter()
        .filter_map(|found| {
            let symbol = found.symbol.filter(|s| !s.is_empty())?;
            let quoted = found.currency.unwrap_or_default();
            let currency = currency_of(&quoted).map_or(quoted, |(code, _)| code);
            Some(SymbolMatch {
                symbol,
                name: found.instrument_name.unwrap_or_default(),
                exchange: found.mic_code.unwrap_or_default(),
                exchange_name: found.exchange.unwrap_or_default(),
                country: found.country.unwrap_or_default(),
                currency,
                kind: found.instrument_type.unwrap_or_default(),
            })
        })
        .take(MAX_MATCHES)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn series(currency: &str, closes: &[(&str, &str)]) -> Value {
        let values: Vec<Value> =
            closes.iter().map(|(d, c)| json!({ "datetime": d, "close": c })).collect();
        json!({
            "meta": { "symbol": "X", "currency": currency, "mic_code": "XNGS" },
            "values": values,
            "status": "ok"
        })
    }

    #[test]
    fn a_decimal_is_read_exactly() {
        assert_eq!(scaled("342.010010", 4), Some(3_420_100));
        assert_eq!(scaled("336.20001", 4), Some(3_362_000));
        assert_eq!(scaled("0.00005", 4), Some(1));
        assert_eq!(scaled("12", 4), Some(120_000));
        assert_eq!(scaled(".5", 4), Some(5_000));
        assert_eq!(scaled("1234.5", 2), Some(123_450));
        for bad in ["", ".", "0", "0.00001", "-1", "1e3", "1,000", "NaN", "99999999999999999999"] {
            assert_eq!(scaled(bad, 4), None, "{bad:?}");
        }
    }

    #[test]
    fn closes_come_oldest_first_and_unusable_days_are_left_out() {
        let answer = series(
            "USD",
            &[
                ("2026-12-21", "342.01"),
                ("2026-12-18", "0"),
                ("2026-12-17", "-3"),
                ("2026-12-16", "336.2"),
            ],
        );
        let series = series_from(answer).unwrap();
        assert_eq!(series.currency, "USD");
        assert_eq!(series.exchange, "XNGS");
        let closes: Vec<i64> = series.closes.iter().map(|c| c.close).collect();
        assert_eq!(closes, vec![3_362_000, 3_420_100]);
    }

    #[test]
    fn pence_cents_and_agorot_become_the_main_unit() {
        for (quoted, main) in [("GBp", "GBP"), ("GBX", "GBP"), ("ZAc", "ZAR"), ("ILA", "ILS")] {
            let got = series_from(series(quoted, &[("2026-12-21", "1234.5")])).unwrap();
            assert_eq!((got.currency.as_str(), got.closes[0].close), (main, 123_450), "{quoted}");
        }
        let pounds = series_from(series("GBP", &[("2026-12-21", "12.5")])).unwrap();
        assert_eq!(pounds.closes[0].close, 125_000);
    }

    #[test]
    fn an_empty_series_or_the_wrong_shape_is_a_failure() {
        let unpriced = series("", &[("2026-12-21", "1")]);
        for answer in [series("USD", &[]), unpriced, json!({}), json!(3)] {
            assert!(matches!(series_from(answer), Err(PriceError::Failed(_))));
        }
    }

    #[test]
    fn a_refusal_is_sorted_and_its_words_are_not_passed_on() {
        let refusal = |code: u16, message: &str| {
            let body = json!({ "code": code, "message": message, "status": "error" });
            judge(200, body.to_string().as_bytes()).unwrap_err()
        };
        assert_eq!(refusal(401, "your apikey abc123 is wrong"), PriceError::BadKey);
        assert_eq!(
            refusal(429, "You have run out of API credits for the current minute."),
            PriceError::TooMany { today: false }
        );
        assert_eq!(
            refusal(429, "You have run out of API credits for the day."),
            PriceError::TooMany { today: true }
        );
        assert!(matches!(refusal(404, "no"), PriceError::Unknown(_)));
        assert!(matches!(refusal(403, "no"), PriceError::Unknown(_)));
        let other = refusal(500, "apikey abc123");
        assert!(!format!("{other:?}").contains("abc123"));
        assert_eq!(judge(401, b"<html>"), Err(PriceError::BadKey));
        assert!(matches!(judge(200, b"<html>"), Err(PriceError::Failed(_))));
    }

    #[test]
    fn a_search_keeps_what_a_stock_needs() {
        let found = matches_from(json!({ "data": [
            { "symbol": "VOD", "instrument_name": "Vodafone", "exchange": "LSE",
              "mic_code": "XLON", "instrument_type": "Common Stock",
              "country": "United Kingdom", "currency": "GBp" },
            { "instrument_name": "nameless" }
        ], "status": "ok" }))
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].exchange.as_str(), found[0].currency.as_str()), ("XLON", "GBP"));
    }
}
