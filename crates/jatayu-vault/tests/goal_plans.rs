//! Goals with plans, targets and sessions, at the vault: the attention dial,
//! plan versions and facts, target normalisation, the sessions a plan writes,
//! progress, the digest and the watchdog.

mod support;

use jatayu_core::completable::Completable;
use jatayu_core::filing::FilingOutcome;
use jatayu_core::health::Activity;
use jatayu_core::measure::Access;
use jatayu_core::plan::{
    Attention, Baseline, Experiment, ExperimentStatus, FactEdit, MAX_FACT_KEY_CHARS, MAX_FACT_LOG,
    MAX_FACT_VALUE_CHARS, MAX_FACTS, MAX_GUARDRAILS_CHARS, MAX_PLAN_CHARS, MAX_PLAN_VERSIONS,
    PlanEdit, PlannedSession, SessionPlan,
};
use jatayu_core::purpose::Drive;
use jatayu_core::purpose::{Area, Forecast, Goal, GoalReview, GoalStatus, MAX_GOAL_REVIEWS};
use jatayu_core::store::tasks::{BlockQuery, TaskQuery};
use jatayu_core::task::{
    BlockSubject, Project, Session, SessionItem, Task, TaskOrigin, TaskStatus, TimeBlock,
};
use jatayu_core::tracker::{Period, Target, Tracker, TrackerKind, TrackerSource};
use jatayu_core::{Reading, Vault};
use jiff::civil::{Date, time};
use support::vault;

const TODAY: Date = Date::constant(2099, 1, 15);

fn a_goal(v: &Vault, title: &str) -> Goal {
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let goal = Goal::new(area.id, title);
    v.save_goal(&goal).unwrap();
    goal
}

fn add_days(day: Date, n: i64) -> Date {
    day.checked_add(jiff::Span::new().days(n)).unwrap()
}

fn session_task(title: &str, goal: Goal, due: Date) -> Task {
    let mut task = Task::new(title);
    task.due_date = Some(due);
    task.session = Some(Session::new(goal.id));
    task.origin = TaskOrigin::Plan;
    task
}

fn experiment(question: &str) -> Experiment {
    Experiment {
        deciding: None,
        id: "x1234abcd".into(),
        question: question.into(),
        measures: vec![],
        exposure: None,
        baseline: Baseline::Collect { days: 7 },
        created: TODAY,
        started: None,
        check_by: add_days(TODAY, 14),
        changes: vec![],
        status: ExperimentStatus::Collecting,
        verdict: None,
        decision: None,
    }
}

#[test]
fn the_attention_dial_is_refused_on_a_finished_goal_unless_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Run a marathon");
    let pushed = v.set_attention(goal.id, Attention::Push).unwrap();
    assert_eq!(pushed.attention, Attention::Push);
    let quiet = v.set_attention(goal.id, Attention::Quiet).unwrap();
    assert_eq!(quiet.attention, Attention::Quiet);

    let mut done = v.goal(goal.id).unwrap();
    done.status = GoalStatus::Done;
    v.save_goal(&done).unwrap();
    let err = v.set_attention(goal.id, Attention::Nudge).unwrap_err().to_string();
    assert!(err.contains("done"), "{err}");
    assert_eq!(v.set_attention(goal.id, Attention::Quiet).unwrap().attention, Attention::Quiet);
}

