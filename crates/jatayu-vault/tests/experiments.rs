//! Experiments on goals: starting, collecting a baseline, the numbers code
//! works out, inconclusive reasons, other changes and the status rules.

mod support;
use jatayu_core::measure::{
    Access, Circumstance, Observation, ObservedValue, Origin, context, eloquence, meetings,
};
use support::vault;

use jatayu_core::agent::tools::{self, Domain, ToolContext};
use jatayu_core::health::{
    Activity, DoseChange, MedKind, MedSchedule, MedStatus, Medication, Workout,
};
use jatayu_core::meeting::Transcript;
use jatayu_core::plan::{
    Baseline, Decision, ExperimentChange, ExperimentDraft, ExperimentNumbers, ExperimentOutcome,
    ExperimentStatus, ExperimentUpdate, Exposure, GoalTarget, MAX_EXPERIMENTS, MAX_QUESTION_CHARS,
    MAX_VERDICT_CHARS, PlanEdit, Verdict,
};
use jatayu_core::purpose::{Area, Goal, GoalStatus};
use jatayu_core::tracker::{Period, TrackerSource, WorkoutMeasure};
use jatayu_core::{Note, Reading, Target, Tracker, TrackerId, TrackerKind, TranscriptId, Vault};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span};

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

// ---- experiments on what is measured event by event ------------------------

fn following(v: &Vault, name: &str, source: TrackerSource) -> Tracker {
    let mut tracker = Tracker::new(name, TrackerKind::Amount);
    tracker.source = source;
    v.save_tracker(&tracker).unwrap();
    v.tracker(&Access::everything(), tracker.id).unwrap()
}

fn spoken(v: &Vault, name: &str, measure: &str) -> Tracker {
    following(v, name, TrackerSource::Measure { measure: measure.into(), only: Vec::new() })
}

/// What one meeting on `on`, at nine in the morning UTC, was measured at.
fn meeting(on: Date, values: &[(&str, f64)]) -> Observation {
    let at = on.at(9, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp();
    Observation {
        origin: Origin::transcript(TranscriptId::new()),
        at,
        until: None,
        tz: "UTC".into(),
        local_date: on,
        values: values
            .iter()
            .map(|&(key, value)| {
                (key.to_string(), ObservedValue { value, method: "voiced.1".into() })
            })
            .collect(),
        context: [
            (context::MIC, "headset"),
            (context::GROUP, context::GROUP_ONE),
            (context::PLACE, context::PLACE_CALL),
            (context::SERIES, "weekly"),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), Circumstance::from(value)))
        .collect(),
        projector: 1,
        origin_updated_at: at,
    }
}

fn after(from: Date, days: i64) -> Date {
    from.checked_add(Span::new().days(days)).unwrap()
}

/// Five meetings in each of the twelve ten-day stretches before June: enough
/// of a past for six pairs, none of which moved.
fn a_steady_past(v: &Vault, values: &[(&str, f64)]) {
    for stretch in 1..=12 {
        for i in 0..5 {
            let on = after(day(2026, 6, 1), -10 * stretch + i);
            v.put_observation(&meeting(on, values)).unwrap();
        }
    }
}

/// Before is the first ten days of June, during the ten after.
fn june(question: &str, measures: Vec<TrackerId>) -> ExperimentDraft {
    ExperimentDraft {
        deciding: None,
        question: question.into(),
        measures,
        exposure: None,
        baseline: Baseline::Window { from: day(2026, 6, 1), to: day(2026, 6, 10) },
        check_by: day(2026, 6, 30),
        changes: Vec::new(),
    }
}

const STARTS: Date = Date::constant(2026, 6, 11);
const TODAY: Date = Date::constant(2026, 6, 20);

fn numbers(v: &Vault, access: &Access, goal: &Goal, id: &str) -> ExperimentNumbers {
    v.experiment_numbers(access, goal.id, id, TODAY).unwrap()
}

