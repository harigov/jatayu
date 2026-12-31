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
//! where it was. One that was only left alone stays there after that, until the
//! vault says how it did end. While the vault cannot be asked, one that is no
//! longer done here is paused ([`hold`]).
//!
//! What was never followed here is found in the vault afterwards
//! ([`catch_up`]): done on the computer, or before the person let workouts be
//! saved. The rules are in [`super::workout`].

use std::sync::{Mutex, MutexGuard, PoisonError};

use jatayu_core::health::{Workout, WorkoutDetail};
use jatayu_core::sitting::Sitting;
use jatayu_phone::{
    EndWorkout, FollowWorkout, PhoneExt, WorkoutAccess, WorkoutEnded, WorkoutState, WorkoutStatus,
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
    FollowedWorkout, KEPT, LoggedWorkout, PhoneRecording, Recording, WorkoutEnd, keep, left_front,
    logged_as, looks_through, missed, next_look,
};
use crate::state::AppState;

/// What the vault says of a workout.
enum Answer {
    GoesOn,
    Over(WorkoutEnd),
    /// Nothing: it could not be asked, or has not heard of all of it yet.
    Unknown,
}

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
    /// When the vault was last looked through for what was missed.
    caught_up: Option<Timestamp>,
}

static KNOWN: Mutex<Known> =
    Mutex::new(Known { front: None, later: None, said: None, caught_up: None });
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
            // After those, which may be among what the vault has.
            catch_up(&app).await;
            {
                // The person may have been to the Health app and allowed it.
                let _turn = TELLING.lock().await;
                tell(&app).await;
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
    let now = Timestamp::now();
    if before != key {
        if let Some(left) = before {
            app.state::<Shell>().change_quietly(|c| left_front(&mut c.health_workouts, &left, now));
        }
        nudge();
    }
    let (Some(sitting), Some(workout)) = (front, workout) else { return };
    match WorkoutEnd::of_sitting(&sitting, now) {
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
        let answer = match &holder {
            Some(holder) if asked(workout) => looked_up(app, holder, workout, now).await,
            _ => Answer::Unknown,
        };
        let _turn = TELLING.lock().await;
        // Gone on with while the vault was asked: what it said is out of date.
        if !app.state::<Shell>().snapshot().health_workouts.contains(workout) {
            continue;
        }
        let end = match answer {
            Answer::GoesOn => continue,
            Answer::Over(end) => Some(end),
            Answer::Unknown if left || old => Some(workout.last_word(now)),
            Answer::Unknown => workout.end,
        };
        match end {
            Some(end) => finish(app, &workout.key, end).await,
            None => hold(app, workout, now).await,
        }
        if old {
            forget(app, &workout.key);
        }
        tell(app).await;
    }
}

/// Have Apple Health hold what was done lately and never followed here. Nothing
/// is asked of the person for it. What cannot be told now, as while the phone is
/// locked, is found again at the next look.
async fn catch_up(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let config = shell.snapshot();
    let now = Timestamp::now();
    if config.health_workouts_off
        || config.health_workouts_here_only
        || vault_left(app, &config)
        || !looks_through(known().caught_up, now)
        || !status(app).await.is_ok_and(|s| s.access == WorkoutAccess::Allowed)
    {
        return;
    }
    let Some(holder) = reach(app).await else { return };
    // Paired a moment ago with another vault, which the next sync takes note of.
    if holder.id().as_ref() != Some(&config.server) {
        return;
    }
    let answer = match holder.call("list_workouts", json!({ "from": now - KEPT, "to": now })).await
    {
        Ok(answer) => answer,
        Err(e) => {
            tracing::debug!(code = %e.code, "phone: the vault’s workouts could not be listed");
            return;
        }
    };
    let workouts: Vec<Workout> = match serde_json::from_value(answer) {
        Ok(workouts) => workouts,
        Err(e) => {
            tracing::warn!(error = %e, "phone: the vault’s workouts could not be read");
            known().caught_up = Some(now);
            return;
        }
    };
    let PhoneConfig { server, health_workouts, health_sittings, health_workouts_gaps, .. } =
        &config;
    for workout in missed(&workouts, health_workouts, health_sittings, health_workouts_gaps, now) {
        let _turn = TELLING.lock().await;
        let config = shell.snapshot();
        // Turned off, or taken up here, since the vault was asked.
        if config.health_workouts_off || config.server != *server {
            return;
        }
        if config.health_workouts.iter().any(|w| w.key == workout.key) {
            continue;
        }
        let Some(end) = workout.end else { continue };
        match end_in_health(app, &workout, end, true).await {
            Ok(WorkoutEnded::Denied | WorkoutEnded::Unavailable) => return,
            Ok(became) => tracing::debug!(?became, "phone: a workout done elsewhere was looked at"),
            Err(e) => {
                tracing::info!(error = %e, "phone: a workout done elsewhere is still to be saved");
                return;
            }
        }
    }
    known().caught_up = Some(now);
}

/// Tell Apple Health how `workout` ended.
async fn end_in_health(
    app: &AppHandle,
    workout: &FollowedWorkout,
    end: WorkoutEnd,
    missed: bool,
) -> jatayu_phone::Result<WorkoutEnded> {
    let args = EndWorkout {
        key: workout.key.clone(),
        activity: workout.activity,
        name: workout.name.clone(),
        start_ms: workout.start.as_millisecond(),
        end_ms: end.at.max(workout.start).as_millisecond(),
        keep: end.keep,
        missed,
    };
    ask(app, Some(NATIVE_LIMIT), move |app| async move { app.phone().end_workout(&args).await })
        .await
}

