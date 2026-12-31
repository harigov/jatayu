//! What an iPhone records in Apple Health, and when that is over.
//!
//! A session that is exercise, in front on the phone, and a workout in
//! Health's logger are recorded there while they go on. Which ones is kept in
//! `phone.json` until Apple Health has been told how each ended, so that one
//! begun before the app was killed, or finished on the computer, still ends as
//! it did. One only left alone is told of as over and stays on the list, as it
//! may be gone on with or thrown away yet. Only the rules are here; the telling
//! is in `workout_shell`.

use std::time::Duration;

use jatayu_core::WorkoutId;
use jatayu_core::health::connect::phone::ios_raw_activity;
use jatayu_core::health::{Activity, Workout};
use jatayu_core::sitting::{IDLE_HOURS, Outcome, Sitting};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

/// The most kept at once.
const MAX_FOLLOWED: usize = 10;
/// The most sessions whose workout is remembered: those of [`KEPT`], as one
/// that is forgotten sooner would be looked for under a key Apple Health was
/// never told, and saved again after the person deleted it there.
const MAX_SITTINGS: usize = 100;
/// How long one whose end cannot be learned, or told, is kept, and how far back
/// the vault is looked through for what was missed.
pub(crate) const KEPT: SignedDuration = SignedDuration::from_hours(10 * 24);
/// How long after the last of a session was done it is taken as over, though
/// nobody has pressed Finish.
const DONE: SignedDuration = SignedDuration::from_mins(15);
/// How long one with more to do may go with nothing pressed.
const QUIET: SignedDuration = SignedDuration::from_mins(45);
/// How long after its last set the logger takes a workout up again:
/// `OPEN_SESSION_MINUTES` in `ui/src/lib/health/health.ts`.
const REOPENS: SignedDuration = SignedDuration::from_mins(90);
/// How long what was pressed here with no connection has to reach the vault.
const SENT: SignedDuration = SignedDuration::from_hours(24);
/// How long after the vault was looked through it is again.
const LOOKED: SignedDuration = SignedDuration::from_mins(15);
/// Two that began within this of each other are the same one.
const SAME: SignedDuration = SignedDuration::from_secs(2);
/// How long the logger has to put a workout just begun in the vault.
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
    /// That is the last word on it. One that was only left alone may be gone
    /// on with, finished or thrown away yet.
    #[serde(default)]
    pub settled: bool,
}

/// A workout being recorded in Apple Health, or still to be ended there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FollowedWorkout {
    /// `sitting:<id>` or `workout:<id>`, which what is written carries.
    pub key: String,
    /// The workout in Health's logger, which is what the vault is asked about.
    /// None for a session. The key can be a session's all the same: see
    /// [`LoggedSitting`].
    #[serde(default)]
    pub logged: Option<WorkoutId>,
    /// Apple's number for what sort of exercise it is.
    pub activity: u32,
    pub name: String,
    pub start: Timestamp,
    /// Since when none of it is measured, while that is so: it was paused, the
    /// last of it was done, or it left the front.
    #[serde(default)]
    pub paused_at: Option<Timestamp>,
    /// When something was last pressed in it on this phone, which the vault may
    /// not have heard of yet. None for a run, which goes on with nothing
    /// pressed.
    #[serde(default)]
    pub pressed_at: Option<Timestamp>,
    /// How it ended, as far as is known.
    #[serde(default)]
    pub end: Option<WorkoutEnd>,
    /// Apple Health has been told of that end.
    #[serde(default)]
    pub told: bool,
}

/// What a session was logged as. "Resume workout" in Health opens that workout,
/// and it is the session's in Apple Health still: under a key of its own the
/// same hour would be there twice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoggedSitting {
    pub workout: WorkoutId,
    /// The session's, as in [`FollowedWorkout::key`].
    pub key: String,
}