#[test]
fn every_meeting_is_compared_against_the_persons_own_past() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let pace = spoken(&v, "Pace", meetings::PACE);
    let goal = a_goal(&v, "Slow down");
    let paced = |value| [(meetings::PACE, value)];
    a_steady_past(&v, &paced(150.0));
    for i in 0..10 {
        v.put_observation(&meeting(after(day(2026, 6, 1), i), &paced(150.0))).unwrap();
    }
    // Two on one day, whose median is that day's number.
    v.put_observation(&meeting(day(2026, 6, 1), &paced(130.0))).unwrap();

    // The newest meeting is still there to give the series its name.
    let note = Note::new("Design sync");
    v.save_note(&note, None).unwrap();
    let transcript = a_transcript(note.id);
    v.save_transcript(&transcript).unwrap();
    for i in 0..10 {
        let mut o = meeting(after(STARTS, i), &paced(130.0));
        // Nine in the morning UTC is the evening in Tokyo.
        o.tz = "Asia/Tokyo".into();
        if i == 9 {
            o.origin = Origin::transcript(transcript.id);
        }
        v.put_observation(&o).unwrap();
    }

    let experiment = v.start_experiment(goal.id, june("Slower?", vec![pace.id]), STARTS).unwrap();
    assert_eq!(experiment.deciding, Some(pace.id), "the first, when none is named");
    let out = numbers(&v, &Access::everything(), &goal, &experiment.id);
    let measure = &out.measures[0];
    assert!(measure.decides);
    let events = measure.events.as_ref().unwrap();
    assert_eq!((events.before.days, events.before.points.len()), (10, 11));
    assert_eq!((events.before.median, events.during.median), (Some(150.0), Some(130.0)));
    assert_eq!(events.change, Some(-20.0));
    let usual = events.usual.unwrap();
    assert_eq!((usual.stretches, usual.as_big, usual.typical), (11, 0, 0.0));
    let kinds: Vec<_> = events.alike.iter().map(|a| a.kind.as_str()).collect();
    assert_eq!(kinds, ["Design sync", "one-to-one meetings"]);
    assert_eq!(events.else_changed, ["More of them were in the afternoon: 100%, from 0%."]);
    assert_eq!(events.too_few, None);
    assert_eq!(out.inconclusive_because, None);
    // The day with two meetings is one day of 140, not two numbers.
    assert_eq!(measure.before.days, 10);
    assert!((measure.before.mean.unwrap() - 149.0).abs() < 1e-9);
    assert!((measure.change.unwrap() + 19.0).abs() < 1e-9);
}

#[test]
fn only_the_deciding_measure_makes_a_result_inconclusive() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let pace = spoken(&v, "Pace", meetings::PACE);
    let mood = amount_tracker(&v, "Mood", "points");
    let goal = a_goal(&v, "Calmer");
    let values = [(meetings::PACE, 150.0)];
    a_steady_past(&v, &values);
    for i in 0..20 {
        v.put_observation(&meeting(after(day(2026, 6, 1), i), &values)).unwrap();
    }
    reading(&v, &mood, day(2026, 6, 2), 3.0);

    let other = amount_tracker(&v, "Elsewhere", "");
    let mut draft = june("Calmer?", vec![mood.id, pace.id]);
    draft.deciding = Some(other.id);
    assert_eq_code(v.start_experiment(goal.id, draft.clone(), STARTS), "invalid");

    draft.deciding = Some(pace.id);
    let by_pace = v.start_experiment(goal.id, draft.clone(), STARTS).unwrap();
    let out = numbers(&v, &Access::everything(), &goal, &by_pace.id);
    assert_eq!(out.inconclusive_because, None, "mood has one day, and only was looked at");
    assert_eq!(out.measures.iter().map(|m| m.decides).collect::<Vec<_>>(), [false, true]);
    assert_eq!(out.measures[0].events, None, "filled in by hand: a day, not an event");

    draft.deciding = None;
    let by_mood = v.start_experiment(goal.id, draft, STARTS).unwrap();
    let out = numbers(&v, &Access::everything(), &goal, &by_mood.id);
    assert_eq!(out.inconclusive_because.as_deref(), Some("fewer than 7 days before"));

    // Eight days in, the deciding measure has too few meetings to say, though
    // more days than an experiment on a daily number needs.
    let early = v
        .experiment_numbers(&Access::everything(), goal.id, &by_pace.id, day(2026, 6, 18))
        .unwrap();
    assert_eq!(early.inconclusive_because.as_deref(), Some("fewer than 10 meetings during"));
    assert!(early.measures[1].events.as_ref().unwrap().change.is_some(), "numbers still given");
}

