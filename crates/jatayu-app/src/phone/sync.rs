//! The sync: what the phone has seen, sent to the vault it uses, and that
//! vault's limits handed to the guard.
//!
//! The vault is on the computer this phone is paired with, or on the phone
//! itself (`docs/plans/phone-own-vault.md`); [`Holder`] is which, and every
//! step asks it the same things the same way. Where the rest of this module
//! says "the computer", a phone with a vault of its own is both ends.
//!
//! Five steps, in this order, each only when the person turned it on here:
//!
//! 1. **Usage.** The runs of apps in front since the cursor (a week back the
//!    first time) are read, cut into heartbeats ([`super::beats`]) and sent
//!    with `record_screen_time`, a batch at a time. The cursor moves to the
//!    read's `now_ms` only once every batch was taken -- with, on Android,
//!    the start of whatever run was still open, so the next read sees it
//!    whole -- so a sync that failed halfway is read again exactly as it was
//!    next time, and the vault takes what it already has as the same time.
//!    After a rename, runs start no earlier than the clip, so the overlap
//!    with the read before is not sent again under the new name.
//! 2. **The guard.** `screen_time_collector`'s limits, handed to the native
//!    side as the vault keeps them. It enforces them by itself from then on,
//!    with or without this process; a sync that cannot reach the computer
//!    leaves it enforcing the limits it was last given.
//! 3. **Health.** Nothing is read while the computer last said the source
//!    is paused, unless somebody asked for this sync. Then a batch at a time, at most
//!    [`MAX_HEALTH_ROUNDS`] of them: read on the phone, sent with
//!    `record_phone_health` in calls of at most [`super::health::CHUNK`]
//!    entries, and only once every call was taken committed on the phone, so
//!    a batch the computer did not take is read again. A sync that found
//!    nothing new sends an empty batch every few hours, so the computer does
//!    not take a phone that syncs for one that has gone quiet.
//! 4. **Calendars** (iPhone). Those the person ticked, each read whole and
//!    sent when something on it changed ([`super::calendars_shell`]).
//! 5. **Contacts.** All of them, sent when one changed
//!    ([`super::contacts_shell`]).
//!
//! A failure is kept per feature in `phone.json` for the settings page, as a
//! sentence, and never raised: the sync runs on a timer with nobody to raise
//! it to, and a failure of one step does not stop the next. Nothing at all
//! happens while the phone is on its setup screen, paired with nothing.
//!
//! One sync at a time. A request that arrives while one runs waits for it,
//! and then is satisfied by the next sync to finish that *began* after the
//! request did -- its own, or another waiter's -- never by the one that was
//! already running, which may have read the settings before the change the
//! request is about (`phone_enable` turning usage on, then asking for a sync).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use jatayu_phone::{Error as PhoneError, GuardConfig, NativeStatus, PhoneExt};
use jatayu_server::client::RemoteClient;
use jatayu_service::Ctx;
use jatayu_service::domains::health::PAUSED_PHONE_SOURCE;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::service::Service;
use jiff::Timestamp;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::beats::{self, Run};
use super::config::{FILE, Feature, PhoneConfig, UsageSent};
use super::native::{NATIVE_LIMIT, ask, native_error};
use super::platform;
use super::status;
use crate::state::{AppState, SessionHandle};

/// How long after start the first sync waits: past the reconnection to the
/// computer that starting begins with, and out of the way of the interface's
/// own first loads.
const FIRST_SYNC: Duration = Duration::from_secs(20);

/// Between syncs while the process lives. Android keeps about ten days of
/// usage events, Health Connect's change tokens last 30 days and HealthKit's
/// anchors for ever, so nothing is lost by a phone that syncs rarely; this
/// is for Screen time being up to date when the person looks at it on the
/// computer, and for the guard having the limits as they were set there.
const SYNC_EVERY: Duration = Duration::from_secs(10 * 60);

/// Batches of health data in one sync. A read stops at about 5,000 records
/// (more when a page of them holds long series, see
/// [`super::health::CHUNK`]), so this is about 100,000 -- a month of a
/// watch's heart rate -- after which the rest waits for the next sync rather
/// than holding this one for minutes.
const MAX_HEALTH_ROUNDS: usize = 20;

/// Weighted entries one background health read asks for. Small enough to fit
/// an iOS background wake with the connection and upload; the cursor carries
/// the rest to the next wake.
pub(super) const BACKGROUND_HEALTH_LIMIT: u32 = 500;

/// The longest turning Health off waits for the computer to pause the
/// phone's source there. It is a courtesy (see [`pause_source`]), and
/// turning Health off works with no computer to reach.
const PAUSE_LIMIT: Duration = Duration::from_secs(15);

