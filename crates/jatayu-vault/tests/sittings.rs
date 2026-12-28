//! Sessions gone through step by step in a real vault: what starting one makes
//! of a task, a saved list or a workout, and what finishing one leaves in
//! Health, on the calendar, in the journal and on the task.

mod support;

use jatayu_core::health::{
    Activity, HealthSettings, HealthUnits, RoutineItem, SetKind, TrainingRoutine, Workout,
};
use jatayu_core::plan::FactEdit;
use jatayu_core::purpose::{Area, Goal};
use jatayu_core::recurrence::{Frequency, Recurrence};
use jatayu_core::sitting::{
    Act, Did, Outcome, SavedSession, SavedStep, SessionLook, Sitting, SittingFrom, StampedAct,
    StepAsk, StepKind, StepState, TodayChange, TodayExercise, WhyKind,
};
use jatayu_core::store::EntryQuery;
use jatayu_core::store::tasks::BlockQuery;
use jatayu_core::task::{
    BlockKind, BlockSubject, Project, Repeat, RepeatEvery, Session, SessionItem, TaskStarts,
};
use jatayu_core::{Completable, Task, TaskStatus, Vault};
use jiff::civil::date;
use jiff::{SignedDuration, Timestamp};

/// A vault that counts in kilograms, whatever zone this machine is in.
fn vault(dir: &std::path::Path) -> Vault {
    let v = support::vault(dir);
    v.save_health_settings(&HealthSettings::default()).unwrap();
    v
}

/// A day and minutes into a week that is over: an hour still to come goes on
/// the calendar as a plan.
fn t(day: i64, minutes: i64) -> Timestamp {
    "2026-12-07T18:00:00Z".parse::<Timestamp>().unwrap()
        + SignedDuration::from_mins(day * 1440 + minutes)
}

/// Press one thing, `op` never having been used.
fn press(v: &Vault, s: &Sitting, at: Timestamp, act: Act) -> Sitting {
    let op = format!("op{}", s.ops.len());
    v.act_on_sitting(s.id, &[StampedAct::new(op, at, act)], at).unwrap()
}

/// Do every step that is left, a minute apart, then finish.
fn see_through(v: &Vault, mut s: Sitting, from: Timestamp, reps: Option<u32>) -> Sitting {
    let mut at = from;
    while let Some(step) = s.current {
        at += SignedDuration::from_mins(1);
        let did = reps
            .filter(|_| s.step(step).unwrap().kind == StepKind::Set)
            .map(|reps| Did { reps: Some(reps), ..Did::default() });
        s = press(v, &s, at, Act::Done { step, did });
    }
    press(v, &s, at, Act::Finish { effort: Some(8), felt: "Solid.".into() })
}

fn weight_of(s: &Sitting, name: &str) -> f64 {
    let exercise = s.exercises.iter().find(|e| e.name == name).unwrap();
    exercise.planned.weight_kg.unwrap()
}

fn workout_from(v: &Vault, name: &str) -> SittingFrom {
    let routines = v.health_settings().unwrap().routines;
    SittingFrom::Workout { id: routines.into_iter().find(|r| r.name == name).unwrap().id }
}

fn only_workout(v: &Vault) -> Workout {
    let mut all = v.all_workouts().unwrap();
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn a_goal(v: &Vault) -> Goal {
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let goal = Goal::new(area.id, "Get strong");
    v.save_goal(&goal).unwrap();
    goal
}

/// What the goal's plan works from.
fn know(v: &Vault, goal: &Goal, facts: &[(&str, &str)]) {
    let edits = facts
        .iter()
        .map(|(key, value)| FactEdit { key: (*key).into(), value: Some((*value).into()) })
        .collect();
    v.set_plan_facts(goal.id, edits, "Tested", date(2026, 12, 1)).unwrap();
}

#[test]
fn in_pounds_it_is_a_45_pound_bar_and_goes_up_by_fives() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let units = HealthUnits { weight: "lb".into(), ..HealthUnits::default() };
    v.save_health_settings(&HealthSettings { units, ..HealthSettings::default() }).unwrap();
    let pounds = |s: &Sitting| -> Vec<f64> {
        let kg = s.exercises.iter().map(|e| e.planned.weight_kg.unwrap());
        kg.map(|kg| (kg / 0.453_592_37 * 100.0).round() / 100.0).collect()
    };
    let kit = SittingFrom::Kit { id: "five-by-five".into() };
    let a = v.start_sitting(&kit, None, t(0, 0)).unwrap();
    assert_eq!(pounds(&a), [45.0, 45.0, 65.0]);
    see_through(&v, a, t(0, 0), None);
    let b = v.start_sitting(&workout_from(&v, "Workout B"), None, t(2, 0)).unwrap();
    assert_eq!(pounds(&b), [50.0, 45.0, 95.0]);
    see_through(&v, b, t(2, 0), None);
    let a = v.preview_sitting(&workout_from(&v, "Workout A"), t(4, 0)).unwrap();
    assert_eq!(pounds(&a), [55.0, 50.0, 70.0]);
}