#[test]
fn saving_a_goal_keeps_its_plan_reviews_and_drive_from_the_stored_copy() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Run a marathon");
    v.set_attention(goal.id, Attention::Push).unwrap();
    v.write_plan(
        goal.id,
        PlanEdit {
            prose: Some("Run Tuesdays.".into()),
            reason: "first".into(),
            ..Default::default()
        },
        TODAY,
    )
    .unwrap();
    v.add_goal_review(
        goal.id,
        GoalReview {
            on: TODAY,
            forecast: Forecast::OnTrack,
            summary: "Good week".into(),
            next: "Keep going".into(),
        },
    )
    .unwrap();
    // A drive stored by an older build is kept too, and only a raw write can
    // put one there now.
    v.with_store_writing(|s| {
        let p = s.purpose().unwrap();
        let mut g = p.get_goal(goal.id)?;
        g.drive = Some(Drive::new(TODAY));
        p.put_goal(&g)
    })
    .unwrap();

    let mut stale = v.goal(goal.id).unwrap();
    stale.plan = None;
    stale.reviews.clear();
    stale.drive = None;
    stale.notes = "Sub four hours".into();
    stale.why = "My kids".into();
    stale.targets.clear();
    v.save_goal(&stale).unwrap();
    let kept = v.goal(goal.id).unwrap();
    assert_eq!(kept.notes, "Sub four hours");
    assert_eq!(kept.why, "My kids");
    assert_eq!(kept.plan.as_ref().unwrap().prose, "Run Tuesdays.");
    assert_eq!(kept.reviews.len(), 1);
    assert!(kept.drive.is_some());

    // A new goal cannot bring a plan, experiments or drive in with it, singly
    // or in a batch.
    let area = kept.area_id;
    let mut fresh = Goal::new(area, "Sleep more");
    fresh.drive = Some(Drive::new(TODAY));
    fresh.reviews = kept.reviews.clone();
    v.save_goal(&fresh).unwrap();
    let stored = v.goal(fresh.id).unwrap();
    assert!(stored.drive.is_none());
    assert!(stored.reviews.is_empty());
    assert!(stored.plan.is_none());

    let mut again = v.goal(goal.id).unwrap();
    again.plan = None;
    let mut sneaky = v.goal(fresh.id).unwrap();
    sneaky.reviews = kept.reviews.clone();
    v.save_goals(&[again, sneaky]).unwrap();
    assert!(v.goal(goal.id).unwrap().plan.is_some());
    assert!(v.goal(fresh.id).unwrap().reviews.is_empty());
}

#[test]
fn saving_a_goal_normalises_its_targets_against_the_metrics() {
    use jatayu_core::plan::GoalTarget;

    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let check = Tracker::new("Floss", TrackerKind::Check);
    v.save_tracker(&check).unwrap();
    let mut derived = Tracker::new("Books", TrackerKind::Amount);
    derived.source = TrackerSource::Finished { kind_id: None };
    v.save_tracker(&derived).unwrap();
    let amount = Tracker::new("Walk", TrackerKind::Amount);
    v.save_tracker(&amount).unwrap();

    let mut goal = Goal::new(area.id, "Health");
    goal.targets = vec![
        GoalTarget {
            metric: check.id,
            target: Target {
                tally: jatayu_core::Tally::Value,
                ..Target::at_least(3.0, Period::Week)
            },
            karma: Some(999),
        },
        GoalTarget {
            metric: derived.id,
            target: Target::days(12, Period::Year),
            karma: Some(-999),
        },
        GoalTarget { metric: amount.id, target: Target::at_least(0.0, Period::Day), karma: None },
        GoalTarget { metric: amount.id, target: Target::at_least(30.0, Period::Day), karma: None },
    ];
    v.save_goal(&goal).unwrap();
    let saved = v.goal(goal.id).unwrap();
    assert_eq!(saved.targets.len(), 3, "the empty target is dropped");
    assert_eq!(saved.targets[0].target.tally, jatayu_core::Tally::Days);
    assert_eq!(saved.targets[0].karma, Some(jatayu_core::karma::HABIT_LIMIT));
    assert_eq!(saved.targets[1].target.tally, jatayu_core::Tally::Value);
    assert_eq!(saved.targets[1].karma, Some(-jatayu_core::karma::HABIT_LIMIT));

    let mut missing = Goal::new(area.id, "Bad metric");
    missing.targets = vec![GoalTarget {
        metric: jatayu_core::TrackerId::new(),
        target: Target::at_least(1.0, Period::Day),
        karma: None,
    }];
    assert!(v.save_goal(&missing).is_err(), "a target must name a tracker that exists");
}