/// The origin this shell's own calls are stamped with on the computer:
/// `window:phone-sync`, as a window of its own would be. Not [`Ctx::local`],
/// whose changes the phone's own window takes for its own and does not
/// reload for -- and the phone's Screen time and Health pages are exactly
/// where the person looks for what the sync just sent.
const ORIGIN: &str = "phone-sync";

fn ctx() -> Ctx {
    Ctx::window(ORIGIN)
}

/// Who holds the vault this phone sends to. Not [`crate::remote::Session`],
/// whose remote half is a session with its event stream: a background pass
/// resumes a pairing as a bare client.
#[derive(Clone)]
pub(super) enum Holder {
    /// This phone, which keeps a vault of its own.
    Here(Arc<Service>),
    /// The computer it is paired with.
    Computer(Arc<RemoteClient>),
}

impl Holder {
    fn of(session: &SessionHandle) -> Self {
        match session {
            SessionHandle::Local(service) => Holder::Here(service.clone()),
            SessionHandle::Remote(remote) => Holder::Computer(remote.client.clone()),
        }
    }

    /// What the cursors in `phone.json` belong to (`PhoneConfig::server`): a
    /// pairing's id, or this phone's own vault by the id in its header -- not
    /// by its folder, whose path changes when iOS updates the app. None on
    /// the setup screen, where there is no vault yet.
    pub(super) fn id(&self) -> Option<String> {
        match self {
            Holder::Here(service) => {
                let vault = service.get()?;
                Some(match vault.vault_id() {
                    Some(id) => format!("here:{id}"),
                    None => "here".to_string(),
                })
            }
            Holder::Computer(client) => Some(client.connection().id.clone()),
        }
    }

    pub(super) fn here(&self) -> bool {
        matches!(self, Holder::Here(_))
    }

    /// Which copy of this phone's own vault it is (`PhoneConfig::copy`): its
    /// folder's name, which unlike the path stays when iOS updates the app.
    /// Empty for a computer's, which does not say.
    fn copy(&self) -> String {
        let Holder::Here(service) = self else { return String::new() };
        let vault = service.get();
        let folder = vault.as_ref().and_then(|vault| vault.path().file_name());
        folder.map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub(super) async fn call(&self, name: &str, args: Value) -> CommandResult<Value> {
        match self {
            Holder::Here(service) => service.call(ctx(), name, args).await,
            Holder::Computer(client) => client.call(&ctx(), name, args).await,
        }
    }

    /// A failure, as the settings page says it.
    pub(super) fn said(&self, error: &CommandError) -> String {
        if self.here() { status::said_here(error) } else { status::said(error) }
    }
}

/// Who holds the vault, connecting where need be: a launch in the background
/// has no session with the computer, so one is resumed from the pairing, and
/// a vault of this phone's own is opened. None for a computer that cannot be
/// reached or was disconnected.
pub(super) async fn reach(app: &AppHandle) -> Option<Holder> {
    if let SessionHandle::Local(_) = app.state::<AppState>().session() {
        let config = app.state::<Shell>().snapshot();
        if super::plan::resumes(super::local::has_vault(app), &config.server) {
            if config.disconnected {
                return None;
            }
            return match crate::remote::resume(&config.server).await {
                Ok(client) => Some(Holder::Computer(Arc::new(client))),
                Err(e) => {
                    tracing::debug!(code = %e.code, "phone: the computer could not be reached");
                    None
                }
            };
        }
        super::local::open(app).await;
    }
    Some(holder(app))
}

/// Who holds the vault the app is looking at.
pub(super) fn holder(app: &AppHandle) -> Holder {
    Holder::of(&app.state::<AppState>().session())
}

/// What to say to somebody turning something on with no vault to send it to.
pub(super) fn no_vault() -> CommandError {
    CommandError::new(
        codes::NO_VAULT,
        "Set Jatayu up on this phone first, or connect it to your computer",
    )
}

/// The phone's own half, held in the app's state for the life of the process.
pub(crate) struct Shell {
    /// `phone.json`.
    path: PathBuf,
    config: Mutex<PhoneConfig>,
    /// The phone's own name, asked once: on Android it is two `getprop` runs.
    own_name: OnceLock<String>,
    /// How many syncs have begun. Read by a request on arrival, so it can
    /// tell a sync that began after it from the one it found running.
    started: AtomicU64,
    /// The sync lock, holding the number of the last sync to finish. Also
    /// held while a Health source is bound outside a sync, which must not
    /// happen beside one (see [`connect_now`]).
    finished: tokio::sync::Mutex<u64>,
    /// Held while the guard's switch is read and the native side is told
    /// what it says, by the sync and by turning the guard off. Without it a
    /// sync that read the switch on, and handed the limits over after the
    /// person turned the guard off, would start the guard again, blocking
    /// apps under a switch that says off until the next sync. Not the sync
    /// lock, which turning the guard off would wait behind for as long as a
    /// sync's health rounds take.
    guard_switch: tokio::sync::Mutex<()>,
    /// Held while notifications are turned on or off, or the computer is
    /// told about this phone, so that two of them never race each other to
    /// register it and to take it away.
    notify_gate: tokio::sync::Mutex<()>,
}

impl Shell {
    fn load(path: PathBuf) -> Self {
        Self {
            config: Mutex::new(PhoneConfig::load(&path)),
            path,
            own_name: OnceLock::new(),
            started: AtomicU64::new(0),
            finished: tokio::sync::Mutex::new(0),
            guard_switch: tokio::sync::Mutex::new(()),
            notify_gate: tokio::sync::Mutex::new(()),
        }
    }

