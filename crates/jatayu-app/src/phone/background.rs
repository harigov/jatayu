//! **Work while the app is closed**: for a vault the phone keeps itself
//! (`docs/plans/phone-own-vault.md`), its Health, calendars and contacts
//! included, and, headlessly, those sent to a remote vault without attaching a session or
//! unlocking the computer.
//!
//! The phone's system hands the app time when it decides: iOS's background
//! tasks and HealthKit background delivery, Android's WorkManager. The native
//! side says so through the background channel; this runs the pass in the
//! time given, answers, and asks for the next turn. While the app is in front
//! the native side hears what job or routine is running, so that when the app
//! goes behind it can have the system keep it going at once; behind, it hears
//! the moment that ends.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use jatayu_phone::{BackgroundEvent, PhoneExt, Wake};
use jatayu_service::service::{Service, blocking};
use jiff::Timestamp;
use tauri::{AppHandle, Manager};
use tokio::sync::watch;

use super::native::{NATIVE_LIMIT, ask};
use super::platform;
use super::status::said;
use crate::state::{AppState, SessionHandle};

/// Whether the app is in front, as the native side last said. Initialised
/// from the native state at startup (a cold background launch starts behind).
static IN_FRONT: AtomicBool = AtomicBool::new(true);

/// One background pass at a time: a HealthKit observer firing while a
/// scheduled pass runs joins it rather than starting another.
static PASSING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Cancellation senders for running passes, by id, so `Expired` can stop one.
fn passes() -> &'static Mutex<HashMap<String, watch::Sender<bool>>> {
    static PASSES: OnceLock<Mutex<HashMap<String, watch::Sender<bool>>>> = OnceLock::new();
    PASSES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether a watch on work that keeps going behind the app is running.
static KEEPING: AtomicBool = AtomicBool::new(false);

/// Whether the watch that tells the native side what is running, while the
/// app is in front, is running.
static TELLING: AtomicBool = AtomicBool::new(false);

/// How often work kept going behind the app is looked at, to let the system
/// know the moment it has ended.
const KEEP_LOOK: Duration = Duration::from_secs(10);

/// How often what is running is looked at while the app is in front. iOS
/// takes a request to keep work going only while the app is in front, so the
/// native side has to know before the person leaves (see [`tell_in_front`]).
const FRONT_LOOK: Duration = Duration::from_secs(5);

/// Whether the app is in front now.
pub(crate) fn in_front() -> bool {
    IN_FRONT.load(Ordering::Relaxed)
}

/// The native side's answer now, falling back to the last event.
pub(crate) async fn foreground_now(app: &AppHandle) -> bool {
    let foreground = app.phone().app_foreground().await.unwrap_or_else(|_| in_front());
    IN_FRONT.store(foreground, Ordering::Relaxed);
    foreground
}

/// Listen to the background channel, for the life of the process.
pub(crate) fn start(app: &AppHandle) {
    let initial = app.clone();
    tauri::async_runtime::spawn(async move {
        let foreground = initial.phone().app_foreground().await.unwrap_or(true);
        IN_FRONT.store(foreground, Ordering::Relaxed);
        if foreground {
            tell_in_front(&initial);
        }
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let heard = app.clone();
        let watching = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone()
                .watch_background(move |event| {
                    let app = heard.clone();
                    tauri::async_runtime::spawn(async move { on_event(&app, event).await });
                })
                .await
        })
        .await;
        if let Err(e) = watching {
            tracing::warn!(error = %e, "phone: the background channel could not be watched");
        }
    });
}

/// The service holding a vault on this phone, when the app is looking at one.
fn local(app: &AppHandle) -> Option<Arc<Service>> {
    app.try_state::<AppState>().and_then(|state| state.local_service())
}

async fn on_event(app: &AppHandle, event: BackgroundEvent) {
    match event {
        BackgroundEvent::Pass { id, seconds } => {
            let (tx, rx) = watch::channel(false);
            passes().lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), tx);
            let ok = run_pass(app, seconds, rx).await;
            passes().lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            let done = ask(app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().background_done(&id, ok).await
            })
            .await;
            if let Err(e) = done {
                tracing::debug!(error = %e, "phone: the end of a background pass was not heard");
            }
            reschedule(app).await;
        }
        // iOS wants its time back: signal the pass to stop; whatever it was
        // doing is written down as it goes, and what was left is picked up
        // next time.
        BackgroundEvent::Expired { id } => {
            tracing::debug!(%id, "phone: the system took a background pass's time back");
            if let Some(tx) = passes().lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
                let _ = tx.send(true);
            }
        }
        BackgroundEvent::Foreground => {
            IN_FRONT.store(true, Ordering::Relaxed);
            super::player::came_to_front();
            crate::handoff::sweep(crate::handoff::LINGER);
            // Before anything is asked of the computer, here or by the page.
            if let SessionHandle::Remote(remote) = app.state::<AppState>().session() {
                remote.client.woke();
            }
            if let Some(service) = local(app) {
                // Catch up on what came due while the app was closed.
                service.wake_scheduler();
                service.wake_jobs();
            }
            if let SessionHandle::Remote(remote) = app.state::<AppState>().session() {
                crate::remote::settle_pending(app, &remote).await;
                // The keyboard may have been turned on in the phone's
                // settings since. Nothing here waits for it.
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    super::keyboard::settle(&app, &remote.client).await;
                });
            }
            tell_in_front(app);
            // What was pressed on the lock screen with no connection.
            let pressed = app.clone();
            tauri::async_runtime::spawn(async move { super::sitting::apply(&pressed).await });
            // A workout that ended with the phone locked can be saved now.
            super::workout_shell::nudge();
            reschedule(app).await;
        }
        BackgroundEvent::Background => {
            IN_FRONT.store(false, Ordering::Relaxed);
            if local(app).is_some() {
                keep_going(app);
            }
            reschedule(app).await;
            // Last: it may wait for a computer that does not answer, longer
            // than the system lets the app run.
            super::notify_shell::refresh_coming(app).await;
        }
    }
}