#[test]
fn a_loudness_on_two_microphones_is_never_one_figure() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let loudness = spoken(&v, "Loudness", meetings::LOUDNESS);
    let goal = a_goal(&v, "Speak up");
    for i in 0..20 {
        let mut o = meeting(after(day(2026, 6, 1), i), &[(meetings::LOUDNESS, -30.0)]);
        if i >= 10 {
            o.context.insert(context::MIC.into(), "laptop".into());
        }
        v.put_observation(&o).unwrap();
    }
    let experiment =
        v.start_experiment(goal.id, june("Louder?", vec![loudness.id]), STARTS).unwrap();
    let out = numbers(&v, &Access::everything(), &goal, &experiment.id);
    let measure = &out.measures[0];
    // A loudness below nought is a value like any other.
    assert_eq!((measure.before.days, measure.before.mean), (10, Some(-30.0)));
    assert_eq!((measure.during.days, measure.during.mean), (10, Some(-30.0)));
    assert_eq!((measure.change, measure.effect), (None, None));
    assert_eq!(
        out.inconclusive_because.as_deref(),
        Some("no one microphone was heard both before and during")
    );
}

fn a_run(v: &Vault, on: Date, minutes: i64) {
    let start = on.at(12, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp();
    let now = jiff::Timestamp::now();
    v.save_workout(&Workout {
        id: jatayu_core::WorkoutId::new(),
        activity: Activity::Running,
        name: String::new(),
        start,
        end: start + SignedDuration::from_mins(minutes),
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
        exercises: Vec::new(),
        key: String::new(),
        hidden: false,
        created_at: now,
        updated_at: now,
    })
    .unwrap();
}

#[test]
fn what_a_caller_may_not_see_is_left_out_of_the_numbers_altogether() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let minutes = following(
        &v,
        "Secret running",
        TrackerSource::Workouts { activity: None, measure: WorkoutMeasure::Minutes },
    );
    let mood = amount_tracker(&v, "Mood", "points");
    let goal = a_goal(&v, "Run more");
    for i in 0..20 {
        a_run(&v, after(day(2026, 6, 1), i), if i < 10 { 20 } else { 30 });
        reading(&v, &mood, after(day(2026, 6, 1), i), 3.0);
    }
    let tablet = v.save_medication(&medication("Secretol")).unwrap();
    let mut started = v.get_medication(tablet.id).unwrap();
    started.started = Some(day(2026, 6, 12));
    v.save_medication(&started).unwrap();

    let mut draft = june("Longer runs?", vec![minutes.id, mood.id]);
    draft.exposure = Some(Exposure::Medication { id: tablet.id });
    let experiment = v.start_experiment(goal.id, draft, STARTS).unwrap();
    v.start_experiment(goal.id, june("Is secret running good?", vec![minutes.id]), STARTS).unwrap();

    let all = numbers(&v, &Access::everything(), &goal, &experiment.id);
    // Added up by the day, as an amount always was.
    assert_eq!(all.measures[0].events, None);
    assert_eq!(all.measures[0].before.mean, Some(20.0));
    assert!(all.other_changes.join(" ").contains("secret running"));
    assert!(all.other_changes.join(" ").contains("Secretol"));
    assert!(all.exposure.is_some());

    let no_health = Access::withholding([Domain::Health]);
    let some = numbers(&v, &no_health, &goal, &experiment.id);
    assert_eq!(some.measures.len(), 1);
    assert_eq!(some.measures[0].name, "Mood");
    assert_eq!(some.exposure, None);
    assert_eq!(
        some.inconclusive_because.as_deref(),
        Some("the deciding measure is not available here")
    );
    assert_eq!(some.other_changes, ["another experiment overlapped"]);
    let said = serde_json::to_string(&some).unwrap().to_lowercase();
    assert!(!said.contains("secret"), "{said}");
}

