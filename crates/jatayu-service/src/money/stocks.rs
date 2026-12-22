//! Keeping prices current, and saying when one crosses an alert.
//!
//! # A stock's turn
//!
//! One request to the provider at a time, whether the loop or a person asked:
//! each stock's turn holds [`Runtime::turn`] from reading what is stored to
//! storing what came back, and looks again at whether it is still wanted once
//! it has it, so "Update prices" pressed during a pass fetches nothing twice.
//! The turn is per stock, not per pass, so neither waits for the other's
//! whole list.
//!
//! - The first fetch is [`FULL_DAYS`] days; after that [`SHORT_DAYS`], merged
//!   by day. A close that differs by more than 1% from the one stored for the
//!   same day means a split, and the whole history is fetched again.
//! - At most [`PER_MINUTE`] requests a minute and [`PER_DAY`] a day, counted
//!   in memory: the free plan allows eight and eight hundred.
//! - A stock is due six hours after a success; after a failure, 15 minutes
//!   doubling to a day; a symbol the provider does not know, a day.
//! - A bad key stops the pass, and is said once an unlock.
//!
//! What is read before a request is read again before the answer is stored: a
//! stock deleted, or changed to another symbol, while its price was on the
//! way gets nothing.
//!
//! Nothing logged here names more than a stock's id.

use super::prices::{self, Api, PriceError, Series};
use crate::ctx::Scope;
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Level, Notification, Op};
use crate::service::{Service, blocking};
use crate::supervisor::{Outcome, TaskResult};
use jatayu_core::Vault;
use jatayu_core::id::StockId;
use jatayu_core::money::stocks::{DayPrice, PricesKey, Stock, StockPrices};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

/// How long "Update prices" is waited for. A long list takes many minutes at
/// the free plan's pace: the rest go on after the answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// How often a pass still going says what it has stored so far.
const SAY_EVERY: Duration = Duration::from_secs(20);

/// The supervisor key of the one task.
pub const TASK_KEY: &str = "stocks";

/// Requests a minute, one under the free plan's, which leaves one for a
/// symbol search.
const PER_MINUTE: usize = 7;
/// Requests a day, under the free plan's eight hundred.
const PER_DAY: u32 = 700;
/// What a first fetch asks for: a little over five years of trading days.
const FULL_DAYS: u32 = 1_300;
/// What every fetch after it asks for.
const SHORT_DAYS: u32 = 30;
/// Stored closes older than this many days may not meet a short fetch, so the
/// whole history is asked for instead.
const STALE_DAYS: i64 = 40;
/// How many times one request waits out "too often" before the pass gives up.
const MINUTE_WAITS: u32 = 2;

const SUCCESS_INTERVAL: SignedDuration = SignedDuration::from_hours(6);
const UNKNOWN_INTERVAL: SignedDuration = SignedDuration::from_hours(24);
const BACKOFF_FIRST_MINUTES: i64 = 15;
const BACKOFF_MOST_MINUTES: i64 = 24 * 60;

const LONGEST_SLEEP: Duration = Duration::from_secs(30 * 60);
const SHORTEST_SLEEP: Duration = Duration::from_secs(60);

const BAD_KEY: &str = "The price provider did not accept the key.";

/// How fast the provider is asked. A field rather than the constants, so a
/// test need not wait a real minute.
struct Limits {
    per_minute: usize,
    minute: Duration,
    per_day: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self { per_minute: PER_MINUTE, minute: Duration::from_secs(60), per_day: PER_DAY }
    }
}

#[derive(Default)]
struct Pace {
    limits: Limits,
    /// When the requests of the last minute were made.
    recent: VecDeque<Instant>,
    /// The UTC day `used` counts, and how many it counts.
    day: Option<Date>,
    used: u32,
    /// The day the provider said was used up.
    spent: Option<Date>,
    /// Nothing is asked before this: the provider said "too often".
    hold: Option<Instant>,
}

/// This session's state for prices. Part of [`super::MoneyRuntime`].
#[derive(Default)]
pub(crate) struct Runtime {
    /// One request at a time.
    turn: tokio::sync::Mutex<()>,
    wake: tokio::sync::Notify,
    pace: Mutex<Pace>,
    /// The key was refused; the loop leaves it until something changes.
    bad_key: AtomicBool,
    told_bad_key: AtomicBool,
}

impl Runtime {
    /// The vault locked or closed. The counts stay: the provider's limits do
    /// not start again because a screen locked.
    pub(crate) fn on_lock(&self) {
        self.bad_key.store(false, Ordering::SeqCst);
        self.told_bad_key.store(false, Ordering::SeqCst);
    }