#[test]
fn five_by_five_from_nothing_goes_up_after_every_good_day() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let ready = v.sessions_overview(t(0, 0)).unwrap().ready;
    assert!(ready.iter().any(|r| r.name == "5×5 strength" && r.exercises.len() == 3));

    let kit = SittingFrom::Kit { id: "five-by-five".into() };
    let s = v.start_sitting(&kit, None, t(0, 0)).unwrap();
    assert_eq!((s.name.as_str(), s.look), ("Workout A", SessionLook::Workout));
    assert_eq!(s.work().count(), 15);
    assert_eq!(weight_of(&s, "Squat"), 20.0);
    assert!(s.exercises[0].why.is_none());
    assert_eq!(v.health_settings().unwrap().routines.len(), 2, "both are kept, to change");
    assert!(v.all_workouts().unwrap().is_empty(), "nothing is logged until it is over");

    let done = see_through(&v, s, t(0, 0), None);
    let workout = only_workout(&v);
    assert_eq!(done.workout_id, Some(workout.id));
    assert_eq!((workout.effort, workout.note.as_str()), (Some(8.0), "Solid."));
    assert_eq!(workout.exercises.len(), 3);
    assert_eq!(workout.exercises[0].sets.len(), 5);
    let plan = workout.exercises[0].plan.as_ref().unwrap();
    assert_eq!((plan.sets, plan.reps, plan.weight_kg, plan.eased), (5, Some(5), Some(20.0), false));

    // Workout B squats too, on the same bar.
    let b = v.start_sitting(&workout_from(&v, "Workout B"), None, t(2, 0)).unwrap();
    assert_eq!(weight_of(&b, "Squat"), 22.5);
    assert_eq!(b.exercises[0].why.unwrap().kind, WhyKind::Up);
    see_through(&v, b, t(2, 0), None);
    let saved = v.health_settings().unwrap().routines;
    let squats: Vec<_> = saved.iter().map(|r| r.items[0].weight_kg).collect();
    assert_eq!(squats, [Some(22.5), Some(22.5)]);

    // Then a day that comes up short: the same again.
    let a = workout_from(&v, "Workout A");
    let third = v.start_sitting(&a, None, t(4, 0)).unwrap();
    assert_eq!((weight_of(&third, "Squat"), weight_of(&third, "Barbell row")), (25.0, 32.5));
    see_through(&v, third, t(4, 0), Some(4));
    let fourth = v.preview_sitting(&a, t(7, 0)).unwrap();
    assert_eq!(weight_of(&fourth, "Squat"), 25.0);
    let why = fourth.exercises[0].why.unwrap();
    assert_eq!((why.kind, why.short), (WhyKind::Again, 5));
    // The kit is not offered beside what it became.
    assert!(v.sessions_overview(t(7, 0)).unwrap().ready.iter().all(|r| r.name != "5×5 strength"));
}

#[test]
fn a_lighter_day_changes_nothing_that_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let kit = SittingFrom::Kit { id: "five-by-five".into() };
    see_through(&v, v.start_sitting(&kit, None, t(0, 0)).unwrap(), t(0, 0), None);
    let before = v.health_settings().unwrap().routines;

    let a = workout_from(&v, "Workout A");
    let preview = v.preview_sitting(&a, t(2, 0)).unwrap();
    let lighter = TodayChange {
        exercises: preview
            .exercises
            .iter()
            .map(|e| TodayExercise {
                id: Some(e.id),
                name: e.name.clone(),
                sets: 3,
                reps: e.planned.reps,
                weight_kg: Some(15.0),
                ..TodayExercise::default()
            })
            .collect(),
        ..TodayChange::default()
    };
    let s = v.start_sitting(&a, Some(&lighter), t(2, 0)).unwrap();
    assert_eq!(s.work().count(), 9);
    assert!(s.exercises.iter().all(|e| e.eased));
    see_through(&v, s, t(2, 0), None);
    assert_eq!(v.health_settings().unwrap().routines, before);
    let next = v.preview_sitting(&a, t(4, 0)).unwrap();
    assert_eq!(weight_of(&next, "Squat"), 22.5, "from the last day that was not chosen lighter");
}

#[test]
fn a_goals_session_is_its_sets_and_is_done_when_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v);
    know(&v, &goal, &[("Squat", "80 kg")]);
    let item = |what: &str, target: &str| SessionItem { what: what.into(), target: target.into() };
    let mut task = Task::new("Heavy day");
    let mut session = Session::new(goal.id);
    session.items = vec![
        item("Warm up", "10 min"),
        item("Squat", "5×5 @ 82.5 kg, rest 3 min"),
        item("Farmer’s carry with the shopping", "3 × 45 s"),
        item("Stretch", "hips and back"),
    ];
    session.activity = Some(jatayu_core::health::Activity::StrengthTraining);
    task.session = Some(session);
    v.save_task(&task).unwrap();

    let from = SittingFrom::Task { id: task.id };
    let s = v.start_sitting(&from, None, t(0, 0)).unwrap();
    assert_eq!(
        (s.look, s.goal_id, s.task_id),
        (SessionLook::Workout, Some(goal.id), Some(task.id))
    );
    let first = s.current_step().unwrap();
    assert_eq!(
        (first.what.as_str(), first.kind, first.seconds),
        ("Warm up", StepKind::Do, Some(600))
    );
    assert_eq!(s.exercises.len(), 2);
    assert_eq!(s.exercises[0].rest_seconds, 180);
    assert_eq!(s.steps.last().unwrap().how, "hips and back");
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Todo, "begun is not done");

    // Pressing Start again is the same one.
    assert_eq!(v.start_sitting(&from, None, t(0, 1)).unwrap().id, s.id);

    let done = see_through(&v, s, t(0, 0), None);
    let task = v.task(task.id).unwrap();
    assert_eq!(task.status, TaskStatus::Done);
    let session = task.session.unwrap();
    assert_eq!((session.effort, session.felt.as_str()), (Some(8), "Solid."));
    let workout = only_workout(&v);
    assert_eq!((session.workout_id, done.workout_id), (Some(workout.id), Some(workout.id)));
    assert_eq!(workout.exercises.len(), 2);
    assert!(!workout.exercises[1].exercise.is_empty(), "an exercise of their own is kept as one");
    assert_eq!(v.goal(goal.id).unwrap().plan.unwrap().fact("squat").unwrap().value, "82.5 kg");
}

