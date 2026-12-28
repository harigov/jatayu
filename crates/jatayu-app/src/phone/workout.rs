//! What an iPhone records in Apple Health, and when that is over.
//!
//! A session that is exercise, in front on the phone, and a workout in
//! Health's logger are recorded there while they go on. Which ones is kept in
//! `phone.json` until Apple Health has been told how each ended, so that one
//! begun before the app was killed, or finished on the computer, still ends as
//! it did. Only the rules are here; the telling is in `workout_shell`.

use std::time::Duration;

use jatayu_core::WorkoutId;
use jatayu_core::health::connect::phone::ios_raw_activity;
use jatayu_core::health::{Activity, Workout};
use jatayu_core::sitting::{Outcome, Sitting};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

/// The most kept at once.
const MAX_FOLLOWED: usize = 10;
/// How long one whose end cannot be learned, or told, is kept.
const KEPT: SignedDuration = SignedDuration::from_hours(10 * 24);
/// How long after the last of a session was done it is taken as over, though
/// nobody has pressed Finish.
const DONE: SignedDuration = SignedDuration::from_mins(15);
/// How long one with more to do may go with nothing pressed.
const QUIET: SignedDuration = SignedDuration::from_mins(45);
/// How long the logger has to put a workout just opened in the vault.
const NEW: SignedDuration = SignedDuration::from_mins(3);

/// Seconds between looks at one that has left the front. Most likely it was
/// finished a moment ago, and the vault is about to hear of it.
const LOOKS: [u64; 4] = [2, 5, 15, 60];
/// Seconds between looks after that, and at one still in front.
const THEN: u64 = 3 * 60;

/// How a workout ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkoutEnd {
    pub at: Timestamp,
    /// Whether it came to anything. One thrown away is not in Apple Health.
    pub keep: bool,
}

/// A workout being recorded in Apple Health, or still to be ended there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FollowedWorkout {
    /// `sitting:<id>` or `workout:<id>`, which what is written carries.
    pub key: String,
    /// Apple's number for what sort of exercise it is.
    pub activity: u32,
    pub name: String,
    pub start: Timestamp,
    #[serde(default)]
    pub paused_at: Option<Timestamp>,
    /// How it ended, once that is known and until Apple Health has been told.
    #[serde(default)]
    pub end: Option<WorkoutEnd>,
}

/// The workout in Health's logger, as the page tells of it: `LoggedWorkout` in
/// `ui/src/lib/types/phone.ts`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoggedWorkout {
    id: WorkoutId,
    activity: Activity,
    name: String,
    start: Timestamp,
    end: Timestamp,
    /// It was finished.
    done: bool,
    /// It came from a source, which Apple Health has it from too.
    imported: bool,
}

/// How a workout is recorded, as the page is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Recording {
    /// As it goes on.
    Live,
    /// Once it is over.
    Later,
}

/// `PhoneRecording` in `ui/src/lib/types/phone.ts`. Generic over the access's
/// type, as [`super::status::PhoneStatus`] is over the permission's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhoneRecording<A> {
    /// The person has not turned it off.
    pub on: bool,
    pub access: A,
    pub state: Option<Recording>,
    /// Which one that is said of.
    pub key: Option<String>,
}

impl FollowedWorkout {
    /// `sitting` as Apple Health is to have it; none for one that is no
    /// exercise.
    pub(crate) fn of_sitting(sitting: &Sitting) -> Option<Self> {
        Some(Self {
            key: format!("sitting:{}", sitting.id),
            activity: ios_raw_activity(sitting.activity?),
            name: sitting.name.clone(),
            start: sitting.started_at,
            paused_at: sitting.paused_at,
            end: None,
        })
    }

    pub(crate) fn of_logged(workout: &LoggedWorkout) -> Self {
        let name = workout.name.trim();
        Self {
            key: format!("workout:{}", workout.id),
            activity: ios_raw_activity(workout.activity),
            name: if name.is_empty() { words(workout.activity) } else { name.to_string() },
            start: workout.start,
            paused_at: None,
            end: None,
        }
    }

    /// Too long ago to go on trying.
    pub(crate) fn too_old(&self, now: Timestamp) -> bool {
        now.duration_since(self.start) > KEPT
    }

    /// Whether the vault can be asked how it ended. The logger saves a workout
    /// with its first set, and before that the vault would say it is gone.
    pub(crate) fn can_be_looked_up(&self, now: Timestamp) -> bool {
        self.end.is_none() && (self.is_sitting() || now.duration_since(self.start) >= NEW)
    }