#[test]
fn a_plan_keeps_versions_with_reasons_and_refuses_nothing_empty_or_too_long() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Run a marathon");

    let first = v
        .write_plan(
            goal.id,
            PlanEdit {
                prose: Some("  Run on Tuesdays.  ".into()),
                guardrails: Some("Never two long runs in a row.".into()),
                skill_id: Some(jatayu_core::id::SkillId::new()),
                reason: "first draft".into(),
            },
            TODAY,
        )
        .unwrap();
    let plan = first.plan.unwrap();
    assert_eq!(plan.prose, "Run on Tuesdays.");
    assert_eq!(plan.guardrails, "Never two long runs in a row.");
    assert!(plan.skill_id.is_some());
    assert!(plan.versions.is_empty(), "the first plan has no earlier version");

    let second = v
        .write_plan(
            goal.id,
            PlanEdit { prose: Some("Run on Tuesdays and Saturdays.".into()), ..Default::default() },
            add_days(TODAY, 1),
        )
        .unwrap()
        .plan
        .unwrap();
    assert_eq!(second.prose, "Run on Tuesdays and Saturdays.");
    assert_eq!(second.guardrails, "Never two long runs in a row.");
    assert_eq!(second.versions.len(), 1);
    assert_eq!(second.versions[0].prose, "Run on Tuesdays.");
    assert_eq!(second.versions[0].guardrails, "Never two long runs in a row.");
    assert_eq!(second.versions[0].on, add_days(TODAY, 1));

    let third = v
        .write_plan(
            goal.id,
            PlanEdit {
                guardrails: Some("Only weekdays.".into()),
                reason: "too tired on weekends".into(),
                ..Default::default()
            },
            add_days(TODAY, 2),
        )
        .unwrap()
        .plan
        .unwrap();
    assert_eq!(third.versions.len(), 2);
    assert_eq!(third.versions[1].guardrails, "Never two long runs in a row.");
    assert_eq!(third.versions[1].reason, "too tired on weekends");

    assert!(v.write_plan(goal.id, PlanEdit::default(), TODAY).is_err());
    assert!(
        v.write_plan(
            goal.id,
            PlanEdit { prose: Some("x".repeat(MAX_PLAN_CHARS + 1)), ..Default::default() },
            TODAY,
        )
        .is_err()
    );
    assert!(
        v.write_plan(
            goal.id,
            PlanEdit {
                guardrails: Some("x".repeat(MAX_GUARDRAILS_CHARS + 1)),
                ..Default::default()
            },
            TODAY,
        )
        .is_err()
    );

    for i in 0..=(MAX_PLAN_VERSIONS as i64 + 3) {
        v.write_plan(
            goal.id,
            PlanEdit {
                prose: Some(format!("Plan {i}")),
                reason: format!("reason {i}"),
                ..Default::default()
            },
            add_days(TODAY, 3 + i),
        )
        .unwrap();
    }
    let kept = v.goal(goal.id).unwrap().plan.unwrap();
    assert_eq!(kept.versions.len(), MAX_PLAN_VERSIONS);
    assert_eq!(kept.prose, format!("Plan {}", MAX_PLAN_VERSIONS as i64 + 3));
    assert!(kept.versions.iter().all(|ver| ver.reason != "reason 0"));
}

#[test]
fn plan_facts_log_their_changes_and_are_capped_without_making_versions() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Get stronger");
    v.write_plan(
        goal.id,
        PlanEdit { prose: Some("Lift.".into()), reason: "first".into(), ..Default::default() },
        TODAY,
    )
    .unwrap();

    let g = v
        .set_plan_facts(
            goal.id,
            vec![FactEdit { key: "Squat".into(), value: Some("140 kg".into()) }],
            "from the log",
            TODAY,
        )
        .unwrap();
    let plan = g.plan.as_ref().unwrap();
    assert_eq!(plan.versions.len(), 0, "facts are not plan versions");
    assert_eq!(plan.facts.len(), 1);
    assert_eq!((plan.facts[0].key.as_str(), plan.facts[0].value.as_str()), ("Squat", "140 kg"));
    assert_eq!(plan.facts[0].on, TODAY);
    assert_eq!(plan.fact_log.len(), 1);
    assert_eq!(plan.fact_log[0].from, None);
    assert_eq!(plan.fact_log[0].to.as_deref(), Some("140 kg"));
    assert_eq!(plan.fact_log[0].reason, "from the log");

    let g = v
        .set_plan_facts(
            goal.id,
            vec![FactEdit { key: "squat".into(), value: Some("142.5 kg".into()) }],
            "worked up",
            TODAY,
        )
        .unwrap();
    let plan = g.plan.as_ref().unwrap();
    assert_eq!(plan.facts.len(), 1, "case is not a second fact");
    assert_eq!(plan.facts[0].key, "Squat");
    assert_eq!(plan.facts[0].value, "142.5 kg");
    assert_eq!(plan.fact_log.len(), 2);
    assert_eq!(plan.fact_log[1].from.as_deref(), Some("140 kg"));
    assert_eq!(plan.fact_log[1].to.as_deref(), Some("142.5 kg"));

    let g = v
        .set_plan_facts(
            goal.id,
            vec![FactEdit { key: "Squat".into(), value: None }],
            "reset",
            TODAY,
        )
        .unwrap();
    let plan = g.plan.as_ref().unwrap();
    assert!(plan.facts.is_empty());
    assert_eq!(plan.fact_log.len(), 3);
    assert_eq!(plan.fact_log[2].to, None);

    // Key and value caps.
    assert!(
        v.set_plan_facts(
            goal.id,
            vec![FactEdit { key: "k".repeat(MAX_FACT_KEY_CHARS + 1), value: Some("v".into()) }],
            "x",
            TODAY,
        )
        .is_err()
    );
    assert!(
        v.set_plan_facts(
            goal.id,
            vec![FactEdit { key: "k".into(), value: Some("v".repeat(MAX_FACT_VALUE_CHARS + 1)) }],
            "x",
            TODAY,
        )
        .is_err()
    );
    assert!(
        v.set_plan_facts(goal.id, vec![FactEdit { key: " ".into(), value: None }], "x", TODAY,)
            .is_err()
    );

    // At most MAX_FACTS facts.
    let edits: Vec<FactEdit> = (0..MAX_FACTS)
        .map(|i| FactEdit { key: format!("Fact {i}"), value: Some("1".into()) })
        .collect();
    v.set_plan_facts(goal.id, edits, "seed", TODAY).unwrap();
    let extra = FactEdit { key: "One more".into(), value: Some("1".into()) };
    assert!(v.set_plan_facts(goal.id, vec![extra], "over", TODAY).is_err());

    // The log keeps the newest MAX_FACT_LOG.
    let edits: Vec<FactEdit> = (0..=(MAX_FACT_LOG as i64))
        .map(|i| FactEdit { key: "Fact 0".into(), value: Some(format!("v{i}")) })
        .collect();
    let g = v.set_plan_facts(goal.id, edits, "many", TODAY).unwrap();
    let plan = g.plan.as_ref().unwrap();
    assert_eq!(plan.fact_log.len(), MAX_FACT_LOG);
    let last = format!("v{MAX_FACT_LOG}");
    assert_eq!(plan.fact_log.last().unwrap().to.as_deref(), Some(last.as_str()));
}