/// A pass in the `seconds` the system gave. One pass at a time; a second
/// arriving meanwhile is answered `ok` because the running pass reads the
/// latest data. Cancellation from `Expired` or the outer timeout drops the
/// in-flight work before any uncommitted cursor is written.
async fn run_pass(app: &AppHandle, seconds: u64, mut cancel: watch::Receiver<bool>) -> bool {
    let Ok(_only_one) = PASSING.try_lock() else {
        tracing::debug!("phone: a background pass is already running");
        return true;
    };
    // A few seconds kept back for answering and asking for the next turn.
    let budget = Duration::from_secs(seconds.saturating_sub(3).max(1));
    let work = run_pass_inner(app, budget);
    tokio::select! {
        result = tokio::time::timeout(budget + Duration::from_secs(2), work) => {
            match result {
                Ok(ok) => ok,
                Err(_) => {
                    tracing::debug!("phone: a background pass ran out of time");
                    false
                }
            }
        }
        _ = cancel.changed() => {
            tracing::debug!("phone: a background pass was cancelled");
            false
        }
    }
}

async fn run_pass_inner(app: &AppHandle, budget: Duration) -> bool {
    if !in_front()
        && let Some(SessionHandle::Remote(remote)) =
            app.try_state::<AppState>().map(|state| state.session())
    {
        remote.client.woke();
    }
    // First, as it is small: what was pressed on the lock screen, and the
    // workouts still to be ended in Apple Health, which may have to wait for
    // the vault.
    super::sitting::apply(app).await;
    let looked = tokio::time::timeout(budget / 3, super::workout_shell::look(app)).await;
    if looked.is_err() {
        tracing::debug!("phone: the workouts being recorded were not looked up in time");
    }
    let session = app.try_state::<AppState>().map(|state| state.session());
    let has_remote_session = matches!(session, Some(SessionHandle::Remote(_)));
    let has_local_vault = super::local::has_vault(app);
    let is_ios = platform::NAME == "ios";
    let (foreground, protected) = app.phone().app_state().await.unwrap_or((false, false));
    let _ = foreground;
    let shell = app.try_state::<super::sync::Shell>();
    let config = shell.as_ref().map(|s| s.snapshot());
    let disconnected = config.as_ref().is_some_and(|c| c.disconnected);
    let sends = config.as_ref().is_some_and(|c| {
        c.health_source.is_some() || !c.calendars.chosen.is_empty() || (is_ios && c.contacts.on)
    });
    let server = config.as_ref().map(|c| c.server.clone()).unwrap_or_default();

    match super::plan::pass_path(
        has_remote_session,
        has_local_vault,
        is_ios,
        protected,
        disconnected,
        sends,
    ) {
        super::plan::PassPath::Skip => true,
        super::plan::PassPath::Local => {
            // A background launch may have started the app for this alone.
            super::local::open(app).await;
            let Some(service) = local(app) else { return false };
            let begun = tokio::time::Instant::now();
            // The phone's own calendars, contacts and Health first, in a
            // third of the time: a wake may be HealthKit's own, saying there is something
            // new, and a read from this phone into this phone is quick. An
            // iPhone's are readable only while it is unlocked; an Android
            // phone reads its calendars here and leaves Health for the app.
            if !is_ios || protected {
                let holder = super::sync::Holder::Here(service.clone());
                let health = platform::HEALTH_BEHIND;
                super::sync::sync_headless(app, holder, begun + budget / 3, health).await;
            }
            let left = budget.saturating_sub(begun.elapsed());
            let report = jatayu_service::background::pass(&service, left).await;
            super::notify_shell::refresh_coming(app).await;
            report.ran
        }
        super::plan::PassPath::RemoteSession => {
            let Some(SessionHandle::Remote(remote)) = session else { return false };
            let deadline = tokio::time::Instant::now() + budget;
            let holder = super::sync::Holder::Computer(remote.client.clone());
            super::sync::sync_headless(app, holder, deadline, true).await
        }
        super::plan::PassPath::Headless => {
            if server.is_empty() {
                return true;
            }
            let client = match crate::remote::resume(&server).await {
                Ok(client) => client,
                Err(e) if crate::phone::plan::quiet_error(&e.code) => {
                    tracing::debug!(code = %e.code, "phone: background resume skipped quietly");
                    return true;
                }
                Err(e) => {
                    super::sync::note_health_failure(app, said(&e));
                    return false;
                }
            };
            let deadline = tokio::time::Instant::now() + budget;
            let holder = super::sync::Holder::Computer(Arc::new(client));
            super::sync::sync_headless(app, holder, deadline, true).await
        }
    }
}