    fn pace(&self) -> MutexGuard<'_, Pace> {
        self.pace.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Wait until one more request may be made, and count it. False when
    /// there are no more today.
    async fn slot(&self, today: Date) -> bool {
        loop {
            let wait = {
                let mut pace = self.pace();
                if pace.day != Some(today) {
                    pace.day = Some(today);
                    pace.used = 0;
                }
                if pace.spent == Some(today) || pace.used >= pace.limits.per_day {
                    return false;
                }
                let now = Instant::now();
                let minute = pace.limits.minute;
                while pace.recent.front().is_some_and(|at| now.duration_since(*at) >= minute) {
                    pace.recent.pop_front();
                }
                match (pace.hold.filter(|until| *until > now), pace.recent.front().copied()) {
                    (Some(until), _) => until - now,
                    (None, Some(first)) if pace.recent.len() >= pace.limits.per_minute => {
                        (first + minute) - now
                    }
                    _ => {
                        pace.recent.push_back(now);
                        pace.used += 1;
                        return true;
                    }
                }
            };
            tokio::time::sleep(wait).await;
        }
    }

    fn too_often(&self) {
        let mut pace = self.pace();
        pace.hold = Some(Instant::now() + pace.limits.minute);
    }

    fn used_up(&self, today: Date) {
        self.pace().spent = Some(today);
    }
}

/// Why a pass ended before its list did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// The vault locked, closed or changed, or may not be written.
    Gone,
    NoKey,
    BadKey,
    /// The day's requests are used up.
    Today,
    /// Told "too often" again and again.
    Busy,
}

/// What one stock's turn did.
enum Step {
    Skipped,
    Stored,
    /// Why, after it was stored against the stock.
    Failed(String),
    Stop(Stop),
}

/// What a pass came to.
#[derive(Default)]
struct Done {
    /// Stocks that got prices, and whether anything at all was written.
    priced: u32,
    wrote: bool,
    failed: Option<String>,
    stop: Option<Stop>,
}

/// Start the loop if it is not already running, on every unlock.
pub fn ensure_task(svc: &Arc<Service>, vault: &Arc<Vault>) {
    if !vault.supports_money() {
        return;
    }
    // Looks the vault up each time it starts rather than keeping one, as
    // `money::ensure_task` does.
    let svc_for_task = svc.clone();
    svc.supervisor().ensure(TASK_KEY, move |stop| {
        let svc = svc_for_task.clone();
        Box::pin(async move {
            match svc.get() {
                Some(vault) if vault.supports_money() => run(svc, vault, stop).await,
                _ => Ok(Outcome::Done),
            }
        })
    });
}

/// Have the loop look now rather than when it next would: a stock was
/// added, or a key was.
pub fn wake(svc: &Service) {
    let runtime = &svc.money.stocks;
    runtime.bad_key.store(false, Ordering::SeqCst);
    runtime.wake.notify_one();
}

/// Fetch these stocks now -- every one when empty -- and answer when done, or
/// after [`ANSWER_WITHIN`] with the rest still coming. What the "Update
/// prices" button does.
pub async fn refresh_now(svc: &Arc<Service>, only: Vec<StockId>) -> CommandResult<()> {
    let svc = svc.clone();
    let work = tokio::spawn(async move { refresh_from(&svc, &Api::Real, only).await });
    answer_within(work, ANSWER_WITHIN).await
}

/// What `work` came to, or that it is going well if it is not done in time.
async fn answer_within(
    work: tokio::task::JoinHandle<CommandResult<()>>,
    most: Duration,
) -> CommandResult<()> {
    match tokio::time::timeout(most, work).await {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => Err(CommandError::new(codes::INTERNAL, e.to_string())),
        Err(_) => Ok(()),
    }
}

async fn refresh_from(svc: &Arc<Service>, api: &Api, only: Vec<StockId>) -> CommandResult<()> {
    let vault = svc.require_unlocked()?;
    if !vault.is_writable() {
        return Err(CommandError::new(
            codes::VAULT_IN_USE,
            "Another copy of the app has this vault open, so prices are updated there.",
        ));
    }
    let configured = blocking({
        let vault = vault.clone();
        move || Ok(vault.prices_setup()?.configured)
    })
    .await?;
    if !configured {
        return Err(CommandError::new(
            codes::INVALID,
            "Add a price key in Money's settings first.",
        ));
    }
    svc.money.stocks.bad_key.store(false, Ordering::SeqCst);
    let asked = svc.now();
    let done = pass(svc, &vault, api, Some(asked), &only).await?;
    match done.stop {
        Some(Stop::BadKey) => Err(CommandError::new(
            codes::INVALID,
            "The price provider did not accept the key. Check it in Money's settings.",
        )),
        Some(Stop::Today) => Err(CommandError::new(
            codes::RATE_LIMITED,
            "The free price plan is used up for today. Prices will update tomorrow.",
        )),
        Some(Stop::Busy) => Err(CommandError::new(
            codes::RATE_LIMITED,
            "The price provider was asked too often. Try again in a few minutes.",
        )),
        _ => match done.failed {
            // Nothing at all arrived, so the button did nothing: say why.
            Some(why) if done.priced == 0 => Err(CommandError::new(codes::NETWORK, why)),
            _ => Ok(()),
        },
    }
}