#[test]
fn focus_goes_on_the_calendar_and_a_clock_does_not_finish_its_task() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let focus = v.start_sitting(&SittingFrom::Kit { id: "focus".into() }, None, t(0, 0)).unwrap();
    assert_eq!(focus.steps.len(), 7);
    let blocks = || v.blocks(&BlockQuery::default()).unwrap();
    let done = see_through(&v, focus, t(0, 0), None);
    assert_eq!(blocks().len(), 1);
    assert_eq!((blocks()[0].kind, blocks()[0].title.as_str()), (BlockKind::Actual, "Focus"));
    assert_eq!((done.block_id, blocks()[0].minutes()), (Some(blocks()[0].id), 7));
    assert!(v.saved_sessions().unwrap()[0].last_done.is_some());

    // The words a clock was given stay on the hour, whatever it was on.
    let project = Project::new("Book");
    v.save_project(&project).unwrap();
    let subject = BlockSubject::Project { id: project.id };
    let from = SittingFrom::Clock { subject, title: "Chapter 3".into(), seconds: None };
    let clock = v.start_sitting(&from, None, t(0, 60)).unwrap();
    press(&v, &clock, t(0, 90), Act::Finish { effort: None, felt: String::new() });
    let on_it = blocks().into_iter().find(|b| b.subject == subject).unwrap();
    assert_eq!((on_it.title.as_str(), on_it.minutes()), ("Chapter 3", 30));

    let task = Task::new("Write the letter");
    v.save_task(&task).unwrap();
    // A task with nothing in it to go through is a clock on it.
    let clock = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(1, 0)).unwrap();
    assert!(clock.is_clock());
    press(&v, &clock, t(1, 25), Act::Finish { effort: None, felt: String::new() });
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Todo);
    let mine: Vec<_> =
        blocks().into_iter().filter(|b| b.subject == BlockSubject::Task { id: task.id }).collect();
    assert_eq!((mine.len(), mine[0].minutes()), (1, 25));
}

#[test]
fn an_evenings_answers_go_in_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut s =
        v.start_sitting(&SittingFrom::Kit { id: "wind-down".into() }, None, t(0, 0)).unwrap();
    let asked = s.steps.iter().find(|s| s.ask == Some(StepAsk::Journal)).unwrap().id;
    let mut at = 0;
    while let Some(step) = s.current {
        at += 1;
        let did = (step == asked)
            .then(|| Did { text: "A long walk with Asha.".into(), ..Did::default() });
        s = press(&v, &s, t(0, at), Act::Done { step, did });
    }
    let s = press(&v, &s, t(0, at), Act::Finish { effort: None, felt: String::new() });
    let entries = v.entries(&EntryQuery::default()).unwrap();
    assert_eq!(entries.len(), 1);
    let entry = v.entry(entries[0].id).unwrap();
    assert_eq!((s.entry_id, entry.title.as_str()), (Some(entry.id), "Wind down"));
    assert_eq!(entry.body.plain_text().trim(), "A long walk with Asha.");
    assert!(v.blocks(&BlockQuery::default()).unwrap().is_empty(), "no hours for going to bed");
}

#[test]
fn thrown_away_or_with_nothing_done_it_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let task = Task { starts: None, ..Task::new("Pack") };
    v.save_task(&task).unwrap();
    let from = SittingFrom::Kit { id: "five-by-five".into() };
    let s = v.start_sitting(&from, None, t(0, 0)).unwrap();
    let s = press(&v, &s, t(0, 1), Act::Done { step: s.current.unwrap(), did: None });
    let s = press(&v, &s, t(0, 2), Act::Drop);
    assert_eq!(s.outcome, Some(Outcome::Dropped));
    let s = v.start_sitting(&workout_from(&v, "Workout A"), None, t(0, 3)).unwrap();
    press(&v, &s, t(0, 9), Act::Finish { effort: None, felt: String::new() });
    assert!(v.all_workouts().unwrap().is_empty());
    assert!(v.blocks(&BlockQuery::default()).unwrap().is_empty());
    assert!(v.open_sittings().unwrap().is_empty());
}

#[test]
fn left_alone_it_ends_where_it_was_left() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v);
    let mut task = Task::new("Heavy day");
    let mut session = Session::new(goal.id);
    session.items = vec![SessionItem { what: "Squat".into(), target: "5×5 @ 80 kg".into() }];
    task.session = Some(session);
    v.save_task(&task).unwrap();
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    press(&v, &s, t(0, 5), Act::Done { step: s.current.unwrap(), did: None });
    let other = Task::new("Write the letter");
    v.save_task(&other).unwrap();
    let clock = v.start_sitting(&SittingFrom::Task { id: other.id }, None, t(0, 0)).unwrap();

    assert_eq!(v.tidy_sittings(t(0, 60)).unwrap(), 0);
    assert_eq!(v.tidy_sittings(t(0, 5 + 4 * 60 + 4)).unwrap(), 1);
    let s = v.sitting(s.id).unwrap();
    assert_eq!((s.outcome, s.ended_at), (Some(Outcome::Closed), Some(t(0, 5))));
    assert_eq!(only_workout(&v).exercises[0].sets.len(), 1);
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Todo, "begun, and not done");
    assert!(v.sitting(clock.id).unwrap().is_open(), "a clock runs until it is stopped");

    v.tidy_sittings(t(40, 0)).unwrap();
    assert_eq!(v.sittings().unwrap().len(), 1, "long over, and forgotten");
}