    fn is_sitting(&self) -> bool {
        self.key.starts_with("sitting:")
    }
}

impl WorkoutEnd {
    /// Thrown away.
    pub(crate) fn dropped(now: Timestamp) -> Self {
        Self { at: now, keep: false }
    }

    /// How `sitting` ended; none while it goes on.
    pub(crate) fn of_sitting(sitting: &Sitting, now: Timestamp) -> Option<Self> {
        if let Some(outcome) = sitting.outcome {
            let at = sitting.ended_at.unwrap_or(sitting.last_at);
            let logged = sitting.workout_id.is_some();
            return Some(Self { at, keep: logged && outcome != Outcome::Dropped });
        }
        // A run is a clock, with nothing to press until it is over.
        if sitting.is_clock() {
            return None;
        }
        let done = sitting.over_at(now);
        let (at, over) = if done < now {
            (done, now.duration_since(done) >= DONE)
        } else {
            // A long hold is not a quiet one, unless it was paused.
            let clock = sitting.clock.filter(|_| sitting.paused_at.is_none());
            let since = clock.map_or(sitting.last_at, |c| c.ends_at.max(sitting.last_at));
            (sitting.last_at, now.duration_since(since) >= QUIET)
        };
        over.then(|| Self { at, keep: sitting.done() > 0 })
    }

    /// How a workout in the vault, begun in the logger, ended. A watch's own,
    /// which it can have been moved onto, is in Apple Health already.
    pub(crate) fn of_workout(workout: &Workout, now: Timestamp) -> Option<Self> {
        if workout.source_id.is_some() {
            return Some(Self::dropped(now));
        }
        let sets = workout.exercises.iter().flat_map(|e| &e.sets);
        let last = sets.filter_map(|s| s.done_at).max().unwrap_or(workout.end);
        (now.duration_since(last) >= QUIET).then(|| Self::from_to(workout.start, workout.end))
    }

    /// The same, of one the page tells of.
    pub(crate) fn of_logged(workout: &LoggedWorkout, now: Timestamp) -> Option<Self> {
        if workout.imported {
            return Some(Self::dropped(now));
        }
        workout.done.then(|| Self::from_to(workout.start, workout.end))
    }

    /// One of no length had no set done, or a single one: nothing to keep.
    fn from_to(start: Timestamp, end: Timestamp) -> Self {
        Self { at: end, keep: end > start }
    }
}

/// Put `workout` on the list, or in the place of what the list has of it.
pub(crate) fn keep(list: &mut Vec<FollowedWorkout>, workout: FollowedWorkout) {
    match list.iter_mut().find(|w| w.key == workout.key) {
        Some(have) => *have = workout,
        None => {
            if list.len() >= MAX_FOLLOWED {
                list.remove(0);
            }
            list.push(workout);
        }
    }
}

/// How long until the list is looked at again, `looks` looks after something
/// last left the front, which `front` is the key of.
pub(crate) fn next_look(list: &[FollowedWorkout], front: Option<&str>, looks: usize) -> Duration {
    let left =
        list.iter().any(|w| w.end.is_none() && w.is_sitting() && Some(w.key.as_str()) != front);
    let soon = LOOKS.get(looks).filter(|_| left);
    Duration::from_secs(soon.copied().unwrap_or(THEN))
}

