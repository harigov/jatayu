//! Connecting, "Sync now" and the loop that gives every fetched source its
//! turn, for every [`Fetch`] connector in the registry. What a connector
//! knows about its service stays in the connector; everything here is the
//! same for all of them.
//!
//! # A turn
//!
//! [`attempt`] is one source's turn, whether the loop or a person asked:
//!
//! - **One at a time per source**: the caller holds
//!   `svc.state.health_connectors.turn(id)` for the whole of it, so "Sync
//!   now" and the loop never sign in or file at once.
//! - The connector's sealed state is read from the vault (the one door), the
//!   connector is asked with no vault lock held and only through the [`Net`]
//!   its info allows, and what it gave is written back: a changed state
//!   (a renewed session) and the readings, through `Vault::ingest_health`.
//!   Every vault call goes through [`blocking`].
//! - A changed state is sealed again whatever the fetch came to, so a session
//!   that works is kept even when what came after it failed.
//! - A failure that only the person can fix (`NeedsPerson`: a password
//!   refused, terms to accept) is noted on the source as needing them
//!   (`needs_sign_in`) and the source is left alone until they sign in again:
//!   asking again with a password that was refused is how accounts get
//!   locked.
//! - Any other failure is noted on the source and retried on a backoff: 1, 2,
//!   5, 10, 20, then 30 minutes, or what the error says if that is longer
//!   (a lockout, maintenance). An outage is said once, as a notification
//!   titled with the connector's name; a success forgets it.
//! - A success is due again after the connector's own `every_minutes`.
//!
//! # The loop
//!
//! [`run`] fetches every fetched source that is not paused, not waiting for
//! a sign-in and due, one at a time, and sleeps until the next is due: at
//! least 30 seconds, at most [`LONGEST_SLEEP`], so a source connected from
//! another window is noticed. A source whose connector this build no longer
//! has is noted once on its card and left alone. A vault that is not
//! writable fetches nothing.

use super::{
    ConnectorError, FETCH_LIMIT, Fetch, Form, Net, Registry, SIGN_IN_LIMIT, SignedIn, Tripped,
    guarded, intake,
};
use crate::ctx::Scope;
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Level, Notification, Op};
use crate::service::{Service, blocking};
use crate::supervisor::{Outcome, TaskResult};
use jatayu_core::Vault;
use jatayu_core::health::{
    Connector, ConnectorInfo, HealthConnect, HealthIngestReport, HealthSource,
};
use jatayu_core::id::HealthSourceId;
use jiff::{SignedDuration, Timestamp};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;

/// The supervisor key of the one fetcher task.
pub const TASK_KEY: &str = "health-connectors";

/// The loop's longest sleep: a source connected from another window is
/// noticed within this.
pub(crate) const LONGEST_SLEEP: Duration = Duration::from_secs(5 * 60);

/// The loop's shortest sleep.
const SHORTEST_SLEEP: Duration = Duration::from_secs(30);

/// Waits after the first, second, ... failure; the last holds.
const BACKOFF_MINUTES: [i64; 6] = [1, 2, 5, 10, 20, 30];

const NOT_FETCHED: &str = "That connection is not one Jatayu fetches.";
const PAUSED: &str = "This connection is paused; resume it to fetch.";
const NEEDS_SIGN_IN: &str = "This connection needs you to sign in again first.";
const SIGN_IN_AGAIN: &str = "This connection needs you to sign in again.";

/// What `connect_health_source` was sent, its form already checked against
/// the connector's ([`super::check_form`]).
#[derive(Debug, Clone)]
pub struct Connect {
    pub connector: Connector,
    pub form: Form,
    /// What the person picked from an earlier answer's choices.
    pub choice: Option<String>,
    /// Sign in again for this existing source instead of making a new one.
    pub source_id: Option<HealthSourceId>,
    /// The new source's name; empty is what the connector suggests, else the
    /// connector's own name.
    pub name: String,
}

/// When a source is next due and how many times in a row it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Schedule {
    pub(crate) next_due: Timestamp,
    pub(crate) failures: u32,
}

/// This session's fetching state: one lock per source, so the loop and "Sync
/// now" never sign in or file at once for the same source; when each source
/// is next due and how many times in a row it failed; which failures have
/// already been said out loud. Holds no secret.
#[derive(Default)]
pub struct ConnectorRuntime {
    turns: Mutex<HashMap<HealthSourceId, Arc<tokio::sync::Mutex<()>>>>,
    schedule: Mutex<HashMap<HealthSourceId, Schedule>>,
    said: Mutex<HashSet<HealthSourceId>>,
}

impl ConnectorRuntime {
    /// The vault locked or closed: what was due and what was said is
    /// forgotten. The turns are kept, for the reason `MoneyRuntime::on_lock`
    /// gives: a "Sync now" still answering holds one, and a fresh lock for
    /// the same source would let the two race.
    pub fn on_lock(&self) {
        self.schedule.lock().unwrap_or_else(|p| p.into_inner()).clear();
        self.said.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }

    /// Held while `id` is fetched, by the loop and by "Sync now" alike.
    pub(crate) fn turn(&self, id: HealthSourceId) -> Arc<tokio::sync::Mutex<()>> {
        self.turns.lock().unwrap_or_else(|p| p.into_inner()).entry(id).or_default().clone()
    }

    fn schedule_of(&self, id: HealthSourceId) -> Option<Schedule> {
        self.schedule.lock().unwrap_or_else(|p| p.into_inner()).get(&id).copied()
    }

    fn set(&self, id: HealthSourceId, schedule: Schedule) {
        self.schedule.lock().unwrap_or_else(|p| p.into_inner()).insert(id, schedule);
    }

    /// Due at once: no schedule at all.
    pub(crate) fn due_now(&self, id: HealthSourceId) {
        self.schedule.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
    }

    pub(crate) fn is_due(&self, id: HealthSourceId, now: Timestamp) -> bool {
        self.schedule_of(id).is_none_or(|s| s.next_due <= now)
    }

    /// `id` fetched: due again in `every`, nothing failing.
    pub(crate) fn succeeded(&self, id: HealthSourceId, now: Timestamp, every: SignedDuration) {
        self.set(id, Schedule { next_due: after(now, every), failures: 0 });
        self.said.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
    }

    /// `id` failed with `error`: one more failure and a later due time.
    /// Returns the failures so far.
    pub(crate) fn failed(&self, id: HealthSourceId, now: Timestamp, error: &ConnectorError) -> u32 {
        let failures = self.schedule_of(id).map_or(0, |s| s.failures).saturating_add(1);
        self.set(id, Schedule { next_due: after(now, backoff(failures, error)), failures });
        failures
    }