#[test]
fn planned_through_is_recorded_and_reviews_go_on_the_goal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Run a marathon");
    let g = v.set_planned_through(goal.id, Some(add_days(TODAY, 7))).unwrap();
    assert_eq!(g.plan.unwrap().planned_through, Some(add_days(TODAY, 7)));
    let g = v.set_planned_through(goal.id, None).unwrap();
    assert_eq!(g.plan.unwrap().planned_through, None);

    let review = |on: Date, forecast, summary: &str| GoalReview {
        on,
        forecast,
        summary: summary.into(),
        next: String::new(),
    };
    v.add_goal_review(goal.id, review(TODAY, Forecast::OnTrack, "good")).unwrap();
    let g = v.add_goal_review(goal.id, review(TODAY, Forecast::AtRisk, "worse")).unwrap();
    assert!(g.drive.is_none());
    assert_eq!(g.reviews.len(), 1);
    assert_eq!(g.reviews[0].summary, "worse");
    for n in 1..=(MAX_GOAL_REVIEWS as i64 + 3) {
        v.add_goal_review(goal.id, review(add_days(TODAY, -n), Forecast::OnTrack, "x")).unwrap();
    }
    let g = v.goal(goal.id).unwrap();
    assert_eq!(g.reviews.len(), MAX_GOAL_REVIEWS);
    assert_eq!(g.reviews.last().unwrap().on, TODAY);
    assert!(g.reviews.windows(2).all(|w| w[0].on < w[1].on));
    assert!(
        v.add_goal_review(goal.id, review(TODAY, Forecast::OnTrack, &"x".repeat(801))).is_err()
    );
}

