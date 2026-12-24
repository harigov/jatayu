//! Company results in the Feed: each followed stock's earnings releases and
//! its quarterly and annual reports, from the SEC.
//!
//! The one source of [`SourceKind::Earnings`] fetches for every stock in
//! Money marked "follow earnings". See `docs/plans/money-dashboard.md`.
//!
//! What leaves the machine is a company's public number, in the address of
//! what is asked for, and in the `User-Agent` the contact address the person
//! gave for the SEC, if any. Never a share count, a cost or an alert: nothing
//! here reads them.
//!
//! The SEC's pages are a stranger's bytes and some are ten megabytes, so
//! they are read on the blocking pool, and only by the pure functions below,
//! which the tests reach with small files of their own.

use super::fetch::FetchError;
use super::{Incoming, refresh};
use crate::error::{CommandError, CommandResult};
use crate::events::{Change, Kind, Op};
use crate::http;
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::id::{NewsSourceId, StockId};
use jatayu_core::money::stocks::Stock;
use jatayu_core::news::schedule::Hints;
use jatayu_core::news::{FetchState, NewsSource, Retention, SourceKind};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use reqwest::Url;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// Who the source's turn talks to.
pub(super) const HOST: &str = "www.sec.gov";

/// What the source is called when it is made; the person's to rename after.
const TITLE: &str = "Company results";

/// How long its stories are kept, read or not: a year of quarters and a
/// little, so last year's figures are there to compare with.
const KEPT_DAYS: u32 = 400;

/// How many earnings releases, and how many reports, each company brings.
const RELEASES: usize = 3;
const REPORTS: usize = 2;

/// The most documents one turn downloads. The rest come at the next.
const DOCUMENTS_PER_TURN: usize = 20;

/// Between two requests. The SEC allows ten a second.
const GAP: Duration = Duration::from_millis(200);

const MAX_TICKERS_BYTES: usize = 4 * 1024 * 1024;
const MAX_SUBMISSIONS_BYTES: usize = 8 * 1024 * 1024;
const MAX_INDEX_BYTES: usize = 1024 * 1024;
const MAX_RELEASE_BYTES: usize = 5 * 1024 * 1024;
const MAX_REPORT_BYTES: usize = 15 * 1024 * 1024;

/// The most of a report's discussion, or of an outsize release, that is kept.
const MAX_CONTENT_BYTES: usize = 200 * 1024;

/// A release longer than this is cut down like a report.
const MAX_WHOLE_RELEASE: usize = 500 * 1024;

/// Fewer characters than this under a heading is a table of contents or a
/// pointer to somewhere else, not the discussion.
const MIN_DISCUSSION: usize = 400;

/// A line longer than this is a paragraph, not a heading.
const MAX_HEADING: usize = 250;

/// How far apart, in days, a release and the report of the same period are
/// filed at most. Quarters are about ninety days apart.
const SAME_PERIOD_DAYS: i64 = 45;

/// The stocks a turn has been started for since the app began, so that saving
/// a stock that was already followed does not ask the SEC again.
static ASKED: LazyLock<Mutex<HashSet<StockId>>> = LazyLock::new(Mutex::default);

// ── A turn ───────────────────────────────────────────────────────────────

/// Why a request failed.
#[derive(Debug, Clone)]
struct Failure {
    message: String,
    /// Asking again now would not help, or would do harm: the SEC said to
    /// slow down, or the vault locked.
    stop: bool,
    hints: Hints,
}

impl Failure {
    fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), stop: false, hints: Hints::default() }
    }

    fn into_fetch_error(self) -> FetchError {
        FetchError { message: self.message, hints: self.hints }
    }
}

impl From<CommandError> for Failure {
    fn from(e: CommandError) -> Self {
        Self::new(http::strip_url(&e.message))
    }
}

/// A followed company: its number and what to call it.
struct Followed {
    cik: u32,
    symbol: String,
    name: String,
}

/// A filing not yet stored.
struct Pending {
    company: usize,
    filing: Filing,
    title: String,
    identity: String,
}

/// What is new for every followed stock, as items ready to store: filings
/// already stored are not fetched again.
pub(super) async fn fetch(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    source: &NewsSource,
) -> Result<Vec<Incoming>, FetchError> {
    let now = svc.now();
    turn(svc, vault, source, now).await.map_err(Failure::into_fetch_error)
}