#[test]
fn the_same_presses_sent_again_do_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let from = SittingFrom::Kit { id: "five-by-five".into() };
    let s = v.start_sitting(&from, None, t(0, 0)).unwrap();
    let acts = [
        StampedAct::new("a", t(0, 1), Act::Done { step: 1, did: None }),
        StampedAct::new("b", t(0, 2), Act::Done { step: 2, did: None }),
        StampedAct::new("c", t(0, 3), Act::Done { step: 3, did: None }),
        StampedAct::new("d", t(0, 4), Act::Finish { effort: None, felt: String::new() }),
    ];
    let once = v.act_on_sitting(s.id, &acts, t(0, 5)).unwrap();
    let twice = v.act_on_sitting(s.id, &acts, t(0, 9)).unwrap();
    assert_eq!(once, twice);
    assert_eq!(only_workout(&v).exercises[0].sets.len(), 2);
}

#[test]
fn subtasks_are_steps_checked_off_as_they_are_done() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let task = Task::new("Leave for Lisbon");
    v.save_task(&task).unwrap();
    let mut subs = Vec::new();
    for title in ["Passport", "Trash out"] {
        let sub = Task { parent_id: Some(task.id), ..Task::new(title) };
        v.save_task(&sub).unwrap();
        subs.push(sub.id);
    }
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    assert_eq!((s.look, s.steps.len()), (SessionLook::Checklist, 2));
    let first = s.steps[0].task_id.unwrap();
    let status = |id| v.task(id).unwrap().status;
    let s = press(&v, &s, t(0, 1), Act::Done { step: s.steps[0].id, did: None });
    assert_eq!(status(first), TaskStatus::Done);
    let s = press(&v, &s, t(0, 2), Act::Undo);
    assert_eq!(status(first), TaskStatus::Todo);
    see_through(&v, s, t(0, 2), None);
    assert!(subs.iter().all(|id| status(*id) == TaskStatus::Done));
    assert_eq!(status(task.id), TaskStatus::Done);
}

#[test]
fn a_task_can_start_something_saved_and_today_lists_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let now = t(0, 0);
    let mut saved = SavedSession::new("Morning pages", SessionLook::Other, now);
    let step = |what: &str| SavedStep { what: what.into(), ..SavedStep::default() };
    saved.steps = vec![step("Coffee"), step("Three pages")];
    let saved = v.save_saved_session(&saved).unwrap();
    let mut task = Task::new("Write first thing");
    task.due_date = Some(now.to_zoned(v.zone()).date());
    task.starts = Some(TaskStarts::Saved { id: saved.id });
    v.save_task(&task).unwrap();

    let list = v.sessions_overview(now).unwrap();
    assert_eq!(list.today.len(), 1);
    assert_eq!((list.today[0].name.as_str(), list.today[0].steps), ("Write first thing", 2));
    let s = v.start_sitting(&list.today[0].from, None, now).unwrap();
    assert_eq!(v.sessions_overview(now).unwrap().today[0].sitting, Some(s.id));
    see_through(&v, s, now, None);
    let list = v.sessions_overview(now).unwrap();
    assert!(list.today[0].done && list.saved[0].last_done.is_some());

    // Deleted, the task can still be started, and the list brought back.
    v.delete_saved_session(saved.id).unwrap();
    assert!(v.preview_sitting(&SittingFrom::Task { id: task.id }, now).unwrap().is_clock());
    let kept = v.trashed().unwrap();
    v.restore_trashed(kept.iter().find(|k| k.title == "Morning pages").unwrap().id).unwrap();
    assert_eq!(v.saved_sessions().unwrap().len(), 1);
}

#[test]
fn an_evening_finished_after_midnight_comes_round_again_that_night() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let evening = date(2026, 12, 28);
    let mut task = Task::new("Wind down");
    task.due_date = Some(evening);
    task.starts = Some(TaskStarts::Workout { id: "wind-down".into() });
    task.repeat = Some(Repeat {
        every: RepeatEvery::Calendar { rule: Recurrence::every(Frequency::Daily) },
        time: None,
    });
    v.save_task(&task).unwrap();
    let mut done = v.task(task.id).unwrap();
    done.set_status(TaskStatus::Done);
    let half_past_midnight = date(2026, 12, 29).at(0, 30, 0, 0);
    done.completed_at = Some(v.zone().to_timestamp(half_past_midnight).unwrap());
    v.save_task(&done).unwrap();
    let all = v.tasks(&Default::default()).unwrap();
    let next = all.iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.due_date, Some(date(2026, 12, 29)));
    assert_eq!(next.starts, task.starts, "and starts the same thing");
}

#[test]
fn a_skipped_set_is_not_logged() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let from = SittingFrom::Kit { id: "five-by-five".into() };
    let s = v.start_sitting(&from, None, t(0, 0)).unwrap();
    let s = press(&v, &s, t(0, 1), Act::Done { step: 1, did: None });
    let s = press(&v, &s, t(0, 5), Act::Skip { step: 3 });
    assert_eq!(s.step(3).unwrap().state, StepState::Skipped);
    press(&v, &s, t(0, 6), Act::Finish { effort: None, felt: String::new() });
    assert_eq!(only_workout(&v).exercises[0].sets.len(), 1);
}

/// A goal, and a session of it due on `day` with these items.
fn a_goal_with(v: &Vault, facts: &[(&str, &str)], items: &[(&str, &str)]) -> (Goal, Task) {
    let goal = a_goal(v);
    know(v, &goal, facts);
    let mut session = Session::new(goal.id);
    session.items = items
        .iter()
        .map(|(what, target)| SessionItem { what: (*what).into(), target: (*target).into() })
        .collect();
    session.activity = Some(jatayu_core::health::Activity::StrengthTraining);
    let mut task = Task::new("Heavy day");
    task.due_date = Some(t(0, 0).to_zoned(v.zone()).date());
    task.session = Some(session);
    v.save_task(&task).unwrap();
    (goal, task)
}

