//! Experiments on goals: starting, collecting a baseline, the numbers code
//! works out, inconclusive reasons, other changes and the status rules.

mod support;
use jatayu_core::measure::Access;
use support::vault;

use jatayu_core::health::{DoseChange, MedKind, MedSchedule, MedStatus, Medication};
use jatayu_core::plan::{
    Baseline, Decision, ExperimentChange, ExperimentDraft, ExperimentOutcome, ExperimentStatus,
    ExperimentUpdate, Exposure, GoalTarget, MAX_EXPERIMENTS, MAX_QUESTION_CHARS, MAX_VERDICT_CHARS,
    PlanEdit, Verdict,
};
use jatayu_core::purpose::{Area, Goal, GoalStatus};
use jatayu_core::tracker::Period;
use jatayu_core::{Reading, Target, Tracker, TrackerKind, Vault};
use jiff::civil::Date;

fn day(y: i16, m: i8, d: i8) -> Date {
    Date::constant(y, m, d)
}

fn a_goal(v: &Vault, title: &str) -> Goal {
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let goal = Goal::new(area.id, title);
    v.save_goal(&goal).unwrap();
    goal
}

fn amount_tracker(v: &Vault, name: &str, unit: &str) -> Tracker {
    let mut tracker = Tracker::new(name, TrackerKind::Amount);
    tracker.unit = unit.into();
    v.save_tracker(&tracker).unwrap();
    v.tracker(&Access::everything(), tracker.id).unwrap()
}

fn reading(v: &Vault, tracker: &Tracker, on: Date, value: f64) {
    v.save_reading(&Reading::on(tracker.id, on, value)).unwrap();
}

fn medication(name: &str) -> Medication {
    let now = jiff::Timestamp::now();
    Medication {
        id: jatayu_core::MedicationId::new(),
        name: name.into(),
        kind: MedKind::Prescription,
        form: String::new(),
        strength: String::new(),
        dose: 1.0,
        dose_unit: String::new(),
        schedule: MedSchedule::Daily { times: vec![jiff::civil::Time::constant(8, 0, 0, 0)] },
        rules: Vec::new(),
        tags: Vec::new(),
        contents: None,
        status: MedStatus::Active,
        started: None,
        stopped: None,
        stop_reason: String::new(),
        history: Vec::new(),
        dose_steps: Vec::new(),
        condition_ids: Vec::new(),
        prescriber: String::new(),
        pharmacy: String::new(),
        supply: None,
        remind: true,
        codes: Vec::new(),
        source_names: Vec::new(),
        notes: String::new(),
        sort_order: 0,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn an_experiment_starts_collects_then_advances_and_lists_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let tracker = amount_tracker(&v, "Sleep score", "points");
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let mut goal = Goal::new(area.id, "Sleep better");
    goal.targets = vec![GoalTarget {
        metric: tracker.id,
        target: Target::at_least(7.0, Period::Day),
        karma: None,
    }];
    v.save_goal(&goal).unwrap();

    let today = day(2026, 1, 10);
    let draft = ExperimentDraft {
        deciding: None,
        question: "  Does magnesium help sleep?  ".into(),
        measures: Vec::new(),
        exposure: None,
        baseline: Baseline::Collect { days: 3 },
        check_by: day(2026, 1, 31),
        changes: Vec::new(),
    };
    let experiment = v.start_experiment(goal.id, draft.clone(), today).unwrap();
    assert!(experiment.id.starts_with('x'));
    assert_eq!(experiment.id.len(), 9);
    assert!(experiment.id[1..].chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(experiment.question, "Does magnesium help sleep?");
    assert_eq!(experiment.measures, vec![tracker.id], "defaults to the goal's targets");
    assert_eq!(experiment.status, ExperimentStatus::Collecting);
    assert_eq!(experiment.started, None);
    assert_eq!(experiment.created, today);
    assert_eq!(experiment.check_by, day(2026, 1, 31));

    // A check-by on or before today is refused, as is an overlong question.
    let late = ExperimentDraft { check_by: today, ..draft.clone() };
    assert_eq_code(v.start_experiment(goal.id, late, today), "invalid");
    let long = ExperimentDraft {
        question: "q".repeat(MAX_QUESTION_CHARS + 50),
        baseline: Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) },
        ..draft.clone()
    };
    let capped = v.start_experiment(goal.id, long, today).unwrap();
    assert_eq!(capped.question.chars().count(), MAX_QUESTION_CHARS);

    // A done goal takes no new experiment.
    let mut done = a_goal(&v, "Finished goal");
    done.status = GoalStatus::Done;
    v.save_goal(&done).unwrap();
    assert_eq!(v.start_experiment(done.id, draft.clone(), today).unwrap_err().code(), "invalid");

    // The baseline days pass on the third day after creation.
    assert_eq!(v.advance_experiments(day(2026, 1, 12)).unwrap(), 0);
    assert_eq!(v.advance_experiments(day(2026, 1, 13)).unwrap(), 1);
    let stored = v.goal(goal.id).unwrap();
    let moved = stored.experiments.iter().find(|e| e.id == experiment.id).unwrap();
    assert_eq!(moved.status, ExperimentStatus::Running);
    assert_eq!(moved.started, Some(day(2026, 1, 13)));
    assert_eq!(v.advance_experiments(day(2026, 1, 13)).unwrap(), 0);

    // Every goal's experiments are listed, newest first.
    let other = a_goal(&v, "Read more");
    let newer = v
        .start_experiment(
            other.id,
            ExperimentDraft {
                deciding: None,
                question: "Do audiobooks count?".into(),
                measures: Vec::new(),
                exposure: None,
                baseline: Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) },
                check_by: day(2026, 2, 1),
                changes: Vec::new(),
            },
            day(2026, 1, 20),
        )
        .unwrap();
    let rows = v.experiments().unwrap();
    assert_eq!(rows.len(), 3, "two here and the capped one");
    assert_eq!(rows[0].experiment.id, newer.id);
    assert!(rows.iter().any(|row| row.goal_title == "Sleep better"));
}