async fn turn(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    source: &NewsSource,
    now: Timestamp,
) -> Result<Vec<Incoming>, Failure> {
    let mut stocks = followed_stocks(vault).await?;
    if stocks.is_empty() {
        return Ok(Vec::new());
    }
    let contact = {
        let vault = vault.clone();
        blocking(move || Ok(vault.results_contact()?)).await?
    };
    let mut failure = None;

    if stocks.iter().any(|s| s.cik.is_none() && may_file_with_the_sec(s)) {
        match learn_numbers(svc, vault, &contact, &mut stocks).await {
            Ok(()) => {}
            Err(f) if f.stop => return Err(f),
            // The companies already known are still asked about.
            Err(f) => failure = Some(f),
        }
    }

    // Two classes of one company's shares are one company.
    let mut companies: Vec<Followed> = Vec::new();
    for stock in &stocks {
        let Some(cik) = stock.cik else { continue };
        if companies.iter().all(|c| c.cik != cik) {
            let (symbol, name) = (stock.symbol.clone(), stock.name.clone());
            companies.push(Followed { cik, symbol, name });
        }
    }
    if companies.is_empty() {
        return match failure {
            Some(f) => Err(f),
            None => Ok(Vec::new()),
        };
    }

    let cutoff = now - SignedDuration::from_hours(24 * i64::from(KEPT_DAYS));
    let mut pending: Vec<Pending> = Vec::new();
    let mut failed: HashSet<usize> = HashSet::new();
    for (index, company) in companies.iter_mut().enumerate() {
        let url = submissions_address(company.cik);
        let listed = match get(vault, &contact, &url, MAX_SUBMISSIONS_BYTES).await {
            Ok(bytes) => blocking(move || Ok(parse_submissions(&bytes))).await?,
            Err(f) if f.stop => return Err(f),
            Err(f) => {
                failed.insert(index);
                failure = Some(f);
                continue;
            }
        };
        let Some(listed) = listed else {
            failed.insert(index);
            failure = Some(Failure::new("the SEC’s list of filings could not be read"));
            continue;
        };
        if company.name.is_empty() {
            company.name = listed.name;
        }
        for filing in newest(&listed.filings) {
            if filing.accepted < cutoff {
                continue;
            }
            let title = title_for(&company.name, &company.symbol, filing, &listed.filings);
            if source.mutes(&title) {
                continue;
            }
            // A release is known by its filing's index page, since which
            // document it is cannot be told without asking for that page.
            let identity = match filing.kind {
                FilingKind::Release => Some(index_address(company.cik, &filing.accession)),
                _ => document_address(company.cik, filing),
            };
            let Some(identity) = identity else { continue };
            pending.push(Pending { company: index, filing: filing.clone(), title, identity });
        }
    }

    // Stored before, or removed by hand since: neither is downloaded again.
    let mut pending = {
        let vault = vault.clone();
        let source = source.id;
        blocking(move || {
            let known: HashSet<String> = vault.story_keys(source)?.into_iter().collect();
            let mut new = Vec::new();
            for filing in pending {
                let key = vault.news_key(&filing.identity)?;
                if !known.contains(&key) && vault.story_by_key(&key)?.is_none() {
                    new.push(filing);
                }
            }
            Ok(new)
        })
        .await?
    };
    pending.sort_by_key(|p| std::cmp::Reverse(p.filing.accepted));
    pending.truncate(DOCUMENTS_PER_TURN);

    let wanted: HashSet<usize> = pending.iter().map(|p| p.company).collect();
    let mut brought: HashSet<usize> = HashSet::new();
    let mut items = Vec::new();
    for filing in pending {
        let index = filing.company;
        match item(vault, &contact, &companies[index], filing).await {
            Ok(Some(item)) => {
                brought.insert(index);
                items.push(item);
            }
            Ok(None) => {}
            Err(f) if f.stop => {
                // What has arrived is kept; the rest waits.
                if items.is_empty() {
                    return Err(f);
                }
                break;
            }
            Err(f) => failure = Some(f),
        }
    }
    failed.extend(wanted.difference(&brought));

    match failure {
        Some(f) if items.is_empty() && failed.len() == companies.len() => Err(f),
        _ => Ok(items),
    }
}

async fn followed_stocks(vault: &Arc<Vault>) -> Result<Vec<Stock>, Failure> {
    let vault = vault.clone();
    let stocks = blocking(move || {
        let mut stocks = vault.stocks()?;
        stocks.retain(|s| s.follow_earnings);
        Ok(stocks)
    })
    .await?;
    Ok(stocks)
}

