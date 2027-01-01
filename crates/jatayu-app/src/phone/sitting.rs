//! The session under way, on the phone's lock screen.
//!
//! The page hands over the one in front (`phone_show_sitting`), and this makes
//! its cards (`jatayu_core::sitting::cards`) for the native side to show. What
//! is pressed there is queued by the native side and applied here through
//! `act_on_sitting`, wherever the vault is: at once while the app runs, which
//! the native side sees to for a while after a press, and otherwise at the
//! next start, foreground or background pass. One that does not get through is
//! sent again soon ([`AGAIN`]). A press is taken off the queue only once it has
//! been answered for, and the page hears what came of it (`phone-sitting`);
//! opened before that, it asks what is still queued (`phone_sitting_presses`)
//! and shows it as done. On an iPhone the one in front is recorded
//! in Apple Health too, when it is exercise: see `workout_shell`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jatayu_core::SittingId;
use jatayu_core::health::HealthUnits;
use jatayu_core::sitting::{Act, Did, Sitting, StampedAct, cards};
use jatayu_phone::{NotifyPermission, PhoneExt, SittingPress, SittingPressKind};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::push::Preview;
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use super::native::{NATIVE_LIMIT, ask};
use super::notify_shell::permission;
use super::sync::{Holder, Shell, reach};
use super::workout_shell;

/// The event the page hears when presses from the lock screen were applied.
const EVENT: &str = "phone-sitting";

/// How long after one that failed presses are sent again, in seconds: a phone
/// just woken is often a moment away from its network. After the last of these
/// they wait for the app to be opened, or for a background pass.
const AGAIN: [u64; 8] = [1, 2, 4, 8, 15, 30, 60, 120];
/// The longest one sending may take, well inside what iOS gives a press.
const SENDING: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Kept {
    /// The sitting on the lock screen, as last heard of.
    front: Option<Sitting>,
    /// Whether what is lifted is said in pounds, once something has said.
    pounds: Option<bool>,
    /// The person turned sessions' sounds off.
    silent: bool,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept { front: None, pounds: None, silent: false });
/// One telling of the native side at a time, so an older one never lands last.
static SHOWING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// One reading of the queue at a time.
static APPLYING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Counts the times [`apply`] began to try again, so that only the newest goes
/// on trying.
static TRYING: AtomicU64 = AtomicU64::new(0);

fn kept() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The session on the lock screen, as last heard of.
pub(super) fn front() -> Option<Sitting> {
    kept().front.clone()
}

/// Show `sitting` on the lock screen, or nothing.
#[tauri::command]
pub async fn phone_show_sitting(
    app: AppHandle,
    sitting: Option<Sitting>,
    pounds: bool,
    sound: Option<bool>,
) -> CommandResult<()> {
    let new = {
        let mut kept = kept();
        kept.pounds = Some(pounds);
        kept.silent = sound == Some(false);
        let new = sitting.as_ref().is_some_and(|given| {
            given.is_open() && kept.front.as_ref().is_none_or(|have| have.id != given.id)
        });
        // The page can be behind what was pressed on the lock screen.
        let behind = matches!(
            (&kept.front, &sitting),
            (Some(have), Some(given)) if have.id == given.id && have.rev > given.rev
        );
        if !behind {
            kept.front = sitting;
        }
        new
    };
    show(&app).await;
    tauri::async_runtime::spawn(async move {
        // The end of a rest is a notification, and on Android so is the card:
        // the first session is the moment to ask, if nothing has yet.
        if new && permission(&app).await == NotifyPermission::Ask {
            match ask(&app, None, |app| async move { app.phone().notify_ask().await }).await {
                Ok(_) => show(&app).await,
                Err(e) => tracing::debug!(error = %e, "phone: the question was not shown"),
            }
        }
        // After that question, as the first one to record asks another.
        workout_shell::follow(&app).await;
        // The page is connected, so what waited for a connection can go now.
        apply(&app).await;
    });
    Ok(())
}

/// Hear presses while the app runs, and apply what was pressed before it did.
pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let presser = app.clone();
        let watching = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone()
                .watch_sitting(move || {
                    let app = presser.clone();
                    tauri::async_runtime::spawn(async move { apply(&app).await });
                })
                .await
        })
        .await;
        if let Err(e) = watching {
            tracing::info!(error = %e, "phone: presses on the lock screen will not be heard live");
        }
        apply(&app).await;
    });
}

/// What was pressed on the lock screen and has not reached the vault, for a
/// page just opened to show as done.
#[tauri::command]
pub async fn phone_sitting_presses(app: AppHandle) -> Vec<StampedAct> {
    let presses = queued(&app).await;
    let acts = presses.iter().filter_map(read);
    acts.map(|(id, act)| StampedAct { sitting: Some(id), ..act }).collect()
}

/// What the native side has queued.
async fn queued(app: &AppHandle) -> Vec<SittingPress> {
    let asked =
        ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().sitting_presses().await })
            .await;
    asked.unwrap_or_else(|e| {
        tracing::debug!(error = %e, "phone: the lock screen's presses could not be read");
        Vec::new()
    })
}