#[test]
fn the_numbers_have_known_means_deviation_change_and_effect() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let tracker = amount_tracker(&v, "Mood", "points");
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let mut goal = Goal::new(area.id, "Feel steadier");
    goal.targets = vec![GoalTarget {
        metric: tracker.id,
        target: Target::at_least(3.0, Period::Day),
        karma: None,
    }];
    v.save_goal(&goal).unwrap();
    for (i, value) in (1..=7).enumerate() {
        reading(&v, &tracker, day(2026, 1, 1 + i as i8), value as f64);
    }
    for (i, value) in (2..=8).enumerate() {
        reading(&v, &tracker, day(2026, 1, 8 + i as i8), value as f64);
    }
    let experiment = v
        .start_experiment(
            goal.id,
            ExperimentDraft {
                deciding: None,
                question: "Does walking help mood?".into(),
                measures: Vec::new(),
                exposure: None,
                baseline: Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) },
                check_by: day(2026, 1, 21),
                changes: Vec::new(),
            },
            day(2026, 1, 8),
        )
        .unwrap();
    let numbers = v
        .experiment_numbers(&Access::everything(), goal.id, &experiment.id, day(2026, 1, 14))
        .unwrap();
    assert_eq!((numbers.before.from, numbers.before.to), (day(2026, 1, 1), day(2026, 1, 7)));
    assert_eq!((numbers.during.from, numbers.during.to), (day(2026, 1, 8), day(2026, 1, 14)));
    assert_eq!(numbers.measures.len(), 1);
    let measure = &numbers.measures[0];
    assert_eq!(measure.tracker_id, tracker.id);
    assert_eq!(measure.name, "Mood");
    assert_eq!(measure.unit, "points");
    assert_eq!(measure.before.days, 7);
    assert!((measure.before.mean.unwrap() - 4.0).abs() < 1e-9);
    assert!((measure.before.sd.unwrap() - (14.0_f64 / 3.0).sqrt()).abs() < 1e-9);
    assert_eq!(measure.during.days, 7);
    assert!((measure.during.mean.unwrap() - 5.0).abs() < 1e-9);
    assert!((measure.during.sd.unwrap() - (14.0_f64 / 3.0).sqrt()).abs() < 1e-9);
    assert!((measure.change.unwrap() - 1.0).abs() < 1e-9);
    assert!((measure.effect.unwrap() - 1.0 / (14.0_f64 / 3.0).sqrt()).abs() < 1e-9);
    assert_eq!(numbers.exposure, None);
    assert_eq!(numbers.inconclusive_because, None);
    assert!(numbers.other_changes.is_empty());
}