    /// The notifications' gate, held: see the field.
    pub(super) async fn hold_notify(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.notify_gate.lock().await
    }

    /// The sync lock, held: see the field.
    pub(super) async fn hold_sync(&self) -> tokio::sync::MutexGuard<'_, u64> {
        self.finished.lock().await
    }

    /// The same, or nothing when a sync is running.
    pub(super) fn try_hold_sync(&self) -> Option<tokio::sync::MutexGuard<'_, u64>> {
        self.finished.try_lock().ok()
    }

    /// The guard's switch, held: see the field.
    pub(super) async fn hold_guard_switch(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.guard_switch.lock().await
    }

    /// Never poisoned in effect: every change is one assignment or two, and
    /// a panic in one leaves settings no worse than a crash would.
    fn lock(&self) -> MutexGuard<'_, PhoneConfig> {
        self.config.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The settings as they are now.
    pub(super) fn snapshot(&self) -> PhoneConfig {
        self.lock().clone()
    }

    /// Change the settings and write them, answering a write that failed:
    /// for a command, whose change the person would otherwise think was kept.
    pub(super) fn change<T>(&self, change: impl FnOnce(&mut PhoneConfig) -> T) -> CommandResult<T> {
        let mut config = self.lock();
        let out = change(&mut config);
        config.save(&self.path)?;
        Ok(out)
    }

    /// [`Shell::change`], for the sync, where a write that failed costs no
    /// more than reading again after a restart -- the vault takes what it has
    /// as the same time, and binding a Health source again finds the same one
    /// -- so it is only logged, and the change stands for this process.
    pub(super) fn change_quietly<T>(&self, change: impl FnOnce(&mut PhoneConfig) -> T) -> T {
        let mut config = self.lock();
        let out = change(&mut config);
        if let Err(e) = config.save(&self.path) {
            tracing::warn!(error = %e, "phone: settings could not be written");
        }
        out
    }

    /// The phone's own name, as the computer lists it among its paired
    /// devices: its maker and model on Android, "An iPhone" on an iPhone.
    pub(super) fn own_name(&self) -> &str {
        self.own_name.get_or_init(crate::device_name::device_name)
    }

    /// The name this phone's usage is filed under.
    pub(super) fn device(&self, config: &PhoneConfig) -> String {
        config.device_or(|| self.own_name().to_string())
    }
}

/// Load `phone.json`, keep it in the app's state, and start syncing: the
/// first time shortly, then every [`SYNC_EVERY`] for the life of the process.
/// Called once, from the phone's setup, after its window exists.
pub(crate) fn start(app: &AppHandle) {
    // The same directory `jatayu_vault::set_app_dirs` was given, the app's
    // private one; the vault's own choice only if the platform could not say.
    let dir = app.path().app_config_dir().unwrap_or_else(|_| jatayu_vault::config_dir());
    app.manage(Shell::load(dir.join(FILE)));
    super::notify_shell::start(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The phone's own name, asked now and off the async workers -- on
        // Android it runs `getprop` -- so that the settings page never waits
        // on it.
        let asking = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            asking.state::<Shell>().own_name();
        })
        .await;
        tokio::time::sleep(FIRST_SYNC).await;
        let mut every = tokio::time::interval(SYNC_EVERY);
        // A phone asleep for an hour syncs once when it wakes, not six times.
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            // On iOS a background wake belongs to the pass: the overdue
            // timer must not take the wake's lock with an unbounded sync.
            if platform::NAME == "ios" && !app.phone().app_foreground().await.unwrap_or(true) {
                continue;
            }
            sync(&app).await;
        }
    });
}

/// Back on the vault this phone keeps: open it and sync, so that what was on
/// for it is on again now rather than at the timer's next turn.
pub(crate) fn resume_own(app: &AppHandle) {
    if !super::local::has_vault(app) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        super::local::open(&app).await;
        sync(&app).await;
    });
}