/// Look up the SEC's number for each stock that has none, and store it. One
/// that is not in the list -- a fund, a company abroad -- is left without.
async fn learn_numbers(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    contact: &str,
    stocks: &mut [Stock],
) -> Result<(), Failure> {
    let url = "https://www.sec.gov/files/company_tickers.json";
    let bytes = get(vault, contact, url, MAX_TICKERS_BYTES).await?;
    let Some(tickers) = blocking(move || Ok(parse_tickers(&bytes))).await? else {
        return Err(Failure::new("the SEC’s list of companies could not be read"));
    };
    let mut found: HashMap<StockId, (String, u32)> = HashMap::new();
    for stock in stocks.iter_mut() {
        if stock.cik.is_some() || !may_file_with_the_sec(stock) {
            continue;
        }
        if let Some(cik) = tickers.get(&ticker_key(&stock.symbol)) {
            stock.cik = Some(*cik);
            found.insert(stock.id, (stock.symbol.clone(), *cik));
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let vault = vault.clone();
    blocking(move || {
        Ok(vault.update_stock_book(|book| {
            for stock in &mut book.stocks {
                // Not for one whose symbol was changed meanwhile.
                if let Some((symbol, cik)) = found.get(&stock.id)
                    && *symbol == stock.symbol
                {
                    stock.cik = Some(*cik);
                }
            }
            Ok(())
        })?)
    })
    .await?;
    svc.events().changed(Change::new(Kind::Stock, Op::Updated));
    Ok(())
}

/// Download one filing and make it an item. `None` for an address that leads
/// somewhere this does not go.
async fn item(
    vault: &Arc<Vault>,
    contact: &str,
    company: &Followed,
    pending: Pending,
) -> Result<Option<Incoming>, Failure> {
    let Pending { filing, title, identity, .. } = pending;
    let primary = document_address(company.cik, &filing);
    let address = if filing.kind == FilingKind::Release {
        let index = get(vault, contact, &identity, MAX_INDEX_BYTES).await?;
        let base = identity.clone();
        let exhibit =
            blocking(move || Ok(exhibit_link(&String::from_utf8_lossy(&index), &base))).await?;
        // A filing with no press release is kept as a link to itself, so it
        // is not looked through again at every turn.
        match exhibit {
            Some(exhibit) => Some(exhibit),
            None => {
                return Ok(primary.map(|url| {
                    let content = link_only("This filing has no press release with it.", &url);
                    incoming(company, &filing, title, identity, url, content)
                }));
            }
        }
    } else {
        primary
    };
    let Some(url) = address else { return Ok(None) };

    let content = if !is_page(&url) {
        link_only("This filing is not a page that can be shown here.", &url)
    } else {
        let release = filing.kind == FilingKind::Release;
        let annual = filing.kind == FilingKind::Annual;
        let max = if release { MAX_RELEASE_BYTES } else { MAX_REPORT_BYTES };
        let bytes = get(vault, contact, &url, max).await?;
        let link = url.clone();
        blocking(move || {
            let html = String::from_utf8_lossy(&bytes);
            Ok(if !release {
                management_discussion(&html, annual).unwrap_or_else(|| {
                    let why = "Management’s discussion could not be picked out of this report.";
                    link_only(why, &link)
                })
            } else if html.len() > MAX_WHOLE_RELEASE {
                shortened(&html)
            } else {
                html.into_owned()
            })
        })
        .await?
    };
    Ok(Some(incoming(company, &filing, title, identity, url, content)))
}

fn incoming(
    company: &Followed,
    filing: &Filing,
    title: String,
    identity: String,
    url: String,
    content: String,
) -> Incoming {
    Incoming {
        identity,
        title,
        base_url: url.clone(),
        url,
        author: if company.name.is_empty() { company.symbol.clone() } else { company.name.clone() },
        published: Some(filing.accepted),
        content: Some(content),
        ..Incoming::default()
    }
}

fn link_only(why: &str, url: &str) -> String {
    let href = url.replace('&', "&amp;").replace('"', "&quot;");
    format!("<p>{why} <a href=\"{href}\">Read it at the SEC</a>.</p>")
}

fn is_page(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    path.ends_with(".htm") || path.ends_with(".html")
}

// ── The network ──────────────────────────────────────────────────────────

/// Who the SEC is told is asking: the app, and the person's contact address
/// when they gave one, which its policy asks for.
pub fn user_agent(contact: &str) -> String {
    if contact.is_empty() {
        http::USER_AGENT.to_string()
    } else {
        format!("{} {contact}", http::USER_AGENT)
    }
}

/// What the source says when the SEC answers 403.
pub fn refusal(contact_given: bool) -> &'static str {
    if contact_given {
        "The SEC refused the request for now."
    } else {
        "The SEC refused the request. It asks who is asking: add a contact email in \
         Settings → Money."
    }
}

/// The client for the SEC: https, and redirects held to `sec.gov`. A longer
/// time than the shared client's, since a report runs to megabytes.
fn client() -> Result<&'static reqwest::Client, Failure> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(90))
                .connect_timeout(Duration::from_secs(10))
                .https_only(true)
                .referer(false)
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() >= 3 {
                        attempt.error("too many redirects")
                    } else if is_sec(attempt.url()) {
                        attempt.follow()
                    } else {
                        attempt.error("a redirect left sec.gov")
                    }
                }))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| Failure::new(format!("could not start the fetcher: {e}")))
}

/// Wait for this request's place in the line, whoever else is asking.
async fn pace() {
    static NEXT: Mutex<Option<tokio::time::Instant>> = Mutex::new(None);
    let at = {
        let mut next = NEXT.lock().unwrap_or_else(PoisonError::into_inner);
        let now = tokio::time::Instant::now();
        let at = next.map_or(now, |n| n.max(now));
        *next = Some(at + GAP);
        at
    };
    tokio::time::sleep_until(at).await;
}

async fn get(vault: &Arc<Vault>, contact: &str, url: &str, max: usize) -> Result<Vec<u8>, Failure> {
    pace().await;
    // Nothing more leaves the machine once the vault is locked.
    if !vault.is_unlocked() {
        return Err(Failure { stop: true, ..Failure::new("the vault is locked") });
    }
    let request = client()?.get(url).header(reqwest::header::USER_AGENT, user_agent(contact));
    let response = request.send().await.map_err(|e| {
        Failure::new(format!("the SEC could not be reached: {}", http::strip_url(&e.to_string())))
    })?;
    let status = response.status();
    if !status.is_success() {
        let mut failure = Failure::new(format!("the SEC answered {}", status.as_u16()));
        if status.as_u16() == 403 {
            failure.stop = true;
            failure.message = refusal(!contact.is_empty()).to_string();
        } else if status.as_u16() == 429 {
            failure.stop = true;
            failure.message = "the SEC asked us to slow down".to_string();
        }
        failure.hints.retry_after_secs = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok());
        return Err(failure);
    }
    Ok(http::read_capped(response, max, || "what the SEC sent is too large".to_string()).await?)
}

// ── Addresses ────────────────────────────────────────────────────────────

fn is_sec(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| h == "sec.gov" || h.ends_with(".sec.gov"))
}