    /// Note that `id`'s outage was said. True the first time, so it is said
    /// once.
    pub(crate) fn say_once(&self, id: HealthSourceId) -> bool {
        self.said.lock().unwrap_or_else(|p| p.into_inner()).insert(id)
    }

    /// The soonest due time among `ids`, treating one with no schedule as
    /// due now.
    pub(crate) fn next_due(&self, ids: &[HealthSourceId], now: Timestamp) -> Option<Timestamp> {
        ids.iter().map(|id| self.schedule_of(*id).map_or(now, |s| s.next_due)).min()
    }
}

fn after(now: Timestamp, wait: SignedDuration) -> Timestamp {
    now.checked_add(wait).unwrap_or(now)
}

fn signed(d: Duration) -> SignedDuration {
    SignedDuration::from_secs(i64::try_from(d.as_secs()).unwrap_or(i64::MAX / 2))
}

/// How long a source is left alone after a success.
fn every(info: &ConnectorInfo) -> SignedDuration {
    SignedDuration::from_mins(i64::from(info.every_minutes.max(1)))
}

/// How long to wait after the `failures`th failure in a row (the first is 1):
/// the schedule, or what the error says, whichever is longer.
pub(crate) fn backoff(failures: u32, error: &ConnectorError) -> SignedDuration {
    let step = (failures.max(1) as usize - 1).min(BACKOFF_MINUTES.len() - 1);
    SignedDuration::from_mins(BACKOFF_MINUTES[step]).max(signed(error.wait()))
}

/// How long the loop sleeps when the next source is due at `next`.
pub(crate) fn sleep_for(next: Option<Timestamp>, now: Timestamp) -> Duration {
    let Some(next) = next else { return LONGEST_SLEEP };
    let millis = next.as_millisecond() - now.as_millisecond();
    Duration::from_millis(millis.max(0) as u64).clamp(SHORTEST_SLEEP, LONGEST_SLEEP)
}

/// The words for a fetched source whose connector is not in the registry.
fn missing_words() -> String {
    "Jatayu no longer has the connector this connection needs.".to_string()
}

/// A fetched source's connector and what it fetches with, or why it is not
/// fetched.
fn fetchable<'r>(
    source: &HealthSource,
    registry: &'r Registry,
) -> Result<(&'r ConnectorInfo, Arc<dyn Fetch>), String> {
    if !source.fetched {
        return Err(NOT_FETCHED.to_string());
    }
    let Some((info, fetcher)) = registry.fetcher(&source.connector) else {
        return Err(missing_words());
    };
    if source.paused {
        Err(PAUSED.to_string())
    } else if source.status.needs_sign_in {
        Err(NEEDS_SIGN_IN.to_string())
    } else {
        Ok((info, fetcher))
    }
}

/// Why a source is not fetched, in words, or `None` when it is.
pub(crate) fn refusal(source: &HealthSource, registry: &Registry) -> Option<String> {
    fetchable(source, registry).err()
}

/// What a fetch failed with.
enum Failure {
    Connector(ConnectorError),
    /// The vault refused or failed.
    Vault(CommandError),
}

impl From<ConnectorError> for Failure {
    fn from(e: ConnectorError) -> Self {
        Failure::Connector(e)
    }
}

impl From<CommandError> for Failure {
    fn from(e: CommandError) -> Self {
        Failure::Vault(e)
    }
}

impl Failure {
    fn into_command(self) -> CommandError {
        match self {
            Failure::Connector(e) => e.into(),
            Failure::Vault(e) => e,
        }
    }

    /// Nothing to note: the vault locked, or the source was paused under us.
    fn is_silent(&self) -> bool {
        matches!(self, Failure::Vault(e) if e.code == codes::LOCKED || e.message == "paused")
    }
}

/// Read, ask and file: the part of a turn that is the fetch itself.
async fn fetch(
    vault: &Arc<Vault>,
    net: &dyn Net,
    info: &ConnectorInfo,
    fetcher: &Arc<dyn Fetch>,
    id: HealthSourceId,
    now: Timestamp,
) -> Result<HealthIngestReport, Failure> {
    let mut state = blocking({
        let vault = vault.clone();
        move || Ok(vault.connector_state(id)?)
    })
    .await
    .map_err(|e| {
        if e.code == codes::INVALID {
            Failure::Connector(ConnectorError::needs_person(SIGN_IN_AGAIN))
        } else {
            Failure::Vault(e)
        }
    })?;
    let before = state.clone();
    // A source that panicked or ran out of time was cut off part way: what
    // it left in the state is not kept.
    let batch = guarded(info, FETCH_LIMIT, || fetcher.fetch(net, &mut state, now))
        .await
        .map_err(|Tripped(e)| Failure::Connector(e))?;
    if state != before {
        // A session that works is worth keeping whatever came after it.
        blocking({
            let vault = vault.clone();
            let state = state.clone();
            move || Ok(vault.set_connector_state(id, &state, false)?)
        })
        .await?;
    }
    let batch = intake(info, batch?)?;
    let report = blocking({
        let vault = vault.clone();
        move || Ok(vault.ingest_health(id, batch, None)?)
    })
    .await?;
    Ok(report)
}