#[test]
fn a_workout_experiment_with_a_week_before_reaches_a_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let workouts =
        |name, measure| following(&v, name, TrackerSource::Workouts { activity: None, measure });
    let minutes = workouts("Running", WorkoutMeasure::Minutes);
    let goal = a_goal(&v, "Run longer");
    let draft = ExperimentDraft {
        baseline: Baseline::Collect { days: 7 },
        ..june("Longer runs?", vec![minutes.id])
    };
    let experiment = v.start_experiment(goal.id, draft, day(2026, 6, 1)).unwrap();
    v.advance_experiments(day(2026, 6, 8)).unwrap();
    for i in 0..14 {
        a_run(&v, after(day(2026, 6, 1), i), if i < 7 { 20 } else { 30 });
    }
    let out = v
        .experiment_numbers(&Access::everything(), goal.id, &experiment.id, day(2026, 6, 14))
        .unwrap();
    let measure = &out.measures[0];
    assert_eq!(measure.events, None);
    assert_eq!((measure.before.days, measure.before.mean), (7, Some(20.0)));
    assert_eq!((measure.during.days, measure.during.mean), (7, Some(30.0)));
    assert_eq!(measure.change, Some(10.0));
    assert_eq!(out.inconclusive_because, None);
}

#[test]
fn a_meeting_measure_cannot_decide_on_a_before_too_short_to_say_anything() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let pace = spoken(&v, "Pace", meetings::PACE);
    let talking = spoken(&v, "Talking", meetings::MINUTES);
    let mood = amount_tracker(&v, "Mood", "points");
    let goal = a_goal(&v, "Calmer");
    let start = |measures: &[TrackerId], baseline| {
        let draft = ExperimentDraft { baseline, ..june("Calmer?", measures.to_vec()) };
        v.start_experiment(goal.id, draft, STARTS)
    };
    let nine = Baseline::Window { from: day(2026, 6, 2), to: day(2026, 6, 10) };

    for decider in [pace.id, talking.id] {
        for short in [Baseline::Collect { days: 9 }, nine] {
            let refused = start(&[decider], short).unwrap_err().to_string();
            assert!(refused.contains("10 different days"), "{refused}");
            assert!(!refused.contains("Pace") && !refused.contains("Talking"), "{refused}");
        }
    }
    start(&[pace.id], Baseline::Collect { days: 10 }).unwrap();
    start(&[pace.id], june("", Vec::new()).baseline).unwrap();
    // Only the measure that decides holds the baseline to that.
    start(&[mood.id, pace.id], nine).unwrap();
}

#[test]
fn a_deciding_measure_that_is_deleted_leaves_the_others_to_be_judged() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mood = amount_tracker(&v, "Mood", "points");
    let energy = amount_tracker(&v, "Energy", "points");
    let goal = a_goal(&v, "Feel better");
    for i in 0..20 {
        reading(&v, &energy, after(day(2026, 6, 1), i), 3.0);
    }
    let experiment =
        v.start_experiment(goal.id, june("Better?", vec![mood.id, energy.id]), STARTS).unwrap();
    let out = numbers(&v, &Access::everything(), &goal, &experiment.id);
    assert_eq!(out.inconclusive_because.as_deref(), Some("fewer than 7 days before"));

    v.delete_tracker(mood.id).unwrap();
    let out = numbers(&v, &Access::everything(), &goal, &experiment.id);
    assert_eq!(out.measures.len(), 1);
    assert_eq!(out.inconclusive_because, None);
}