/// What `link`, found on the page at `base`, points at, when that is an https
/// address on `sec.gov`. A link to the SEC's inline XBRL viewer
/// (`/ix?doc=/Archives/...`) is the document it would show.
pub fn sec_address(base: &str, link: &str) -> Option<String> {
    let base = Url::parse(base).ok()?;
    let mut url = base.join(link.trim()).ok()?;
    if matches!(url.path(), "/ix" | "/ix.xhtml") {
        let doc = url.query_pairs().find(|(k, _)| k == "doc").map(|(_, v)| v.into_owned())?;
        url = url.join(&doc).ok()?;
    }
    is_sec(&url).then(|| url.to_string())
}

pub fn submissions_address(cik: u32) -> String {
    format!("https://data.sec.gov/submissions/CIK{cik:010}.json")
}

fn folder(cik: u32, accession: &str) -> String {
    let plain = accession.replace('-', "");
    format!("https://www.sec.gov/Archives/edgar/data/{cik}/{plain}/")
}

pub fn index_address(cik: u32, accession: &str) -> String {
    format!("{}{accession}-index.html", folder(cik, accession))
}

/// The filing's own document, when its name stays inside the filing's folder.
pub fn document_address(cik: u32, filing: &Filing) -> Option<String> {
    if filing.document.is_empty() {
        return None;
    }
    let folder = folder(cik, &filing.accession);
    sec_address(&folder, &filing.document).filter(|url| url.starts_with(&folder))
}

// ── What the SEC lists ───────────────────────────────────────────────────

/// A ticker as the SEC writes it: `BRK-B`, where a broker writes `BRK.B`.
pub fn ticker_key(symbol: &str) -> String {
    symbol.trim().to_ascii_uppercase().replace(['.', '/', ' '], "-")
}

/// Whether a stock's ticker can be looked up in the SEC's list: one on an
/// American exchange, or priced in dollars. The same letters on an exchange
/// elsewhere are often another company.
fn may_file_with_the_sec(stock: &Stock) -> bool {
    const AMERICAN: [&str; 14] = [
        "XNAS", "XNGS", "XNMS", "XNCM", "XNYS", "XASE", "ARCX", "BATS", "IEXG", "OTCM", "PINX",
        "OTCQ", "OTCB", "XOTC",
    ];
    stock.exchange.is_empty()
        || stock.currency == "USD"
        || AMERICAN.contains(&stock.exchange.as_str())
}