/// One source's turn, recorded: the caller holds the turn lock and has
/// checked [`refusal`]. A failure is noted on the source and in the schedule;
/// said out loud once when `background`.
async fn attempt(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    registry: &Registry,
    info: &ConnectorInfo,
    fetcher: &Arc<dyn Fetch>,
    id: HealthSourceId,
    background: bool,
) -> CommandResult<HealthIngestReport> {
    let before = read_source(vault, id).await?;
    let now = svc.now();
    let net = registry.net(info);
    let result = fetch(vault, &*net, info, fetcher, id, now).await;
    let runtime = &svc.state.health_connectors;
    let outcome = match result {
        Ok(report) => {
            runtime.succeeded(id, now, every(info));
            // Only when a person asked. A sensor brings readings every few
            // minutes for as long as the vault is open, and a window on
            // Health reloads for each announcement -- which counts as
            // somebody at the vault (`command::IDLE`), so announcing them
            // from the loop would keep the key in memory for as long as
            // that window was showing. The screen reads them on the way
            // back in instead (`health.svelte.ts`, `FRESH_MS`).
            if !background && report.samples_added > 0 {
                svc.events().changed(Change::new(Kind::HealthSample, Op::Updated));
            }
            Ok(report)
        }
        Err(failure) if failure.is_silent() => Err(failure.into_command()),
        Err(failure) => {
            let error = match failure {
                Failure::Connector(e) => e,
                Failure::Vault(e) => ConnectorError::failed(format!(
                    "{} readings could not be filed: {}",
                    info.name, e.message
                )),
            };
            let words = error.words.clone();
            let needs_person = error.needs_person_now();
            let vault_noted = blocking({
                let vault = vault.clone();
                let words = words.clone();
                move || Ok(vault.note_health_source_problem(id, &words, needs_person)?)
            })
            .await;
            if let Err(e) = vault_noted {
                tracing::warn!(source = %id, error = %e, "could not note a connection problem");
            }
            if needs_person {
                runtime.due_now(id);
            } else {
                runtime.failed(id, now, &error);
            }
            tracing::info!(source = %id, connector = %info.id, "a health fetch failed");
            if background && runtime.say_once(id) {
                svc.events().notify(notice(id, &info.name, &words));
            }
            Err(CommandError::from(error))
        }
    };
    // A problem starting or ending is news, whoever asked; a source heard
    // from again, with nothing else different, is news only to a person who
    // asked -- for the reason above.
    if let Ok(after) = read_source(vault, id).await {
        let (was, is) = (&before.status, &after.status);
        let problem = was.last_error != is.last_error || was.needs_sign_in != is.needs_sign_in;
        if problem || (!background && was != is) {
            svc.events().changed(Change::new(Kind::HealthSource, Op::Updated));
        }
    }
    outcome
}

/// "<Connector>: <words>", once per outage, for the person wherever they
/// are.
fn notice(id: HealthSourceId, title: &str, words: &str) -> Notification {
    Notification::new(Level::Info, title)
        .body(words)
        .key(format!("health-connector-{id}"))
        .domain(Scope::Health)
        .for_user()
}

async fn read_source(vault: &Arc<Vault>, id: HealthSourceId) -> CommandResult<HealthSource> {
    blocking({
        let vault = vault.clone();
        move || Ok(vault.health_source(id)?)
    })
    .await
}

/// The turn lock held, the source re-read under it, and [`attempt`]; the
/// source skipped with `Ok(None)` when it should not be fetched.
async fn turn(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    registry: &Registry,
    id: HealthSourceId,
    background: bool,
) -> CommandResult<Option<CommandResult<HealthIngestReport>>> {
    let lock = svc.state.health_connectors.turn(id);
    let _held = lock.lock().await;
    let source = read_source(vault, id).await?;
    let Ok((info, fetcher)) = fetchable(&source, registry) else {
        svc.state.health_connectors.due_now(id);
        return Ok(None);
    };
    match attempt(svc, vault, registry, info, &fetcher, id, background).await {
        Err(e) if e.code == codes::LOCKED => Err(e),
        other => Ok(Some(other)),
    }
}

// ── Connect ──────────────────────────────────────────────────────────────

/// Sign in with a fetched connector and connect a source, or sign an
/// existing one in again (`source_id`).
///
/// - The sign-in is tried first; nothing is stored unless it answers done.
/// - When there is more than one thing to connect and none was chosen, the
///   choices are answered and nothing is stored.
/// - Signing in again replaces the source's sealed state and clears what it
///   was waiting for; the connector is handed the old state to keep what was
///   chosen before.
/// - A new source is named as given, else as the connector suggests, else as
///   the connector is called, and is fetched at once so its card is full
///   when it appears; a source signed in again is due at once.
pub async fn connect(
    svc: &Arc<Service>,
    vault: Arc<Vault>,
    registry: &Registry,
    args: Connect,
) -> CommandResult<HealthConnect> {
    let Some((info, fetcher)) = registry.fetcher(&args.connector) else {
        return Err(CommandError::new(
            codes::INVALID,
            format!("{} is not a connection Jatayu signs in to.", args.connector),
        ));
    };
    // Signing in again takes the source's turn, from reading the old state to
    // sealing the new: a fetch already under way with the old state would
    // otherwise write it back over the new one, or mark the source as waiting
    // for a sign-in it has just had. Released before the first fetch below,
    // which takes the turn itself.
    let turn_held = match args.source_id {
        Some(id) => Some(svc.state.health_connectors.turn(id).lock_owned().await),
        None => None,
    };
    // Signing in again is for a source that is there and this connector's.
    let previous = match args.source_id {
        Some(id) => {
            let source = read_source(&vault, id).await?;
            if !source.fetched || source.connector != args.connector {
                return Err(CommandError::new(
                    codes::INVALID,
                    format!("That connection does not sign in to {}.", info.name),
                ));
            }
            blocking({
                let vault = vault.clone();
                move || Ok(vault.connector_state(id).ok())
            })
            .await?
        }
        None => None,
    };
    let net = registry.net(info);
    let signing = || fetcher.sign_in(&*net, &args.form, args.choice.as_deref(), previous.as_ref());
    let signed = guarded(info, SIGN_IN_LIMIT, signing)
        .await
        .map_err(|Tripped(e)| e)
        .and_then(|answer| answer)
        .map_err(CommandError::from)?;
    let (state, suggested) = match signed {
        // Nothing to choose from would leave the form with no way on.
        SignedIn::Choose(choices) if choices.is_empty() => {
            return Err(CommandError::new(
                codes::INVALID,
                format!("{} found nothing on that account to connect.", info.name),
            ));
        }
        SignedIn::Choose(choices) => return Ok(HealthConnect { source: None, choices }),
        SignedIn::Done { state, name } => (state, name),
    };
    let runtime = &svc.state.health_connectors;
    let id = match args.source_id {
        Some(id) => {
            blocking({
                let vault = vault.clone();
                move || Ok(vault.set_connector_state(id, &state, true)?)
            })
            .await?;
            id
        }
        None => {
            let name = [args.name.trim(), suggested.trim(), info.name.trim()]
                .into_iter()
                .find(|n| !n.is_empty())
                .unwrap_or("Connection")
                .to_string();
            let connector = args.connector.clone();
            let source = blocking({
                let vault = vault.clone();
                move || Ok(vault.create_fetched_source(&connector, &name, &state)?)
            })
            .await?;
            source.id
        }
    };
    drop(turn_held);
    runtime.due_now(id);
    // The first fetch, in this call, so the card is full when it appears. A
    // failure is on the source, not the answer.
    if let Err(e) = turn(svc, &vault, registry, id, false).await {
        tracing::info!(source = %id, code = %e.code, "the first health fetch could not run");
    }
    svc.events().changed(Change::new(Kind::HealthSource, Op::Updated));
    let source = read_source(&vault, id).await?;
    Ok(HealthConnect { source: Some(source), choices: Vec::new() })
}