/// The supervised loop. Returns when `stop` turns `true`.
async fn run(svc: Arc<Service>, vault: Arc<Vault>, mut stop: watch::Receiver<bool>) -> TaskResult {
    loop {
        if *stop.borrow() {
            return Ok(Outcome::Done);
        }
        // Raced with the signal, so a provider that has stopped answering, or
        // a wait for the minute's limit, does not hold up a lock.
        let sleep = tokio::select! {
            turn = turn_of_loop(&svc, &vault, &Api::Real) => match turn {
                Ok(sleep) => sleep,
                Err(e) if e.code == codes::LOCKED => LONGEST_SLEEP,
                Err(e) => return Err(e.into()),
            },
            changed = stop.changed() => {
                if changed.is_err() {
                    return Ok(Outcome::Done);
                }
                continue;
            }
        };
        tokio::select! {
            _ = tokio::time::sleep(sleep) => {}
            // A wake during the pass is kept, and ends this at once.
            _ = svc.money.stocks.wake.notified() => {}
            changed = stop.changed() => {
                if changed.is_err() {
                    return Ok(Outcome::Done);
                }
            }
        }
    }
}

/// One turn of [`run`]: every due stock, and how long to sleep.
async fn turn_of_loop(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    api: &Api,
) -> CommandResult<Duration> {
    if !vault.is_writable() || svc.money.stocks.bad_key.load(Ordering::SeqCst) {
        return Ok(LONGEST_SLEEP);
    }
    let configured = blocking({
        let vault = vault.clone();
        move || Ok(vault.prices_setup()?.configured)
    })
    .await?;
    if !configured {
        return Ok(LONGEST_SLEEP);
    }
    let done = pass(svc, vault, api, None, &[]).await?;
    if done.stop == Some(Stop::Busy) {
        return Ok(SHORTEST_SLEEP);
    }
    let next = blocking({
        let vault = vault.clone();
        move || {
            let stocks = vault.priced_stocks()?;
            Ok(stocks.into_iter().filter_map(|(_, p)| p.map(|p| p.next_at)).min())
        }
    })
    .await?;
    Ok(sleep_for(next, svc.now()))
}

/// How long to sleep for a stock due at `next`. One already due after a pass
/// is one that could not be fetched or stored, which asking again in a minute
/// would not help.
fn sleep_for(next: Option<Timestamp>, now: Timestamp) -> Duration {
    let Some(next) = next else { return LONGEST_SLEEP };
    let millis = next.as_millisecond() - now.as_millisecond();
    if millis <= 0 {
        return LONGEST_SLEEP;
    }
    Duration::from_millis(millis as u64).clamp(SHORTEST_SLEEP, LONGEST_SLEEP)
}

/// Give each stock its turn: the due ones, or with `asked` every one in
/// `only` (all, when empty) not fetched since then. Raises one change if
/// anything was written.
async fn pass(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    api: &Api,
    asked: Option<Timestamp>,
    only: &[StockId],
) -> CommandResult<Done> {
    let stocks = blocking({
        let vault = vault.clone();
        move || Ok(vault.stocks()?)
    })
    .await?;
    let mut done = Done::default();
    let mut said = Instant::now();
    for stock in stocks {
        if done.wrote && said.elapsed() >= SAY_EVERY {
            svc.events().changed(Change::new(Kind::Stock, Op::Updated));
            done.wrote = false;
            said = Instant::now();
        }
        if !only.is_empty() && !only.contains(&stock.id) {
            continue;
        }
        match one(svc, vault, api, stock.id, asked).await {
            Ok(Step::Skipped) => {}
            Ok(Step::Stored) => {
                done.priced += 1;
                done.wrote = true;
            }
            Ok(Step::Failed(why)) => {
                done.wrote = true;
                done.failed.get_or_insert(why);
            }
            Ok(Step::Stop(stop)) => {
                done.stop = Some(stop);
                done.wrote |= stop == Stop::BadKey;
                break;
            }
            Err(e) if e.code == codes::LOCKED => return Err(e),
            // One stock's record that cannot be read or written does not cost
            // the others their prices.
            Err(e) => {
                tracing::warn!(stock = %stock.id, code = %e.code, "a price could not be stored");
                done.failed.get_or_insert(e.message);
            }
        }
    }
    if done.wrote {
        svc.events().changed(Change::new(Kind::Stock, Op::Updated));
    }
    Ok(done)
}

/// May a request still be made for this vault? A locked or replaced one sends
/// nothing more.
fn live(svc: &Service, vault: &Arc<Vault>) -> bool {
    vault.is_unlocked()
        && vault.is_writable()
        && svc.get().is_some_and(|open| Arc::ptr_eq(&open, vault))
}