/// Sync, or wait for a sync that began after this was asked to finish. See
/// the module's doc.
pub(super) async fn sync(app: &AppHandle) {
    let shell = app.state::<Shell>();
    {
        let asked = shell.started.load(Ordering::SeqCst);
        let mut finished = shell.finished.lock().await;
        if *finished > asked {
            return;
        }
        let this = shell.started.fetch_add(1, Ordering::SeqCst) + 1;
        run(app, &shell).await;
        *finished = this;
    }
    super::background::reschedule(app).await;
    super::notify_shell::keep(app).await;
}

async fn run(app: &AppHandle, shell: &Shell) {
    let holder = holder(app);
    // On the setup screen, paired with nothing: there is nowhere to send
    // anything, and the guard keeps whatever it was last given.
    let Some(server) = holder.id() else { return };
    // This phone's own vault, waiting for its password: nothing to say on a
    // settings page nobody can open until it is typed.
    if let Holder::Here(service) = &holder
        && !service.get().is_some_and(|vault| vault.is_unlocked())
    {
        return;
    }
    adopt(app, shell, &holder, &server).await;
    let config = shell.snapshot();
    // Asked once for the whole sync, to say "not allowed" in a sentence of
    // ours rather than as whatever the read would fail with. Unknown when
    // the native side could not answer, and then each step tries anyway.
    let status = ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().status().await });
    let native = match status.await {
        Ok(native) => Some(native),
        Err(e) => {
            tracing::debug!(error = %e, "phone: no status from the native side");
            None
        }
    };

    if config.usage {
        let result = usage(app, shell, &holder, native.as_ref()).await;
        note(shell, Feature::Usage, result);
    }
    if config.guard {
        let result = guard(app, shell, &holder).await;
        note(shell, Feature::Guard, result);
    } else {
        // Told every time, not only when it seems to be running: the native
        // side keeps its own copy of whether it is on, which a phone that
        // lost its settings here, or a switch turned off while the native
        // side could not be told, would leave saying yes -- and its service
        // would start enforcing again the moment a missing permission was
        // granted, or the phone restarted. Unless the switch was turned on
        // since this sync read it: turning it on asked for a sync of its own,
        // which hands the guard its limits, and stopping it now would only
        // undo that for a while.
        let _switch = shell.hold_guard_switch().await;
        if !shell.snapshot().guard {
            let stop = ask(app, Some(NATIVE_LIMIT), |app| async move {
                app.phone().set_guard(&GuardConfig::default()).await
            })
            .await;
            if let Err(e) = stop {
                tracing::debug!(error = %e, "phone: the guard could not be told to stop");
            }
        }
    }
    if config.health {
        let result = health(app, shell, &holder, native.as_ref(), None, false).await;
        // Turned off by hand while this ran -- which paused the source on the
        // computer and cleared the last error -- how it ended is nothing to
        // show any more, least of all a batch refused because the source had
        // just been paused. Turned off by the sync itself, its source gone,
        // it is what to show; that leaves no source kept.
        let now = shell.snapshot();
        if now.health || now.health_source.is_none() {
            match result {
                Ok(()) => note(shell, Feature::Health, Ok(())),
                Err(HealthError::Sentence(error)) => note_err(shell, Feature::Health, error),
                Err(HealthError::Quiet) => {}
            }
        }
    }
    super::calendars_shell::step(app, shell, &holder, None).await;
    super::contacts_shell::step(app, shell, &holder, None).await;
}

/// Keep what became of `feature`'s step for the settings page, and say a
/// failure in the log too -- at `info`, since the commonest is the vault
/// locked on the computer, every ten minutes until somebody opens it.
fn note(shell: &Shell, feature: Feature, result: Result<(), String>) {
    if let Err(error) = &result {
        tracing::info!(?feature, %error, "phone: sync step failed");
    }
    shell.change_quietly(|c| c.record(feature, result, Timestamp::now()));
}

/// Record a failed sync step already reduced to its sentence.
fn note_err(shell: &Shell, feature: Feature, error: String) {
    note(shell, feature, Err(error));
}

/// Record a background Health failure on the settings page, when there is a
/// Shell to hold it and Health is on.
pub(super) fn note_health_failure(app: &AppHandle, error: String) {
    if let Some(shell) = app.try_state::<Shell>()
        && shell.snapshot().health
    {
        note_err(shell.inner(), Feature::Health, error);
    }
}

/// Remember that the person disconnected on purpose (or reconnected).
pub(crate) fn set_disconnected(app: &AppHandle, on: bool) {
    if let Some(shell) = app.try_state::<Shell>() {
        shell.change_quietly(|c| c.disconnected = on);
    }
}

/// The pairing `id` was forgotten: do not let a background pass resume it.
/// Whether it was the computer this phone last used.
pub(crate) fn note_forgotten(app: &AppHandle, id: &str) -> bool {
    app.try_state::<Shell>().is_some_and(|shell| {
        shell.change_quietly(|c| {
            let used = c.server == id;
            c.disconnected |= used;
            used
        })
    })
}