#[test]
fn a_goals_repeated_session_goes_up_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (goal, mut task) = a_goal_with(&v, &[], &[("Squat", "5×5 @ 80 kg, rest 3 min")]);
    // One planned ahead at the same weight, and one at a weight of its own.
    let mut ahead = Vec::new();
    for target in ["5×5 @ 80 kg", "5×5 @ 60 kg"] {
        let mut later = Task::new("Another day");
        let mut session = Session::new(goal.id);
        session.items = vec![SessionItem { what: "Squat".into(), target: target.into() }];
        later.session = Some(session);
        v.save_task(&later).unwrap();
        ahead.push(later.id);
    }
    task.repeat = Some(Repeat {
        every: RepeatEvery::Calendar { rule: Recurrence::every(Frequency::Daily) },
        time: None,
    });
    v.save_task(&task).unwrap();
    let mut lifted = Vec::new();
    for day in 0..4 {
        let open = v.tasks(&Default::default()).unwrap();
        let next = open.iter().find(|t| t.status.is_open() && !ahead.contains(&t.id)).unwrap().id;
        let s = v.start_sitting(&SittingFrom::Task { id: next }, None, t(day, 0)).unwrap();
        assert_eq!(s.exercises[0].rest_seconds, 180);
        lifted.push(weight_of(&s, "Squat"));
        // The third day comes up short.
        see_through(&v, s, t(day, 0), (day == 2).then_some(4));
    }
    assert_eq!(lifted, [80.0, 82.5, 85.0, 85.0]);
    let target = |id| v.task(id).unwrap().session.unwrap().items[0].target.clone();
    assert_eq!((target(ahead[0]), target(ahead[1])), {
        ("5×5 @ 85 kg".to_string(), "5×5 @ 60 kg".to_string())
    });
}

#[test]
fn only_what_was_lifted_goes_up() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let facts = [("Front squat", "60 kg"), ("Squat", "80 kg"), ("Bench press", "50 kg")];
    let items = [("Squat", "5×5 @ 82.5 kg"), ("Bench press", "2×5 @ 55 kg")];
    let (goal, task) = a_goal_with(&v, &facts, &items);
    let mut s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    let bench = s.exercises[1].id;
    let mut at = 0;
    // Every squat skipped, and the bench tried and not made.
    while let Some(step) = s.current_step().cloned() {
        at += 1;
        let act = if step.exercise == Some(bench) && step.kind == StepKind::Set {
            Act::Done { step: step.id, did: Some(Did { reps: Some(3), ..Did::default() }) }
        } else {
            Act::Skip { step: step.id }
        };
        s = press(&v, &s, t(0, at), act);
    }
    press(&v, &s, t(0, at), Act::Finish { effort: None, felt: String::new() });
    let plan = v.goal(goal.id).unwrap().plan.unwrap();
    for (key, value) in facts {
        assert_eq!(plan.fact(key).unwrap().value, value);
    }
    let workout = only_workout(&v);
    assert_eq!(workout.exercises.len(), 1);
}

#[test]
fn presses_kept_by_a_phone_with_no_signal_are_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (_, task) = a_goal_with(&v, &[], &[("Squat", "3×5 @ 80 kg")]);
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    // Straight to the sets, the warm-up left alone.
    let set = |n: usize| s.steps.iter().filter(|s| s.is_working_set()).nth(n).unwrap().id;
    press(&v, &s, t(0, 1), Act::Done { step: set(0), did: None });
    assert_eq!(v.tidy_sittings(t(0, 300)).unwrap(), 1);
    let first = only_workout(&v);
    assert_eq!(first.exercises[0].sets.len(), 1);

    // It was not left alone: the phone was.
    let late = [
        StampedAct::new("p1", t(0, 5), Act::Done { step: set(1), did: None }),
        StampedAct::new("p2", t(0, 9), Act::Done { step: set(2), did: None }),
        StampedAct::new("p3", t(0, 10), Act::Finish { effort: Some(7), felt: "Good".into() }),
    ];
    let s = v.act_on_sitting(s.id, &late, t(0, 310)).unwrap();
    // Over when the last set was done, not when Finish was pressed.
    assert_eq!((s.outcome, s.ended_at), (Some(Outcome::Finished), Some(t(0, 9))));
    let workout = only_workout(&v);
    assert_eq!((workout.id, workout.exercises[0].sets.len()), (first.id, 3));
    assert_eq!((workout.end, workout.effort), (t(0, 9), Some(7.0)));
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Done);
}

#[test]
fn an_answer_is_written_down_once() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let ask = |what: &str| SavedStep {
        what: what.into(),
        ask: Some(StepAsk::Journal),
        ..SavedStep::default()
    };
    let from = SittingFrom::Steps {
        name: "Evening".into(),
        look: SessionLook::WindDown,
        rounds: 1,
        steps: vec![ask("What went well?"), ask("What next?")],
    };
    let s = v.start_sitting(&from, None, t(0, 0)).unwrap();
    let say = |step, text: &str| Act::Done {
        step,
        did: Some(Did { text: text.into(), ..Did::default() }),
    };
    press(&v, &s, t(0, 1), say(1, "The walk."));
    v.tidy_sittings(t(0, 300)).unwrap();
    let late = [
        StampedAct::new("p1", t(0, 2), say(2, "The letter.")),
        StampedAct::new("p2", t(0, 3), Act::Finish { effort: None, felt: String::new() }),
    ];
    v.act_on_sitting(s.id, &late, t(0, 310)).unwrap();
    let mut written: Vec<_> = v
        .entries(&EntryQuery::default())
        .unwrap()
        .iter()
        .map(|e| v.entry(e.id).unwrap().body.plain_text().trim().to_string())
        .collect();
    written.sort();
    assert_eq!(written, ["The letter.", "The walk."]);
}