/// One stock's turn.
async fn one(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    api: &Api,
    id: StockId,
    asked: Option<Timestamp>,
) -> CommandResult<Step> {
    let runtime = &svc.money.stocks;
    let _turn = runtime.turn.lock().await;
    if !live(svc, vault) {
        return Ok(Step::Stop(Stop::Gone));
    }
    // Read only now the turn is held: the request ahead in the queue may have
    // been for this stock.
    let now = svc.now();
    let loaded = blocking({
        let vault = vault.clone();
        move || {
            let Some(stock) = vault.stocks()?.into_iter().find(|s| s.id == id) else {
                return Ok(None);
            };
            let prices = vault.stock_prices(id)?;
            let wanted = match (&prices, asked) {
                (None, _) => true,
                (Some(p), None) => p.next_at <= now,
                (Some(p), Some(asked)) => p.fetched_at.is_none_or(|at| at < asked),
            };
            if !wanted {
                return Ok(None);
            }
            let key = vault.prices_access()?;
            Ok(Some((stock, prices, key)))
        }
    })
    .await?;
    let Some((stock, prices, key)) = loaded else { return Ok(Step::Skipped) };
    let Some(key) = key else { return Ok(Step::Stop(Stop::NoKey)) };

    let old = prices.map(|p| p.closes).unwrap_or_default();
    let today = now.to_zoned(jiff::tz::TimeZone::UTC).date();
    let stale = old.last().is_none_or(|last| {
        today.duration_since(last.day) > SignedDuration::from_hours(24 * STALE_DAYS)
    });
    let days = if stale { FULL_DAYS } else { SHORT_DAYS };
    let mut answer = match daily(svc, vault, api, &key, &stock, days).await {
        Ok(answer) => answer,
        Err(stop) => return Ok(Step::Stop(stop)),
    };
    if !stale && answer.as_ref().is_ok_and(|series| needs_whole(&old, &series.closes)) {
        answer = match daily(svc, vault, api, &key, &stock, FULL_DAYS).await {
            Ok(answer) => answer,
            Err(stop) => return Ok(Step::Stop(stop)),
        };
        // The whole history replaces what was stored; merging it in would
        // keep the closes from before the split.
        if let Ok(series) = answer {
            return keep(svc, vault, api, &key, stock, series, true).await;
        }
    }
    match answer {
        Ok(series) => keep(svc, vault, api, &key, stock, series, stale).await,
        Err(PriceError::BadKey) => {
            refused(svc, vault, stock).await?;
            Ok(Step::Stop(Stop::BadKey))
        }
        Err(PriceError::Unknown(why)) => {
            failed(svc, vault, stock, why, Some(UNKNOWN_INTERVAL)).await
        }
        Err(PriceError::Failed(why)) => failed(svc, vault, stock, why, None).await,
        // `daily` waits these out or stops.
        Err(PriceError::TooMany { .. }) => Ok(Step::Stop(Stop::Busy)),
    }
}

/// One paced request for `stock`'s closes, waiting out "too often".
async fn daily(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    api: &Api,
    key: &PricesKey,
    stock: &Stock,
    days: u32,
) -> Result<Result<Series, PriceError>, Stop> {
    let runtime = &svc.money.stocks;
    let mut waits = 0;
    loop {
        let today = svc.now().to_zoned(jiff::tz::TimeZone::UTC).date();
        if !runtime.slot(today).await {
            return Err(Stop::Today);
        }
        // Looked at after the wait, which may have been most of a minute.
        if !live(svc, vault) {
            return Err(Stop::Gone);
        }
        match prices::daily_at(api, key, &stock.symbol, &stock.exchange, days).await {
            Err(PriceError::TooMany { today: true }) => {
                runtime.used_up(today);
                return Err(Stop::Today);
            }
            Err(PriceError::TooMany { today: false }) => {
                runtime.too_often();
                waits += 1;
                if waits > MINUTE_WAITS {
                    return Err(Stop::Busy);
                }
            }
            answer => return Ok(answer),
        }
    }
}

/// Does a short fetch show that the stored history can no longer be added to?
/// It does when the two do not meet, or a day they share moved by more than
/// 1%, which is a split. The newest stored day is left out: it may have been
/// taken while the market was open.
fn needs_whole(old: &[DayPrice], new: &[DayPrice]) -> bool {
    let (Some(newest), Some(first)) = (old.last(), new.first()) else { return false };
    if first.day > newest.day {
        return true;
    }
    new.iter().filter(|n| n.day < newest.day).any(|n| {
        old.binary_search_by_key(&n.day, |c| c.day).is_ok_and(|i| {
            let was = i128::from(old[i].close);
            (was - i128::from(n.close)).abs() * 100 > was
        })
    })
}

/// `new` over `old` by day, oldest first, no longer than a first fetch.
fn merged(old: &[DayPrice], new: &[DayPrice]) -> Vec<DayPrice> {
    let days: BTreeMap<Date, i64> = old.iter().chain(new).map(|c| (c.day, c.close)).collect();
    let skip = days.len().saturating_sub(FULL_DAYS as usize);
    days.into_iter().skip(skip).map(|(day, close)| DayPrice { day, close }).collect()
}