/// Make the settings' cursors belong to the computer this phone is connected
/// to now, starting them over when they belonged to another pairing -- the
/// native side's health reading too, since the source it will send to has
/// none of what was read for the old one. A backup of this phone's own vault
/// brought back starts them over too ([`PhoneConfig::adopt_copy`]).
pub(super) async fn adopt(app: &AppHandle, shell: &Shell, holder: &Holder, server: &str) {
    let copy = holder.copy();
    let (paired, restored) =
        shell.change_quietly(|c| (c.adopt_server(server), c.adopt_copy(&copy)));
    if restored {
        tracing::info!("phone: another copy of the vault; everything is sent again");
    }
    if paired {
        tracing::info!("phone: a new pairing; usage and health start over");
        if let Err(e) = reset_health(app).await {
            tracing::warn!(error = %e, "phone: health reading could not be started over");
        }
    }
}

/// Step 1: the app usage since the cursor, to Screen time.
async fn usage(
    app: &AppHandle,
    shell: &Shell,
    holder: &Holder,
    native: Option<&NativeStatus>,
) -> Result<(), String> {
    if let Some(native) = native {
        if !native.usage_available {
            return Err(platform::USAGE_UNAVAILABLE.to_string());
        }
        if !native.usage_permitted {
            return Err(platform::USAGE_NOT_ALLOWED.to_string());
        }
    }
    let config = shell.snapshot();
    let device = shell.device(&config);
    let since = beats::since(config.usage_cursor_ms, Timestamp::now().as_millisecond());
    let from = config.usage_open_from_ms;
    let read = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().usage_since(since, from).await
    })
    .await
    .map_err(|e| e.to_string())?;
    let clip = config.usage_clip_ms;
    let runs = read.runs.iter().map(|run| {
        Run { app: &run.app, name: &run.name, start_ms: run.start_ms, end_ms: run.end_ms }
            .after(clip)
    });
    let beats = beats::heartbeats(runs, read.now_ms);
    for batch in beats::batches(&beats) {
        let args = json!({ "device": device, "collector": platform::NAME, "beats": batch });
        holder.call("record_screen_time", args).await.map_err(|e| holder.said(&e))?;
    }
    let sent = UsageSent {
        server: &config.server,
        sent_as: &device,
        clip_ms: clip,
        now_ms: read.now_ms,
        open_from_ms: read.open_from_ms,
    };
    shell.change_quietly(|c| {
        let name_now = shell.device(c);
        c.usage_sent(sent, &name_now);
    });
    Ok(())
}