/// `company_tickers.json` as ticker to number.
pub fn parse_tickers(json: &[u8]) -> Option<HashMap<String, u32>> {
    #[derive(Deserialize)]
    struct Row {
        #[serde(default)]
        cik_str: Option<u32>,
        #[serde(default)]
        ticker: Option<String>,
    }
    let rows: HashMap<String, Row> = serde_json::from_slice(json).ok()?;
    Some(
        rows.into_values()
            .filter_map(|row| Some((ticker_key(&row.ticker?), row.cik_str?)))
            .collect(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilingKind {
    /// An 8-K reporting results (item 2.02): its press release.
    Release,
    Quarterly,
    Annual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filing {
    pub kind: FilingKind,
    pub accession: String,
    /// The primary document's file name.
    pub document: String,
    pub filed: Date,
    /// The end of the period a report is about.
    pub period: Option<Date>,
    pub accepted: Timestamp,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Company {
    pub name: String,
    /// Releases and reports only, newest first.
    pub filings: Vec<Filing>,
}

/// A company's `submissions` file. Its lists run side by side; one that is
/// missing or short costs the rows that needed it, no more.
pub fn parse_submissions(json: &[u8]) -> Option<Company> {
    type Column = Vec<Option<String>>;
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Recent {
        form: Column,
        items: Column,
        accession_number: Column,
        primary_document: Column,
        filing_date: Column,
        report_date: Column,
        acceptance_date_time: Column,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Filings {
        recent: Recent,
    }
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        name: Option<String>,
        filings: Filings,
    }
    fn at(column: &[Option<String>], i: usize) -> &str {
        column.get(i).and_then(Option::as_deref).unwrap_or("")
    }

    let file: File = serde_json::from_slice(json).ok()?;
    let recent = file.filings.recent;
    let mut filings = Vec::new();
    for i in 0..recent.accession_number.len() {
        let kind = match at(&recent.form, i) {
            "8-K" if at(&recent.items, i).split(',').any(|item| item.trim() == "2.02") => {
                FilingKind::Release
            }
            "10-Q" => FilingKind::Quarterly,
            "10-K" | "20-F" | "40-F" => FilingKind::Annual,
            _ => continue,
        };
        let accession = at(&recent.accession_number, i);
        if accession.is_empty() || !accession.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            continue;
        }
        let Ok(filed) = at(&recent.filing_date, i).parse::<Date>() else { continue };
        let accepted = at(&recent.acceptance_date_time, i)
            .parse::<Timestamp>()
            .ok()
            .or_else(|| format!("{filed}T12:00:00Z").parse().ok());
        let Some(accepted) = accepted else { continue };
        filings.push(Filing {
            kind,
            accession: accession.to_string(),
            document: at(&recent.primary_document, i).to_string(),
            filed,
            period: at(&recent.report_date, i).parse().ok(),
            accepted,
        });
    }
    Some(Company { name: file.name.unwrap_or_default(), filings })
}

/// The newest releases and the newest reports of a list that is newest first.
pub fn newest(filings: &[Filing]) -> Vec<&Filing> {
    let releases = filings.iter().filter(|f| f.kind == FilingKind::Release).take(RELEASES);
    let reports = filings.iter().filter(|f| f.kind != FilingKind::Release).take(REPORTS);
    releases.chain(reports).collect()
}

/// What a filing is called in the Feed.
pub fn title_for(name: &str, symbol: &str, filing: &Filing, all: &[Filing]) -> String {
    let who = if name.is_empty() || name == symbol {
        symbol.to_string()
    } else {
        format!("{name} ({symbol})")
    };
    let day = |d: Date| d.strftime("%-d %B %Y").to_string();
    match filing.kind {
        FilingKind::Release => {
            let apart = |f: &Filing| (f.filed.duration_since(filing.filed).as_hours() / 24).abs();
            let report = all
                .iter()
                .filter(|f| f.kind != FilingKind::Release && apart(f) <= SAME_PERIOD_DAYS)
                .filter(|f| f.period.is_some_and(|p| p <= filing.filed))
                .min_by_key(|f| apart(f));
            match report.and_then(|r| r.period.map(|p| (r.kind, p))) {
                Some((FilingKind::Annual, p)) => {
                    format!("{who}: results for the year to {}", day(p))
                }
                Some((_, p)) => format!("{who}: results for the quarter to {}", day(p)),
                None => format!("{who}: results, {}", day(filing.filed)),
            }
        }
        FilingKind::Quarterly => match filing.period {
            Some(p) => format!("{who}: quarterly report to {}", day(p)),
            None => format!("{who}: quarterly report, {}", day(filing.filed)),
        },
        FilingKind::Annual => match filing.period {
            Some(p) => format!("{who}: annual report to {}", day(p)),
            None => format!("{who}: annual report, {}", day(filing.filed)),
        },
    }
}

// ── Reading a page ───────────────────────────────────────────────────────

enum Token<'a> {
    Text(&'a str),
    /// `raw` is the tag as written, `<` to `>`.
    Open {
        name: String,
        raw: &'a str,
        closed: bool,
    },
    Close(String),
}

/// Tags and text, in order. Comments, declarations and the insides of
/// scripts and styles are dropped. Every slice ends beside an ASCII byte, so
/// none splits a character.
struct Tokens<'a> {
    rest: &'a str,
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let rest = self.rest;
            if rest.is_empty() {
                return None;
            }
            let bytes = rest.as_bytes();
            let second = bytes.get(1).copied().unwrap_or(0);
            if rest.starts_with("<!--") {
                self.rest = rest.find("-->").map_or("", |at| &rest[at + 3..]);
                continue;
            }
            if bytes[0] == b'<' && (second == b'!' || second == b'?') {
                self.rest = rest.find('>').map_or("", |at| &rest[at + 1..]);
                continue;
            }
            let closing = bytes[0] == b'<' && second == b'/';
            let start = if closing { 2 } else { 1 };
            if bytes[0] == b'<' && bytes.get(start).is_some_and(u8::is_ascii_alphabetic) {
                let end = tag_end(bytes);
                let raw = &rest[..end];
                self.rest = &rest[end..];
                let name: String = raw[start..]
                    .chars()
                    .take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>')
                    .collect::<String>()
                    .to_ascii_lowercase();
                if closing {
                    return Some(Token::Close(name));
                }
                let closed = raw.ends_with("/>");
                if !closed && (name == "script" || name == "style") {
                    self.rest = from_closing(self.rest, &name);
                }
                return Some(Token::Open { name, raw, closed });
            }
            // Text, up to the next `<`. A `<` that begins no tag is text.
            let end = rest.char_indices().skip(1).find(|(_, c)| *c == '<').map(|(at, _)| at);
            let end = end.unwrap_or(rest.len());
            self.rest = &rest[end..];
            return Some(Token::Text(&rest[..end]));
        }
    }
}

/// The length of the tag `bytes` begins with, a `>` in a quoted value and all.
fn tag_end(bytes: &[u8]) -> usize {
    let mut quote = 0u8;
    let mut last = 0u8;
    for (i, &b) in bytes.iter().enumerate().skip(1) {
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'>' {
            return i + 1;
        } else if (b == b'"' || b == b'\'') && last == b'=' {
            quote = b;
        }
        if !b.is_ascii_whitespace() {
            last = b;
        }
    }
    bytes.len()
}

/// `rest` from the `</name` that ends a script or a style.
fn from_closing<'a>(rest: &'a str, name: &str) -> &'a str {
    let mut from = 0;
    while let Some(at) = rest[from..].find("</").map(|at| at + from) {
        let after = rest.as_bytes().get(at + 2..at + 2 + name.len());
        if after.is_some_and(|a| a.eq_ignore_ascii_case(name.as_bytes())) {
            return &rest[at..];
        }
        from = at + 2;
    }
    ""
}

/// A tag's value for `wanted`; empty for an attribute with none.
fn attribute<'a>(raw: &'a str, wanted: &str) -> Option<&'a str> {
    let inside = raw.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/');
    let mut rest = inside.find(char::is_whitespace).map_or("", |at| &inside[at..]);
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() {
            return None;
        }
        let end =
            rest.find(|c: char| c.is_whitespace() || c == '=' || c == '/').unwrap_or(rest.len());
        let name = &rest[..end];
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            match after.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let body = &after[1..];
                    let close = body.find(q).unwrap_or(body.len());
                    value = &body[..close];
                    rest = body.get(close + 1..).unwrap_or("");
                }
                _ => {
                    let close = after.find(char::is_whitespace).unwrap_or(after.len());
                    value = &after[..close];
                    rest = &after[close..];
                }
            }
        }
        if name.eq_ignore_ascii_case(wanted) {
            return Some(value);
        }
    }
}

