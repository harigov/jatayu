//! **Work while the app is closed**, for a vault this phone keeps itself
//! (`docs/plans/phone-own-vault.md`, "Work while the app is closed").
//!
//! The phone's system hands the app time when it decides: iOS's background
//! tasks, Android's WorkManager. The native side says so through the
//! background channel; this runs a pass of the service
//! ([`jatayu_service::background::pass`]) in the time given, answers, and asks
//! for the next turn at the service's [`next_wake`]. While the app is in
//! front the native side hears what job or routine is running, so that when
//! the app goes behind it can have the system keep it going at once (iOS's
//! grace period and continued processing, Android's foreground service);
//! behind, it hears the moment that ends. A vault on a computer needs none of this: the
//! computer's own loops run all the time.
//!
//! [`next_wake`]: jatayu_service::background::next_wake

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use jatayu_phone::{BackgroundEvent, PhoneExt, Wake};
use jatayu_service::service::{Service, blocking};
use tauri::{AppHandle, Manager};

use super::native::{NATIVE_LIMIT, ask};
use crate::state::AppState;

/// Whether the app is in front, as the native side last said. In front until
/// told otherwise: the app starts in front, except for a background launch,
/// which says so before anything is raised.
static IN_FRONT: AtomicBool = AtomicBool::new(true);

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
/// native side has to know before the person leaves (see [`tell_in_front`]);
/// work begun less than this before they do is asked for late, as it leaves.
const FRONT_LOOK: Duration = Duration::from_secs(5);

/// Whether the app is in front now.
pub(crate) fn in_front() -> bool {
    IN_FRONT.load(Ordering::Relaxed)
}

/// Listen to the background channel, for the life of the process.
pub(crate) fn start(app: &AppHandle) {
    tell_in_front(app);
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
    app.state::<AppState>().local_service()
}

async fn on_event(app: &AppHandle, event: BackgroundEvent) {
    match event {
        BackgroundEvent::Pass { id, seconds } => {
            let ok = run_pass(app, seconds).await;
            let done = ask(app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().background_done(&id, ok).await
            })
            .await;
            if let Err(e) = done {
                tracing::debug!(error = %e, "phone: the end of a background pass was not heard");
            }
        }
        // The pass goes on until its own end; whatever it was doing is
        // written down as it goes, and what was left is picked up next time.
        BackgroundEvent::Expired { id } => {
            tracing::debug!(%id, "phone: the system took a background pass's time back");
        }
        BackgroundEvent::Foreground => {
            IN_FRONT.store(true, Ordering::Relaxed);
            if let Some(service) = local(app) {
                // Catch up on what came due while the app was closed.
                service.wake_scheduler();
                service.wake_jobs();
            }
            // The native side let go of any work it was keeping going as the
            // app came back; from now on it hears what is running for the
            // moment the app next leaves.
            tell_in_front(app);
        }
        BackgroundEvent::Background => {
            IN_FRONT.store(false, Ordering::Relaxed);
            if local(app).is_some() {
                super::notify_shell::schedule_here(app).await;
                schedule_next(app).await;
                keep_going(app);
            }
        }
    }
}

/// A pass in the `seconds` the system gave: open the vault if this launch has
/// not yet, run the service's pass, schedule what is coming up and ask for the
/// next turn. Whether it ran.
async fn run_pass(app: &AppHandle, seconds: u64) -> bool {
    if local(app).is_none() {
        return false;
    }
    // A background launch may have started the app for this alone.
    super::local::open(app).await;
    let Some(service) = local(app) else { return false };
    // A few seconds kept back for answering and asking for the next turn.
    let budget = Duration::from_secs(seconds.saturating_sub(3).max(1));
    let report = jatayu_service::background::pass(&service, budget).await;
    super::notify_shell::schedule_here(app).await;
    schedule_next(app).await;
    report.ran
}

/// Ask the system for time again when this vault next has something to do.
async fn schedule_next(app: &AppHandle) {
    let Some(service) = local(app) else { return };
    let at = blocking(move || Ok(jatayu_service::background::next_wake(&service))).await;
    let wake = Wake { at: at.ok().flatten().map(|t| t.as_second()), overnight: true };
    let asked = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().background_schedule(wake).await
    })
    .await;
    if let Err(e) = asked {
        tracing::debug!(error = %e, "phone: the next background pass was not asked for");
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
/// keep it going without waiting on Rust: iOS takes that request only from
/// an app still in front, and Android starts a foreground service most
/// readily then. In front, the native side only remembers what it is told.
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