/// Step 2: the computer's limits, handed to the guard.
async fn guard(app: &AppHandle, shell: &Shell, holder: &Holder) -> Result<(), String> {
    let answer =
        holder.call("screen_time_collector", json!({})).await.map_err(|e| holder.said(&e))?;
    // Passed through as the vault keeps them: the native side reads what it
    // enforces, and a field added to a limit later reaches it untouched.
    // A computer on a build from before limits answers without the key at
    // all -- not "no limits", but nothing to say about them. Handing the guard
    // an empty list then would make an iPhone forget every app chosen for a
    // limit, so the guard keeps what it has.
    let Some(limits) = answer.get("limits").and_then(Value::as_array).cloned() else {
        return Err(platform::NO_LIMITS.to_string());
    };
    // The switch read again, under its lock: turned off since this sync
    // began, the guard is told to stop -- as turning it off told it, maybe a
    // moment ago -- rather than started again on the limits just fetched.
    let _switch = shell.hold_guard_switch().await;
    let config = if shell.snapshot().guard {
        GuardConfig { enabled: true, limits }
    } else {
        GuardConfig::default()
    };
    ask(app, Some(NATIVE_LIMIT), move |app| async move { app.phone().set_guard(&config).await })
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Why a health step stopped: `Quiet` is a background wake finding the phone
/// or computer locked (nothing to show, retry later); `Sentence` is a line for
/// the settings page.
enum HealthError {
    Quiet,
    Sentence(String),
}

fn phone_err(error: PhoneError, background: bool) -> HealthError {
    match error {
        PhoneError::Locked(message) if background => {
            tracing::debug!(%message, "phone: background health read skipped while locked");
            HealthError::Quiet
        }
        PhoneError::Locked(message) => HealthError::Sentence(message),
        other => HealthError::Sentence(other.to_string()),
    }
}

/// Step 3: the health data read since the last commit, to the Health source
/// bound to this phone. `background` bounds the read/route work and treats a
/// locked phone quietly; `deadline` stops between rounds.
async fn health(
    app: &AppHandle,
    shell: &Shell,
    holder: &Holder,
    native: Option<&NativeStatus>,
    deadline: Option<tokio::time::Instant>,
    background: bool,
) -> Result<(), HealthError> {
    if let Some(native) = native {
        if !native.health_available {
            return Err(HealthError::Sentence(
                native.health_note.clone().unwrap_or_else(|| platform::HEALTH_UNAVAILABLE.into()),
            ));
        }
        if !native.health_permitted {
            return Err(HealthError::Sentence(platform::HEALTH_NOT_ALLOWED.to_string()));
        }
    }
    let config = shell.snapshot();
    // The computer said the source is paused: the timer's syncs read nothing
    // until somebody asks for one (see `PhoneConfig::health_paused`). Not
    // asked of the computer first, on every sync -- any read but the ingest
    // itself counts as somebody at the vault there, and a phone asking every
    // ten minutes would keep the vault from ever locking itself.
    if config.health_paused {
        return Err(HealthError::Sentence(paused_words(holder)));
    }
    let source = match config.health_source {
        Some(source) => source,
        None if background => return Err(HealthError::Quiet),
        // A new pairing, or a source bound whose reading could not be
        // started over: bind one on this computer now, and keep it once the
        // reading has started over for it.
        None => {
            let bound =
                connect(shell, holder).await.map_err(|e| HealthError::Sentence(holder.said(&e)))?;
            reset_health(app).await.map_err(|e| phone_err(e, background))?;
            keep_source(shell, &config.server, &bound.id);
            if bound.paused {
                return Err(HealthError::Sentence(paused(shell, holder)));
            }
            bound.id
        }
    };
    let mut sent = false;
    let mut unmatched = 0u64;
    for _ in 0..MAX_HEALTH_ROUNDS {
        if deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline) {
            break;
        }
        // Turned off, or the source no longer this one's, while this sync
        // ran: stopped before a read, which leaves nothing half done -- never
        // between a send and its commit.
        let now = shell.snapshot();
        if !now.health || now.health_source.as_deref() != Some(source.as_str()) {
            return Ok(());
        }
        let limit = background.then_some(BACKGROUND_HEALTH_LIMIT);
        let include_routes = !background;
        let read = ask(app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone().health_read(limit, include_routes).await
        })
        .await
        .map_err(|e| phone_err(e, background))?;
        for call in super::health::chunks(read.batch, super::health::CHUNK) {
            let has_doses =
                call.get("doses").and_then(Value::as_array).is_some_and(|d| !d.is_empty());
            let n = send(app, shell, holder, &source, call, background).await?;
            if has_doses {
                unmatched += n;
                shell.change_quietly(|c| c.health_unmatched_doses = unmatched);
            }
            sent = true;
        }
        // Committed even when there was nothing to send: the cursor may have
        // moved past deletions, which the vault keeps no record of.
        let cursor = read.cursor;
        ask(
            app,
            Some(NATIVE_LIMIT),
            move |app| async move { app.phone().health_commit(&cursor).await },
        )
        .await
        .map_err(|e| phone_err(e, background))?;
        if !read.more {
            break;
        }
    }
    // Nothing new, every read committed: now and then an empty batch, which
    // the computer takes as word that this phone still sends. On an iPhone
    // it also hides access to Health turned off in the phone's settings --
    // HealthKit reads a refused type as empty, so the phone cannot tell
    // that from nothing recorded, and neither could the computer's notice.
    if !sent
        && !deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline)
        && super::health::heartbeat_due(shell.snapshot().health_heard_at, Timestamp::now())
    {
        send(app, shell, holder, &source, super::health::empty(platform::NAME), background).await?;
    }
    Ok(())
}

/// One `record_phone_health` call into `source`, answering the unmatched dose
/// count in its report and what the settings page says when it was refused.
async fn send(
    app: &AppHandle,
    shell: &Shell,
    holder: &Holder,
    source: &str,
    batch: Value,
    background: bool,
) -> Result<u64, HealthError> {
    let args = json!({ "sourceId": source, "batch": batch });
    match holder.call("record_phone_health", args).await {
        Ok(report) => {
            shell.change_quietly(|c| c.health_heard_at = Some(Timestamp::now()));
            Ok(report.get("dosesUnmatched").and_then(Value::as_u64).unwrap_or(0))
        }
        Err(e) if e.code == codes::NOT_FOUND || e.code == codes::FORBIDDEN => {
            Err(HealthError::Sentence(gone(app, shell, holder, source).await))
        }
        Err(e) if e.code == codes::INVALID && e.message == PAUSED_PHONE_SOURCE => {
            Err(HealthError::Sentence(paused(shell, holder)))
        }
        Err(e) if e.code == codes::LOCKED && background => Err(HealthError::Quiet),
        Err(e) => Err(HealthError::Sentence(holder.said(&e))),
    }
}

/// The computer refused a batch because this phone's source is paused there:
/// remembered, so the timer's syncs stop reading batches only to have them
/// refused. Answers what the settings page says.
fn paused(shell: &Shell, holder: &Holder) -> String {
    shell.change_quietly(|c| c.health_paused = true);
    paused_words(holder)
}

