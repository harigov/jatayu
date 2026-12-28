//! Workouts recorded in Apple Health, on an iPhone: the session in front and
//! the workout in Health's logger, followed until they are over.
//!
//! `sitting` says when the session in front changed ([`follow`]), and the page
//! says what the logger has (`phone_follow_workout`). A press of Finish says
//! nothing here, and may be on another device: one that is no longer in front
//! is looked up in the vault until it is over ([`look`]), soon after it left
//! the front, then every few minutes while the app runs, and in a background
//! pass. What is recorded is in `phone.json` from before Apple Health is told
//! of it until it has been told how it ended, so an app that is killed goes on
//! where it was. The rules are in [`super::workout`].

use std::sync::{Mutex, MutexGuard, PoisonError};

use jatayu_core::health::WorkoutDetail;
use jatayu_core::sitting::Sitting;
use jatayu_phone::{
    EndWorkout, FollowWorkout, PhoneExt, WorkoutAccess, WorkoutState, WorkoutStatus,
};
use jatayu_service::error::{CommandResult, codes};
use jiff::Timestamp;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use super::config::PhoneConfig;
use super::native::{NATIVE_LIMIT, ask};
use super::platform;
use super::sync::{Holder, Shell, reach};
use super::workout::{
    FollowedWorkout, LoggedWorkout, PhoneRecording, Recording, WorkoutEnd, keep, next_look,
};
use crate::state::AppState;

/// The event the page hears when what the commands answer changed.
const EVENT: &str = "phone-workout";

/// What the commands answer: `PhoneRecording` in `ui/src/lib/types/phone.ts`.
pub type Status = PhoneRecording<WorkoutAccess>;

struct Known {
    /// The key of the session in front.
    front: Option<String>,
    /// The key of the one Apple Health is to have once it is over.
    later: Option<String>,
    /// What the page was last told.
    said: Option<Status>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known { front: None, later: None, said: None });
/// One telling of Apple Health at a time: one ended must not be begun again by
/// what was decided before.
static TELLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// A session left the front, or the app came back to it.
static CHANGED: Notify = Notify::const_new();

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Look after what is recorded, for as long as the app runs. The only loop
/// that does.
pub(crate) fn start(app: &AppHandle) {
    if platform::NAME != "ios" {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut looks = 0;
        loop {
            let list = app.state::<Shell>().snapshot().health_workouts;
            if !list.is_empty() {
                // The vault is to know of every press before it is asked.
                super::sitting::apply(&app).await;
                look(&app).await;
            }
            let list = app.state::<Shell>().snapshot().health_workouts;
            let wait = next_look(&list, known().front.as_deref(), looks);
            tokio::select! {
                () = CHANGED.notified() => looks = 0,
                () = tokio::time::sleep(wait) => looks += 1,
            }
        }
    });
}

/// Look again now.
pub(super) fn nudge() {
    CHANGED.notify_one();
}

/// Have Apple Health follow the session in front, as it is now.
pub(super) async fn follow(app: &AppHandle) {
    if platform::NAME != "ios" {
        return;
    }
    let _turn = TELLING.lock().await;
    let front = super::sitting::front();
    let workout = front.as_ref().and_then(FollowedWorkout::of_sitting);
    let key = workout.as_ref().map(|w| w.key.clone());
    let before = std::mem::replace(&mut known().front, key.clone());
    if before != key {
        nudge();
    }
    let (Some(sitting), Some(workout)) = (front, workout) else { return };
    match WorkoutEnd::of_sitting(&sitting, Timestamp::now()) {
        Some(end) => finish(app, &workout.key, end).await,
        None if app.state::<Shell>().snapshot().health_workouts_off => {}
        None => record(app, workout).await,
    }
    tell(app).await;
}

