//! Sessions matching workouts and the person's note on how one went.

mod support;

use jatayu_core::health::{Activity, ExerciseLog, Workout};
use jatayu_core::task::{Session, Task, TaskStatus};
use jatayu_core::{GoalId, Vault, WorkoutId};
use jiff::Timestamp;
use jiff::civil::{Date, Time, date, time};
use support::vault;

fn at_local(v: &Vault, day: Date, hour: i8, minute: i8) -> Timestamp {
    v.zone().to_timestamp(day.at(hour, minute, 0, 0)).unwrap()
}

fn session_task(goal: GoalId, day: Date, due_time: Time, activity: Option<Activity>) -> Task {
    let mut task = Task::new("A session");
    task.due_date = Some(day);
    task.due_time = Some(due_time);
    let mut session = Session::new(goal);
    session.activity = activity;
    task.session = Some(session);
    task
}

fn workout(activity: Activity, start: Timestamp, end: Timestamp, with_exercises: bool) -> Workout {
    let now = Timestamp::now();
    Workout {
        id: WorkoutId::new(),
        activity,
        name: String::new(),
        start,
        end,
        offset_min: 0,
        active_energy_kcal: None,
        total_energy_kcal: None,
        distance_m: None,
        elevation_up_m: None,
        avg_hr: None,
        max_hr: None,
        effort: None,
        indoor: None,
        source: String::new(),
        source_id: None,
        external_id: String::new(),
        route: None,
        note: String::new(),
        exercises: if with_exercises {
            vec![ExerciseLog {
                exercise: "squat".into(),
                name: "Squat".into(),
                sets: Vec::new(),
                note: String::new(),
                plan: None,
            }]
        } else {
            Vec::new()
        },
        key: String::new(),
        hidden: false,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn a_session_matches_the_nearest_workout_of_its_activity_and_stays_matched() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let day = date(2026, 10, 12);
    let goal = GoalId::new();
    let wrong =
        workout(Activity::Cycling, at_local(&v, day, 9, 0), at_local(&v, day, 10, 0), false);
    let early =
        workout(Activity::Running, at_local(&v, day, 8, 0), at_local(&v, day, 8, 45), false);
    let near =
        workout(Activity::Running, at_local(&v, day, 9, 15), at_local(&v, day, 10, 0), false);
    for w in [&wrong, &early, &near] {
        v.save_workout(w).unwrap();
    }
    // The session is written after the workouts, so saving each workout did
    // not already match it before the chosen one was in place.
    let session = session_task(goal, day, time(9, 0, 0, 0), Some(Activity::Running));
    v.save_task(&session).unwrap();

    assert_eq!(v.match_sessions(day, day).unwrap(), 1);
    let done = v.task(session.id).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.completed_at, Some(near.end));
    assert_eq!(done.session.as_ref().unwrap().workout_id, Some(near.id));

    assert_eq!(v.match_sessions(day, day).unwrap(), 0, "a second run matches nothing");
    assert_eq!(v.task(session.id).unwrap(), done);
}

#[test]
fn activity_must_match_and_a_session_with_none_takes_a_workout_with_exercises() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = GoalId::new();

    let day = date(2026, 10, 13);
    let run = workout(Activity::Running, at_local(&v, day, 7, 0), at_local(&v, day, 7, 30), false);
    v.save_workout(&run).unwrap();
    let swimming = session_task(goal, day, time(7, 0, 0, 0), Some(Activity::Swimming));
    v.save_task(&swimming).unwrap();
    assert_eq!(v.match_sessions(day, day).unwrap(), 0, "a different activity is not it");
    assert_eq!(v.task(swimming.id).unwrap().status, TaskStatus::Todo);

    let other_day = date(2026, 10, 14);
    let plain = workout(
        Activity::Running,
        at_local(&v, other_day, 12, 5),
        at_local(&v, other_day, 12, 35),
        false,
    );
    let strength = workout(
        Activity::StrengthTraining,
        at_local(&v, other_day, 11, 50),
        at_local(&v, other_day, 12, 40),
        true,
    );
    for w in [&plain, &strength] {
        v.save_workout(w).unwrap();
    }
    let untyped = session_task(goal, other_day, time(12, 0, 0, 0), None);
    v.save_task(&untyped).unwrap();
    assert_eq!(v.match_sessions(other_day, other_day).unwrap(), 1);
    let done = v.task(untyped.id).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.session.as_ref().unwrap().workout_id, Some(strength.id));
    assert_eq!(done.completed_at, Some(strength.end));
}

/// Which kind of strength training a workout is called goes by what was lifted.
#[test]
fn a_strength_session_is_any_kind_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let days = [
        (13, Activity::StrengthTraining, Activity::FunctionalTraining, 1),
        (14, Activity::StrengthTraining, Activity::CoreTraining, 1),
        (15, Activity::StrengthTraining, Activity::Hiit, 0),
        (16, Activity::CoreTraining, Activity::StrengthTraining, 0),
    ];
    for (day, wanted, done, matched) in days {
        let day = date(2026, 10, day);
        let task = session_task(GoalId::new(), day, time(18, 0, 0, 0), Some(wanted));
        let (from, to) = (at_local(&v, day, 18, 0), at_local(&v, day, 18, 40));
        v.save_workout(&workout(done, from, to, true)).unwrap();
        v.save_task(&task).unwrap();
        assert_eq!(v.match_sessions(day, day).unwrap(), matched, "{wanted:?}, {done:?}");
    }
}