/// "Strength training", for a workout nobody named.
fn words(activity: Activity) -> String {
    match activity {
        Activity::Other => return "Workout".into(),
        Activity::Hiit => return "HIIT".into(),
        _ => {}
    }
    let known = serde_json::to_value(activity).ok();
    let name = known.as_ref().and_then(|v| v.as_str()).unwrap_or("workout").replace('_', " ");
    name[..1].to_uppercase() + &name[1..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::sitting::{Act, Blueprint, SessionLook, SittingFrom, StampedAct, one_step};
    use serde_json::json;

    /// `minute` minutes in.
    fn t(minute: i64) -> Timestamp {
        Timestamp::from_second(1_798_480_800 + minute * 60).unwrap()
    }

    /// One begun at the start, of steps with these many seconds on their
    /// clocks.
    fn begun(look: SessionLook, steps: &[Option<u32>]) -> Sitting {
        let blueprint = Blueprint {
            name: "Evening yoga".into(),
            look,
            activity: Some(Activity::Yoga),
            from: SittingFrom::Kit { id: "yoga".into() },
            goal_id: None,
            task_id: None,
            plan: steps.iter().map(|seconds| one_step("Pose", "", *seconds)).collect(),
        };
        let mut sitting = blueprint.sitting(t(0));
        sitting.begin(t(0));
        sitting
    }

    fn press(sitting: &mut Sitting, minute: i64, act: Act) {
        assert!(sitting.act(&StampedAct::new(format!("op{minute}"), t(minute), act)));
    }

    fn done(step: u32) -> Act {
        Act::Done { step, did: None }
    }

    fn kept(at: Timestamp) -> Option<WorkoutEnd> {
        Some(WorkoutEnd { at, keep: true })
    }

    #[test]
    fn a_session_goes_on_until_it_is_left_alone() {
        let mut sitting = begun(SessionLook::Other, &[None, None]);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(44)), None);
        let nothing_done = WorkoutEnd::of_sitting(&sitting, t(45)).unwrap();
        assert!(!nothing_done.keep, "nothing was done, so there is nothing to save");

        press(&mut sitting, 5, done(1));
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(49)), None);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(50)), kept(t(5)));
        // Pressed again, it goes on.
        press(&mut sitting, 51, Act::Undo);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(60)), None);
    }

    #[test]
    fn a_session_with_everything_done_is_over_sooner_and_when_the_last_was() {
        let mut sitting = begun(SessionLook::Other, &[None, None]);
        press(&mut sitting, 5, done(1));
        press(&mut sitting, 12, done(2));
        assert!(sitting.is_open());
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(12)), None);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(26)), None);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(27)), kept(t(12)));
    }

    #[test]
    fn a_clock_running_is_not_quiet_and_a_paused_one_is() {
        let mut sitting = begun(SessionLook::Other, &[None, Some(3600)]);
        press(&mut sitting, 1, done(1));
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(60)), None, "an hour's hold");
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(106)), kept(t(1)));
        press(&mut sitting, 10, Act::Pause);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(54)), None);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(55)), kept(t(10)));

        // Nobody presses anything on a run.
        let run = begun(SessionLook::Clock, &[None]);
        assert_eq!(WorkoutEnd::of_sitting(&run, t(180)), None);
    }

    #[test]
    fn a_finished_session_is_saved_when_it_came_to_a_workout() {
        let mut sitting = begun(SessionLook::Other, &[None, None]);
        press(&mut sitting, 5, done(1));
        let mut dropped = sitting.clone();
        press(&mut sitting, 20, Act::Finish { effort: None, felt: String::new() });
        assert_eq!(
            WorkoutEnd::of_sitting(&sitting, t(21)),
            Some(WorkoutEnd { at: t(20), keep: false }),
            "nothing was logged of it"
        );
        sitting.workout_id = Some(WorkoutId::new());
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(21)), kept(t(20)));
        sitting.outcome = Some(Outcome::Closed);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(21)), kept(t(20)));

        dropped.workout_id = Some(WorkoutId::new());
        press(&mut dropped, 20, Act::Drop);
        assert!(!WorkoutEnd::of_sitting(&dropped, t(21)).unwrap().keep);
    }

    fn in_the_vault(sets: &[i64], source: Option<&str>) -> Workout {
        let sets: Vec<_> = sets.iter().map(|m| json!({ "reps": 5, "doneAt": t(*m) })).collect();
        serde_json::from_value(json!({
            "id": WorkoutId::new(), "activity": "strength_training",
            "start": t(0), "end": t(30), "sourceId": source,
            "exercises": [{ "exercise": "Barbell_Squat", "name": "Squat", "sets": sets }],
            "createdAt": t(0), "updatedAt": t(30),
        }))
        .unwrap()
    }

    #[test]
    fn a_logged_workout_is_over_long_after_its_last_set() {
        let mine = in_the_vault(&[0, 30, 10], None);
        assert_eq!(WorkoutEnd::of_workout(&mine, t(74)), None);
        assert_eq!(WorkoutEnd::of_workout(&mine, t(75)), kept(t(30)));
        assert_eq!(WorkoutEnd::of_workout(&in_the_vault(&[], None), t(75)), kept(t(30)));
        let watch = in_the_vault(&[30], Some("0194a1f0-0000-7000-8000-000000000001"));
        assert!(!WorkoutEnd::of_workout(&watch, t(31)).unwrap().keep);
    }

    #[test]
    fn the_loggers_workout_is_followed_until_the_page_says_it_is_done() {
        let said = |end: i64, done: bool, imported: bool| -> LoggedWorkout {
            serde_json::from_value(json!({
                "id": "0194a1f0-0000-7000-8000-000000000002", "activity": "strength_training",
                "name": " ", "start": t(0), "end": t(end), "done": done, "imported": imported,
            }))
            .unwrap()
        };
        assert_eq!(WorkoutEnd::of_logged(&said(10, false, false), t(10)), None);
        assert_eq!(WorkoutEnd::of_logged(&said(10, true, false), t(12)), kept(t(10)));
        assert!(!WorkoutEnd::of_logged(&said(0, true, false), t(12)).unwrap().keep, "one set");
        assert!(!WorkoutEnd::of_logged(&said(10, false, true), t(12)).unwrap().keep);

        let followed = FollowedWorkout::of_logged(&said(10, false, false));
        assert_eq!(followed.key, "workout:0194a1f0-0000-7000-8000-000000000002");
        assert_eq!((followed.name.as_str(), followed.activity), ("Strength training", 50));
        assert!(!followed.can_be_looked_up(t(2)), "it may not be saved yet");
        assert!(followed.can_be_looked_up(t(3)));
        assert_eq!(words(Activity::Hiit), "HIIT");
        assert_eq!(words(Activity::Other), "Workout");
    }

    fn followed(key: &str) -> FollowedWorkout {
        FollowedWorkout {
            key: key.into(),
            activity: 57,
            name: "Evening yoga".into(),
            start: t(0),
            paused_at: None,
            end: None,
        }
    }

    #[test]
    fn a_session_is_followed_when_it_is_exercise() {
        let mut sitting = begun(SessionLook::Other, &[None, None]);
        let key = format!("sitting:{}", sitting.id);
        assert_eq!(FollowedWorkout::of_sitting(&sitting), Some(followed(&key)));
        press(&mut sitting, 3, Act::Pause);
        assert_eq!(FollowedWorkout::of_sitting(&sitting).unwrap().paused_at, Some(t(3)));
        sitting.activity = None;
        assert_eq!(FollowedWorkout::of_sitting(&sitting), None);
    }

    #[test]
    fn the_list_has_each_once_and_no_more_than_it_may() {
        let mut list = Vec::new();
        for n in 0..12 {
            keep(&mut list, followed(&format!("sitting:{n}")));
        }
        assert_eq!((list.len(), list[0].key.as_str()), (MAX_FOLLOWED, "sitting:2"));
        let paused = FollowedWorkout { paused_at: Some(t(4)), ..followed("sitting:5") };
        keep(&mut list, paused.clone());
        assert_eq!((list.len(), &list[3]), (MAX_FOLLOWED, &paused));
        assert!(!paused.too_old(t(10 * 24 * 60)) && paused.too_old(t(10 * 24 * 60 + 1)));
    }

    #[test]
    fn one_that_left_the_front_is_looked_at_soon_and_then_now_and_again() {
        let list = [followed("sitting:a"), followed("workout:b")];
        let waits = |front, looks| next_look(&list, front, looks).as_secs();
        assert_eq!([0, 1, 2, 3, 4].map(|n| waits(None, n)), [2, 5, 15, 60, THEN]);
        assert_eq!(waits(Some("sitting:a"), 0), THEN, "in front");
        assert_eq!(waits(Some("sitting:c"), 0), 2, "another came in front");
        assert_eq!(next_look(&[], None, 0).as_secs(), THEN);
        let told = FollowedWorkout { end: kept(t(9)), ..followed("sitting:a") };
        assert_eq!(next_look(&[told], None, 0).as_secs(), THEN, "nothing to look up");
    }

    #[test]
    fn the_file_and_the_page_are_told_in_these_shapes() {
        let ended = FollowedWorkout { end: kept(t(9)), ..followed("sitting:a") };
        let value = serde_json::to_value(&ended).unwrap();
        assert_eq!(
            value,
            json!({
                "key": "sitting:a", "activity": 57, "name": "Evening yoga", "start": t(0),
                "pausedAt": null, "end": { "at": t(9), "keep": true },
            })
        );
        assert_eq!(serde_json::from_value::<FollowedWorkout>(value).unwrap(), ended);

        let nothing = PhoneRecording { on: true, access: "ask", state: None, key: None };
        assert_eq!(
            serde_json::to_value(&nothing).unwrap(),
            json!({ "on": true, "access": "ask", "state": null, "key": null })
        );
        let live = PhoneRecording {
            state: Some(Recording::Live),
            key: Some("sitting:a".into()),
            ..nothing.clone()
        };
        assert_eq!(serde_json::to_value(&live).unwrap()["state"], "live");
        let later = PhoneRecording { state: Some(Recording::Later), ..live };
        assert_eq!(serde_json::to_value(&later).unwrap()["state"], "later");
    }
}