/// Look up how what is recorded has ended, and have Apple Health told of what
/// has.
pub(super) async fn look(app: &AppHandle) {
    let config = app.state::<Shell>().snapshot();
    let now = Timestamp::now();
    let left = vault_left(app, &config);
    let asked = |w: &FollowedWorkout| !left && !w.too_old(now) && w.can_be_looked_up(now);
    let holder = if config.health_workouts.iter().any(asked) { reach(app).await } else { None };
    for workout in &config.health_workouts {
        let old = workout.too_old(now);
        let end = match (workout.end, &holder) {
            (Some(end), _) => Some(end),
            (None, _) if left || old => Some(WorkoutEnd::dropped(now)),
            (None, Some(holder)) if asked(workout) => looked_up(holder, &workout.key, now).await,
            _ => None,
        };
        let Some(end) = end else { continue };
        let _turn = TELLING.lock().await;
        finish(app, &workout.key, end).await;
        if old {
            forget(app, &workout.key);
        }
        tell(app).await;
    }
}

/// Whether the person disconnected from the vault this was recorded for, with
/// none on this phone in its place: nothing will ever say how it ended.
fn vault_left(app: &AppHandle, config: &PhoneConfig) -> bool {
    config.disconnected && !app.state::<AppState>().is_remote() && !super::local::has_vault(app)
}

/// How the workout called `key` ended, by the vault. None while it goes on, and
/// when the vault cannot say.
async fn looked_up(holder: &Holder, key: &str, now: Timestamp) -> Option<WorkoutEnd> {
    let (kind, id) = key.split_once(':')?;
    let session = kind == "sitting";
    let command = if session { "sitting" } else { "get_workout" };
    let answer = match holder.call(command, json!({ "id": id })).await {
        Ok(answer) => answer,
        // Deleted, moved onto a watch's own record of it, or in the vault this
        // phone used before.
        Err(e) if e.code == codes::NOT_FOUND => return Some(WorkoutEnd::dropped(now)),
        Err(e) => {
            tracing::debug!(code = %e.code, "phone: a workout could not be looked up");
            return None;
        }
    };
    let read = if session {
        serde_json::from_value::<Sitting>(answer).map(|s| WorkoutEnd::of_sitting(&s, now))
    } else {
        serde_json::from_value::<WorkoutDetail>(answer)
            .map(|d| WorkoutEnd::of_workout(&d.workout, now))
    };
    read.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "phone: the vault’s answer about a workout could not be read");
        None
    })
}

/// Be recording `workout`, as it is now. With [`TELLING`] held.
async fn record(app: &AppHandle, workout: FollowedWorkout) {
    let access = match status(app).await {
        Ok(status) => status.access,
        Err(e) => {
            tracing::debug!(error = %e, "phone: Apple Health could not be asked about workouts");
            return;
        }
    };
    let key = workout.key.clone();
    if matches!(access, WorkoutAccess::Denied | WorkoutAccess::Unavailable) {
        return forget(app, &key);
    }
    let shell = app.state::<Shell>();
    if !shell.snapshot().health_workouts.contains(&workout) {
        shell.change_quietly(|c| keep(&mut c.health_workouts, workout.clone()));
    }
    let args = FollowWorkout {
        key: workout.key,
        activity: workout.activity,
        name: workout.name,
        start_ms: workout.start.as_millisecond(),
        paused_at_ms: workout.paused_at.map(Timestamp::as_millisecond),
    };
    // Asked for the first time, the person takes as long as they like.
    let limit = (access != WorkoutAccess::Ask).then_some(NATIVE_LIMIT);
    let told =
        ask(app, limit, move |app| async move { app.phone().follow_workout(&args).await }).await;
    match told {
        Ok(WorkoutState::Live) => known().later = None,
        Ok(WorkoutState::Later) => known().later = Some(key),
        Ok(WorkoutState::Denied | WorkoutState::Unavailable) => forget(app, &key),
        Err(e) => tracing::debug!(error = %e, "phone: Apple Health does not follow the workout"),
    }
}