fn paused_words(holder: &Holder) -> String {
    let words = if holder.here() { platform::HEALTH_PAUSED_HERE } else { platform::HEALTH_PAUSED };
    words.to_string()
}

/// The source this phone sent to was deleted on the computer, or bound to
/// another device there. Somebody did that on purpose, and Health there says
/// readings stop until it is connected again -- so this phone stops sending,
/// rather than quietly binding a new source the person just deleted. Turning
/// Health on again binds a new one, and reads everything from the start.
/// Answers what the settings page says.
async fn gone(app: &AppHandle, shell: &Shell, holder: &Holder, source: &str) -> String {
    tracing::info!("phone: health source gone; Health is off");
    shell.change_quietly(|c| {
        if c.health_source.as_deref() == Some(source) {
            c.health = false;
            c.health_source = None;
        }
    });
    // Started over now, for whichever source comes next. One that fails here
    // is made when Health is turned on again: with no source kept, the one
    // bound then is a different one, and the reading starts over for it.
    if let Err(e) = reset_health(app).await {
        tracing::warn!(error = %e, "phone: health reading could not be started over");
    }
    let words = if holder.here() {
        platform::HEALTH_SOURCE_GONE_HERE
    } else {
        platform::HEALTH_SOURCE_GONE
    };
    words.to_string()
}

/// The source `id` as the computer holds it now (a `HealthSource`, as JSON),
/// or none when it holds no such source.
async fn held_source(holder: &Holder, id: &str) -> CommandResult<Option<Value>> {
    let sources = holder.call("list_health_sources", json!({})).await?;
    let held = sources
        .as_array()
        .into_iter()
        .flatten()
        .find(|source| source.get("id").and_then(Value::as_str) == Some(id));
    Ok(held.cloned())
}

fn is_paused(source: &Value) -> bool {
    source.get("paused").and_then(Value::as_bool).unwrap_or(false)
}

/// A Health source bound to this phone on the computer.
struct Bound {
    id: String,
    paused: bool,
}

/// Bind a Health source to this phone on the computer it is connected to --
/// the one already bound to it, or a new one. Not kept here: see
/// [`keep_source`].
async fn connect(shell: &Shell, holder: &Holder) -> CommandResult<Bound> {
    let name = shell.device(&shell.snapshot());
    let args = json!({ "connector": platform::CONNECTOR, "name": name });
    let answer = holder.call("connect_phone_health", args).await?;
    let id = answer
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            CommandError::new(codes::INTERNAL, "the computer bound a health source with no id")
        })?;
    Ok(Bound { id, paused: is_paused(&answer) })
}

/// Keep `id` as the source this phone sends to -- only once the native
/// side's reading was started over for it, when it is not the one kept
/// before. Kept first and the reset failing, the next sync would find a
/// source kept, never start over, and send on from where the old source's
/// reading had got to: the new source would never get what came before.
/// Only for the pairing `server` it was bound on; one made meanwhile has
/// its own.
fn keep_source(shell: &Shell, server: &str, id: &str) {
    shell.change_quietly(|c| {
        if c.server == server {
            c.health_source = Some(id.to_string());
        }
    });
}

/// Tell the native side to forget where its health reading had got to, so
/// the next read starts over: for a source that has none of it yet.
async fn reset_health(app: &AppHandle) -> jatayu_phone::Result<()> {
    ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().health_reset().await }).await
}

/// Clear one kind's native anchor under the sync lock, so an in-flight read
/// cannot commit its old anchor over the clear. Zeroes the unmatched-dose
/// count for medications.
pub(super) async fn reset_health_kind(app: &AppHandle, kind: &str) -> CommandResult<()> {
    let shell = app.state::<Shell>();
    let _not_beside_a_sync = shell.finished.lock().await;
    if kind == "medications" {
        shell.change_quietly(|c| c.health_unmatched_doses = 0);
    }
    ask(app, Some(NATIVE_LIMIT), move |app| {
        let kind = kind.to_string();
        async move { app.phone().health_reset_kind(&kind).await }
    })
    .await
    .map_err(native_error)?;
    Ok(())
}

/// Turning Health on: bind a source in the vault this phone uses -- its own,
/// or the one on the computer it is connected to -- now, so the person learns
/// at once that it cannot be done (the vault locked, nothing paired) rather
/// than from the sync's last error later.
/// The computer resumes the source if it was paused, as turning Health off
/// left it.
///
/// Under the sync lock. A sync running beside this could commit a health
/// read made for the old source after this started the reading over for the
/// new one, and the new source would never get the data before it.
pub(super) async fn connect_now(app: &AppHandle) -> CommandResult<()> {
    let holder = holder(app);
    let Some(server) = holder.id() else { return Err(no_vault()) };
    let shell = app.state::<Shell>();
    let _not_beside_a_sync = shell.hold_sync().await;
    adopt(app, &shell, &holder, &server).await;
    let config = shell.snapshot();
    let bound = connect(&shell, &holder).await?;
    if config.health_source.as_deref() != Some(bound.id.as_str()) {
        reset_health(app).await.map_err(native_error)?;
        keep_source(&shell, &config.server, &bound.id);
    }
    Ok(())
}