#[test]
fn exposure_is_days_with_a_value_and_inconclusive_reasons_follow_their_order() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());

    // 7 of 14 days during kept the change: enough days to read, too few kept.
    let tracker = amount_tracker(&v, "Steps", "steps");
    let goal = a_goal(&v, "Walk daily");
    for (i, value) in (1..=7).enumerate() {
        reading(&v, &tracker, day(2026, 1, 1 + i as i8), value as f64);
    }
    for (i, value) in (2..=8).enumerate() {
        reading(&v, &tracker, day(2026, 1, 8 + i as i8), value as f64);
    }
    let experiment = v
        .start_experiment(
            goal.id,
            ExperimentDraft {
                deciding: None,
                question: "Do steps lift my energy?".into(),
                measures: vec![tracker.id],
                exposure: Some(Exposure::Tracker { id: tracker.id }),
                baseline: Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) },
                check_by: day(2026, 1, 31),
                changes: Vec::new(),
            },
            day(2026, 1, 8),
        )
        .unwrap();
    let numbers = v
        .experiment_numbers(&Access::everything(), goal.id, &experiment.id, day(2026, 1, 21))
        .unwrap();
    let exposure = numbers.exposure.unwrap();
    assert_eq!((exposure.expected, exposure.done), (14, 7));
    assert!((exposure.ratio - 0.5).abs() < 1e-9);
    assert_eq!(
        numbers.inconclusive_because.as_deref(),
        Some("the change was kept on fewer than 70% of days")
    );

    // Five days before is inconclusive before anything else is checked.
    let short_before = amount_tracker(&v, "Before", "");
    let goal = a_goal(&v, "Before short");
    for (i, value) in (1..=5).enumerate() {
        reading(&v, &short_before, day(2025, 12, 1 + i as i8), value as f64);
    }
    for (i, value) in (1..=7).enumerate() {
        reading(&v, &short_before, day(2025, 12, 8 + i as i8), value as f64);
    }
    let experiment = v
        .start_experiment(
            goal.id,
            ExperimentDraft {
                deciding: None,
                question: "Too short before?".into(),
                measures: vec![short_before.id],
                exposure: Some(Exposure::Tracker { id: short_before.id }),
                baseline: Baseline::Window { from: day(2025, 12, 1), to: day(2025, 12, 7) },
                check_by: day(2025, 12, 31),
                changes: Vec::new(),
            },
            day(2025, 12, 8),
        )
        .unwrap();
    let numbers = v
        .experiment_numbers(&Access::everything(), goal.id, &experiment.id, day(2025, 12, 14))
        .unwrap();
    assert_eq!(numbers.inconclusive_because.as_deref(), Some("fewer than 7 days before"));

    // Seven days before and only three during is the second reason.
    let short_during = amount_tracker(&v, "During", "");
    let goal = a_goal(&v, "During short");
    for (i, value) in (1..=7).enumerate() {
        reading(&v, &short_during, day(2026, 2, 1 + i as i8), value as f64);
    }
    for (i, value) in (1..=3).enumerate() {
        reading(&v, &short_during, day(2026, 2, 8 + i as i8), value as f64);
    }
    let experiment = v
        .start_experiment(
            goal.id,
            ExperimentDraft {
                deciding: None,
                question: "Too short during?".into(),
                measures: vec![short_during.id],
                exposure: None,
                baseline: Baseline::Window { from: day(2026, 2, 1), to: day(2026, 2, 7) },
                check_by: day(2026, 2, 28),
                changes: Vec::new(),
            },
            day(2026, 2, 8),
        )
        .unwrap();
    let numbers = v
        .experiment_numbers(&Access::everything(), goal.id, &experiment.id, day(2026, 2, 14))
        .unwrap();
    assert_eq!(numbers.inconclusive_because.as_deref(), Some("fewer than 7 days during"));
}