/// Have Apple Health hold the workout called `key` as it ended, and be done
/// with it. One it cannot be told of, as while the phone is locked, stays on
/// the list with its end. Nothing for one that is not on the list, and an end
/// decided before stands. With [`TELLING`] held.
async fn finish(app: &AppHandle, key: &str, end: WorkoutEnd) {
    let ended = app.state::<Shell>().change_quietly(|c| {
        let workout = c.health_workouts.iter_mut().find(|w| w.key == key)?;
        let end = *workout.end.get_or_insert(end);
        Some((workout.clone(), end))
    });
    let Some((workout, end)) = ended else { return };
    let args = EndWorkout {
        key: workout.key,
        activity: workout.activity,
        name: workout.name,
        start_ms: workout.start.as_millisecond(),
        end_ms: end.at.max(workout.start).as_millisecond(),
        keep: end.keep,
    };
    let told =
        ask(
            app,
            Some(NATIVE_LIMIT),
            move |app| async move { app.phone().end_workout(&args).await },
        )
        .await;
    match told {
        Ok(became) => {
            tracing::debug!(?became, "phone: a workout was ended in Apple Health");
            forget(app, key);
        }
        Err(e) => tracing::info!(error = %e, "phone: a workout is still to be ended"),
    }
}

/// Take the workout called `key` off the list.
fn forget(app: &AppHandle, key: &str) {
    known().later.take_if(|later| later == key);
    let shell = app.state::<Shell>();
    if shell.snapshot().health_workouts.iter().any(|w| w.key == key) {
        shell.change_quietly(|c| c.health_workouts.retain(|w| w.key != key));
    }
}

async fn status(app: &AppHandle) -> jatayu_phone::Result<WorkoutStatus> {
    ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().workout_status().await }).await
}

/// What is recorded now, for the page.
async fn view(app: &AppHandle) -> Status {
    let on = !app.state::<Shell>().snapshot().health_workouts_off;
    let WorkoutStatus { access, live } = status(app).await.unwrap_or_default();
    // Another can still be live while the one in front waits its turn.
    let later = known().later.clone().map(|key| (Recording::Later, key));
    let (state, key) = later.or(live.map(|key| (Recording::Live, key))).unzip();
    PhoneRecording { on, access, state, key }
}

/// Tell the page, when there is something new to tell. With [`TELLING`] held.
async fn tell(app: &AppHandle) {
    let now = view(app).await;
    if known().said.as_ref() == Some(&now) {
        return;
    }
    if let Err(e) = app.emit(EVENT, &now) {
        tracing::debug!(error = %e, "phone: the page was not told of the workout");
    }
    known().said = Some(now);
}

/// Whether workouts go to Apple Health from this phone, and what is recorded.
#[tauri::command]
pub async fn phone_workout_status(app: AppHandle) -> CommandResult<Status> {
    Ok(view(&app).await)
}

/// Save workouts to Apple Health from now on, or stop. Stopping throws away
/// what is being recorded; what was saved before stays.
#[tauri::command]
pub async fn set_phone_workouts(app: AppHandle, on: bool) -> CommandResult<Status> {
    app.state::<Shell>().change(|c| c.health_workouts_off = !on)?;
    if on {
        follow(&app).await;
    } else {
        let _turn = TELLING.lock().await;
        for workout in app.state::<Shell>().snapshot().health_workouts {
            finish(&app, &workout.key, WorkoutEnd::dropped(Timestamp::now())).await;
        }
        tell(&app).await;
    }
    Ok(view(&app).await)
}

/// The workout in Health's logger, whenever it changed and when it is done.
#[tauri::command]
pub async fn phone_follow_workout(app: AppHandle, workout: LoggedWorkout) -> CommandResult<()> {
    if platform::NAME != "ios" {
        return Ok(());
    }
    let _turn = TELLING.lock().await;
    let shell = app.state::<Shell>();
    if shell.snapshot().health_workouts_off {
        return Ok(());
    }
    let followed = FollowedWorkout::of_logged(&workout);
    match WorkoutEnd::of_logged(&workout, Timestamp::now()) {
        None => record(&app, followed).await,
        Some(end) => {
            let key = followed.key.clone();
            // The last set may have come with Finish.
            if end.keep {
                shell.change_quietly(|c| keep(&mut c.health_workouts, followed));
            }
            finish(&app, &key, end).await;
            // Moved onto a watch's, the one followed until now is gone.
            nudge();
        }
    }
    tell(&app).await;
    Ok(())
}