#[test]
fn a_session_left_half_way_does_not_finish_its_task_later() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (_, task) = a_goal_with(&v, &[], &[("Squat", "5×5 @ 80 kg")]);
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    press(&v, &s, t(0, 5), Act::Done { step: 1, did: None });
    v.tidy_sittings(t(0, 300)).unwrap();
    let day = task.due_date.unwrap();
    assert_eq!(v.match_sessions(day, day).unwrap(), 0);
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Todo);
}

#[test]
fn a_clock_on_a_task_is_not_its_workout() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (_, task) = a_goal_with(&v, &[], &[("Squat", "5×5 @ 80 kg")]);
    let clock = SittingFrom::Clock {
        subject: BlockSubject::Task { id: task.id },
        title: String::new(),
        seconds: None,
    };
    let clock = v.start_sitting(&clock, None, t(0, 0)).unwrap();
    assert_eq!(v.sessions_overview(t(0, 1)).unwrap().today[0].sitting, None);
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 1)).unwrap();
    assert_ne!(s.id, clock.id);
    assert_eq!(s.look, SessionLook::Workout);
    assert_eq!(v.sessions_overview(t(0, 1)).unwrap().today[0].sitting, Some(s.id));
}

#[test]
fn a_long_title_does_not_keep_a_session_from_being_finished() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let long = "A very long name indeed ".repeat(12);
    let (_, mut task) = a_goal_with(&v, &[], &[(long.as_str(), "2×5 @ 80 kg")]);
    task.title = long.clone();
    v.save_task(&task).unwrap();
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    see_through(&v, s, t(0, 0), None);
    assert!(long.starts_with(&only_workout(&v).name));
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Done);
}

#[test]
fn thrown_away_after_it_was_logged_it_is_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    v.start_sitting(&SittingFrom::Kit { id: "five-by-five".into() }, None, t(0, 0)).unwrap();
    let s = v.open_sittings().unwrap().remove(0);
    press(&v, &s, t(0, 1), Act::Done { step: 1, did: None });
    v.tidy_sittings(t(0, 300)).unwrap();
    assert_eq!(v.all_workouts().unwrap().len(), 1);
    let late = [
        StampedAct::new("p1", t(0, 2), Act::Done { step: 3, did: None }),
        StampedAct::new("p2", t(0, 3), Act::Drop),
    ];
    let s = v.act_on_sitting(s.id, &late, t(0, 310)).unwrap();
    assert_eq!((s.outcome, s.workout_id), (Some(Outcome::Dropped), None));
    assert!(v.all_workouts().unwrap().is_empty());
    let saved = v.sessions_overview(t(0, 311)).unwrap().saved;
    assert!(saved.iter().all(|row| row.last_done.is_none()), "nothing was done");

    // The hour and the words of another go the same way.
    let line = SavedStep {
        what: "What went well?".into(),
        ask: Some(StepAsk::Journal),
        ..SavedStep::default()
    };
    let from = SittingFrom::Steps {
        name: "Review".into(),
        look: SessionLook::Review,
        rounds: 1,
        steps: vec![line, SavedStep { what: "Next week".into(), ..SavedStep::default() }],
    };
    let s = v.start_sitting(&from, None, t(1, 0)).unwrap();
    let did = Did { text: "The walk.".into(), ..Did::default() };
    press(&v, &s, t(1, 20), Act::Done { step: 1, did: Some(did) });
    v.tidy_sittings(t(1, 300)).unwrap();
    let kept = || {
        let entries = v.entries(&EntryQuery::default()).unwrap().len();
        (v.blocks(&BlockQuery::default()).unwrap().len(), entries)
    };
    assert_eq!(kept(), (1, 1));
    let late = [
        StampedAct::new("p1", t(1, 21), Act::Done { step: 2, did: None }),
        StampedAct::new("p2", t(1, 22), Act::Drop),
    ];
    v.act_on_sitting(s.id, &late, t(1, 310)).unwrap();
    assert_eq!(kept(), (0, 0));
}

#[test]
fn starting_a_clock_stops_the_one_running() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (letter, call) = (Task::new("Write the letter"), Task::new("Ring the bank"));
    v.save_task(&letter).unwrap();
    v.save_task(&call).unwrap();
    let first = v.start_sitting(&SittingFrom::Task { id: letter.id }, None, t(0, 0)).unwrap();
    // A list is no clock: both can go on.
    v.start_sitting(&SittingFrom::Kit { id: "wind-down".into() }, None, t(0, 5)).unwrap();
    assert!(v.sitting(first.id).unwrap().is_open());
    let second = v.start_sitting(&SittingFrom::Task { id: call.id }, None, t(0, 20)).unwrap();
    let first = v.sitting(first.id).unwrap();
    assert_eq!((first.outcome, first.ended_at), (Some(Outcome::Finished), Some(t(0, 20))));
    let blocks = v.blocks(&BlockQuery::default()).unwrap();
    assert_eq!((blocks.len(), blocks[0].minutes()), (1, 20));
    assert!(v.sitting(second.id).unwrap().is_open());
}

#[test]
fn an_exercise_typed_by_name_is_looked_up_when_the_workout_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    v.start_sitting(&SittingFrom::Kit { id: "five-by-five".into() }, None, t(0, 0)).unwrap();
    let mut workout = v.health_settings().unwrap().routines.remove(0);
    let known = workout.items[1].clone();
    let typed =
        |name: &str| RoutineItem { exercise: String::new(), name: name.into(), ..known.clone() };
    workout.items = vec![typed("Squat"), typed("Zercher shrug hold")];
    let saved = v.save_training_routine(&workout).unwrap();
    assert!(!saved.items[0].exercise.starts_with("own:"), "{}", saved.items[0].exercise);
    let own = v.health_settings().unwrap().exercises;
    assert_eq!((own.len(), &own[0].id), (1, &saved.items[1].exercise));
    // Saved again, it is the same one.
    let mut again = saved.clone();
    again.items[1].exercise = String::new();
    assert_eq!(v.save_training_routine(&again).unwrap(), saved);
    again.items[1].name = " ".into();
    assert!(v.save_training_routine(&again).is_err(), "no name and no exercise");
}

