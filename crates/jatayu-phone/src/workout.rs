//! Workouts written to Apple Health (iPhone): recorded as they go on where iOS
//! can (26 and later), and saved when they end where it cannot.
//!
//! The shell says what is being done now ([`Phone::follow_workout`]) and how it
//! ended ([`Phone::end_workout`]), as often as it likes: each says how things
//! are to be, not what changed, and saying it again changes nothing. Said
//! otherwise, the last stands: one gone on with after it was saved is saved in
//! the place of the first. A workout is known by the shell's own `key`, which
//! what is written carries. Android and a computer have no Apple Health, and
//! answer `Unavailable`.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tauri::Runtime;

use crate::{NO_ARGS, Phone, Platform, Result, native};

/// Whether the person lets workouts be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkoutAccess {
    /// Never asked. The first workout followed with the app in front asks, and
    /// so does [`Phone::ask_workouts`].
    Ask,
    Allowed,
    Denied,
    /// No Apple Health here.
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkoutStatus {
    pub access: WorkoutAccess,
    /// The key of the one being recorded now.
    #[serde(default)]
    pub live: Option<String>,
}

/// What became of following a workout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkoutState {
    /// Being recorded.
    Live,
    /// To be saved when it ends: an iOS that cannot record from an iPhone, a
    /// question that can only be asked with the app in front, or a workout
    /// that was saved already.
    Later,
    Denied,
    Unavailable,
}

/// What became of ending one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkoutEnded {
    Saved,
    /// Not there: thrown away, or another app has the same workout.
    Gone,
    Denied,
    Unavailable,
}

/// A workout being done, as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowWorkout {
    pub key: String,
    /// `HKWorkoutActivityType`'s number.
    pub activity: u32,
    pub name: String,
    pub start_ms: i64,
    /// When it was paused, while it is, or when the last of it was done, with
    /// nothing left to do but finish.
    pub paused_at_ms: Option<i64>,
}

/// A workout that is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EndWorkout {
    pub key: String,
    pub activity: u32,
    pub name: String,
    pub start_ms: i64,
    pub end_ms: i64,
    /// `false` for one thrown away: Apple Health is to have none of it.
    pub keep: bool,
    /// Found in the vault afterwards, not followed as it was done. One Apple
    /// Health was told of before is left as it is there, deleted or not.
    pub missed: bool,
}

#[derive(Deserialize)]
struct Answer<T> {
    state: T,
}

impl<R: Runtime> Phone<R> {
    pub async fn workout_status(&self) -> Result<WorkoutStatus> {
        if native::THIS != Some(Platform::Ios) {
            return Ok(WorkoutStatus::default());
        }
        self.run("workoutStatus", NO_ARGS).await
    }

    /// Ask the person whether workouts may be saved, which takes as long as
    /// they do. Nothing is shown to one who was asked before.
    pub async fn ask_workouts(&self) -> Result<WorkoutStatus> {
        if native::THIS != Some(Platform::Ios) {
            return Ok(WorkoutStatus::default());
        }
        self.run("workoutAsk", NO_ARGS).await
    }

    /// Be recording this. The first time it asks the person, so it can take as
    /// long as they do.
    pub async fn follow_workout(&self, workout: &FollowWorkout) -> Result<WorkoutState> {
        self.tell_health("workoutFollow", workout, WorkoutState::Unavailable).await
    }

    /// Have Apple Health hold this one workout, from its start to its end, or
    /// none of it. [`Error::Locked`] while the phone is locked, which seals
    /// Health.
    ///
    /// [`Error::Locked`]: crate::Error::Locked
    pub async fn end_workout(&self, workout: &EndWorkout) -> Result<WorkoutEnded> {
        self.tell_health("workoutEnd", workout, WorkoutEnded::Unavailable).await
    }

    async fn tell_health<T: DeserializeOwned>(
        &self,
        command: &str,
        workout: impl Serialize,
        elsewhere: T,
    ) -> Result<T> {
        if native::THIS != Some(Platform::Ios) {
            return Ok(elsewhere);
        }
        let answer: Answer<T> = self.run(command, workout).await?;
        Ok(answer.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_workout_is_said_as_the_iphone_reads_it() {
        let mut follow = FollowWorkout {
            key: "sitting:s1".into(),
            activity: 50,
            name: "Workout A".into(),
            start_ms: 1_000,
            paused_at_ms: None,
        };
        assert_eq!(
            serde_json::to_value(&follow).unwrap(),
            json!({
                "key": "sitting:s1", "activity": 50, "name": "Workout A",
                "startMs": 1_000, "pausedAtMs": null,
            })
        );
        follow.paused_at_ms = Some(2_000);
        assert_eq!(serde_json::to_value(&follow).unwrap()["pausedAtMs"], 2_000);

        let end = EndWorkout {
            key: "workout:w1".into(),
            activity: 62,
            name: "Stretch".into(),
            start_ms: 1_000,
            end_ms: 3_000,
            keep: true,
            missed: false,
        };
        assert_eq!(
            serde_json::to_value(&end).unwrap(),
            json!({
                "key": "workout:w1", "activity": 62, "name": "Stretch",
                "startMs": 1_000, "endMs": 3_000, "keep": true, "missed": false,
            })
        );
    }

    #[test]
    fn the_answers_are_read_as_the_iphone_writes_them() {
        let status = |text: &str| serde_json::from_str::<WorkoutStatus>(text).unwrap();
        assert_eq!(
            status(r#"{"access":"allowed","live":"sitting:s1"}"#),
            WorkoutStatus { access: WorkoutAccess::Allowed, live: Some("sitting:s1".into()) }
        );
        assert_eq!(status(r#"{"access":"ask","live":null}"#).access, WorkoutAccess::Ask);
        assert_eq!(status(r#"{"access":"denied"}"#).live, None);
        assert_eq!(status(r#"{"access":"unavailable"}"#), WorkoutStatus::default());

        let state = |text: &str| serde_json::from_str::<Answer<WorkoutState>>(text).unwrap().state;
        assert_eq!(state(r#"{"state":"live"}"#), WorkoutState::Live);
        assert_eq!(state(r#"{"state":"later"}"#), WorkoutState::Later);
        assert_eq!(state(r#"{"state":"denied"}"#), WorkoutState::Denied);
        assert_eq!(state(r#"{"state":"unavailable"}"#), WorkoutState::Unavailable);

        let ended = |text: &str| serde_json::from_str::<Answer<WorkoutEnded>>(text).unwrap().state;
        assert_eq!(ended(r#"{"state":"saved"}"#), WorkoutEnded::Saved);
        assert_eq!(ended(r#"{"state":"gone"}"#), WorkoutEnded::Gone);
        assert_eq!(ended(r#"{"state":"denied"}"#), WorkoutEnded::Denied);
        assert_eq!(ended(r#"{"state":"unavailable"}"#), WorkoutEnded::Unavailable);
    }
}