#[test]
fn other_changes_name_unlinked_ones_and_skip_linked_ones() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Headache free");

    // Two plan versions inside the trial period; the later one will be linked.
    v.write_plan(
        goal.id,
        PlanEdit { prose: Some("first".into()), reason: "start".into(), ..Default::default() },
        day(2026, 1, 1),
    )
    .unwrap();
    v.write_plan(
        goal.id,
        PlanEdit { prose: Some("pivot".into()), reason: "plan pivot".into(), ..Default::default() },
        day(2026, 1, 14),
    )
    .unwrap();
    v.write_plan(
        goal.id,
        PlanEdit {
            prose: Some("tweak".into()),
            reason: "linked tweak".into(),
            ..Default::default()
        },
        day(2026, 1, 15),
    )
    .unwrap();

    // One medication is the experiment's change and is skipped; another
    // changed its dose inside the window and is named.
    let linked_med = medication("LinkedMed");
    let linked_med = v.save_medication(&linked_med).unwrap();
    let mut linked_changed = v.get_medication(linked_med.id).unwrap();
    linked_changed.history.push(DoseChange {
        on: day(2026, 1, 12),
        dose: 1.0,
        strength: String::new(),
        note: String::new(),
    });
    v.save_medication(&linked_changed).unwrap();
    let other_med = medication("UnlinkedMed");
    let other_med = v.save_medication(&other_med).unwrap();
    let mut other_changed = v.get_medication(other_med.id).unwrap();
    other_changed.history.push(DoseChange {
        on: day(2026, 1, 12),
        dose: 1.0,
        strength: String::new(),
        note: String::new(),
    });
    other_changed.started = Some(day(2026, 1, 11));
    v.save_medication(&other_changed).unwrap();

    let first = v
        .start_experiment(
            goal.id,
            ExperimentDraft {
                deciding: None,
                question: "Does the new plan help?".into(),
                measures: Vec::new(),
                exposure: None,
                baseline: Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) },
                check_by: day(2026, 1, 31),
                changes: vec![
                    ExperimentChange::PlanVersion { on: day(2026, 1, 15) },
                    ExperimentChange::Medication { id: linked_med.id },
                ],
            },
            day(2026, 1, 8),
        )
        .unwrap();
    let second = v
        .start_experiment(
            goal.id,
            ExperimentDraft {
                deciding: None,
                question: "Overlapping question".into(),
                measures: Vec::new(),
                exposure: None,
                baseline: Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) },
                check_by: day(2026, 1, 20),
                changes: Vec::new(),
            },
            day(2026, 1, 10),
        )
        .unwrap();
    let numbers =
        v.experiment_numbers(&Access::everything(), goal.id, &first.id, day(2026, 1, 20)).unwrap();
    let text = numbers.other_changes.join(" | ");
    assert!(text.contains("plan pivot"), "{text}");
    assert!(!text.contains("linked tweak"), "{text}");
    assert!(text.contains("UnlinkedMed") && text.contains("dose changed"), "{text}");
    assert!(text.contains("UnlinkedMed") && text.contains("started"), "{text}");
    assert!(!text.contains("LinkedMed"), "{text}");
    assert!(text.contains(&second.question), "{text}");
}