/// A saved workout of one exercise.
fn one_exercise(v: &Vault, name: &str, sets: u32, reps: u32, kg: f64) -> TrainingRoutine {
    let item = RoutineItem {
        exercise: String::new(),
        name: name.into(),
        sets,
        reps: Some(reps),
        weight_kg: Some(kg),
        seconds: None,
        rest_seconds: Some(180),
        step_kg: None,
        warmup_sets: None,
    };
    let routine = TrainingRoutine { id: String::new(), name: name.into(), items: vec![item] };
    v.save_training_routine(&routine).unwrap()
}

/// The weight of each warm-up set in a session, in kilograms.
fn warm_ups(s: &Sitting) -> Vec<f64> {
    let sets = s.steps.iter().filter(|s| s.warmup && s.kind == StepKind::Set);
    sets.map(|s| s.amount.as_ref().unwrap().weight_kg.unwrap()).collect()
}

#[test]
fn a_heavy_lift_is_warmed_up_for_and_only_the_sets_after_it_count() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let squats = SittingFrom::Workout { id: one_exercise(&v, "Squat", 3, 5, 60.0).id };
    let s = v.start_sitting(&squats, None, t(0, 0)).unwrap();
    assert_eq!(warm_ups(&s), [20.0, 35.0, 47.5]);
    assert_eq!(s.exercises[0].planned.sets, 3, "what was asked for is as it was");
    see_through(&v, s, t(0, 0), None);

    let logged = only_workout(&v).exercises.remove(0);
    let kinds: Vec<_> = logged.sets.iter().map(|s| (s.kind, s.weight_kg.unwrap())).collect();
    assert_eq!(kinds[..3], [20.0, 35.0, 47.5].map(|kg| (SetKind::Warmup, kg)));
    assert_eq!(kinds[3..], [(SetKind::Working, 60.0); 3]);
    // Made every set: up, from the weight and not from the lighter ones before.
    let next = v.preview_sitting(&squats, t(2, 0)).unwrap();
    assert_eq!(weight_of(&next, "Squat"), 62.5);

    // None of it for this exercise, or for any.
    let mut settings = v.health_settings().unwrap();
    let mut routine = settings.routines.remove(0);
    routine.items[0].warmup_sets = Some(0);
    v.save_training_routine(&routine).unwrap();
    assert_eq!(warm_ups(&v.preview_sitting(&squats, t(2, 0)).unwrap()), [0.0; 0]);
    routine.items[0].warmup_sets = Some(2);
    v.save_training_routine(&routine).unwrap();
    settings.training.warmup = false;
    v.save_health_settings(&settings).unwrap();
    assert_eq!(warm_ups(&v.preview_sitting(&squats, t(2, 0)).unwrap()).len(), 2, "asked for");
    routine.items[0].warmup_sets = None;
    v.save_training_routine(&routine).unwrap();
    assert!(warm_ups(&v.preview_sitting(&squats, t(2, 0)).unwrap()).is_empty());
}

#[test]
fn warmed_up_and_then_left_is_no_miss() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let squats = SittingFrom::Workout { id: one_exercise(&v, "Squat", 3, 5, 60.0).id };
    let mut s = v.start_sitting(&squats, None, t(0, 0)).unwrap();
    s = press(&v, &s, t(0, 1), Act::Done { step: 1, did: None });
    press(&v, &s, t(0, 2), Act::Finish { effort: None, felt: String::new() });
    let logged = only_workout(&v).exercises.remove(0);
    assert_eq!((logged.sets.len(), logged.plan), (1, None));
    let next = v.preview_sitting(&squats, t(2, 0)).unwrap();
    assert_eq!(weight_of(&next, "Squat"), 60.0);
}

#[test]
fn what_you_lift_has_a_unit_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let units = HealthUnits { lifting: Some("lb".into()), ..HealthUnits::default() };
    assert_eq!(units.weight, "kg");
    v.save_health_settings(&HealthSettings { units, ..HealthSettings::default() }).unwrap();
    let kit = SittingFrom::Kit { id: "five-by-five".into() };
    let s = v.start_sitting(&kit, None, t(0, 0)).unwrap();
    assert!((weight_of(&s, "Squat") - 45.0 * 0.453_592_37).abs() < 1e-6, "a 45 lb bar");
    let stones = HealthUnits { lifting: Some("stone".into()), ..HealthUnits::default() };
    let refused = HealthSettings { units: stones, ..HealthSettings::default() };
    assert!(v.save_health_settings(&refused).is_err());
}

#[test]
fn stretching_is_a_session_with_clocks_and_is_kept_as_flexibility() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let kit = SittingFrom::Kit { id: "stretch".into() };
    let s = v.start_sitting(&kit, None, t(0, 0)).unwrap();
    assert_eq!((s.look, s.activity), (SessionLook::Stretch, Some(Activity::Flexibility)));
    assert!(s.steps.iter().all(|s| s.seconds.is_some() && s.kind == StepKind::Set));
    let sides = s.steps.iter().filter(|step| step.exercise == Some(s.exercises[2].id)).count();
    assert_eq!((s.exercises[2].sides, sides), (true, 2));
    assert!(warm_ups(&s).is_empty());
    see_through(&v, s, t(0, 0), None);
    let workout = only_workout(&v);
    assert_eq!(workout.activity, Activity::Flexibility);
    assert_eq!(workout.exercises.len(), 9);
    assert!(workout.exercises.iter().flat_map(|e| &e.sets).all(|s| s.seconds.is_some()));
    // Kept to be started again, not made twice.
    let ready = v.sessions_overview(t(1, 0)).unwrap().ready;
    assert!(ready.iter().all(|r| r.name != "Stretch"));
    assert!(
        ready.iter().any(|r| r.look == SessionLook::Workout),
        "stretches are no workout of one's own, so the beginner's is still there"
    );
    assert_eq!(v.health_settings().unwrap().routines.len(), 1);
}

