//! The session under way, on the phone's lock screen.
//!
//! The page hands over the one in front (`phone_show_sitting`), and this makes
//! its cards (`jatayu_core::sitting::cards`) for the native side to show. What
//! is pressed there is queued by the native side and applied here through
//! `act_on_sitting`, wherever the vault is: at once while the app runs, and
//! otherwise at the next start, foreground or background pass. A press is
//! taken off the queue only once it has been answered for, and the page hears
//! what came of it (`phone-sitting`).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jatayu_core::SittingId;
use jatayu_core::sitting::{Act, Did, Sitting, StampedAct, cards};
use jatayu_phone::{NotifyPermission, PhoneExt, SittingPress, SittingPressKind};
use jatayu_service::error::{CommandResult, codes};
use jatayu_service::push::Preview;
use jiff::Timestamp;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use super::native::{NATIVE_LIMIT, ask};
use super::notify_shell::permission;
use super::sync::{Holder, Shell};
use crate::state::{AppState, SessionHandle};

/// The event the page hears when presses from the lock screen were applied.
const EVENT: &str = "phone-sitting";

#[derive(Default)]
struct Kept {
    /// The sitting on the lock screen, as last heard of.
    front: Option<Sitting>,
    /// Whether the person reads weights in pounds, once something has said.
    pounds: Option<bool>,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept { front: None, pounds: None });
/// One telling of the native side at a time, so an older one never lands last.
static SHOWING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// One reading of the queue at a time.
static APPLYING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn kept() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Show `sitting` on the lock screen, or nothing.
#[tauri::command]
pub async fn phone_show_sitting(
    app: AppHandle,
    sitting: Option<Sitting>,
    pounds: bool,
) -> CommandResult<()> {
    let new = {
        let mut kept = kept();
        kept.pounds = Some(pounds);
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

/// Who holds the vault. A launch in the background has no session with the
/// computer, so one is resumed from the pairing.
async fn holder(app: &AppHandle) -> Option<Holder> {
    if let SessionHandle::Local(_) = app.state::<AppState>().session() {
        let config = app.state::<Shell>().snapshot();
        if !config.server.is_empty() && !config.server.starts_with("here") {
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
    Some(super::sync::holder(app))
}

/// Send what was pressed on the lock screen, and show what came of it.
pub(crate) async fn apply(app: &AppHandle) {
    let _turn = APPLYING.lock().await;
    let presses = queued(app).await;
    if presses.is_empty() {
        return;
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
    let Some(holder) = holder(app).await else { return };
    let mut changed = false;
    for (id, acts) in batches {
        let ops = acts.iter().map(|a| a.op.clone()).collect::<Vec<_>>();
        match holder.call("act_on_sitting", json!({ "id": id, "acts": acts })).await {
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
    }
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
        let unit = settings.pointer("/units/weight").and_then(Value::as_str);
        kept().pounds = unit.map(|u| u.starts_with("lb"));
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
    let (front, pounds) = {
        let kept = kept();
        (kept.front.clone(), kept.pounds.unwrap_or(false))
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
            Some(cards(&sitting, Timestamp::now(), pounds, hide))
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