/// Turning Health off: pause the phone's source on the computer too, so it
/// does not wait there for readings that will not come -- the computer says
/// "No health data from your phone" every day about a source that has gone
/// quiet without being paused. Best effort and never long: Health is off on
/// the phone whether or not this worked, and a source left unpaused costs
/// the person a notice, not their data.
pub(super) async fn pause_source(app: &AppHandle, id: &str) {
    let holder = holder(app);
    match tokio::time::timeout(PAUSE_LIMIT, pause(&holder, id)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::info!(code = %e.code, "phone: the health source was not paused"),
        Err(_) => tracing::info!("phone: the computer did not pause the health source in time"),
    }
}

/// `id` paused on the computer, as its card there pauses it. A source the
/// computer no longer holds has nothing to pause.
async fn pause(holder: &Holder, id: &str) -> CommandResult<()> {
    let Some(mut held) = held_source(holder, id).await? else { return Ok(()) };
    if is_paused(&held) {
        return Ok(());
    }
    if let Some(fields) = held.as_object_mut() {
        fields.insert("paused".to_string(), Value::Bool(true));
    }
    holder.call("save_health_source", json!({ "source": held })).await?;
    Ok(())
}

/// Sync the calendars, the contacts and Health only, headlessly, for one
/// background wake: into this phone's own vault, or over a `RemoteClient`
/// resumed for this pass, never `state.connect` or a device-key unlock. The
/// calendars and contacts first: they are read in a moment and seldom sent,
/// and Health takes whatever time there is, where `health` says it can be read
/// from here. The contacts on an iPhone alone. Holds the sync
/// lock with `try_lock` only so it never interleaves a foreground sync's
/// cursor, and leaves the foreground counters alone.
pub(super) async fn sync_headless(
    app: &AppHandle,
    holder: Holder,
    deadline: tokio::time::Instant,
    with_health: bool,
) -> bool {
    let Some(shell) = app.try_state::<Shell>() else { return false };
    let shell = shell.inner();
    let Ok(_not_beside_a_sync) = shell.finished.try_lock() else {
        tracing::debug!("phone: background sync skipped beside another");
        return true;
    };
    let config = shell.snapshot();
    let health_on =
        with_health && config.health && !config.health_paused && config.health_source.is_some();
    let contacts_on = platform::NAME == "ios" && config.contacts.on;
    let nothing = !health_on && !contacts_on && config.calendars.chosen.is_empty();
    if (config.disconnected && !holder.here()) || nothing {
        return true;
    }
    // `status` is idle-exempt and tells us whether the computer's vault is
    // open before reading anything (or resetting the idle lock timer).
    match holder.call("status", json!({})).await {
        Ok(status) => {
            if status.get("unlocked").and_then(Value::as_bool) != Some(true) {
                tracing::debug!("phone: background sync skipped while the vault is locked");
                return true;
            }
        }
        Err(e) if crate::phone::plan::quiet_error(&e.code) => return true,
        Err(e) => {
            if health_on {
                note_err(shell, Feature::Health, holder.said(&e));
            }
            return false;
        }
    }
    let Some(server) = holder.id() else { return true };
    adopt(app, shell, &holder, &server).await;
    let calendars = super::calendars_shell::step(app, shell, &holder, Some(deadline)).await;
    let contacts =
        !contacts_on || super::contacts_shell::step(app, shell, &holder, Some(deadline)).await;
    let others = calendars && contacts;
    // Turned off by a new pairing just now, too.
    if !health_on || !shell.snapshot().health {
        return others;
    }
    let status =
        ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().status().await }).await;
    let native = match status {
        Ok(native) => Some(native),
        Err(PhoneError::Locked(_)) => return others,
        Err(e) => {
            note_err(shell, Feature::Health, e.to_string());
            return false;
        }
    };
    match health(app, shell, &holder, native.as_ref(), Some(deadline), true).await {
        Ok(()) => {
            let now = shell.snapshot();
            if now.health || now.health_source.is_none() {
                note(shell, Feature::Health, Ok(()));
            }
            others
        }
        Err(HealthError::Quiet) => others,
        Err(HealthError::Sentence(error)) => {
            let now = shell.snapshot();
            if now.health || now.health_source.is_none() {
                note_err(shell, Feature::Health, error);
            }
            false
        }
    }
}