/// Whether the person disconnected from the vault this was recorded for, with
/// none on this phone in its place: nothing will ever say how it ended.
fn vault_left(app: &AppHandle, config: &PhoneConfig) -> bool {
    config.disconnected && !app.state::<AppState>().is_remote() && !super::local::has_vault(app)
}

/// How `workout` ended, by the vault.
async fn looked_up(
    app: &AppHandle,
    holder: &Holder,
    workout: &FollowedWorkout,
    now: Timestamp,
) -> Answer {
    let (command, id) = match workout.logged {
        Some(id) => ("get_workout", id.to_string()),
        None => ("sitting", workout.key.trim_start_matches("sitting:").to_string()),
    };
    let answer = match holder.call(command, json!({ "id": id })).await {
        Ok(answer) => answer,
        // Deleted, moved onto a watch's own record of it, or in the vault this
        // phone used before.
        Err(e) if e.code == codes::NOT_FOUND => return Answer::Over(WorkoutEnd::dropped(now)),
        Err(e) => {
            tracing::debug!(code = %e.code, "phone: a workout could not be looked up");
            return Answer::Unknown;
        }
    };
    let over = |end: Option<WorkoutEnd>| end.map_or(Answer::GoesOn, Answer::Over);
    let read = if workout.logged.is_some() {
        serde_json::from_value::<WorkoutDetail>(answer)
            .map(|d| over(WorkoutEnd::of_workout(&d.workout, now)))
    } else {
        serde_json::from_value::<Sitting>(answer).map(|sitting| {
            if workout.is_ahead_of(&sitting, now) {
                return Answer::Unknown;
            }
            if !sitting.is_open() {
                app.state::<Shell>()
                    .change_quietly(|c| logged_as(&mut c.health_sittings, &sitting));
            }
            over(WorkoutEnd::of_sitting(&sitting, now))
        })
    };
    match read {
        Ok(answer) => answer,
        Err(e) => {
            tracing::warn!(error = %e, "phone: the vault’s answer about a workout could not be read");
            Answer::Unknown
        }
    }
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

/// Leave off recording `workout`, which the vault cannot be asked about, once
/// it is taken to have stopped. It goes on when it is in front again, and Apple
/// Health is told how it ended when the vault can say. With [`TELLING`] held.
async fn hold(app: &AppHandle, workout: &FollowedWorkout, now: Timestamp) {
    let front = known().front.clone();
    if !workout.has_stopped(front.as_deref(), now) {
        return;
    }
    // Of one that is only saved when it is over, nothing is recorded meanwhile.
    let live = status(app).await.is_ok_and(|s| s.live.as_ref() == Some(&workout.key));
    if live {
        let paused_at = workout.paused_at.or(Some(now));
        record(app, FollowedWorkout { paused_at, ..workout.clone() }).await;
    }
}

/// Have Apple Health hold the workout called `key` as it ended, unless it was
/// told that already, and be done with it when that is the last word on it. One
/// it cannot be told of, as while the phone is locked, stays on the list with
/// its end. Nothing for one that is not on the list. With [`TELLING`] held.
async fn finish(app: &AppHandle, key: &str, end: WorkoutEnd) {
    let shell = app.state::<Shell>();
    let list = shell.snapshot().health_workouts;
    let Some(mut workout) = list.into_iter().find(|w| w.key == key) else { return };
    let news = workout.ended(end);
    if news {
        // Written down first, to be told later if it cannot be now.
        shell.change_quietly(|c| keep(&mut c.health_workouts, workout.clone()));
        match end_in_health(app, &workout, end, false).await {
            Ok(became) => tracing::debug!(?became, "phone: a workout was ended in Apple Health"),
            Err(e) => {
                tracing::info!(error = %e, "phone: a workout is still to be ended");
                return;
            }
        }
    }
    if end.settled {
        forget(app, key);
    } else if news {
        known().later.take_if(|later| later == key);
        workout.told = true;
        shell.change_quietly(|c| keep(&mut c.health_workouts, workout));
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

/// Save workouts to Apple Health from now on, asking the person where iOS has
/// not, or stop. Stopping throws away what is being recorded; what was saved
/// before stays.
#[tauri::command]
pub async fn set_phone_workouts(app: AppHandle, on: bool) -> CommandResult<Status> {
    app.state::<Shell>().change(|c| c.save_workouts(on, Timestamp::now()))?;
    if on {
        // No limit: the person takes as long as they like.
        let asked = ask(&app, None, |app| async move { app.phone().ask_workouts().await }).await;
        if let Err(e) = asked {
            tracing::info!(error = %e, "phone: could not ask to save workouts");
        }
        known().caught_up = None;
        follow(&app).await;
        nudge();
    } else {
        let _turn = TELLING.lock().await;
        let now = Timestamp::now();
        for workout in app.state::<Shell>().snapshot().health_workouts {
            finish(&app, &workout.key, workout.last_word(now)).await;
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
    let shell = app.state::<Shell>();
    let config = shell.snapshot();
    // It may be what a session finished a moment ago was logged as, which is
    // known once that has been looked up.
    let front = known().front.clone();
    let new = config.health_workouts.iter().all(|w| w.logged != Some(workout.id));
    if new && config.health_workouts.iter().any(|w| w.has_left(front.as_deref())) {
        look(&app).await;
    }
    let _turn = TELLING.lock().await;
    let config = shell.snapshot();
    if config.health_workouts_off {
        return Ok(());
    }
    let followed = FollowedWorkout::of_logged(&workout, &config.health_sittings);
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