/// The stored stock, if it is still the one that was asked about: not
/// deleted, and not changed to another symbol or exchange meanwhile.
fn still(vault: &Vault, asked: &Stock) -> jatayu_core::Result<Option<Stock>> {
    Ok(vault
        .stocks()?
        .into_iter()
        .find(|s| s.id == asked.id && s.symbol == asked.symbol && s.exchange == asked.exchange))
}

/// Store a series, fill what the stock did not yet say about itself, and say
/// any alert the newest price has reached.
async fn keep(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    api: &Api,
    key: &PricesKey,
    stock: Stock,
    series: Series,
    replace: bool,
) -> CommandResult<Step> {
    let name = if stock.name.is_empty() {
        name_of(svc, vault, api, key, &stock, &series.exchange).await
    } else {
        None
    };
    let now = svc.now();
    // One step on the blocking pool, so that an alert noted as told is also
    // said, even if the loop is stopped meanwhile.
    let svc = svc.clone();
    let vault = vault.clone();
    blocking(move || {
        let Some(mut current) = still(&vault, &stock)? else { return Ok(Step::Skipped) };
        let unfilled = current.currency.is_empty()
            || (current.exchange.is_empty() && !series.exchange.is_empty())
            || (current.name.is_empty() && name.is_some());
        // Somebody may have typed another currency than the prices are in.
        // What they paid and their alerts were in that one.
        let was = Some(current.currency.clone())
            .filter(|c| !c.is_empty() && !series.currency.is_empty() && *c != series.currency);
        let lost = was.is_some()
            && (current.cost.is_some()
                || current.alert_above.is_some()
                || current.alert_below.is_some());
        if unfilled || was.is_some() {
            current = vault.update_stock_book(|book| {
                // An exchange is filled in only where it would not make two
                // stocks the same one.
                let taken = book.stocks.iter().any(|s| {
                    s.id != stock.id && s.symbol == stock.symbol && s.exchange == series.exchange
                });
                let Some(s) = book.stocks.iter_mut().find(|s| s.id == stock.id) else {
                    return Ok(current.clone());
                };
                if was.is_some() {
                    s.cost = None;
                    s.alert_above = None;
                    s.alert_below = None;
                }
                if s.currency.is_empty() || was.is_some() {
                    s.currency.clone_from(&series.currency);
                }
                if s.exchange.is_empty() && !taken {
                    s.exchange.clone_from(&series.exchange);
                }
                if s.name.is_empty()
                    && let Some(name) = &name
                {
                    s.name.clone_from(name);
                }
                Ok(s.clone())
            })?;
        }
        // Read again here: changing an alert clears what was told.
        let mut prices =
            vault.stock_prices(current.id)?.unwrap_or_else(|| StockPrices::new(current.id));
        let old = if replace { &[][..] } else { &prices.closes[..] };
        prices.closes = merged(old, &series.closes);
        prices.fetched_at = Some(now);
        prices.last_error = None;
        prices.failures = 0;
        prices.next_at = now + SUCCESS_INTERVAL;
        let mut notices = alerts(&current, &mut prices);
        if let Some(was) = was.filter(|_| lost) {
            notices.push(recount(&current, &was));
        }
        vault.save_stock_prices(&prices)?;
        for notice in notices {
            svc.events().notify(notice);
        }
        Ok(Step::Stored)
    })
    .await
}

/// Said when a stock turns out to be priced in another currency than `was`,
/// so that what was typed in that one has been taken off it.
fn recount(stock: &Stock, was: &str) -> Notification {
    let (title, now) = (stock.title(), &stock.currency);
    Notification::new(Level::Info, format!("{title} is priced in {now}, not {was}"))
        .body(format!(
            "What you paid and your price alerts were in {was}, so they were taken off. \
             Add them again in {now}."
        ))
        .key(format!("money:stock:{}:currency", stock.id))
        .domain(Scope::Money)
        .for_user()
}

/// The company's name, from a search for the same symbol on the same
/// exchange. One more request, and nothing is lost if it fails.
async fn name_of(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    api: &Api,
    key: &PricesKey,
    stock: &Stock,
    exchange: &str,
) -> Option<String> {
    let today = svc.now().to_zoned(jiff::tz::TimeZone::UTC).date();
    if !svc.money.stocks.slot(today).await || !live(svc, vault) {
        return None;
    }
    let exchange = if stock.exchange.is_empty() { exchange } else { &stock.exchange };
    let found = prices::search_at(api, Some(key), &stock.symbol).await.ok()?;
    found
        .into_iter()
        .find(|m| m.symbol.eq_ignore_ascii_case(&stock.symbol) && m.exchange == exchange)
        .map(|m| m.name)
        .filter(|name| !name.is_empty())
}