/// The workout in Health's logger, as the page tells of it: `LoggedWorkout` in
/// `ui/src/lib/types/phone.ts`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoggedWorkout {
    pub id: WorkoutId,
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
            key: sitting_key(sitting),
            logged: None,
            activity: ios_raw_activity(sitting.activity?),
            name: sitting.name.clone(),
            start: sitting.started_at,
            // With nothing left to do it ends when the last was done, however
            // much later Finish is pressed. What is measured until then is no
            // part of it.
            paused_at: sitting.paused_at.or_else(|| done_at(sitting)),
            pressed_at: (!sitting.is_clock()).then_some(sitting.last_at),
            end: None,
            told: false,
        })
    }

    /// `workout` as Apple Health is to have it, where `sittings` is what
    /// sessions were logged as.
    pub(crate) fn of_logged(workout: &LoggedWorkout, sittings: &[LoggedSitting]) -> Self {
        let name = workout.name.trim();
        let sitting = sittings.iter().find(|s| s.workout == workout.id);
        Self {
            key: sitting.map_or_else(|| format!("workout:{}", workout.id), |s| s.key.clone()),
            logged: Some(workout.id),
            activity: ios_raw_activity(workout.activity),
            name: if name.is_empty() { words(workout.activity) } else { name.to_string() },
            start: workout.start,
            paused_at: None,
            pressed_at: Some(workout.end),
            end: None,
            told: false,
        }
    }

    /// Too long ago to go on trying.
    pub(crate) fn too_old(&self, now: Timestamp) -> bool {
        now.duration_since(self.start) > KEPT
    }

    /// Whether the vault can be asked how it ended. The logger saves a workout
    /// with its first set, and before that the vault would say it is gone.
    pub(crate) fn can_be_looked_up(&self, now: Timestamp) -> bool {
        !self.settled() && (self.logged.is_none() || now.duration_since(self.start) >= NEW)
    }

    fn settled(&self) -> bool {
        self.end.is_some_and(|end| end.settled)
    }

    /// Whether it is a session other than the one in front, which `front` is
    /// the key of.
    pub(crate) fn has_left(&self, front: Option<&str>) -> bool {
        self.logged.is_none() && Some(self.key.as_str()) != front
    }

    /// Whether it is taken to have stopped, when the vault cannot be asked.
    pub(crate) fn has_stopped(&self, front: Option<&str>, now: Timestamp) -> bool {
        // The page tells of every set in the logger, connected or not. What is
        // pressed on the lock screen with no connection is not heard of here,
        // so a session in front has as long as the vault itself would give it.
        let limit =
            if self.logged.is_some() { QUIET } else { SignedDuration::from_hours(IDLE_HOURS) };
        let quiet = self.pressed_at.is_some_and(|at| now.duration_since(at) >= limit);
        quiet || self.has_left(front)
    }

    /// Whether `sitting`, the vault's copy, has yet to hear of what was pressed
    /// here with no connection. Then it only looks left alone, and to end it
    /// where the vault last heard of it would throw away most of what was
    /// recorded.
    pub(crate) fn is_ahead_of(&self, sitting: &Sitting, now: Timestamp) -> bool {
        let ended = matches!(sitting.outcome, Some(Outcome::Finished | Outcome::Dropped));
        let ahead = |at: Timestamp| at > sitting.last_at && now.duration_since(at) < SENT;
        !ended && self.pressed_at.is_some_and(ahead)
    }

    /// Take `end` for how it ended. Whether Apple Health is to be told: once of
    /// each end, and again when the real one is another.
    pub(crate) fn ended(&mut self, end: WorkoutEnd) -> bool {
        let same = |had: WorkoutEnd| had.keep == end.keep && (had.at == end.at || !end.keep);
        self.told = self.told && self.end.is_some_and(same);
        self.end = Some(end);
        !self.told
    }

    /// How it ended when nothing more is to be heard of it: as was known, and
    /// thrown away if nothing was.
    pub(crate) fn last_word(&self, now: Timestamp) -> WorkoutEnd {
        WorkoutEnd { settled: true, ..self.end.unwrap_or_else(|| WorkoutEnd::dropped(now)) }
    }
}

impl WorkoutEnd {
    /// Thrown away.
    pub(crate) fn dropped(now: Timestamp) -> Self {
        Self { at: now, keep: false, settled: true }
    }