// ── Sync now ─────────────────────────────────────────────────────────────

/// Fetch one source now, whatever its schedule says: "Sync now". Refused
/// with `invalid` for a source that is not fetched, is paused, or waits for
/// the person to sign in again.
pub async fn sync_now(
    svc: &Arc<Service>,
    vault: Arc<Vault>,
    registry: &Registry,
    id: HealthSourceId,
) -> CommandResult<HealthIngestReport> {
    let lock = svc.state.health_connectors.turn(id);
    let _held = lock.lock().await;
    let source = read_source(&vault, id).await?;
    match fetchable(&source, registry) {
        Err(words) => Err(CommandError::new(codes::INVALID, words)),
        Ok((info, fetcher)) => attempt(svc, &vault, registry, info, &fetcher, id, false).await,
    }
}

// ── The loop ─────────────────────────────────────────────────────────────

/// The supervised loop. Returns when `stop` turns `true`, or its sender is
/// gone.
pub(crate) async fn run(
    svc: Arc<Service>,
    vault: Arc<Vault>,
    mut stop: watch::Receiver<bool>,
) -> TaskResult {
    let registry = super::registry();
    loop {
        if *stop.borrow() {
            return Ok(Outcome::Done);
        }
        // Raced with the signal so a server that has stopped answering never
        // holds up a lock; what a fetch stores goes through the blocking
        // pool and lands whether or not anyone is still waiting.
        let sleep = tokio::select! {
            pass = pass(&svc, &vault, registry) => match pass {
                Ok(sleep) => sleep,
                // Locked between one turn and the next: wait.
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
            changed = stop.changed() => {
                if changed.is_err() {
                    return Ok(Outcome::Done);
                }
            }
        }
    }
}

/// One look: every due source fetched in turn, and how long to sleep.
async fn pass(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    registry: &Registry,
) -> CommandResult<Duration> {
    if !vault.is_writable() {
        return Ok(LONGEST_SLEEP);
    }
    let sources = blocking({
        let vault = vault.clone();
        move || Ok(vault.health_sources()?)
    })
    .await?;
    let runtime = &svc.state.health_connectors;
    let mut live = Vec::new();
    for source in sources.iter().filter(|s| s.fetched) {
        if registry.fetcher(&source.connector).is_none() {
            // Said on the card, once: noting writes only on a change.
            let words = missing_words();
            if source.status.last_error != words {
                let id = source.id;
                let noted = blocking({
                    let vault = vault.clone();
                    move || Ok(vault.note_health_source_problem(id, &words, false)?)
                })
                .await;
                match noted {
                    Ok(()) => svc.events().changed(Change::new(Kind::HealthSource, Op::Updated)),
                    Err(e) if e.code == codes::LOCKED => return Err(e),
                    Err(e) => {
                        tracing::debug!(source = %id, code = %e.code, "could not note a missing connector");
                    }
                }
            }
            runtime.due_now(source.id);
            continue;
        }
        if refusal(source, registry).is_some() {
            // Paused, or waiting for the person: resuming makes it due at
            // once.
            runtime.due_now(source.id);
            continue;
        }
        live.push(source.id);
        if runtime.is_due(source.id, svc.now()) {
            match turn(svc, vault, registry, source.id, true).await {
                Ok(Some(Err(e))) => {
                    tracing::debug!(source = %source.id, code = %e.code, "a health fetch failed");
                }
                Ok(_) => {}
                Err(e) if e.code == codes::LOCKED => return Err(e),
                // Deleted between the list and its turn, say: one source's
                // trouble is not the loop's, and the others still get theirs.
                Err(e) => {
                    tracing::debug!(source = %source.id, code = %e.code, "a health turn failed");
                }
            }
        }
    }
    Ok(sleep_for(runtime.next_due(&live, svc.now()), svc.now()))
}

/// Start the fetcher if it is not already running. Idempotent -- see
/// [`crate::supervisor::Supervisor::ensure`] -- so it is called from every
/// unlock and costs nothing when the task is already there. A vault with no
/// fetched source costs one read of the sources list every [`LONGEST_SLEEP`].
pub fn ensure_task(svc: &Arc<Service>, vault: &Arc<Vault>) {
    if !vault.supports_health() {
        return;
    }
    // Looks the vault up each time it starts rather than keeping one, for
    // the reason `calendar_refresh::ensure_task` gives.
    let svc_for_task = svc.clone();
    svc.supervisor().ensure(TASK_KEY, move |stop| {
        let svc = svc_for_task.clone();
        Box::pin(async move {
            match svc.get() {
                Some(vault) if vault.supports_health() => run(svc, vault, stop).await,
                _ => Ok(Outcome::Done),
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use super::super::{Batch, BoxFuture, Entry, ErrorKind, Reading, Way};
    use super::*;
    use jatayu_core::health::{
        ConnectChoice, ConnectorWay, FieldKind, FormField, SignInForm, Writes,
    };
    use jatayu_sources::testing::FakeNet;
    use serde_json::{Value, json};
    use std::collections::{BTreeMap, VecDeque};
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn ts(seconds: i64) -> Timestamp {
        Timestamp::from_second(seconds).unwrap()
    }

    fn id() -> HealthSourceId {
        HealthSourceId::new()
    }

    fn limited(minutes: u64) -> ConnectorError {
        ConnectorError::new(
            ErrorKind::Limited { at_least: Duration::from_secs(minutes * 60) },
            "limited",
        )
    }

    // ── The scripted connector ───────────────────────────────────────────

    /// One scripted fetch: the state it leaves and what it answers.
    struct Step {
        state: Option<Value>,
        result: Result<Batch, ConnectorError>,
    }

    /// A connector with no network: what it answers is queued by the test,
    /// and what it was asked is kept.
    #[derive(Default)]
    struct Fake {
        sign_ins: Mutex<VecDeque<Result<SignedIn, ConnectorError>>>,
        steps: Mutex<VecDeque<Step>>,
        /// Answered when `steps` is empty: the same readings every time.
        steady: Mutex<Batch>,
        /// Panic in the next fetch, part way through renewing the state.
        panic_next: AtomicBool,
        sign_in_calls: Mutex<Vec<(Option<String>, Option<Value>)>>,
        fetch_calls: AtomicUsize,
        last_state: Mutex<Option<Value>>,
    }

    impl Fake {
        fn will_sign_in(&self, answer: Result<SignedIn, ConnectorError>) {
            self.sign_ins.lock().unwrap().push_back(answer);
        }

        fn will_fetch(&self, state: Option<Value>, result: Result<Batch, ConnectorError>) {
            self.steps.lock().unwrap().push_back(Step { state, result });
        }

        fn fetches(&self) -> usize {
            self.fetch_calls.load(Ordering::SeqCst)
        }
    }

    impl Fetch for Fake {
        fn sign_in<'a>(
            &'a self,
            _net: &'a dyn Net,
            _form: &'a Form,
            choice: Option<&'a str>,
            previous: Option<&'a Value>,
        ) -> BoxFuture<'a, Result<SignedIn, ConnectorError>> {
            self.sign_in_calls
                .lock()
                .unwrap()
                .push((choice.map(str::to_string), previous.cloned()));
            let answer = self
                .sign_ins
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err(ConnectorError::failed("no sign-in scripted")));
            Box::pin(async move { answer })
        }

        fn fetch<'a>(
            &'a self,
            _net: &'a dyn Net,
            state: &'a mut Value,
            _now: Timestamp,
        ) -> BoxFuture<'a, Result<Batch, ConnectorError>> {
            self.fetch_calls.fetch_add(1, Ordering::SeqCst);
            *self.last_state.lock().unwrap() = Some(state.clone());
            if self.panic_next.swap(false, Ordering::SeqCst) {
                *state = json!({ "half": "renewed" });
                panic!("a source fell over");
            }
            let step = self.steps.lock().unwrap().pop_front();
            let answer = match step {
                Some(step) => {
                    if let Some(new) = step.state {
                        *state = new;
                    }
                    step.result
                }
                None => Ok(self.steady.lock().unwrap().clone()),
            };
            Box::pin(async move { answer })
        }
    }

    fn info(id: &str) -> ConnectorInfo {
        ConnectorInfo {
            id: Connector::new(id).unwrap(),
            name: "Fake Meter".into(),
            describe: "A scripted meter".into(),
            icon: "activity".into(),
            way: ConnectorWay::Fetched,
            every_minutes: 5,
            hosts: vec!["example.test".into()],
            writes: Writes { readings: vec!["blood_glucose".into()] },
            quiet_words: String::new(),
            quiet_hint: String::new(),
            sign_in: Some(SignInForm {
                lead: "Sign in".into(),
                steps_title: String::new(),
                steps: Vec::new(),
                fields: vec![FormField {
                    key: "password".into(),
                    label: "Password".into(),
                    kind: FieldKind::Password,
                    max_len: 50,
                }],
                choose: String::new(),
                note: String::new(),
            }),
            import: None,
        }
    }

    fn readings(metric: &str, minutes: &[i64]) -> Batch {
        Batch {
            readings: minutes
                .iter()
                .map(|m| Reading {
                    metric: metric.into(),
                    start: ts(1_797_000_000 + m * 60),
                    end: ts(1_797_000_000 + m * 60),
                    value: 100.0 + *m as f64,
                    unit: String::new(),
                    device: "Fake Meter".into(),
                    offset_min: 0,
                })
                .collect(),
            ..Default::default()
        }
    }

    fn glucose(minutes: &[i64]) -> Batch {
        readings("blood_glucose", minutes)
    }

    struct Rig {
        svc: Arc<Service>,
        vault: Arc<Vault>,
        fake: Arc<Fake>,
        registry: Registry,
        connector: Connector,
        _dir: tempfile::TempDir,
    }

    fn rig() -> Rig {
        let (svc, vault, dir) = crate::money::plaid::fake::test_vault();
        let fake = Arc::new(Fake::default());
        *fake.steady.lock().unwrap() = glucose(&[0, 5, 10]);
        let info = info("fake");
        let connector = info.id.clone();
        let registry = Registry::for_tests(
            vec![Entry { info, way: Way::Fetch(fake.clone() as Arc<dyn Fetch>) }],
            FakeNet::refusing(),
        );
        Rig { svc, vault, fake, registry, connector, _dir: dir }
    }

    fn form() -> Form {
        Form::new(BTreeMap::from([("password".to_string(), "pw".to_string())]))
    }

    fn done(state: Value, name: &str) -> Result<SignedIn, ConnectorError> {
        Ok(SignedIn::Done { state, name: name.into() })
    }

    impl Rig {
        fn args(&self, name: &str, source_id: Option<HealthSourceId>) -> Connect {
            Connect {
                connector: self.connector.clone(),
                form: form(),
                choice: None,
                source_id,
                name: name.into(),
            }
        }

        async fn connect(&self, args: Connect) -> CommandResult<HealthConnect> {
            connect(&self.svc, self.vault.clone(), &self.registry, args).await
        }

        async fn sync(&self, id: HealthSourceId) -> CommandResult<HealthIngestReport> {
            sync_now(&self.svc, self.vault.clone(), &self.registry, id).await
        }

        async fn pass(&self) {
            pass(&self.svc, &self.vault, &self.registry).await.unwrap();
        }

        /// Connected with the default sign-in; the first fetch has run.
        async fn connected(&self, name: &str) -> HealthSource {
            self.fake.will_sign_in(done(json!({ "n": 1 }), ""));
            self.connect(self.args(name, None)).await.unwrap().source.unwrap()
        }

        fn source(&self, id: HealthSourceId) -> HealthSource {
            self.vault.health_source(id).unwrap()
        }

        fn runtime(&self) -> &ConnectorRuntime {
            &self.svc.state.health_connectors
        }
    }

    // ── Pure parts ───────────────────────────────────────────────────────

    #[test]
    fn the_backoff_is_one_two_five_ten_twenty_thirty_and_then_thirty() {
        let plain = ConnectorError::failed("x");
        let minutes: Vec<i64> = (1..=9).map(|n| backoff(n, &plain).as_secs() / 60).collect();
        assert_eq!(minutes, [1, 2, 5, 10, 20, 30, 30, 30, 30]);
        assert_eq!(backoff(0, &plain).as_secs(), 60, "never less than the first step");
    }

    #[test]
    fn an_error_can_ask_for_longer_than_the_schedule_but_not_less() {
        assert_eq!(backoff(1, &limited(45)).as_secs() / 60, 45);
        assert_eq!(backoff(1, &limited(0)).as_secs() / 60, 1);
        assert_eq!(backoff(6, &limited(1)).as_secs() / 60, 30, "the schedule can be longer");
        let down = ConnectorError::new(
            ErrorKind::Unavailable { at_least: Duration::from_secs(15 * 60) },
            "down",
        );
        assert_eq!(backoff(1, &down).as_secs() / 60, 15);
        assert_eq!(backoff(5, &down).as_secs() / 60, 20);
    }

    #[test]
    fn a_source_is_due_when_it_has_no_schedule_or_its_time_has_come() {
        let runtime = ConnectorRuntime::default();
        let a = id();
        let now = ts(1_000_000);
        assert!(runtime.is_due(a, now));
        runtime.succeeded(a, now, SignedDuration::from_mins(5));
        assert!(!runtime.is_due(a, now));
        assert!(!runtime.is_due(a, ts(1_000_000 + 299)));
        assert!(runtime.is_due(a, ts(1_000_000 + 300)));
        runtime.due_now(a);
        assert!(runtime.is_due(a, now));
    }

    #[test]
    fn a_success_is_due_again_after_the_connectors_own_interval() {
        let mut slow = info("slow");
        slow.every_minutes = 15;
        assert_eq!(every(&slow), SignedDuration::from_mins(15));
        slow.every_minutes = 0;
        assert_eq!(every(&slow), SignedDuration::from_mins(1), "never a busy loop");
    }

    #[test]
    fn failures_count_up_and_a_success_resets_them_and_the_outage_is_said_once() {
        let runtime = ConnectorRuntime::default();
        let a = id();
        let now = ts(2_000_000);
        let e = ConnectorError::failed("x");
        assert_eq!(runtime.failed(a, now, &e), 1);
        assert_eq!(runtime.schedule_of(a).unwrap().next_due, ts(2_000_060));
        assert_eq!(runtime.failed(a, now, &e), 2);
        assert_eq!(runtime.schedule_of(a).unwrap().next_due, ts(2_000_120));
        assert!(runtime.say_once(a));
        assert!(!runtime.say_once(a));
        runtime.succeeded(a, now, SignedDuration::from_mins(5));
        assert_eq!(runtime.schedule_of(a).unwrap().failures, 0);
        assert!(runtime.say_once(a), "a new outage is news again");
    }

    #[test]
    fn locking_forgets_what_was_due_and_said_but_keeps_the_turns() {
        let runtime = ConnectorRuntime::default();
        let a = id();
        let turn = runtime.turn(a);
        runtime.succeeded(a, ts(1), SignedDuration::from_mins(5));
        runtime.say_once(a);
        runtime.on_lock();
        assert!(runtime.schedule_of(a).is_none());
        assert!(runtime.say_once(a));
        assert!(Arc::ptr_eq(&turn, &runtime.turn(a)));
    }

    #[test]
    fn the_sleep_is_until_the_next_is_due_between_thirty_seconds_and_five_minutes() {
        let now = ts(3_000_000);
        assert_eq!(sleep_for(None, now), LONGEST_SLEEP);
        assert_eq!(sleep_for(Some(ts(3_000_000 - 50)), now), SHORTEST_SLEEP);
        assert_eq!(sleep_for(Some(ts(3_000_010)), now), SHORTEST_SLEEP);
        assert_eq!(sleep_for(Some(ts(3_000_100)), now), Duration::from_secs(100));
        assert_eq!(sleep_for(Some(ts(3_100_000)), now), LONGEST_SLEEP);
        let runtime = ConnectorRuntime::default();
        let (a, b, c) = (id(), id(), id());
        runtime.succeeded(a, now, SignedDuration::from_mins(5));
        runtime.set(b, Schedule { next_due: ts(3_000_100), failures: 0 });
        assert_eq!(runtime.next_due(&[a, b], now), Some(ts(3_000_100)));
        assert_eq!(runtime.next_due(&[a, b, c], now), Some(now), "no schedule is due now");
        assert_eq!(runtime.next_due(&[], now), None);
    }

    #[test]
    fn the_notice_is_titled_with_the_connector_and_keyed_by_the_source() {
        let a = id();
        let n = notice(a, "Fake Meter", "The service is down.");
        assert_eq!(n.title, "Fake Meter");
        assert_eq!(n.body.as_deref(), Some("The service is down."));
        assert_eq!(n.key, Some(format!("health-connector-{a}")));
    }

    // ── Over a real vault ────────────────────────────────────────────────

    #[tokio::test]
    async fn connecting_seals_the_state_names_the_source_and_files_the_readings() {
        let rig = rig();
        let source = rig.connected("").await;
        assert_eq!(source.name, "Fake Meter", "the connector's name when nothing better is known");
        assert!(source.fetched);
        assert_eq!(source.connector, rig.connector);
        assert_eq!(source.status.samples_total, 3, "the first fetch ran in the same call");
        assert!(source.status.last_error.is_empty());
        assert_eq!(rig.vault.connector_state(source.id).unwrap(), json!({ "n": 1 }));
        assert_eq!(rig.fake.fetches(), 1);
        assert_eq!(
            rig.fake.last_state.lock().unwrap().clone(),
            Some(json!({ "n": 1 })),
            "the fetch saw the sealed state"
        );
        assert!(!rig.runtime().is_due(source.id, rig.svc.now()), "due again after every_minutes");
        let later = rig.svc.now().checked_add(SignedDuration::from_mins(5)).unwrap();
        assert!(rig.runtime().is_due(source.id, later));

        let report = rig.sync(source.id).await.unwrap();
        assert_eq!((report.samples_added, report.samples_duplicate), (0, 3));
        assert_eq!(rig.fake.fetches(), 2);
    }

    #[tokio::test]
    async fn a_new_source_is_named_as_given_else_as_suggested_else_as_the_connector() {
        let rig = rig();
        rig.fake.will_sign_in(done(json!({}), " Ada "));
        let suggested = rig.connect(rig.args("  ", None)).await.unwrap().source.unwrap();
        assert_eq!(suggested.name, "Ada");
        rig.fake.will_sign_in(done(json!({}), "Ada"));
        let given = rig.connect(rig.args(" Mum ", None)).await.unwrap().source.unwrap();
        assert_eq!(given.name, "Mum");
        rig.fake.will_sign_in(done(json!({}), "  "));
        let plain = rig.connect(rig.args("", None)).await.unwrap().source.unwrap();
        assert_eq!(plain.name, "Fake Meter");
    }

    #[tokio::test]
    async fn a_connector_that_is_not_fetched_is_refused() {
        let rig = rig();
        let mut args = rig.args("", None);
        args.connector = Connector::MANUAL;
        let e = rig.connect(args).await.unwrap_err();
        assert_eq!(e.code, codes::INVALID);
    }

    #[tokio::test]
    async fn several_choices_are_answered_and_nothing_is_stored_until_one_is_picked() {
        let rig = rig();
        let choices = vec![
            ConnectChoice { id: "a".into(), label: "Sam".into() },
            ConnectChoice { id: "b".into(), label: "Alex".into() },
        ];
        rig.fake.will_sign_in(Ok(SignedIn::Choose(choices.clone())));
        let answer = rig.connect(rig.args("", None)).await.unwrap();
        assert!(answer.source.is_none());
        assert_eq!(answer.choices, choices);
        assert!(rig.vault.health_sources().unwrap().is_empty());
        assert_eq!(rig.fake.fetches(), 0);

        rig.fake.will_sign_in(done(json!({ "who": "b" }), "Alex"));
        let mut args = rig.args("", None);
        args.choice = Some("b".into());
        let answer = rig.connect(args).await.unwrap();
        assert!(answer.choices.is_empty());
        assert_eq!(answer.source.unwrap().name, "Alex");
        let calls = rig.fake.sign_in_calls.lock().unwrap().clone();
        assert_eq!(calls[0].0, None);
        assert_eq!(calls[1].0.as_deref(), Some("b"), "the choice reached the connector");
    }

    #[tokio::test]
    async fn nothing_to_choose_from_is_an_error_not_an_empty_form() {
        let rig = rig();
        rig.fake.will_sign_in(Ok(SignedIn::Choose(Vec::new())));
        let e = rig.connect(rig.args("", None)).await.unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        assert!(e.message.contains("nothing"), "{}", e.message);
        assert!(rig.vault.health_sources().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_failed_sign_in_stores_nothing_and_says_why() {
        let rig = rig();
        rig.fake.will_sign_in(Err(ConnectorError::needs_person("That password was refused.")));
        let e = rig.connect(rig.args("", None)).await.unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        assert!(e.message.contains("refused"));
        assert!(rig.vault.health_sources().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_refusal_waits_for_the_person_and_signing_in_again_clears_it() {
        let rig = rig();
        let source = rig.connected("").await;
        rig.fake.will_fetch(None, Err(ConnectorError::needs_person("Password refused.")));
        let e = rig.sync(source.id).await.unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        let held = rig.source(source.id);
        assert!(held.status.needs_sign_in);
        assert_eq!(held.status.last_error, "Password refused.");
        assert_eq!(rig.fake.fetches(), 2);

        // Neither the loop nor "Sync now" asks again with it.
        rig.pass().await;
        assert_eq!(rig.sync(source.id).await.unwrap_err().code, codes::INVALID);
        assert_eq!(rig.fake.fetches(), 2, "the refused sign-in was used once");

        // Signing in again clears it, keeps the source, and fetches.
        rig.fake.will_sign_in(done(json!({ "n": 2 }), ""));
        let answer = rig.connect(rig.args("", Some(source.id))).await.unwrap();
        let held = answer.source.unwrap();
        assert_eq!(held.id, source.id, "the same source, not a new one");
        assert!(!held.status.needs_sign_in && held.status.last_error.is_empty());
        assert_eq!(rig.vault.health_sources().unwrap().len(), 1);
        assert_eq!(rig.vault.connector_state(source.id).unwrap(), json!({ "n": 2 }));
        assert_eq!(rig.fake.fetches(), 3);
        let calls = rig.fake.sign_in_calls.lock().unwrap().clone();
        assert_eq!(calls[1].1, Some(json!({ "n": 1 })), "the old state was handed over");
    }

    #[tokio::test]
    async fn signing_in_again_waits_for_a_fetch_under_way_and_its_state_wins() {
        let rig = rig();
        let source = rig.connected("").await;
        // A fetch under way holds the source's turn.
        let fetching = rig.runtime().turn(source.id).lock_owned().await;
        rig.fake.will_sign_in(done(json!({ "n": 2 }), ""));
        let mut signing = std::pin::pin!(rig.connect(rig.args("", Some(source.id))));
        let waited = tokio::time::timeout(Duration::from_millis(100), &mut signing).await;
        assert!(waited.is_err(), "signing in again waits for the fetch");
        assert_eq!(rig.fake.sign_in_calls.lock().unwrap().len(), 1, "not asked yet");

        // The fetch finishes and writes back the state it renewed.
        rig.vault.set_connector_state(source.id, &json!({ "n": "renewed" }), false).unwrap();
        drop(fetching);
        let held = signing.await.unwrap().source.unwrap();
        assert_eq!(held.id, source.id);
        assert_eq!(rig.vault.connector_state(source.id).unwrap(), json!({ "n": 2 }));
        let calls = rig.fake.sign_in_calls.lock().unwrap().clone();
        assert_eq!(calls[1].1, Some(json!({ "n": "renewed" })), "handed what the fetch left");
    }

    #[tokio::test]
    async fn a_state_changed_by_a_fetch_that_then_fails_is_sealed_anyway() {
        let rig = rig();
        let source = rig.connected("").await;
        rig.fake.will_fetch(
            Some(json!({ "n": 7, "token": "new" })),
            Err(ConnectorError::failed("graph down")),
        );
        let e = rig.sync(source.id).await.unwrap_err();
        assert_eq!(e.code, codes::NETWORK);
        assert_eq!(
            rig.vault.connector_state(source.id).unwrap(),
            json!({ "n": 7, "token": "new" })
        );
        let held = rig.source(source.id);
        assert_eq!(held.status.last_error, "graph down");
        assert!(!held.status.needs_sign_in);
    }

    #[tokio::test]
    async fn a_state_left_alone_is_not_written_again() {
        let rig = rig();
        let source = rig.connected("").await;
        rig.sync(source.id).await.unwrap();
        assert_eq!(rig.vault.connector_state(source.id).unwrap(), json!({ "n": 1 }));
    }

    #[tokio::test]
    async fn a_limit_is_not_asked_again_before_the_time_it_named() {
        let rig = rig();
        let source = rig.connected("").await;
        rig.fake.will_fetch(None, Err(limited(20)));
        let e = rig.sync(source.id).await.unwrap_err();
        assert_eq!(e.code, codes::RATE_LIMITED);
        let now = rig.svc.now();
        let at = |m: i64, s: i64| {
            now.checked_add(SignedDuration::from_mins(m))
                .unwrap()
                .checked_add(SignedDuration::from_secs(s))
                .unwrap()
        };
        assert!(!rig.runtime().is_due(source.id, at(19, 0)));
        assert!(!rig.runtime().is_due(source.id, at(19, 50)));
        assert!(rig.runtime().is_due(source.id, at(20, 10)));
        assert!(!rig.source(source.id).status.needs_sign_in, "a limit does not need the person");
    }

    #[tokio::test]
    async fn the_loop_skips_a_paused_source_and_the_connector_it_lacks_and_goes_on_past_a_failure()
    {
        let rig = rig();
        let a = rig.connected("A").await;
        let b = rig.connected("B").await;
        let c = rig.connected("C").await;
        let calls = rig.fake.fetches();
        assert_eq!(calls, 3);

        // A is paused: skipped, though due.
        let mut paused = rig.source(a.id);
        paused.paused = true;
        rig.vault.save_health_source(&paused).unwrap();
        for s in [&a, &b, &c] {
            rig.runtime().due_now(s.id);
        }
        // The first fetch the loop makes fails; the second still happens.
        rig.fake.will_fetch(None, Err(ConnectorError::failed("one failed")));
        rig.pass().await;
        assert_eq!(rig.fake.fetches(), calls + 2, "paused A skipped, B and C asked");
        let errors: Vec<bool> =
            [b.id, c.id].iter().map(|i| !rig.source(*i).status.last_error.is_empty()).collect();
        assert_eq!(errors.iter().filter(|e| **e).count(), 1, "one failed, the other was fetched");
        assert!(rig.source(a.id).status.last_error.is_empty());

        // A registry without the connector: the card says so, nothing is asked.
        let bare = Registry::for_tests(Vec::new(), FakeNet::refusing());
        for s in [&a, &b, &c] {
            rig.runtime().due_now(s.id);
        }
        let before = rig.fake.fetches();
        pass(&rig.svc, &rig.vault, &bare).await.unwrap();
        assert_eq!(rig.fake.fetches(), before);
        for s in [&a, &b, &c] {
            let held = rig.source(s.id);
            assert!(held.status.last_error.contains("no longer has"), "{}", held.status.last_error);
            assert!(!held.status.needs_sign_in);
        }
        let e = sync_now(&rig.svc, rig.vault.clone(), &bare, b.id).await.unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        assert!(e.message.contains("no longer has"));
    }

    #[tokio::test]
    async fn a_background_pass_fetches_what_is_due_and_leaves_what_is_not() {
        let rig = rig();
        let source = rig.connected("").await;
        rig.pass().await;
        assert_eq!(rig.fake.fetches(), 1, "not due yet");
        rig.runtime().due_now(source.id);
        rig.pass().await;
        assert_eq!(rig.fake.fetches(), 2);
    }

    #[tokio::test]
    async fn only_a_fetched_source_of_the_same_connector_signs_in_again_or_syncs() {
        let rig = rig();
        // A second fetched connector in the same registry.
        let other_fake = Arc::new(Fake::default());
        let registry = Registry::for_tests(
            vec![
                Entry { info: info("fake"), way: Way::Fetch(rig.fake.clone() as Arc<dyn Fetch>) },
                Entry {
                    info: info("other"),
                    way: Way::Fetch(other_fake.clone() as Arc<dyn Fetch>),
                },
            ],
            FakeNet::refusing(),
        );
        let mine = rig.connected("").await;

        let now = Timestamp::now();
        let typed = rig
            .vault
            .save_health_source(&HealthSource {
                id: id(),
                connector: Connector::HEALTH_AUTO_EXPORT,
                name: "iPhone".into(),
                paused: false,
                status: Default::default(),
                token_id: String::new(),
                fetched: false,
                created_at: now,
                updated_at: now,
            })
            .unwrap();

        let again = |source: HealthSourceId, connector: &str| Connect {
            connector: Connector::new(connector).unwrap(),
            form: form(),
            choice: None,
            source_id: Some(source),
            name: String::new(),
        };
        // Another connector's source.
        let e = connect(&rig.svc, rig.vault.clone(), &registry, again(mine.id, "other"))
            .await
            .unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        assert!(e.message.contains("does not sign in to Fake Meter"), "{}", e.message);
        // A source that is not fetched at all.
        let e = connect(&rig.svc, rig.vault.clone(), &registry, again(typed.id, "fake"))
            .await
            .unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        let e = sync_now(&rig.svc, rig.vault.clone(), &registry, typed.id).await.unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        assert_eq!(e.message, NOT_FETCHED);
        assert!(rig.fake.sign_in_calls.lock().unwrap().len() == 1, "only the first connect");
        assert!(other_fake.sign_in_calls.lock().unwrap().is_empty(), "never asked");
        assert_eq!(rig.fake.fetches(), 1);
        assert_eq!(other_fake.fetches(), 0);
    }

    // ── The guard and the intake ─────────────────────────────────────────

    #[tokio::test]
    async fn a_source_that_panics_is_an_error_on_it_and_its_half_renewed_state_is_not_kept() {
        let rig = rig();
        let source = rig.connected("").await;
        let sealed = rig.vault.connector_state(source.id).unwrap();
        rig.fake.panic_next.store(true, Ordering::SeqCst);
        let e = rig.sync(source.id).await.unwrap_err();
        assert_eq!(e.message, "Fake Meter stopped working. Jatayu will try again later.");
        let held = rig.source(source.id);
        assert_eq!(held.status.last_error, e.message);
        assert!(!held.status.needs_sign_in, "tried again later, not waiting for the person");
        assert_eq!(rig.vault.connector_state(source.id).unwrap(), sealed, "not kept");
        // And the next fetch is an ordinary one.
        assert!(rig.sync(source.id).await.is_ok());
    }

    #[tokio::test]
    async fn readings_a_source_did_not_declare_are_refused_whole() {
        let rig = rig();
        let source = rig.connected("").await;
        let before = rig.source(source.id).status.samples_total;
        let mut stray = glucose(&[60, 65]);
        stray.readings.extend(readings("weight", &[70]).readings);
        rig.fake.will_fetch(None, Ok(stray));
        let e = rig.sync(source.id).await.unwrap_err();
        assert!(e.message.contains("did not say it would"), "{}", e.message);
        assert_eq!(rig.source(source.id).status.samples_total, before, "nothing was kept");

        // Declared, but not a metric Health has.
        let mut info = info("fake");
        info.writes.readings.push("blood_glucose_ish".into());
        let batch = readings("blood_glucose_ish", &[80]);
        assert!(super::super::intake(&info, batch).unwrap_err().words.contains("does not know"));
    }
}