/// The notices the newest price earns, noting each as told. A side whose
/// price has come back across is forgotten, so the next crossing is news.
fn alerts(stock: &Stock, prices: &mut StockPrices) -> Vec<Notification> {
    let Some(last) = prices.last() else { return Vec::new() };
    let price = price_text(last.close, &stock.currency);
    let mut notices = Vec::new();
    let mut side = |alert: Option<i64>, told: &mut Option<i64>, above: bool| {
        let reached = alert.filter(|a| if above { last.close >= *a } else { last.close <= *a });
        if let Some(alert) = reached
            && *told != Some(alert)
        {
            let level = price_text(alert, &stock.currency);
            let (verb, edge, way) =
                if above { ("reached", "above", "above") } else { ("fell to", "below", "below") };
            notices.push(
                Notification::new(Level::Info, format!("{} {verb} {level}", stock.title()))
                    .body(format!("Now {price}. You asked to hear at {level} or {edge}."))
                    .key(format!("money:stock:{}:{way}", stock.id))
                    .domain(Scope::Money)
                    .for_user(),
            );
        }
        *told = reached;
    };
    side(stock.alert_above, &mut prices.told_above, true);
    side(stock.alert_below, &mut prices.told_below, false);
    notices
}

/// A price in ten-thousandths, as a person writes it: no places when whole,
/// otherwise at least two.
fn price_text(price: i64, currency: &str) -> String {
    let (whole, fraction) = (price / 10_000, price % 10_000);
    let number = if fraction == 0 {
        whole.to_string()
    } else {
        let mut places = format!("{fraction:04}");
        while places.len() > 2 && places.ends_with('0') {
            places.pop();
        }
        format!("{whole}.{places}")
    };
    super::with_currency(&number, currency)
}

/// Record a failure against the stock: its words, and when to try again.
async fn failed(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    stock: Stock,
    why: String,
    wait: Option<SignedDuration>,
) -> CommandResult<Step> {
    tracing::info!(stock = %stock.id, "a price could not be fetched");
    let now = svc.now();
    let vault = vault.clone();
    blocking(move || {
        if still(&vault, &stock)?.is_none() {
            return Ok(Step::Skipped);
        }
        let mut prices =
            vault.stock_prices(stock.id)?.unwrap_or_else(|| StockPrices::new(stock.id));
        prices.next_at = now + wait.unwrap_or_else(|| backoff(prices.failures));
        prices.failures = prices.failures.saturating_add(1);
        prices.last_error = Some(why.clone());
        vault.save_stock_prices(&prices)?;
        Ok(Step::Failed(why))
    })
    .await
}

fn backoff(failures_before: u32) -> SignedDuration {
    let minutes = BACKOFF_FIRST_MINUTES.saturating_mul(1i64 << failures_before.min(16));
    SignedDuration::from_mins(minutes.min(BACKOFF_MOST_MINUTES))
}