#[test]
fn stretching_is_not_the_lifting_due_the_same_day() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = GoalId::new();
    let day = date(2026, 10, 13);
    let lifting = session_task(goal, day, time(18, 0, 0, 0), None);
    v.save_task(&lifting).unwrap();
    let from = at_local(&v, day, 7, 0);
    let stretched = workout(Activity::Flexibility, from, at_local(&v, day, 7, 10), true);
    v.save_workout(&stretched).unwrap();
    assert_eq!(v.task(lifting.id).unwrap().status, TaskStatus::Todo);

    let mut stretching = session_task(goal, day, time(20, 0, 0, 0), None);
    stretching.title = "Evening stretches".into();
    v.save_task(&stretching).unwrap();
    v.match_sessions(day, day).unwrap();
    assert_eq!(v.task(stretching.id).unwrap().status, TaskStatus::Done);
    assert_eq!(v.task(lifting.id).unwrap().status, TaskStatus::Todo);
}

#[test]
fn opening_a_workout_to_write_in_does_not_finish_a_session() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let day = date(2026, 10, 15);
    let start = at_local(&v, day, 7, 0);
    let session =
        session_task(GoalId::new(), day, time(7, 0, 0, 0), Some(Activity::StrengthTraining));
    v.save_task(&session).unwrap();

    let mut opened = workout(Activity::StrengthTraining, start, start, true);
    v.save_workout(&opened).unwrap();
    v.match_sessions(day, day).unwrap();
    assert_eq!(v.task(session.id).unwrap().status, TaskStatus::Todo, "nothing was done yet");

    opened.end = at_local(&v, day, 7, 45);
    v.save_workout(&opened).unwrap();
    v.match_sessions(day, day).unwrap();
    let done = v.task(session.id).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.session.unwrap().workout_id, Some(opened.id));
}

#[test]
fn a_workout_is_linked_to_one_session_only() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let day = date(2026, 10, 15);
    let goal = GoalId::new();
    let w = workout(Activity::Running, at_local(&v, day, 9, 10), at_local(&v, day, 9, 40), false);
    v.save_workout(&w).unwrap();
    let first = session_task(goal, day, time(9, 0, 0, 0), Some(Activity::Running));
    let second = session_task(goal, day, time(10, 0, 0, 0), Some(Activity::Running));
    v.save_tasks(&[first.clone(), second.clone()]).unwrap();

    assert_eq!(v.match_sessions(day, day).unwrap(), 1);
    let a = v.task(first.id).unwrap();
    let b = v.task(second.id).unwrap();
    assert_eq!(a.status, TaskStatus::Done, "the nearer session wins");
    assert_eq!(b.status, TaskStatus::Todo, "the same workout is not linked twice");
    assert_eq!(v.match_sessions(day, day).unwrap(), 0);
}

#[test]
fn an_unlinked_session_reopens_and_stays_out_of_matching() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let day = date(2026, 10, 16);
    let goal = GoalId::new();
    let w = workout(Activity::Running, at_local(&v, day, 9, 0), at_local(&v, day, 9, 30), false);
    v.save_workout(&w).unwrap();
    let session = session_task(goal, day, time(9, 0, 0, 0), Some(Activity::Running));
    v.save_task(&session).unwrap();
    assert_eq!(v.match_sessions(day, day).unwrap(), 1);

    let reopened = v.unlink_session(session.id).unwrap();
    assert_eq!(reopened.status, TaskStatus::Todo);
    assert!(reopened.completed_at.is_none());
    let s = reopened.session.as_ref().unwrap();
    assert!(s.unlinked);
    assert!(s.workout_id.is_none());

    assert_eq!(v.match_sessions(day, day).unwrap(), 0, "matching leaves it alone now");
    let still = v.task(session.id).unwrap();
    assert_eq!(still.status, TaskStatus::Todo);
    assert!(still.session.as_ref().unwrap().workout_id.is_none());
}

#[test]
fn recording_a_session_sets_effort_felt_and_the_workouts_effort() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let day = date(2026, 10, 17);
    let goal = GoalId::new();
    let w = workout(Activity::Running, at_local(&v, day, 9, 0), at_local(&v, day, 9, 30), false);
    v.save_workout(&w).unwrap();
    let session = session_task(goal, day, time(9, 0, 0, 0), Some(Activity::Running));
    v.save_task(&session).unwrap();
    assert_eq!(v.match_sessions(day, day).unwrap(), 1);

    for bad in [0, 11] {
        assert_eq!(
            v.record_session(session.id, Some(bad), "too hard").unwrap_err().code(),
            "invalid",
            "effort {bad} is outside 1 to 10",
        );
    }

    let recorded = v.record_session(session.id, Some(7), " Felt strong ").unwrap();
    let s = recorded.session.as_ref().unwrap();
    assert_eq!(s.effort, Some(7));
    assert_eq!(s.felt, "Felt strong");
    assert_eq!(v.task(session.id).unwrap(), recorded);
    assert_eq!(v.workout_detail(w.id).unwrap().workout.effort, Some(7.0));

    let long = "x".repeat(1200);
    let capped = v.record_session(session.id, None, &long).unwrap();
    let s = capped.session.as_ref().unwrap();
    assert_eq!(s.effort, None);
    assert_eq!(s.felt.chars().count(), 1000);
    assert_eq!(
        v.workout_detail(w.id).unwrap().workout.effort,
        Some(7.0),
        "clearing the session's effort does not erase the workout's",
    );

    let plain = Task::new("Not a session");
    v.save_task(&plain).unwrap();
    assert_eq!(v.record_session(plain.id, Some(5), "hello").unwrap_err().code(), "invalid",);
    assert_eq!(v.unlink_session(plain.id).unwrap_err().code(), "invalid");
}