/// The press release in an 8-K's index page: the document of the first row
/// of the file table whose type begins `EX-99`.
pub fn exhibit_link(index: &str, base: &str) -> Option<String> {
    let mut in_table = false;
    // Each cell's words, and the first link in it.
    let mut cells: Vec<(String, Option<String>)> = Vec::new();
    for token in (Tokens { rest: index }) {
        match token {
            Token::Open { name, raw, .. } => match name.as_str() {
                "table" => {
                    in_table = attribute(raw, "class")
                        .is_some_and(|c| c.split_whitespace().any(|c| c == "tableFile"));
                }
                "tr" => cells.clear(),
                "td" => cells.push((String::new(), None)),
                "a" => {
                    if let Some(cell) = cells.last_mut()
                        && cell.1.is_none()
                    {
                        cell.1 = attribute(raw, "href").map(|h| h.replace("&amp;", "&"));
                    }
                }
                _ => {}
            },
            Token::Text(text) => {
                if let Some(cell) = cells.last_mut() {
                    cell.0.push_str(text);
                }
            }
            Token::Close(name) if name == "table" => in_table = false,
            Token::Close(name) if name == "tr" => {
                // Seq, Description, Document, Type.
                if in_table
                    && let [_, _, (_, Some(link)), (kind, _), ..] = cells.as_slice()
                    && kind.trim().to_ascii_uppercase().starts_with("EX-99")
                    && let Some(url) = sec_address(base, link)
                {
                    return Some(url);
                }
                cells.clear();
            }
            Token::Close(_) => {}
        }
    }
    None
}

/// One piece of a page as it will be written out again.
enum Part<'a> {
    Open(String, String),
    Close(String),
    Void(String),
    Text(&'a str),
}

/// One line as a reader would see it: what headings are found by.
#[derive(Default)]
struct Line {
    /// The first part of it.
    start: usize,
    /// Its first words, lower-cased, spaces collapsed, apostrophes plain.
    head: String,
    /// How many characters it has in all.
    length: usize,
}

struct Page<'a> {
    parts: Vec<Part<'a>>,
    lines: Vec<Line>,
}

const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

const BLOCKS: [&str; 20] = [
    "address", "article", "br", "center", "div", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "li",
    "ol", "p", "section", "table", "tbody", "tr", "ul",
];

/// Not shown to a reader: the XBRL facts at the head of a filing, and what
/// the page itself hides.
fn is_hidden(name: &str, raw: &str) -> bool {
    matches!(name, "head" | "script" | "style" | "noscript" | "ix:header" | "ix:hidden")
        || attribute(raw, "hidden").is_some()
        || attribute(raw, "style").is_some_and(|style| {
            let style: String = style.chars().filter(|c| !c.is_whitespace()).collect();
            style.to_ascii_lowercase().contains("display:none")
        })
}

/// A tag that is dropped and its contents kept.
fn is_unwrapped(name: &str) -> bool {
    name.contains(':') || matches!(name, "html" | "body" | "font" | "a" | "img")
}

/// The page without what is hidden and without its styling, every element
/// that opens closing again.
fn read_page(html: &str) -> Page<'_> {
    let mut parts: Vec<Part<'_>> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut line = Line::default();
    let mut open: Vec<String> = Vec::new();
    // The hidden element being passed over, and how deep in its own kind.
    let mut hidden: Option<(String, usize)> = None;

    for token in (Tokens { rest: html }) {
        if let Some((skipped, depth)) = hidden.as_mut() {
            match token {
                Token::Open { name, closed, .. } if name == *skipped && !closed => *depth += 1,
                Token::Close(name) if name == *skipped => {
                    *depth -= 1;
                    if *depth == 0 {
                        hidden = None;
                    }
                }
                _ => {}
            }
            continue;
        }
        match token {
            Token::Open { name, raw, closed } => {
                let void = VOID.contains(&name.as_str());
                if is_hidden(&name, raw) {
                    if !void && !closed {
                        hidden = Some((name, 1));
                    }
                    continue;
                }
                if BLOCKS.contains(&name.as_str()) {
                    end_line(&mut lines, &mut line, parts.len());
                } else if name == "td" || name == "th" {
                    add_words(&mut line, " ");
                }
                if is_unwrapped(&name) || (closed && !void) {
                    continue;
                }
                if void {
                    parts.push(Part::Void(name));
                    continue;
                }
                let mut tag = format!("<{name}");
                for kept in ["colspan", "rowspan"] {
                    if let Some(value) = attribute(raw, kept)
                        && !value.is_empty()
                        && value.bytes().all(|b| b.is_ascii_digit())
                    {
                        tag.push_str(&format!(" {kept}=\"{value}\""));
                    }
                }
                tag.push('>');
                open.push(name.clone());
                parts.push(Part::Open(name, tag));
            }
            Token::Close(name) => {
                if let Some(at) = open.iter().rposition(|n| *n == name) {
                    while open.len() > at {
                        if let Some(closing) = open.pop() {
                            parts.push(Part::Close(closing));
                        }
                    }
                }
                if BLOCKS.contains(&name.as_str()) {
                    end_line(&mut lines, &mut line, parts.len());
                }
            }
            Token::Text(text) => {
                add_words(&mut line, text);
                parts.push(Part::Text(text));
            }
        }
    }
    let end = parts.len();
    end_line(&mut lines, &mut line, end);
    Page { parts, lines }
}