    /// How `sitting` ended; none while it goes on.
    pub(crate) fn of_sitting(sitting: &Sitting, now: Timestamp) -> Option<Self> {
        if let Some(outcome) = sitting.outcome {
            let at = sitting.ended_at.unwrap_or(sitting.last_at);
            let logged = sitting.workout_id.is_some();
            let keep = logged && outcome != Outcome::Dropped;
            return Some(Self { at, keep, settled: true });
        }
        // A run is a clock, with nothing to press until it is over.
        if sitting.is_clock() {
            return None;
        }
        let (at, over) = match done_at(sitting) {
            Some(done) => (done, now.duration_since(done) >= DONE),
            None => {
                // A long hold is not a quiet one, unless it was paused.
                let clock = sitting.clock.filter(|_| sitting.paused_at.is_none());
                let since = clock.map_or(sitting.last_at, |c| c.ends_at.max(sitting.last_at));
                (sitting.last_at, now.duration_since(since) >= QUIET)
            }
        };
        over.then(|| Self { at, keep: sitting.done() > 0, settled: false })
    }

    /// How a workout in the vault, begun in the logger, ended. A watch's own,
    /// which it can have been moved onto, is in Apple Health already.
    pub(crate) fn of_workout(workout: &Workout, now: Timestamp) -> Option<Self> {
        if workout.source_id.is_some() {
            return Some(Self::dropped(now));
        }
        let sets = workout.exercises.iter().flat_map(|e| &e.sets);
        let last = sets.filter_map(|s| s.done_at).max().unwrap_or(workout.end);
        let quiet = now.duration_since(last);
        let end = Self::from_to(workout.start, workout.end);
        (quiet >= QUIET).then(|| Self { settled: quiet > REOPENS, ..end })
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
        Self { at: end, keep: end > start, settled: true }
    }
}

fn sitting_key(sitting: &Sitting) -> String {
    format!("sitting:{}", sitting.id)
}