#[test]
fn plan_sessions_writes_sessions_and_blocks_and_refuses_past_the_horizon() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Run a marathon");
    let mut stored = v.goal(goal.id).unwrap();
    stored.horizon = Some(add_days(TODAY, 30));
    v.save_goal(&stored).unwrap();

    let plan = SessionPlan {
        sessions: vec![
            PlannedSession {
                title: "Long run".into(),
                date: add_days(TODAY, 1),
                time: Some(time(7, 0, 0, 0)),
                minutes: Some(45),
                items: vec![SessionItem { what: "Run".into(), target: "8 km".into() }],
                test: false,
                activity: Some(Activity::Running),
            },
            PlannedSession {
                title: "Easy run".into(),
                date: add_days(TODAY, 2),
                time: None,
                minutes: Some(20),
                items: vec![],
                test: false,
                activity: None,
            },
        ],
        planned_through: add_days(TODAY, 7),
        replace: false,
    };
    let out = v.plan_sessions(goal.id, plan, TODAY).unwrap();
    assert_eq!((out.written.len(), out.removed.len()), (2, 0));
    let first = &out.written[0];
    assert_eq!(first.origin, TaskOrigin::Plan);
    assert_eq!(first.purpose, None);
    assert!(!first.time_sensitive);
    assert!(first.filed.is_some());
    assert!(!matches!(&first.filed.as_ref().unwrap().outcome, FilingOutcome::Ask { .. }));
    let session = first.session.as_ref().unwrap();
    assert_eq!(session.goal_id, goal.id);
    assert_eq!(session.items.len(), 1);
    assert_eq!(session.activity, Some(Activity::Running));
    assert_eq!(first.due_date, Some(add_days(TODAY, 1)));
    assert_eq!(first.due_time, Some(time(7, 0, 0, 0)));
    assert_eq!(first.estimate_minutes, Some(45));
    assert_eq!(v.goal(goal.id).unwrap().plan.unwrap().planned_through, Some(add_days(TODAY, 7)));

    let blocks = v.blocks(&BlockQuery::between(add_days(TODAY, 1), add_days(TODAY, 1))).unwrap();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].subject, BlockSubject::Task { id: first.id });
    assert_eq!(blocks[0].purpose, Some(goal.purpose()));
    assert_eq!(blocks[0].minutes(), 45);

    let past = SessionPlan {
        sessions: vec![PlannedSession {
            title: "Too far".into(),
            date: add_days(TODAY, 31),
            time: None,
            minutes: None,
            items: vec![],
            test: false,
            activity: None,
        }],
        planned_through: add_days(TODAY, 31),
        replace: false,
    };
    assert!(v.plan_sessions(goal.id, past, TODAY).is_err());
    let through_past =
        SessionPlan { sessions: vec![], planned_through: add_days(TODAY, 31), replace: false };
    assert!(v.plan_sessions(goal.id, through_past, TODAY).is_err());
}

#[test]
fn replacing_plan_sessions_keeps_pinned_user_done_and_out_of_range_ones() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Run a marathon");

    let replaceable = session_task("old plan", goal.clone(), add_days(TODAY, 2));
    v.save_task(&replaceable).unwrap();
    let mut pinned_content = session_task("pinned content", goal.clone(), add_days(TODAY, 2));
    pinned_content.pins.content = true;
    v.save_task(&pinned_content).unwrap();
    let mut pinned_time = session_task("pinned time", goal.clone(), add_days(TODAY, 2));
    pinned_time.pins.time = true;
    v.save_task(&pinned_time).unwrap();
    let mut user = session_task("by the person", goal.clone(), add_days(TODAY, 2));
    user.origin = TaskOrigin::User;
    v.save_task(&user).unwrap();
    let mut done = session_task("already done", goal.clone(), add_days(TODAY, 2));
    done.status = TaskStatus::Done;
    v.save_task(&done).unwrap();
    let past = session_task("in the past", goal.clone(), add_days(TODAY, -1));
    v.save_task(&past).unwrap();
    let later = session_task("past the window", goal.clone(), add_days(TODAY, 20));
    v.save_task(&later).unwrap();
    let mut block_pinned = session_task("moved block", goal.clone(), add_days(TODAY, 2));
    block_pinned.due_time = Some(time(8, 0, 0, 0));
    block_pinned.estimate_minutes = Some(30);
    v.save_task(&block_pinned).unwrap();
    let start = add_days(TODAY, 2).at(8, 0, 0, 0).to_zoned(v.zone()).unwrap().timestamp();
    let mut block =
        TimeBlock::new(BlockSubject::Task { id: block_pinned.id }, start, 30, &v.zone_name())
            .for_purpose(goal.purpose());
    block.pinned = true;
    v.save_block(&block).unwrap();

    let plan = SessionPlan {
        sessions: vec![PlannedSession {
            title: "new plan".into(),
            date: add_days(TODAY, 1),
            time: None,
            minutes: None,
            items: vec![],
            test: false,
            activity: None,
        }],
        planned_through: add_days(TODAY, 7),
        replace: true,
    };
    let out = v.plan_sessions(goal.id, plan, TODAY).unwrap();
    assert_eq!(out.removed.len(), 1, "only the unpinned future plan session went");
    assert_eq!(out.written.len(), 1);
    let titles: Vec<_> = v
        .tasks(&TaskQuery::default())
        .unwrap()
        .into_iter()
        .filter(|t| t.session.as_ref().is_some_and(|s| s.goal_id == goal.id))
        .map(|t| t.title)
        .collect();
    assert!(!titles.contains(&"old plan".to_string()));
    for kept in [
        "pinned content",
        "pinned time",
        "by the person",
        "already done",
        "in the past",
        "past the window",
        "moved block",
        "new plan",
    ] {
        assert!(titles.contains(&kept.to_string()), "missing {kept}: {titles:?}");
    }
}