#[test]
fn experiment_status_moves_only_along_the_allowed_edges() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Strength");
    let window = Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) };
    let draft = ExperimentDraft {
        deciding: None,
        question: "Does it work?".into(),
        measures: Vec::new(),
        exposure: None,
        baseline: window,
        check_by: day(2026, 1, 31),
        changes: Vec::new(),
    };
    let running = v.start_experiment(goal.id, draft.clone(), day(2026, 1, 8)).unwrap();
    assert_eq!(running.status, ExperimentStatus::Running);
    assert_eq!(running.started, Some(day(2026, 1, 8)));

    // Running cannot go back to collecting.
    let err = v
        .update_experiment(
            goal.id,
            &running.id,
            ExperimentUpdate { status: Some(ExperimentStatus::Collecting), ..Default::default() },
        )
        .unwrap_err();
    assert_eq!(err.code(), "invalid");

    // Collecting may go on to running or be abandoned.
    let collecting_draft =
        ExperimentDraft { baseline: Baseline::Collect { days: 5 }, ..draft.clone() };
    let collecting = v.start_experiment(goal.id, collecting_draft, day(2026, 1, 8)).unwrap();
    let promoted = v
        .update_experiment(
            goal.id,
            &collecting.id,
            ExperimentUpdate {
                status: Some(ExperimentStatus::Running),
                started: Some(day(2026, 1, 9)),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(promoted.status, ExperimentStatus::Running);
    assert_eq!(promoted.started, Some(day(2026, 1, 9)));
    let abandoned = v
        .update_experiment(
            goal.id,
            &promoted.id,
            ExperimentUpdate { status: Some(ExperimentStatus::Abandoned), ..Default::default() },
        )
        .unwrap();
    assert_eq!(abandoned.status, ExperimentStatus::Abandoned);
    assert_eq_code(
        v.update_experiment(
            goal.id,
            &promoted.id,
            ExperimentUpdate { status: Some(ExperimentStatus::Running), ..Default::default() },
        ),
        "invalid",
    );

    // Running may be concluded with a verdict, whose text is capped.
    let long = "v".repeat(MAX_VERDICT_CHARS + 100);
    let concluded = v
        .update_experiment(
            goal.id,
            &running.id,
            ExperimentUpdate {
                status: Some(ExperimentStatus::Concluded),
                verdict: Some(Verdict {
                    outcome: ExperimentOutcome::Helped,
                    text: long,
                    on: day(2026, 1, 14),
                }),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(concluded.status, ExperimentStatus::Concluded);
    assert_eq!(concluded.verdict.as_ref().unwrap().text.chars().count(), MAX_VERDICT_CHARS);

    // A concluded experiment cannot change its mind or reopen; it only gains
    // the person's decision.
    assert_eq!(
        v.update_experiment(
            goal.id,
            &running.id,
            ExperimentUpdate { status: Some(ExperimentStatus::Running), ..Default::default() },
        )
        .unwrap_err()
        .code(),
        "invalid"
    );
    assert_eq!(
        v.update_experiment(
            goal.id,
            &running.id,
            ExperimentUpdate {
                verdict: Some(Verdict {
                    outcome: ExperimentOutcome::DidNot,
                    text: "changed".into(),
                    on: day(2026, 1, 15),
                }),
                ..Default::default()
            },
        )
        .unwrap_err()
        .code(),
        "invalid"
    );
    let decided = v
        .update_experiment(
            goal.id,
            &running.id,
            ExperimentUpdate { decision: Some(Decision::Keep), ..Default::default() },
        )
        .unwrap();
    assert_eq!(decided.decision, Some(Decision::Keep));
    assert_eq!(decided.status, ExperimentStatus::Concluded);
}

fn assert_eq_code<T: std::fmt::Debug>(result: jatayu_core::Result<T>, code: &str) {
    let err = result.expect_err("expected an error");
    assert_eq!(err.code(), code, "{err}");
}

#[test]
fn the_caps_refuse_the_experiment_after_maximum() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Many questions");
    let draft = ExperimentDraft {
        deciding: None,
        question: "A question?".into(),
        measures: Vec::new(),
        exposure: None,
        baseline: Baseline::Window { from: day(2026, 1, 1), to: day(2026, 1, 7) },
        check_by: day(2026, 1, 31),
        changes: Vec::new(),
    };
    for _ in 0..MAX_EXPERIMENTS {
        v.start_experiment(goal.id, draft.clone(), day(2026, 1, 8)).unwrap();
    }
    assert_eq!(v.start_experiment(goal.id, draft, day(2026, 1, 8)).unwrap_err().code(), "invalid");
}