#[test]
fn the_assistant_is_told_how_many_meetings_there_were_and_not_each_one() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let pace = spoken(&v, "Pace", meetings::PACE);
    let goal = a_goal(&v, "Slow down");
    for i in 0..20 {
        v.put_observation(&meeting(after(day(2026, 6, 1), i), &[(meetings::PACE, 150.0)])).unwrap();
    }
    let experiment = v.start_experiment(goal.id, june("Slower?", vec![pace.id]), STARTS).unwrap();
    let ctx = ToolContext::new(&v, TODAY, "UTC");
    let asked = serde_json::json!({ "goal": "Slow down", "experiment": experiment.id });
    let out = tools::dispatch(&ctx, "experiment_numbers", &asked).unwrap();
    let events = &out["measures"][0]["events"];
    for side in ["before", "during"] {
        assert_eq!(events[side]["count"], 10, "{events}");
        assert_eq!(events[side]["median"], 150.0);
        assert!(events[side].get("points").is_none(), "{events}");
    }
    assert!(!out.to_string().contains("headset"), "{out}");
}

/// An experiment with no measures of its own names none to decide, as every
/// one saved before that could be named does not. It follows the goal's
/// targets.
#[test]
fn an_experiment_with_no_deciding_measure_is_judged_by_the_day() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let minutes = following(
        &v,
        "Running",
        TrackerSource::Workouts { activity: None, measure: WorkoutMeasure::Minutes },
    );
    let goal = a_goal(&v, "Run more");
    let experiment = v.start_experiment(goal.id, june("Longer?", Vec::new()), STARTS).unwrap();
    assert_eq!(experiment.deciding, None);
    let mut goal = v.goal(goal.id).unwrap();
    goal.targets = vec![GoalTarget {
        metric: minutes.id,
        target: Target::at_least(10.0, Period::Day),
        karma: None,
    }];
    v.save_goal(&goal).unwrap();
    for i in 0..20 {
        a_run(&v, after(day(2026, 6, 1), i), 20);
    }

    let out = numbers(&v, &Access::everything(), &goal, &experiment.id);
    assert_eq!((out.measures[0].before.days, out.measures[0].during.days), (10, 10));
    assert!(!out.measures[0].decides);
    assert_eq!(out.measures[0].events, None);
    assert_eq!(out.inconclusive_because, None);
}

#[test]
fn a_score_is_left_out_when_the_assistant_speaks_first() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let score = spoken(&v, "Eloquence", eloquence::OVERALL);
    let goal = a_goal(&v, "Say it well");
    let experiment = v.start_experiment(goal.id, june("Better?", vec![score.id]), STARTS).unwrap();
    assert_eq!(numbers(&v, &Access::everything(), &goal, &experiment.id).measures.len(), 1);
    let unasked = numbers(&v, &Access::everything().unprompted(), &goal, &experiment.id);
    assert!(unasked.measures.is_empty());
    assert_eq!(
        unasked.inconclusive_because.as_deref(),
        Some("the deciding measure is not available here")
    );
}

fn a_transcript(note_id: jatayu_core::NoteId) -> Transcript {
    let then: jiff::Timestamp = "2026-06-20T09:00:00Z".parse().unwrap();
    Transcript {
        id: TranscriptId::new(),
        note_id,
        recording_id: None,
        language: None,
        backend: "local:test".into(),
        speakers: Vec::new(),
        segments: Vec::new(),
        room: false,
        parts: Vec::new(),
        eloquence: None,
        eloquence_check: None,
        left_out: false,
        created_at: then,
        updated_at: then,
    }
}