/// Finish the line, and begin the next at `next`.
fn end_line(lines: &mut Vec<Line>, line: &mut Line, next: usize) {
    if line.head.is_empty() {
        // An empty line gives its place to the block that follows it.
        *line = Line { start: next, ..Line::default() };
        return;
    }
    let mut done = std::mem::replace(line, Line { start: next, ..Line::default() });
    let end = done.head.trim_end().len();
    done.head.truncate(end);
    lines.push(done);
}

fn add_words(line: &mut Line, text: &str) {
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let (c, used) = if c == '&' { entity(rest) } else { (c, c.len_utf8()) };
        rest = &rest[used..];
        let c = match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{200b}' | '\u{feff}' | '\u{ad}' => continue,
            c if c.is_whitespace() => ' ',
            c => c,
        };
        if c == ' ' && (line.head.is_empty() || line.head.ends_with(' ')) {
            continue;
        }
        line.length += 1;
        if line.length <= MAX_HEADING {
            line.head.extend(c.to_lowercase());
        }
    }
}

/// The character an entity at the start of `text` stands for, and how many
/// bytes it takes. Only those a heading can hold; an unknown one is a `&`.
fn entity(text: &str) -> (char, usize) {
    let Some(end) = text.bytes().take(12).position(|b| b == b';') else { return ('&', 1) };
    let name = &text[1..end];
    let found = if let Some(number) = name.strip_prefix('#') {
        match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => number.parse().ok(),
        }
        .and_then(char::from_u32)
    } else {
        match name {
            "amp" => Some('&'),
            "nbsp" | "ensp" | "emsp" | "thinsp" => Some(' '),
            "rsquo" | "lsquo" | "apos" => Some('\''),
            "mdash" => Some('\u{2014}'),
            "ndash" => Some('\u{2013}'),
            _ => None,
        }
    };
    match found {
        // Windows-1252's apostrophe, written as a number by old filing tools.
        Some('\u{92}') => ('\'', end + 1),
        Some(c) => (c, end + 1),
        None => ('&', 1),
    }
}

/// The item a line is numbered as ("2", "7a"), and what follows the number.
fn item_of(head: &str) -> (Option<&str>, &str) {
    const BETWEEN: [char; 8] = [' ', '.', ':', ',', '-', '|', '\u{2013}', '\u{2014}'];
    let mut text = head;
    if let Some(part) = text.strip_prefix("part ") {
        let numeral = part.trim_start_matches(['i', 'v']);
        text = numeral.trim_start_matches(BETWEEN);
    }
    let Some(after) = text.strip_prefix("item") else { return (None, text) };
    let after = after.trim_start();
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return (None, text);
    }
    let letter = after[digits..].bytes().next().filter(u8::is_ascii_lowercase);
    let end = digits + usize::from(letter.is_some());
    (Some(&after[..end]), after[end..].trim_start_matches(BETWEEN))
}

fn begins_discussion(line: &Line, annual: bool) -> bool {
    if line.length > MAX_HEADING {
        return false;
    }
    let (item, title) = item_of(&line.head);
    let numbered = item.is_none_or(|i| matches!(i, "2" | "5" | "7"));
    let named = ["management's discussion", "managements discussion", "management discussion"]
        .iter()
        .any(|name| title.starts_with(name))
        || (annual && title.starts_with("operating and financial review"));
    numbered && named
}

fn ends_discussion(line: &Line, annual: bool) -> bool {
    if line.length > MAX_HEADING {
        return false;
    }
    let (item, _) = item_of(&line.head);
    let next: &[&str] = if annual { &["6", "7a", "8"] } else { &["3", "4"] };
    item.is_some_and(|i| next.contains(&i))
}

/// The lines Management's Discussion and Analysis runs over, as `from..to`.
///
/// The heading appears first in the table of contents, and again at the top
/// of later pages: of all the places it stands, the discussion is the one
/// with the most under it before the next item.
fn find_discussion(lines: &[Line], annual: bool) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize, usize)> = None;
    let mut unended = None;
    for (from, line) in lines.iter().enumerate() {
        if !begins_discussion(line, annual) {
            continue;
        }
        let end = lines[from + 1..].iter().position(|l| ends_discussion(l, annual));
        let to = end.map_or(lines.len(), |at| from + 1 + at);
        let length: usize = lines[from..to].iter().map(|l| l.length).sum();
        if length < MIN_DISCUSSION {
            continue;
        }
        if end.is_none() {
            unended = Some((from, to));
        } else if best.is_none_or(|(_, _, most)| length > most) {
            best = Some((from, to, length));
        }
    }
    best.map(|(from, to, _)| (from, to)).or(unended)
}