/// When the last of `sitting` was done, once nothing in it waits to be.
fn done_at(sitting: &Sitting) -> Option<Timestamp> {
    let done = sitting.over_at(Timestamp::MAX);
    (done < Timestamp::MAX).then_some(done)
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

/// Note that the session called `key` left the front at `now`. As far as this
/// phone can tell it was over then.
pub(crate) fn left_front(list: &mut [FollowedWorkout], key: &str, now: Timestamp) {
    if let Some(workout) = list.iter_mut().find(|w| w.logged.is_none() && w.key == key) {
        workout.paused_at.get_or_insert(now);
    }
}

/// Remember which workout `sitting` was logged as, if it was.
pub(crate) fn logged_as(list: &mut Vec<LoggedSitting>, sitting: &Sitting) {
    let Some(workout) = sitting.workout_id else { return };
    let key = sitting_key(sitting);
    list.retain(|s| s.workout != workout && s.key != key);
    if list.len() >= MAX_SITTINGS {
        list.remove(0);
    }
    list.push(LoggedSitting { workout, key });
}

/// How long until the list is looked at again, `looks` looks after something
/// last left the front, which `front` is the key of.
pub(crate) fn next_look(list: &[FollowedWorkout], front: Option<&str>, looks: usize) -> Duration {
    let left = list.iter().any(|w| !w.settled() && w.has_left(front));
    let soon = LOOKS.get(looks).filter(|_| left);
    Duration::from_secs(soon.copied().unwrap_or(THEN))
}

/// Whether the vault is to be looked through for what was missed, when it was
/// last at `looked`.
pub(crate) fn looks_through(looked: Option<Timestamp>, now: Timestamp) -> bool {
    looked.is_none_or(|at| now.duration_since(at) >= LOOKED || at > now)
}

/// Which of `workouts`, the vault's, this phone may have missed, each with how
/// it ended: done on the computer, or before the person let workouts be saved.
/// Only those with a set ticked as it was done, as the times of one written in
/// afterwards are a guess, and only once the logger would no longer take them up
/// again. One that is `followed` is told of in its own time, and none that was
/// going on in one of the `gaps` is, when saving was turned off. Of a session it
/// can still be under the session's key, which `sittings` has.
pub(crate) fn missed(
    workouts: &[Workout],
    followed: &[FollowedWorkout],
    sittings: &[LoggedSitting],
    gaps: &[(Timestamp, Timestamp)],
    now: Timestamp,
) -> Vec<FollowedWorkout> {
    let ticked =
        |w: &Workout| w.exercises.iter().flat_map(|e| &e.sets).any(|s| s.done_at.is_some());
    // A session on the list is not known to be this workout until it is looked
    // up, but it began when this did.
    let on_list = |w: &Workout| {
        followed
            .iter()
            .any(|f| f.logged == Some(w.id) || f.start.duration_since(w.start).abs() < SAME)
    };
    let left_out = |w: &Workout| gaps.iter().any(|(from, to)| w.start < *to && w.end > *from);
    let mut missed: Vec<FollowedWorkout> = workouts
        .iter()
        .filter(|w| !w.hidden && ticked(w) && !on_list(w) && !left_out(w))
        .filter_map(|w| {
            let end = WorkoutEnd::of_workout(w, now).filter(|end| end.settled && end.keep)?;
            let logged = LoggedWorkout {
                id: w.id,
                activity: w.activity,
                name: w.name.clone(),
                start: w.start,
                end: w.end,
                done: true,
                imported: false,
            };
            let workout = FollowedWorkout::of_logged(&logged, sittings);
            Some(FollowedWorkout { end: Some(end), ..workout }).filter(|w| !w.too_old(now))
        })
        .collect();
    missed.sort_by_key(|w| w.start);
    missed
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

    /// Ended for good, and saved.
    fn kept(at: Timestamp) -> Option<WorkoutEnd> {
        Some(WorkoutEnd { at, keep: true, settled: true })
    }

    /// Saved, and only left alone.
    fn quiet(at: Timestamp) -> Option<WorkoutEnd> {
        Some(WorkoutEnd { at, keep: true, settled: false })
    }

    #[test]
    fn a_session_goes_on_until_it_is_left_alone() {
        let mut sitting = begun(SessionLook::Other, &[None, None]);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(44)), None);
        let nothing_done = WorkoutEnd::of_sitting(&sitting, t(45)).unwrap();
        assert!(!nothing_done.keep, "nothing was done, so there is nothing to save");

        press(&mut sitting, 5, done(1));
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(49)), None);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(50)), quiet(t(5)));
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
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(27)), quiet(t(12)));
    }

    #[test]
    fn with_nothing_left_to_do_the_recording_is_paused_from_the_last_step() {
        let paused = |s: &Sitting| FollowedWorkout::of_sitting(s).unwrap().paused_at;
        let mut sitting = begun(SessionLook::Other, &[None, None]);
        press(&mut sitting, 5, done(1));
        assert_eq!(paused(&sitting), None, "one still waits");
        press(&mut sitting, 12, Act::Skip { step: 2 });
        assert_eq!(paused(&sitting), Some(t(12)));
        press(&mut sitting, 13, Act::Undo);
        assert_eq!(paused(&sitting), None, "it goes on");

        // A run has nothing to do but go on.
        assert_eq!(paused(&begun(SessionLook::Clock, &[None])), None);
    }

    #[test]
    fn a_clock_running_is_not_quiet_and_a_paused_one_is() {
        let mut sitting = begun(SessionLook::Other, &[None, Some(3600)]);
        press(&mut sitting, 1, done(1));
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(60)), None, "an hour's hold");
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(106)), quiet(t(1)));
        press(&mut sitting, 10, Act::Pause);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(54)), None);
        assert_eq!(WorkoutEnd::of_sitting(&sitting, t(55)), quiet(t(10)));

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
            Some(WorkoutEnd { at: t(20), keep: false, settled: true }),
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
        assert_eq!(WorkoutEnd::of_workout(&mine, t(75)), quiet(t(30)));
        assert_eq!(WorkoutEnd::of_workout(&in_the_vault(&[], None), t(75)), quiet(t(30)));
        assert_eq!(WorkoutEnd::of_workout(&mine, t(120)), quiet(t(30)), "it can be resumed");
        assert_eq!(WorkoutEnd::of_workout(&mine, t(121)), kept(t(30)));
        let watch = in_the_vault(&[30], Some("0194a1f0-0000-7000-8000-000000000001"));
        assert!(!WorkoutEnd::of_workout(&watch, t(31)).unwrap().keep);
    }

    /// The workout in the logger, as the page tells of it.
    fn said(end: i64, done: bool, imported: bool) -> LoggedWorkout {
        serde_json::from_value(json!({
            "id": "0194a1f0-0000-7000-8000-000000000002", "activity": "strength_training",
            "name": " ", "start": t(0), "end": t(end), "done": done, "imported": imported,
        }))
        .unwrap()
    }

    #[test]
    fn the_loggers_workout_is_followed_until_the_page_says_it_is_done() {
        assert_eq!(WorkoutEnd::of_logged(&said(10, false, false), t(10)), None);
        assert_eq!(WorkoutEnd::of_logged(&said(10, true, false), t(12)), kept(t(10)));
        assert!(!WorkoutEnd::of_logged(&said(0, true, false), t(12)).unwrap().keep, "one set");
        assert!(!WorkoutEnd::of_logged(&said(10, false, true), t(12)).unwrap().keep);

        let followed = FollowedWorkout::of_logged(&said(10, false, false), &[]);
        assert_eq!(followed.key, "workout:0194a1f0-0000-7000-8000-000000000002");
        assert_eq!((followed.name.as_str(), followed.activity), ("Strength training", 50));
        assert!(!followed.can_be_looked_up(t(2)), "it may not be saved yet");
        assert!(followed.can_be_looked_up(t(3)));
        assert_eq!(words(Activity::Hiit), "HIIT");
        assert_eq!(words(Activity::Other), "Workout");
    }

    #[test]
    fn a_session_resumed_in_the_logger_is_the_same_workout() {
        let resumed = said(40, false, false);
        let mut sitting = begun(SessionLook::Other, &[None]);
        let mut sittings = Vec::new();
        logged_as(&mut sittings, &sitting);
        assert!(sittings.is_empty(), "nothing was logged of it");
        sitting.workout_id = Some(resumed.id);
        logged_as(&mut sittings, &sitting);

        let of_sitting = FollowedWorkout::of_sitting(&sitting).unwrap();
        let of_logged = FollowedWorkout::of_logged(&resumed, &sittings);
        assert_eq!(of_logged.key, of_sitting.key);
        assert_eq!(of_logged.logged, Some(resumed.id), "the vault is asked about the workout");
        assert!(!of_logged.has_left(None), "it is no session, whatever its key");
        // One is written, not two.
        let mut list = vec![of_sitting];
        keep(&mut list, of_logged.clone());
        assert_eq!(list, [of_logged]);

        // Looked up again it is remembered once, and not for ever.
        logged_as(&mut sittings, &sitting);
        assert_eq!(sittings.len(), 1);
        for _ in 0..MAX_SITTINGS {
            let mut other = begun(SessionLook::Other, &[None]);
            other.workout_id = Some(WorkoutId::new());
            logged_as(&mut sittings, &other);
        }
        assert_eq!(sittings.len(), MAX_SITTINGS);
        assert!(sittings.iter().all(|s| s.workout != resumed.id));
    }

    fn followed(key: &str) -> FollowedWorkout {
        FollowedWorkout {
            key: key.into(),
            logged: None,
            activity: 57,
            name: "Evening yoga".into(),
            start: t(0),
            paused_at: None,
            pressed_at: Some(t(0)),
            end: None,
            told: false,
        }
    }

    #[test]
    fn a_workout_this_phone_never_followed_is_found_in_the_vault() {
        let mine = in_the_vault(&[0, 30, 10], None);
        let found = |followed: &[FollowedWorkout], now| {
            missed(std::slice::from_ref(&mine), followed, &[], &[], now)
        };
        assert!(found(&[], t(120)).is_empty(), "it can be resumed yet");
        let [only] = &found(&[], t(121))[..] else { panic!("one was missed") };
        assert_eq!(only.key, format!("workout:{}", mine.id));
        assert_eq!((only.start, only.end, only.told), (t(0), kept(t(30)), false));
        assert_eq!((only.name.as_str(), only.activity), ("Strength training", 50));
        assert_eq!(found(&[], t(10 * 24 * 60)).len(), 1);
        assert!(found(&[], t(10 * 24 * 60 + 1)).is_empty(), "too long ago");

        // On the list it is told of in its own time: as itself, or as the
        // session it was, which is not known to be it before it is looked up.
        let logger =
            FollowedWorkout { logged: Some(mine.id), start: t(9), ..followed("workout:x") };
        assert!(found(&[logger], t(121)).is_empty());
        assert!(found(&[followed("sitting:a")], t(121)).is_empty());
        let earlier = FollowedWorkout { start: t(-60), ..followed("sitting:b") };
        assert_eq!(found(&[earlier], t(121)).len(), 1);
    }

    #[test]
    fn a_workout_done_while_saving_was_off_is_not_looked_for() {
        let mine = in_the_vault(&[0, 30], None);
        let found = |gap| missed(std::slice::from_ref(&mine), &[], &[], &[gap], t(300)).len();
        assert_eq!(found((t(-10), t(60))), 0);
        assert_eq!(found((t(20), t(60))), 0, "turned off in the middle of it");
        assert_eq!(found((t(-10), t(0))), 1, "on again as it began");
        assert_eq!(found((t(30), t(60))), 1, "off once it was over");
    }

    #[test]
    fn what_was_missed_is_the_persons_own_and_was_ticked_as_it_was_done() {
        let watch = in_the_vault(&[30], Some("0194a1f0-0000-7000-8000-000000000001"));
        let hidden = Workout { hidden: true, ..in_the_vault(&[30], None) };
        let mut written_in = in_the_vault(&[30], None);
        written_in.exercises[0].sets[0].done_at = None;
        let one_set = Workout { end: t(0), ..in_the_vault(&[0], None) };
        let all = [watch, hidden, written_in, one_set, in_the_vault(&[], None)];
        assert_eq!(missed(&all, &[], &[], &[], t(300)), []);

        // A session's own record of it is looked for by the session's key.
        let mine = in_the_vault(&[30], None);
        let session = LoggedSitting { workout: mine.id, key: "sitting:a".into() };
        let later = Workout { start: t(40), end: t(70), ..in_the_vault(&[70], None) };
        let found = missed(&[later.clone(), mine], &[], &[session], &[], t(300));
        let keys: Vec<&str> = found.iter().map(|w| w.key.as_str()).collect();
        assert_eq!(keys, ["sitting:a", &format!("workout:{}", later.id)], "the first done first");
    }

    #[test]
    fn the_vault_is_looked_through_now_and_again() {
        assert!(looks_through(None, t(0)));
        assert!(!looks_through(Some(t(0)), t(14)));
        assert!(looks_through(Some(t(0)), t(15)));
        assert!(looks_through(Some(t(60)), t(0)), "the clock was put back");
    }

    #[test]
    fn a_quiet_end_is_told_once_and_again_when_the_real_one_is_another() {
        let left_alone = quiet(t(10)).unwrap();
        let thrown_away = WorkoutEnd::dropped(t(55));
        let mut workout = followed("sitting:a");
        assert!(workout.ended(left_alone));
        assert!(workout.ended(left_alone), "Apple Health could not be told");
        workout.told = true;
        assert!(!workout.ended(left_alone));
        assert!(workout.can_be_looked_up(t(60)), "it can end otherwise yet");

        // Finished then is what was told.
        let mut finished = workout.clone();
        assert!(!finished.ended(kept(t(10)).unwrap()));
        assert!(!finished.can_be_looked_up(t(60)));
        // Finished later, on a phone that had no signal.
        assert!(workout.clone().ended(kept(t(60)).unwrap()));

        assert!(workout.ended(thrown_away));
        workout.told = true;
        assert!(!workout.ended(WorkoutEnd::dropped(t(70))), "gone is gone, whenever");
    }

    #[test]
    fn the_last_word_on_one_is_what_was_known_of_it() {
        let mut workout = followed("sitting:a");
        assert_eq!(workout.last_word(t(9)), WorkoutEnd::dropped(t(9)));
        workout.end = quiet(t(5));
        workout.told = true;
        assert_eq!(Some(workout.last_word(t(9))), kept(t(5)));
        assert!(!workout.ended(workout.last_word(t(9))), "what was saved stays");
    }

    #[test]
    fn one_the_vault_cannot_be_asked_about_stops_when_it_left_the_front() {
        let front = Some("sitting:a");
        let mut list = [followed("sitting:a"), followed("sitting:b")];
        assert!(!list[0].has_stopped(front, t(239)));
        assert!(list[0].has_stopped(front, t(240)), "left alone for hours");
        assert!(list[0].has_stopped(Some("sitting:b"), t(1)), "another is in front");

        left_front(&mut list, "sitting:a", t(20));
        assert!(list[0].has_stopped(None, t(21)));
        assert_eq!((list[0].paused_at, list[1].paused_at), (Some(t(20)), None));
        left_front(&mut list, "sitting:a", t(30));
        assert_eq!(list[0].paused_at, Some(t(20)), "since it first did");

        // Hours of a run are not quiet ones.
        let run = FollowedWorkout::of_sitting(&begun(SessionLook::Clock, &[None])).unwrap();
        assert!(!run.has_stopped(Some(&run.key), t(600)));

        // The logger's is in front of nobody, and every set in it is told.
        let logged = FollowedWorkout::of_logged(&said(10, false, false), &[]);
        assert!(!logged.has_stopped(None, t(54)) && logged.has_stopped(None, t(55)));
    }

    #[test]
    fn a_vault_that_has_not_heard_of_every_press_cannot_say_how_it_ended() {
        let mut vaults = begun(SessionLook::Other, &[None, None]);
        let mut here = vaults.clone();
        press(&mut here, 40, done(1));
        let workout = FollowedWorkout::of_sitting(&here).unwrap();
        assert!(workout.is_ahead_of(&vaults, t(60)));
        assert!(!workout.is_ahead_of(&here, t(60)), "it has heard");
        // Ended there for being left alone, which it was not.
        vaults.outcome = Some(Outcome::Closed);
        assert!(workout.is_ahead_of(&vaults, t(300)));
        assert!(!workout.is_ahead_of(&vaults, t(40 + 24 * 60)), "it never will");
        vaults.outcome = Some(Outcome::Finished);
        assert!(!workout.is_ahead_of(&vaults, t(60)));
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
        let logged = FollowedWorkout::of_logged(&said(10, false, false), &[]);
        let list = [followed("sitting:a"), logged];
        let waits = |front, looks| next_look(&list, front, looks).as_secs();
        assert_eq!([0, 1, 2, 3, 4].map(|n| waits(None, n)), [2, 5, 15, 60, THEN]);
        assert_eq!(waits(Some("sitting:a"), 0), THEN, "in front");
        assert_eq!(waits(Some("sitting:c"), 0), 2, "another came in front");
        assert_eq!(next_look(&[], None, 0).as_secs(), THEN);
        let told = FollowedWorkout { end: kept(t(9)), ..followed("sitting:a") };
        assert_eq!(next_look(&[told], None, 0).as_secs(), THEN, "nothing to look up");
        let left_alone = FollowedWorkout { end: quiet(t(9)), ..followed("sitting:a") };
        assert_eq!(next_look(&[left_alone], None, 0).as_secs(), 2, "it may have been finished");
    }

    #[test]
    fn the_file_and_the_page_are_told_in_these_shapes() {
        let ended = FollowedWorkout { end: kept(t(9)), ..followed("sitting:a") };
        let value = serde_json::to_value(&ended).unwrap();
        assert_eq!(
            value,
            json!({
                "key": "sitting:a", "logged": null, "activity": 57, "name": "Evening yoga",
                "start": t(0), "pausedAt": null, "pressedAt": t(0),
                "end": { "at": t(9), "keep": true, "settled": true }, "told": false,
            })
        );
        assert_eq!(serde_json::from_value::<FollowedWorkout>(value).unwrap(), ended);
        let workout = WorkoutId::new();
        assert_eq!(
            serde_json::to_value(LoggedSitting { workout, key: "sitting:a".into() }).unwrap(),
            json!({ "workout": workout, "key": "sitting:a" })
        );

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