#[test]
fn progress_reads_plan_goal_targets_check_ins_sessions_and_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut settings = v.agent_settings().unwrap();
    settings.timezone = Some("UTC".into());
    v.save_agent_settings(&settings).unwrap();
    let goal = a_goal(&v, "Run a marathon");
    v.write_plan(
        goal.id,
        PlanEdit { prose: Some("Run.".into()), reason: "first".into(), ..Default::default() },
        TODAY,
    )
    .unwrap();

    let mut goal_now = v.goal(goal.id).unwrap();
    goal_now.horizon = Some(add_days(TODAY, 16));
    v.save_goal(&goal_now).unwrap();
    let mut goal = v.goal(goal.id).unwrap();

    let walk = Tracker::new("Walk", TrackerKind::Amount).with_unit("min");
    v.save_tracker(&walk).unwrap();
    let mut presence = Tracker::new("Presence", TrackerKind::Scale);
    presence.question = Some("How present were you, 1 to 5?".into());
    presence.purpose = Some(goal.purpose());
    v.save_tracker(&presence).unwrap();
    v.save_reading(&Reading::on(presence.id, TODAY, 4.0)).unwrap();
    goal.targets = vec![jatayu_core::plan::GoalTarget {
        metric: walk.id,
        target: Target::at_least(30.0, Period::Week),
        karma: None,
    }];
    v.save_goal(&goal).unwrap();
    v.save_reading(&Reading::on(walk.id, TODAY, 35.0)).unwrap();

    let mut project = Project::new("Training");
    project.purpose = Some(goal.purpose());
    v.save_project(&project).unwrap();
    let open = Task::new("Book the race").in_project(project.id);
    v.save_task(&open).unwrap();
    let mut finished = Task::new("Buy shoes");
    finished.purpose = Some(goal.purpose());
    finished.set_status(TaskStatus::Done);
    let at = TODAY.at(12, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
    finished.completed_at = Some(at);
    v.save_task(&finished).unwrap();
    v.save_task(&Task::new("Unrelated")).unwrap();

    let mut session = session_task("Long run", v.goal(goal.id).unwrap(), TODAY);
    session.status = TaskStatus::Done;
    session.estimate_minutes = Some(45);
    v.save_task(&session).unwrap();

    let start = TODAY.at(10, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
    v.save_block(
        &TimeBlock::new(BlockSubject::Adhoc, start, 30, "UTC").for_purpose(goal.purpose()),
    )
    .unwrap();

    v.add_goal_review(
        goal.id,
        GoalReview {
            on: TODAY,
            forecast: Forecast::OnTrack,
            summary: "Good".into(),
            next: String::new(),
        },
    )
    .unwrap();

    let p = v.goal_progress(&Access::everything(), goal.id, TODAY).unwrap();
    assert_eq!(p.plan.as_deref().map(str::trim), Some("Run."));
    assert_eq!(p.measures.len(), 2, "{:?}", p.measures);
    let walk_line = p.measures.iter().find(|m| m.name == "Walk").unwrap();
    assert!(
        walk_line.line.contains("35 min") && walk_line.line.contains("at least 30"),
        "{}",
        walk_line.line
    );
    let ask = p.measures.iter().find(|m| m.name == "Presence").unwrap();
    assert!(ask.line.contains("4/10") || ask.line.contains("last"), "{}", ask.line);
    assert_eq!(ask.question.as_deref(), Some("How present were you, 1 to 5?"));
    assert_eq!(p.sessions_planned, 2);
    assert_eq!(p.sessions_done, 1);
    assert_eq!(p.minutes_planned, 75);
    assert_eq!(p.minutes_done, 45);
    assert_eq!((p.open_tasks, p.tasks_done_this_week), (1, 1));
    assert_eq!(p.weeks_left, Some(2));
    assert_eq!(p.last_review.as_ref().map(|r| r.summary.as_str()), Some("Good"));
}

#[test]
fn the_digest_covers_goals_with_attention_and_leaves_quiet_ones_out() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let quiet = a_goal(&v, "Quiet goal");
    v.set_attention(quiet.id, Attention::Quiet).unwrap();
    assert!(v.goals_digest(TODAY).unwrap().is_empty());

    let goal = a_goal(&v, "Run a marathon");
    v.set_attention(goal.id, Attention::Push).unwrap();
    let mut g = v.goal(goal.id).unwrap();
    g.why = "My kids".into();
    v.save_goal(&g).unwrap();
    v.write_plan(
        goal.id,
        PlanEdit {
            prose: Some("Run Tuesday and Saturday.".into()),
            guardrails: Some("Never two long runs in a row.".into()),
            skill_id: None,
            reason: "kickoff".into(),
        },
        TODAY,
    )
    .unwrap();
    v.set_plan_facts(
        goal.id,
        vec![FactEdit { key: "Squat".into(), value: Some("140 kg".into()) }],
        "logged",
        TODAY,
    )
    .unwrap();
    let walk = Tracker::new("Walk", TrackerKind::Amount).with_unit("min");
    v.save_tracker(&walk).unwrap();
    let mut g = v.goal(goal.id).unwrap();
    g.targets = vec![jatayu_core::plan::GoalTarget {
        metric: walk.id,
        target: Target::at_least(30.0, Period::Day),
        karma: None,
    }];
    v.save_goal(&g).unwrap();
    v.with_store_writing(|s| {
        let p = s.purpose().unwrap();
        let mut g = p.get_goal(goal.id)?;
        g.experiments.push(experiment("Does magnesium help sleep?"));
        p.put_goal(&g)
    })
    .unwrap();
    v.add_goal_review(
        goal.id,
        GoalReview {
            on: add_days(TODAY, -2),
            forecast: Forecast::AtRisk,
            summary: format!("Missed the long run. {}", "x ".repeat(300)),
            next: "Move it to Sunday".into(),
        },
    )
    .unwrap();

    let digest = v.goals_digest(TODAY).unwrap();
    assert_eq!(digest.len(), 1, "{digest:#?}");
    let run = &digest[0];
    for want in [
        "Run a marathon",
        "attention push",
        "Why: My kids",
        "Plan: Run Tuesday and Saturday.",
        "Squat: 140 kg",
        "Guardrails: Never two long runs in a row.",
        "Walk",
        "This week:",
        "Does magnesium help sleep?",
        "x1234abcd",
        "Last review",
        "at risk",
        "Move it to Sunday",
    ] {
        assert!(run.contains(want), "missing {want:?}: {run}");
    }
    assert!(run.contains(&goal.id.to_string()));
    assert!(run.chars().count() <= 1_500, "{} chars", run.chars().count());
}