/// The key was refused: leave it alone until something changes, say so beside
/// the stock, and tell the person once an unlock.
async fn refused(svc: &Arc<Service>, vault: &Arc<Vault>, stock: Stock) -> CommandResult<()> {
    let runtime = &svc.money.stocks;
    runtime.bad_key.store(true, Ordering::SeqCst);
    if !runtime.told_bad_key.swap(true, Ordering::SeqCst) {
        svc.events().notify(
            Notification::warning("Stock prices are not updating")
                .body("The price provider did not accept your key. Check it in Money's settings.")
                .key("money:prices-key")
                .domain(Scope::Money)
                .for_user(),
        );
    }
    let vault = vault.clone();
    blocking(move || {
        if still(&vault, &stock)?.is_none() {
            return Ok(());
        }
        // Not a failure of the stock's, so no backoff: a new key is tried at
        // once.
        let mut prices =
            vault.stock_prices(stock.id)?.unwrap_or_else(|| StockPrices::new(stock.id));
        prices.last_error = Some(BAD_KEY.to_string());
        vault.save_stock_prices(&prices)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventSink;
    use crate::money::plaid::fake::test_vault;
    use axum::Json;
    use axum::http::{HeaderMap, Uri, header};
    use axum::response::{IntoResponse, Response};
    use jatayu_core::money::stocks::StockInput;
    use serde_json::{Value, json};

    const KEY: &str = "prices-key-0123456789abcdef";

    /// One request the fake was sent.
    #[derive(Clone)]
    struct Seen {
        path: String,
        query: String,
        authorization: String,
    }

    struct Fake {
        api: Api,
        seen: Arc<Mutex<Vec<Seen>>>,
    }

    impl Fake {
        fn seen(&self) -> Vec<Seen> {
            self.seen.lock().unwrap().clone()
        }
    }

    async fn serve(script: impl Fn(&str, &str) -> Value + Send + Sync + 'static) -> Fake {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let script = Arc::new(script);
        let recorder = seen.clone();
        let app = axum::Router::new().fallback(move |uri: Uri, headers: HeaderMap| {
            let seen = recorder.clone();
            let script = script.clone();
            async move {
                let path = uri.path().to_string();
                let query = uri.query().unwrap_or_default().to_string();
                let authorization = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_string();
                let answer = script(&path, &query);
                seen.lock().unwrap().push(Seen { path, query, authorization });
                let response: Response = Json(answer).into_response();
                response
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        Fake { api: Api::with_base(format!("http://127.0.0.1:{port}")), seen }
    }

    #[derive(Default)]
    struct Heard {
        notices: Mutex<Vec<Notification>>,
        changes: Mutex<Vec<Change>>,
    }

    impl EventSink for Heard {
        fn notify(&self, notification: Notification) {
            self.notices.lock().unwrap().push(notification);
        }
        fn changed(&self, change: Change) {
            self.changes.lock().unwrap().push(change);
        }
    }

    impl Heard {
        fn titles(&self) -> Vec<String> {
            self.notices.lock().unwrap().iter().map(|n| n.title.clone()).collect()
        }
    }

    /// The last `n` days up to today, each at `price`.
    fn series(n: i64, price: &str) -> Value {
        let today = Timestamp::now().to_zoned(jiff::tz::TimeZone::UTC).date();
        let values: Vec<Value> = (0..n)
            .map(|back| {
                let day = today.saturating_sub(SignedDuration::from_hours(24 * back));
                json!({ "datetime": day.to_string(), "close": price })
            })
            .collect();
        json!({
            "meta": { "currency": "USD", "mic_code": "XNGS" },
            "values": values,
            "status": "ok"
        })
    }

    fn found() -> Value {
        json!({ "data": [
            { "symbol": "AAPL", "instrument_name": "Apple Inc.", "mic_code": "XNGS",
              "currency": "USD" }
        ], "status": "ok" })
    }

    fn refusal(code: u16, message: &str) -> Value {
        json!({ "code": code, "message": message, "status": "error" })
    }

    fn setup() -> (Arc<Service>, Arc<Vault>, Arc<Heard>, tempfile::TempDir) {
        let (svc, vault, dir) = test_vault();
        let heard = Arc::new(Heard::default());
        svc.set_events(heard.clone());
        vault.set_prices_key(KEY).unwrap();
        (svc, vault, heard, dir)
    }

    fn add(vault: &Vault, symbol: &str) -> Stock {
        vault.put_stock(&StockInput { symbol: symbol.into(), ..StockInput::default() }).unwrap()
    }

    #[tokio::test]
    async fn a_first_fetch_is_long_later_ones_short_and_the_key_stays_in_its_header() {
        let fake = serve(|path, _| match path {
            "/symbol_search" => found(),
            _ => series(5, "100.00"),
        })
        .await;
        let (svc, vault, heard, _dir) = setup();
        let stock = add(&vault, "AAPL");

        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();
        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();

        let seen = fake.seen();
        let series: Vec<&Seen> = seen.iter().filter(|s| s.path == "/time_series").collect();
        assert_eq!(series.len(), 2);
        assert!(series[0].query.contains("outputsize=1300"));
        assert!(series[1].query.contains("outputsize=30"));
        for request in &seen {
            assert_eq!(request.authorization, format!("apikey {KEY}"));
            assert!(!request.query.contains(KEY));
        }
        let stored = vault.stock(stock.id).unwrap();
        assert_eq!(
            (stored.name.as_str(), stored.exchange.as_str(), stored.currency.as_str()),
            ("Apple Inc.", "XNGS", "USD")
        );
        assert_eq!(vault.stock_prices(stock.id).unwrap().unwrap().closes.len(), 5);
        assert_eq!(heard.changes.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_split_fetches_the_whole_history_again() {
        let split = Arc::new(AtomicBool::new(false));
        let after = split.clone();
        let fake = serve(move |path, _| match path {
            "/symbol_search" => found(),
            _ if after.load(Ordering::SeqCst) => series(5, "25.00"),
            _ => series(5, "100.00"),
        })
        .await;
        let (svc, vault, _heard, _dir) = setup();
        let stock = add(&vault, "AAPL");

        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();
        split.store(true, Ordering::SeqCst);
        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();

        let asked: Vec<String> =
            fake.seen().into_iter().filter(|s| s.path == "/time_series").map(|s| s.query).collect();
        assert_eq!(asked.len(), 3);
        assert!(asked[2].contains("outputsize=1300"));
        let closes = vault.stock_prices(stock.id).unwrap().unwrap().closes;
        assert!(closes.iter().all(|c| c.close == 250_000));
    }

    #[tokio::test]
    async fn an_alert_already_past_is_said_once() {
        let fake = serve(|path, _| match path {
            "/symbol_search" => found(),
            _ => series(3, "352.10"),
        })
        .await;
        let (svc, vault, heard, _dir) = setup();
        vault
            .put_stock(&StockInput {
                symbol: "AAPL".into(),
                alert_above: Some(3_500_000),
                ..StockInput::default()
            })
            .unwrap();

        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();
        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();

        assert_eq!(heard.titles(), vec!["Apple Inc. reached $350"]);
    }

    #[tokio::test]
    async fn a_currency_typed_wrong_is_put_right_and_what_was_in_it_taken_off() {
        let fake = serve(|path, _| match path {
            "/symbol_search" => found(),
            _ => series(3, "352.10"),
        })
        .await;
        let (svc, vault, heard, _dir) = setup();
        let stock = vault
            .put_stock(&StockInput {
                symbol: "AAPL".into(),
                currency: "EUR".into(),
                shares: Some(2_000_000),
                cost: Some(50_000),
                alert_above: Some(3_500_000),
                ..StockInput::default()
            })
            .unwrap();

        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();
        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();

        let stored = vault.stock(stock.id).unwrap();
        assert_eq!((stored.currency.as_str(), stored.shares), ("USD", Some(2_000_000)));
        assert_eq!((stored.cost, stored.alert_above), (None, None));
        assert_eq!(heard.titles(), vec!["Apple Inc. is priced in USD, not EUR"]);
    }

    #[tokio::test]
    async fn a_long_update_is_answered_before_it_is_done() {
        let most = Duration::from_millis(20);
        let slow = tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(())
        });
        answer_within(slow, most).await.unwrap();
        let refused = tokio::spawn(async { Err(CommandError::new(codes::INVALID, "no key")) });
        let error = answer_within(refused, Duration::from_secs(30)).await.unwrap_err();
        assert_eq!(error.code, codes::INVALID);
    }

    #[tokio::test]
    async fn a_refused_key_stops_the_pass_and_is_said_once() {
        let fake = serve(|_, _| refusal(401, "bad apikey")).await;
        let (svc, vault, heard, _dir) = setup();
        add(&vault, "AAPL");
        add(&vault, "MSFT");

        for _ in 0..2 {
            let error = refresh_from(&svc, &fake.api, Vec::new()).await.unwrap_err();
            assert_eq!(error.code, codes::INVALID);
            assert!(!error.message.contains(KEY));
        }

        assert_eq!(fake.seen().len(), 2, "one request a pass");
        assert_eq!(heard.titles().len(), 1);
    }

    #[tokio::test]
    async fn an_unknown_symbol_waits_a_day_and_the_others_are_still_priced() {
        let fake = serve(|path, query| match path {
            "/symbol_search" => found(),
            _ if query.contains("symbol=NOPE") => refusal(404, "not found"),
            _ => series(3, "10"),
        })
        .await;
        let (svc, vault, _heard, _dir) = setup();
        let nope = add(&vault, "NOPE");
        let apple = add(&vault, "AAPL");

        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap();

        let prices = vault.stock_prices(nope.id).unwrap().unwrap();
        assert!(prices.last_error.is_some());
        assert!(prices.next_at.duration_since(svc.now()) > SignedDuration::from_hours(23));
        assert!(!vault.stock_prices(apple.id).unwrap().unwrap().closes.is_empty());
    }

    #[tokio::test]
    async fn requests_are_spaced_and_a_used_up_day_stops_them() {
        let fake = serve(|_, _| refusal(429, "out of API credits for the day")).await;
        let (svc, vault, _heard, _dir) = setup();
        add(&vault, "AAPL");
        add(&vault, "MSFT");

        let error = refresh_from(&svc, &fake.api, Vec::new()).await.unwrap_err();
        assert_eq!(error.code, codes::RATE_LIMITED);
        refresh_from(&svc, &fake.api, Vec::new()).await.unwrap_err();
        assert_eq!(fake.seen().len(), 1);

        let runtime = Runtime::default();
        runtime.pace().limits =
            Limits { per_minute: 2, minute: Duration::from_millis(200), per_day: 3 };
        let today = jiff::civil::date(2026, 12, 21);
        let started = Instant::now();
        assert!(runtime.slot(today).await);
        assert!(runtime.slot(today).await);
        assert!(runtime.slot(today).await);
        assert!(started.elapsed() >= Duration::from_millis(200));
        assert!(!runtime.slot(today).await, "the day's three are used");
    }

    #[test]
    fn a_split_is_told_from_a_days_movement() {
        let at = |day: i8, close: i64| DayPrice { day: jiff::civil::date(2026, 12, day), close };
        let old = [at(1, 1_000), at(2, 1_000), at(3, 1_000)];
        assert!(!needs_whole(&old, &[at(2, 1_005), at(3, 1_200), at(4, 1_300)]));
        assert!(needs_whole(&old, &[at(2, 500), at(3, 500)]));
        assert!(needs_whole(&old, &[at(9, 1_000)]), "nothing in common");
        assert_eq!(merged(&old, &[at(3, 1_100), at(4, 1_200)]).len(), 4);
    }

    #[test]
    fn a_price_is_written_as_a_person_writes_it() {
        assert_eq!(price_text(3_500_000, "USD"), "$350");
        assert_eq!(price_text(3_520_100, "USD"), "$352.01");
        assert_eq!(price_text(125_000, "GBP"), "£12.50");
        assert_eq!(price_text(12_345, "SEK"), "1.2345 SEK");
    }
}