/// A queued press as the act it is, and the sitting it was pressed on.
fn read(press: &SittingPress) -> Option<(SittingId, StampedAct)> {
    let act = match press.kind {
        SittingPressKind::Done => Act::Done {
            step: press.step?,
            did: press.reps.map(|reps| Did { reps: Some(reps), ..Did::default() }),
        },
        SittingPressKind::Skip => Act::Skip { step: press.step? },
        SittingPressKind::More => Act::More { seconds: press.seconds?, step: press.step },
    };
    let id = SittingId::parse(&press.sitting).ok()?;
    Some((id, StampedAct::new(press.op.clone(), press.at.parse().ok()?, act)))
}

/// Send what was pressed on the lock screen, and show what came of it: now,
/// and again in a while if it did not get through.
pub(crate) async fn apply(app: &AppHandle) {
    if send(app).await {
        return;
    }
    // Not before: a background pass that is cut short while it waits for its
    // turn starts no trying of its own, and must not end what is going on.
    let trying = TRYING.fetch_add(1, Ordering::AcqRel) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for wait in AGAIN {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            if TRYING.load(Ordering::Acquire) != trying || send(&app).await {
                return;
            }
        }
    });
}

/// Send what is queued once. Whether nothing is left that could be sent again.
async fn send(app: &AppHandle) -> bool {
    let _turn = APPLYING.lock().await;
    let presses = queued(app).await;
    if presses.is_empty() {
        return true;
    }
    // Presses that are finished with, to come off the queue.
    let mut heard: Vec<String> = Vec::new();
    let mut batches: Vec<(SittingId, Vec<StampedAct>)> = Vec::new();
    for press in presses {
        match read(&press) {
            Some((id, act)) => match batches.iter_mut().find(|(have, _)| *have == id) {
                Some((_, acts)) => acts.push(act),
                None => batches.push((id, vec![act])),
            },
            None => {
                tracing::warn!("phone: a press on the lock screen could not be read");
                heard.push(press.op);
            }
        }
    }
    let Ok(Some(holder)) = tokio::time::timeout(SENDING, reach(app)).await else { return false };
    // The app was most likely asleep until the press, and its connection with it.
    if let Holder::Computer(client) = &holder
        && !super::background::in_front()
    {
        client.woke();
    }
    let (mut changed, mut all) = (false, true);
    for (id, acts) in batches {
        let ops = acts.iter().map(|a| a.op.clone()).collect::<Vec<_>>();
        let sending = holder.call("act_on_sitting", json!({ "id": id, "acts": acts }));
        let sent = tokio::time::timeout(SENDING, sending).await;
        match sent.unwrap_or_else(|_| Err(CommandError::new("network", "it took too long"))) {
            Ok(answer) => {
                heard.extend(ops);
                changed = true;
                took(app, &holder, answer).await;
            }
            // Gone from the vault: there is nothing left to press on.
            Err(e) if e.code == codes::NOT_FOUND => {
                heard.extend(ops);
                changed = true;
                kept().front.take_if(|front| front.id == id);
            }
            Err(e) => {
                tracing::debug!(code = %e.code, "phone: presses on the lock screen are kept");
                all = false;
            }
        }
    }
    let done = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().sitting_presses_done(&heard).await
    })
    .await;
    if let Err(e) = done {
        tracing::debug!(error = %e, "phone: the lock screen's presses stay queued");
    }
    if changed {
        show(app).await;
        workout_shell::follow(app).await;
    }
    all
}

/// Keep the sitting `act_on_sitting` answered with, and tell the page.
async fn took(app: &AppHandle, holder: &Holder, answer: Value) {
    let sitting: Sitting = match serde_json::from_value(answer) {
        Ok(sitting) => sitting,
        Err(e) => {
            tracing::warn!(error = %e, "phone: the session’s answer could not be read");
            return;
        }
    };
    let unknown = kept().pounds.is_none();
    if unknown && let Ok(settings) = holder.call("health_settings", json!({})).await {
        let units = HealthUnits::deserialize(&settings["units"]);
        kept().pounds = units.ok().map(|units| units.lifting_pounds());
    }
    if let Err(e) = app.emit(EVENT, &sitting) {
        tracing::debug!(error = %e, "phone: the page was not told of the presses");
    }
    let mut kept = kept();
    if sitting.is_open() {
        kept.front = Some(sitting);
    } else {
        kept.front.take_if(|front| front.id == sitting.id);
    }
}

/// Bring the lock screen up to what is kept.
pub(super) async fn show(app: &AppHandle) {
    let _turn = SHOWING.lock().await;
    let (front, pounds, sound) = {
        let kept = kept();
        (kept.front.clone(), kept.pounds.unwrap_or(false), !kept.silent)
    };
    // With every step pressed past there are no cards, and the phone says to
    // open the app and finish.
    let shown = match front.filter(Sitting::is_open) {
        Some(mut sitting) => {
            // Presses still waiting for a connection have already moved the
            // lock screen on, and it is not to be taken back.
            for (id, act) in queued(app).await.iter().filter_map(read) {
                if id == sitting.id {
                    sitting.act(&act);
                }
            }
            let hide = app.state::<Shell>().snapshot().notify.preview == Preview::Hidden;
            Some(cards(&sitting, Timestamp::now(), pounds, hide, sound))
        }
        None => None,
    };
    let told = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        match shown {
            Some(cards) => app.phone().show_sitting(cards).await,
            None => app.phone().hide_sitting().await,
        }
    })
    .await;
    if let Err(e) = told {
        tracing::debug!(error = %e, "phone: the session could not be shown on the lock screen");
    }
}