/// Ask the system for the next wake, or cancel it. The wanted wake is the
/// earlier of a local vault's next turn and one hour from now when Health is
/// on (and not paused), a calendar is chosen or contacts are sent, unless the computer they go to
/// was disconnected, or when a workout has still to be ended in Apple Health.
/// HealthKit background delivery is turned on/off alongside.
pub(crate) async fn reschedule(app: &AppHandle) {
    let local_active = super::local::has_vault(app);
    let local_at = if local_active {
        match local(app) {
            Some(service) => blocking(move || Ok(jatayu_service::background::next_wake(&service)))
                .await
                .ok()
                .flatten()
                .map(|t| t.as_second()),
            None => None,
        }
    } else {
        None
    };
    let config = app.try_state::<super::sync::Shell>().map(|s| s.snapshot());
    let is_ios = platform::NAME == "ios";
    let health_on = is_ios
        && config.as_ref().is_some_and(|c| {
            c.health
                && !c.health_paused
                && (local_active || !c.disconnected)
                && c.health_source.is_some()
                && !c.server.is_empty()
        });
    // An Android phone reads its calendars from behind only into a vault of
    // its own: nothing there resumes a pairing with the app shut.
    let calendars_on = (is_ios || local_active)
        && config.as_ref().is_some_and(|c| {
            !c.calendars.chosen.is_empty()
                && (local_active || !c.disconnected)
                && !c.server.is_empty()
        });
    let contacts_on = is_ios
        && config.as_ref().is_some_and(|c| {
            c.contacts.on && (local_active || !c.disconnected) && !c.server.is_empty()
        });
    let workouts_on = is_ios && config.as_ref().is_some_and(|c| !c.health_workouts.is_empty());
    let choice = super::plan::reschedule(
        local_active,
        local_at,
        health_on || calendars_on || contacts_on || workouts_on,
        Timestamp::now().as_second(),
    );
    if is_ios {
        let asked = ask(app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone().set_health_background(health_on).await
        })
        .await;
        if let Err(e) = asked {
            tracing::debug!(error = %e, "phone: Health background delivery could not be set");
        }
    }
    if choice.cancel {
        let asked =
            ask(
                app,
                Some(NATIVE_LIMIT),
                |app| async move { app.phone().background_cancel().await },
            )
            .await;
        if let Err(e) = asked {
            tracing::debug!(error = %e, "phone: background wakes could not be cancelled");
        }
    } else {
        let wake = Wake { at: choice.at, overnight: choice.overnight };
        let asked = ask(app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone().background_schedule(wake).await
        })
        .await;
        if let Err(e) = asked {
            tracing::debug!(error = %e, "phone: the next background pass was not asked for");
        }
    }
    // Keep the local notification schedule in step when a vault is on this
    // phone; harmless otherwise.
    if local_active {
        // Not waited for: what calls this may be holding the notifications'
        // gate, as leaving a computer does.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            super::notify_shell::refresh_coming(&app).await;
        });
    }
}

/// What is running that should keep going behind the app, if anything.
async fn running(app: &AppHandle) -> Option<String> {
    let service = local(app)?;
    blocking(move || Ok(jatayu_service::background::busy(&service))).await.ok().flatten()
}

/// Tell the native side what is running (`label`), or that nothing is.
async fn busy(app: &AppHandle, label: Option<String>) {
    let told = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().background_busy(label.as_deref()).await
    })
    .await;
    if let Err(e) = told {
        tracing::debug!(error = %e, "phone: the system was not told about work in progress");
    }
}

/// While the app is in front, tell the native side what is running each time
/// that changes, so the moment the person leaves it can ask the system to
/// keep it going without waiting on Rust.
fn tell_in_front(app: &AppHandle) {
    if TELLING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Unknown to begin with, so the first look is always said.
        let mut said: Option<Option<String>> = None;
        while in_front() {
            if local(&app).is_some() {
                let now = running(&app).await;
                if said.as_ref() != Some(&now) {
                    busy(&app, now.clone()).await;
                    said = Some(now);
                }
            }
            tokio::time::sleep(FRONT_LOOK).await;
        }
        TELLING.store(false, Ordering::SeqCst);
    });
}

/// The app went behind: if a job or a routine is running, have the system
/// keep it going, and say so the moment it ends or the app is in front again.
fn keep_going(app: &AppHandle) {
    if KEEPING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(label) = running(&app).await {
            busy(&app, Some(label)).await;
            while !in_front() && running(&app).await.is_some() {
                tokio::time::sleep(KEEP_LOOK).await;
            }
            if !in_front() {
                busy(&app, None).await;
            }
        }
        KEEPING.store(false, Ordering::SeqCst);
    });
}