#[test]
fn the_watchdog_copies_the_last_seven_days_as_placeholders_once() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Run a marathon");
    v.set_attention(goal.id, Attention::Nudge).unwrap();
    v.write_plan(
        goal.id,
        PlanEdit { prose: Some("Run.".into()), reason: "first".into(), ..Default::default() },
        TODAY,
    )
    .unwrap();
    v.set_planned_through(goal.id, Some(add_days(TODAY, -1))).unwrap();

    let mut tempo = session_task("Tempo run", v.goal(goal.id).unwrap(), add_days(TODAY, -2));
    tempo.due_time = Some(time(7, 0, 0, 0));
    tempo.estimate_minutes = Some(30);
    tempo.session.as_mut().unwrap().items =
        vec![SessionItem { what: "Run".into(), target: "8 km".into() }];
    v.save_task(&tempo).unwrap();
    let mut test = session_task("Time trial", v.goal(goal.id).unwrap(), add_days(TODAY, -1));
    test.session.as_mut().unwrap().test = true;
    v.save_task(&test).unwrap();
    let mut easy = session_task("Easy run", v.goal(goal.id).unwrap(), add_days(TODAY, -1));
    easy.estimate_minutes = Some(20);
    v.save_task(&easy).unwrap();
    let old = session_task("Too old", v.goal(goal.id).unwrap(), add_days(TODAY, -20));
    v.save_task(&old).unwrap();

    let written = v.write_plan_placeholders(TODAY).unwrap();
    assert_eq!(written, 2, "the test and the old session are not copied");
    let tasks = v.tasks(&TaskQuery::default()).unwrap();
    let placeholders: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.session.as_ref().is_some_and(|s| s.placeholder && s.goal_id == goal.id))
        .collect();
    assert_eq!(placeholders.len(), 2);
    let tempo_copy = placeholders.iter().find(|t| t.title == "Tempo run").unwrap();
    assert_eq!(tempo_copy.due_date, Some(add_days(TODAY, 5)));
    assert_eq!(tempo_copy.due_time, Some(time(7, 0, 0, 0)));
    assert_eq!(tempo_copy.estimate_minutes, Some(30));
    assert!(tempo_copy.session.as_ref().unwrap().items.is_empty());
    assert!(!tempo_copy.session.as_ref().unwrap().test);
    assert_eq!(tempo_copy.origin, TaskOrigin::Plan);
    let easy_copy = placeholders.iter().find(|t| t.title == "Easy run").unwrap();
    assert_eq!(easy_copy.due_date, Some(add_days(TODAY, 6)));
    assert!(!placeholders.iter().any(|t| t.title == "Time trial"));
    assert_eq!(v.goal(goal.id).unwrap().plan.unwrap().planned_through, Some(add_days(TODAY, 6)));

    let blocks = v.blocks(&BlockQuery::between(add_days(TODAY, 5), add_days(TODAY, 5))).unwrap();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].subject, BlockSubject::Task { id: tempo_copy.id });
    assert_eq!(blocks[0].purpose, Some(goal.purpose()));
    assert_eq!(blocks[0].minutes(), 30);

    assert_eq!(v.write_plan_placeholders(TODAY).unwrap(), 0, "a second run writes nothing");

    // A goal with an open session in the next week is left alone, and a Quiet
    // goal is never touched.
    let busy = a_goal(&v, "Busy plan");
    v.set_attention(busy.id, Attention::Push).unwrap();
    v.write_plan(
        busy.id,
        PlanEdit { prose: Some("Run.".into()), reason: "first".into(), ..Default::default() },
        TODAY,
    )
    .unwrap();
    v.set_planned_through(busy.id, Some(add_days(TODAY, -2))).unwrap();
    let source = session_task("Busy old", v.goal(busy.id).unwrap(), add_days(TODAY, -2));
    v.save_task(&source).unwrap();
    let ahead = session_task("Already ahead", v.goal(busy.id).unwrap(), add_days(TODAY, 2));
    v.save_task(&ahead).unwrap();
    let quiet = a_goal(&v, "Quiet stale");
    v.set_attention(quiet.id, Attention::Quiet).unwrap();
    v.write_plan(
        quiet.id,
        PlanEdit { prose: Some("Run.".into()), reason: "first".into(), ..Default::default() },
        TODAY,
    )
    .unwrap();
    v.set_planned_through(quiet.id, Some(add_days(TODAY, -2))).unwrap();
    let qsource = session_task("Quiet old", v.goal(quiet.id).unwrap(), add_days(TODAY, -2));
    v.save_task(&qsource).unwrap();
    assert_eq!(v.write_plan_placeholders(TODAY).unwrap(), 0);

    // Nothing goes past the goal's horizon.
    let horizon = a_goal(&v, "Near horizon");
    v.set_attention(horizon.id, Attention::Nudge).unwrap();
    let mut h = v.goal(horizon.id).unwrap();
    h.horizon = Some(add_days(TODAY, 4));
    v.save_goal(&h).unwrap();
    v.write_plan(
        horizon.id,
        PlanEdit { prose: Some("Run.".into()), reason: "first".into(), ..Default::default() },
        TODAY,
    )
    .unwrap();
    v.set_planned_through(horizon.id, Some(add_days(TODAY, -1))).unwrap();
    let hs = session_task("Horizon old", v.goal(horizon.id).unwrap(), add_days(TODAY, -3));
    v.save_task(&hs).unwrap();
    assert_eq!(v.write_plan_placeholders(TODAY).unwrap(), 1);
    let tasks = v.tasks(&TaskQuery::default()).unwrap();
    assert!(tasks.iter().all(|t| {
        t.session.as_ref().is_none_or(|s| {
            s.goal_id != horizon.id || !s.placeholder || t.due_date.unwrap() <= add_days(TODAY, 4)
        })
    }));
    assert_eq!(v.goal(horizon.id).unwrap().plan.unwrap().planned_through, Some(add_days(TODAY, 4)));
}