#[test]
fn a_goals_stretches_are_held_for_a_side_each_after_its_lifts() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let items = [("Squat", "2×5 @ 60 kg"), ("Kneeling hip flexor", ""), ("Child’s pose", "1 min")];
    let (_, task) = a_goal_with(&v, &[], &items);
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    assert_eq!((s.look, s.activity), (SessionLook::Workout, Some(Activity::StrengthTraining)));
    let held = |at: usize| {
        let of = Some(s.exercises[at].id);
        let sets = s.steps.iter().filter(|s| s.exercise == of && s.kind == StepKind::Set);
        sets.map(|s| s.seconds.unwrap()).collect::<Vec<_>>()
    };
    assert_eq!((held(1), held(2)), (vec![30, 30], vec![60]));
}

/// The library files a split squat with the stretches, and "Shoulders" is the
/// nearest it has to a stretch of them.
#[test]
fn what_is_counted_in_reps_or_only_names_a_body_part_is_not_held() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let items = [
        ("Bulgarian split squat", "3×8 @ 20 kg"),
        ("Leg raises", "3×15"),
        ("Hamstring stretch", "2×10"),
        ("Shoulders", "20 min"),
        ("Upper body strength", "40 min"),
    ];
    let (_, task) = a_goal_with(&v, &[], &items);
    let s = v.start_sitting(&SittingFrom::Task { id: task.id }, None, t(0, 0)).unwrap();
    assert_eq!(s.look, SessionLook::Workout);
    let reps = |at: usize| {
        let of = Some(s.exercises[at].id);
        let sets = s.steps.iter().filter(|s| s.exercise == of && s.is_working_set());
        sets.map(|s| (s.amount.unwrap().reps.unwrap(), s.seconds)).collect::<Vec<_>>()
    };
    assert_eq!(s.exercises.len(), 3, "the last two are only something to do for a time");
    assert_eq!(reps(0), [(8, None); 3]);
    assert_eq!(reps(1), [(15, None); 3]);
    assert_eq!(reps(2), [(10, None); 2]);
    let timed: Vec<_> = s.steps.iter().filter(|s| s.kind == StepKind::Do).collect();
    assert_eq!(timed.iter().map(|s| s.seconds).collect::<Vec<_>>(), [Some(1200), Some(2400)]);
}

#[test]
fn a_run_is_a_workout_with_no_sets_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v);
    let mut session = Session::new(goal.id);
    session.activity = Some(Activity::Running);
    let mut task = Task::new("Easy run");
    task.session = Some(session);
    v.save_task(&task).unwrap();
    let from = SittingFrom::Task { id: task.id };
    // Begun and stopped again is not a run.
    let s = v.start_sitting(&from, None, t(0, 0)).unwrap();
    assert_eq!(s.activity, Some(Activity::Running));
    let end = Act::Finish { effort: None, felt: String::new() };
    press(&v, &s, t(0, 0) + SignedDuration::from_secs(20), end.clone());
    assert!(v.all_workouts().unwrap().is_empty());
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Todo);

    let s = v.start_sitting(&from, None, t(0, 10)).unwrap();
    press(&v, &s, t(0, 40), end);
    let run = only_workout(&v);
    assert_eq!((run.activity, run.start, run.end), (Activity::Running, t(0, 10), t(0, 40)));
    assert!(run.exercises.is_empty());
    assert_eq!(v.task(task.id).unwrap().status, TaskStatus::Done);

    // A clock forgotten over a weekend is not a run of sixty hours, and
    // whether there was one is for them to say.
    let mut next = Task::new("Easy run");
    next.session = Some(Session { activity: Some(Activity::Running), ..Session::new(goal.id) });
    v.save_task(&next).unwrap();
    let s = v.start_sitting(&SittingFrom::Task { id: next.id }, None, t(1, 0)).unwrap();
    let end = Act::Finish { effort: None, felt: String::new() };
    let s = press(&v, &s, t(3, 12 * 60), end);
    assert_eq!((s.workout_id, only_workout(&v).id), (None, run.id));
    assert_eq!(v.task(next.id).unwrap().status, TaskStatus::Todo);
}

#[test]
fn how_a_thing_is_done_is_kept_with_its_video() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let squat = v.exercise_known("", "Squat").unwrap().unwrap();
    assert!(!squat.cues.is_empty() && !squat.instructions.is_empty());
    assert!(v.exercise_known("", "Stretch").unwrap().is_none(), "any stretch would answer to it");
    let own = one_exercise(&v, "Zercher shrug hold", 3, 5, 20.0).items.remove(0).exercise;
    assert_eq!(v.exercise_known(&own, "").unwrap().unwrap().name, "Zercher shrug hold");
    v.show_how(&squat.id, "aaaaaaaaaaa").unwrap();
    v.show_how(&squat.id, "bbbbbbbbbbb").unwrap();
    let book = v.video_book().unwrap();
    let shows = book.shows(&squat.id).unwrap();
    assert_eq!((shows.video.as_str(), shows.passed.len()), ("bbbbbbbbbbb", 1));
}