/// Parts `from..to` as HTML of at most `max` bytes: inside the elements that
/// stood around them, and with every one of those closed.
fn write_parts(parts: &[Part<'_>], from: usize, to: usize, max: usize) -> String {
    let mut open: Vec<(&str, &str)> = Vec::new();
    for part in &parts[..from] {
        match part {
            Part::Open(name, tag) => open.push((name, tag)),
            Part::Close(_) => {
                open.pop();
            }
            _ => {}
        }
    }
    let mut out: String = open.iter().map(|(_, tag)| *tag).collect();
    // Room the closing tags will need.
    let mut owed: usize = open.iter().map(|(name, _)| name.len() + 3).sum();
    for part in &parts[from..to] {
        let room = max.saturating_sub(out.len() + owed);
        match part {
            Part::Open(name, tag) => {
                if tag.len() + name.len() + 3 > room {
                    break;
                }
                out.push_str(tag);
                open.push((name, tag));
                owed += name.len() + 3;
            }
            Part::Close(name) => {
                // One whose opening lies before the cut is closed below.
                if open.last().is_some_and(|(n, _)| *n == name.as_str()) {
                    open.pop();
                    owed -= name.len() + 3;
                    out.push_str(&format!("</{name}>"));
                }
            }
            Part::Void(name) => {
                if name.len() + 2 > room {
                    break;
                }
                out.push_str(&format!("<{name}>"));
            }
            Part::Text(text) => {
                let (lead, text) = match text.strip_prefix('<') {
                    Some(rest) => ("&lt;", rest),
                    None => ("", *text),
                };
                if lead.len() + text.len() <= room {
                    out.push_str(lead);
                    out.push_str(text);
                    continue;
                }
                let mut end = room.saturating_sub(lead.len()).min(text.len());
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                // Not through the middle of an entity.
                if let Some(at) = text[..end].rfind('&')
                    && !text[at..end].contains(';')
                {
                    end = at;
                }
                if lead.len() <= room {
                    out.push_str(lead);
                    out.push_str(&text[..end]);
                }
                break;
            }
        }
    }
    for (name, _) in open.iter().rev() {
        out.push_str(&format!("</{name}>"));
    }
    out
}

/// A report's Management's Discussion and Analysis, from its heading to the
/// next item's. `None` when it cannot be found. `annual` says which items
/// follow it.
pub fn management_discussion(html: &str, annual: bool) -> Option<String> {
    let page = read_page(html);
    let (from, to) = find_discussion(&page.lines, annual)?;
    let start = page.lines[from].start;
    let end = page.lines.get(to).map_or(page.parts.len(), |l| l.start);
    Some(write_parts(&page.parts, start, end.max(start), MAX_CONTENT_BYTES))
}

/// The head of a page too long to keep whole.
fn shortened(html: &str) -> String {
    let page = read_page(html);
    write_parts(&page.parts, 0, page.parts.len(), MAX_CONTENT_BYTES)
}

// ── The source ───────────────────────────────────────────────────────────

/// Bring the Feed into line with which stocks are followed: make the source
/// when the first is followed, and fetch at once for one just followed.
/// Called after any change to a stock; does nothing when nothing changed.
///
/// When none is followed any more the source and its stories stay; it simply
/// finds nothing new.
pub async fn sync_source(svc: &Arc<Service>) -> CommandResult<()> {
    let vault = svc.require_unlocked()?;
    let now = svc.now();
    let due = blocking({
        let vault = vault.clone();
        move || {
            if !vault.supports_news() || !vault.is_writable() {
                return Ok(None);
            }
            let followed: HashSet<StockId> =
                vault.stocks()?.into_iter().filter(|s| s.follow_earnings).map(|s| s.id).collect();
            let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
            // One unfollowed is new again if it is followed again.
            asked.retain(|id| followed.contains(id));
            if followed.is_empty() {
                return Ok(None);
            }
            let existing =
                vault.news_sources()?.into_iter().find(|s| matches!(s.kind, SourceKind::Earnings));
            let created = existing.is_none();
            let source = match existing {
                Some(source) => source,
                None => {
                    let mut source = NewsSource::new(SourceKind::Earnings, TITLE);
                    source.images = false;
                    source.retention =
                        Some(Retention { read_days: KEPT_DAYS, unread_days: KEPT_DAYS });
                    source.automation.summarize = Some(true);
                    vault.save_news_source(&source)?;
                    source
                }
            };
            if source.paused || (!created && followed.is_subset(&asked)) {
                return Ok(None);
            }
            asked.extend(followed);
            // So the refresher does not take the same turn beside this one.
            let mut state =
                vault.news_fetch_state(source.id)?.unwrap_or_else(|| FetchState::new(source.id));
            state.next_at = now + SignedDuration::from_hours(6);
            vault.save_news_fetch_state(&state)?;
            Ok(Some((source.id, created)))
        }
    })
    .await?;
    let Some((id, created)) = due else { return Ok(()) };
    if created {
        svc.events().changed(Change::new(Kind::NewsSource, Op::Created));
    }
    // Not waited for: saving a stock should not take as long as the SEC does.
    spawn_turn(svc, vault, id);
    Ok(())
}

/// Take a turn now, if there is a source to take one: for when something the
/// SEC asks of us changed. A paused source is left alone.
pub async fn ask_again(svc: &Arc<Service>) -> CommandResult<()> {
    let vault = svc.require_unlocked()?;
    let source = {
        let vault = vault.clone();
        blocking(move || {
            if !vault.supports_news() || !vault.is_writable() {
                return Ok(None);
            }
            Ok(vault
                .news_sources()?
                .into_iter()
                .find(|s| matches!(s.kind, SourceKind::Earnings) && !s.paused))
        })
        .await?
    };
    if let Some(source) = source {
        spawn_turn(svc, vault, source.id);
    }
    Ok(())
}

/// Give the source its turn without the caller waiting for the SEC.
fn spawn_turn(svc: &Arc<Service>, vault: Arc<Vault>, id: NewsSourceId) {
    let svc = svc.clone();
    tokio::spawn(async move {
        let report = refresh::refresh_source(&svc, &vault, id).await;
        if report.inserted > 0 {
            svc.events().changed(Change::new(Kind::Story, Op::Created));
        }
        svc.events().changed(Change::new(Kind::NewsSource, Op::Updated));
    });
}
