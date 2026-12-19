//! Goals, plans, sessions, reviews and experiments, through `dispatch`.

use super::support::{call, call_err, ctx, ctx_drafting, vault};
use jatayu_core::agent::tools::{self, Drafting};
use jatayu_core::proposal::ProposalSource;
use jatayu_core::purpose::Goal;
use jatayu_core::store::tasks::TaskQuery;
use jatayu_core::task::TaskOrigin;
use jatayu_core::{Area, RoutineRunId, Tracker, TrackerKind};
use serde_json::json;

fn a_goal(v: &jatayu_core::Vault, title: &str) -> Goal {
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let g = Goal::new(area.id, title);
    v.save_goal(&g).unwrap();
    g
}

fn a_run(direct: Vec<&'static str>) -> Drafting {
    Drafting {
        source: Some(ProposalSource::Run { run_id: RoutineRunId::new() }),
        direct,
        max_proposals: None,
        pass: None,
        moves_directly: true,
    }
}

#[test]
fn a_goal_is_named_by_id_or_title_and_an_ambiguous_title_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let g = a_goal(&v, "Run a marathon");
    let progress = call(&v, "goal_progress", json!({ "goal": "run A MARATHON" }));
    assert_eq!(progress["title"], "Run a marathon");
    let progress = call(&v, "goal_progress", json!({ "goal": g.id.to_string() }));
    assert_eq!(progress["goal_id"], g.id.to_string());

    v.save_goal(&Goal::new(g.area_id, "Twin")).unwrap();
    v.save_goal(&Goal::new(g.area_id, "twin")).unwrap();
    let said = call_err(&v, "goal_progress", json!({ "goal": "Twin" }));
    assert!(said.contains("2 goals") && said.contains("Pass the id"), "{said}");
    assert!(call_err(&v, "goal_progress", json!({ "goal": "Nothing" })).contains("no goal"));
}

#[test]
fn attention_is_set_in_a_chat_and_refused_unwatched() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let g = a_goal(&v, "Read more");
    let out = call(&v, "set_attention", json!({ "goal": "Read more", "attention": "quiet" }));
    assert_eq!(out["attention"], "quiet");
    assert_eq!(v.goal(g.id).unwrap().attention, jatayu_core::plan::Attention::Quiet);

    let unattended = ctx(&v).with_unattended(true);
    let err = tools::dispatch(
        &unattended,
        "set_attention",
        &json!({ "goal": "Read more", "attention": "push" }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("conversation") || err.contains("theirs"), "{err}");
    let said = call_err(&v, "set_attention", json!({ "goal": "Read more", "attention": "loud" }));
    assert!(said.contains("quiet, nudge or push"), "{said}");
}

#[test]
fn the_plan_prose_and_guardrails_are_written_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let g = a_goal(&v, "Read more");
    let made = call(
        &v,
        "write_plan",
        json!({
            "goal": "Read more",
            "prose": "Ten pages a night.",
            "guardrails": "Never after midnight.",
            "reason": "agreed at kickoff",
        }),
    );
    assert_eq!(made["action"], "wrote the plan");
    let goal = v.goal(g.id).unwrap();
    let plan = goal.plan.expect("a plan was made");
    assert_eq!(plan.prose, "Ten pages a night.");
    assert_eq!(plan.guardrails, "Never after midnight.");
    assert!(goal.attention == jatayu_core::plan::Attention::Nudge);

    let again = call(
        &v,
        "write_plan",
        json!({ "goal": g.id.to_string(), "prose": "Twenty pages.", "reason": "more time now" }),
    );
    assert_eq!(again["action"], "updated the plan");
    let plan = v.goal(g.id).unwrap().plan.unwrap();
    assert_eq!(plan.prose, "Twenty pages.");
    assert_eq!(plan.guardrails, "Never after midnight.", "omitted guardrails stay");
    assert!(!plan.versions.is_empty(), "the earlier strategy is kept");

    assert!(
        call_err(&v, "write_plan", json!({ "goal": "Read more", "reason": "nothing changed" }))
            .contains("prose")
    );
    let unattended = ctx(&v).with_unattended(true);
    let err = tools::dispatch(
        &unattended,
        "write_plan",
        &json!({ "goal": "Read more", "prose": "x", "reason": "y" }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("conversation") || err.contains("theirs"), "{err}");
}

#[test]
fn plan_facts_are_set_logged_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let g = a_goal(&v, "Get stronger");
    call(
        &v,
        "write_plan",
        json!({ "goal": "Get stronger", "prose": "Squat heavy.", "reason": "kickoff" }),
    );
    let dream = ctx_drafting(&v, a_run(vec!["set_plan_facts"]));
    let out = tools::dispatch(
        &dream,
        "set_plan_facts",
        &json!({
            "goal": "Get stronger",
            "facts": [{ "key": "Squat", "value": "100 kg" }],
            "reason": "top set logged",
            "why": "the top set moved up",
        }),
    )
    .unwrap();
    assert_eq!(out["action"], "updated plan facts");
    let plan = v.goal(g.id).unwrap().plan.unwrap();
    let fact = plan.fact("squat").expect("the fact was set");
    assert_eq!(fact.value, "100 kg");
    assert_eq!(plan.fact_log.len(), 1);
    assert_eq!(plan.fact_log[0].reason, "top set logged");
    let changes = v.changes(&Default::default()).unwrap();
    assert!(changes.iter().any(|c| c.tool == "set_plan_facts" && c.why == "the top set moved up"));

    let removed = call(
        &v,
        "set_plan_facts",
        json!({
            "goal": g.id.to_string(),
            "facts": [{ "key": "Squat", "value": null }],
            "reason": "starting over",
        }),
    );
    assert_eq!(removed["facts"], json!([]));
}

#[test]
fn sessions_are_written_for_a_goal_and_past_the_horizon_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let g = a_goal(&v, "Get stronger");
    let out = call(
        &v,
        "plan_sessions",
        json!({
            "goal": "Get stronger",
            "sessions": [{
                "title": "Lower body",
                "date": "2026-09-10",
                "time": "07:30",
                "minutes": 45,
                "items": [{ "what": "Squat", "target": "5x5 @ 100 kg" }],
            }],
            "planned_through": "2026-09-14",
        }),
    );
    assert_eq!(out["action"], "planned sessions");
    assert_eq!(out["written"].as_array().unwrap().len(), 1);
    let tasks = v.tasks(&TaskQuery::default()).unwrap();
    let session = tasks.iter().find(|t| t.is_session()).expect("a session was written");
    assert_eq!(session.origin, TaskOrigin::Plan);
    assert_eq!(session.session.as_ref().unwrap().goal_id, g.id);
    assert_eq!(session.session.as_ref().unwrap().items[0].what, "Squat");
    assert_eq!(session.due_date, Some("2026-09-10".parse().unwrap()));
    let goal = v.goal(g.id).unwrap();
    assert_eq!(
        goal.plan.as_ref().and_then(|p| p.planned_through),
        Some("2026-09-14".parse().unwrap())
    );

    let mut limited = g.clone();
    limited.horizon = Some("2026-09-09".parse().unwrap());
    v.save_goal(&limited).unwrap();
    let said = call_err(
        &v,
        "plan_sessions",
        json!({
            "goal": "Get stronger",
            "sessions": [{ "title": "Too far", "date": "2026-09-20" }],
            "planned_through": "2026-09-20",
        }),
    );
    assert!(said.contains("2026-09-09") || said.to_lowercase().contains("horizon"), "{said}");

    let quiet = ctx_drafting(&v, a_run(vec!["plan_sessions"]));
    let mut resting = g.clone();
    resting.horizon = None;
    resting.attention = jatayu_core::plan::Attention::Quiet;
    v.save_goal(&resting).unwrap();
    let err = tools::dispatch(
        &quiet,
        "plan_sessions",
        &json!({
            "goal": "Get stronger",
            "sessions": [{ "title": "Rest", "date": "2026-09-10" }],
            "planned_through": "2026-09-14",
        }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Quiet"), "{err}");
}

#[test]
fn a_weekly_review_replaces_the_same_day_and_is_logged_in_a_dream() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let g = a_goal(&v, "Read more");
    let said = call_err(
        &v,
        "review_goal",
        json!({ "goal": "Read more", "forecast": "fine", "summary": "x" }),
    );
    assert!(said.contains("on track"), "{said}");
    let dream = ctx_drafting(&v, a_run(vec!["review_goal"]));
    let r = tools::dispatch(
        &dream,
        "review_goal",
        &json!({
            "goal": "Read more",
            "forecast": "at risk",
            "summary": "2 of 5 nights",
            "why": "two nights missed",
        }),
    )
    .unwrap();
    assert_eq!(r["forecast"], "at risk");
    call(
        &v,
        "review_goal",
        json!({ "goal": "Read more", "forecast": "off_track", "summary": "again" }),
    );
    let goal = v.goal(g.id).unwrap();
    assert_eq!(goal.reviews.len(), 1, "same day replaces");
    assert_eq!(goal.reviews[0].forecast, jatayu_core::purpose::Forecast::OffTrack);
    let p = call(&v, "goal_progress", json!({ "goal": "Read more" }));
    assert_eq!(p["reviews"].as_array().unwrap().len(), 1);
    let changes = v.changes(&Default::default()).unwrap();
    assert!(changes.iter().any(|c| c.tool == "review_goal" && c.why == "two nights missed"));
}

#[test]
fn experiments_are_started_read_and_concluded_but_never_decided() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let g = a_goal(&v, "Sleep better");
    let tracker = Tracker::new("Sleep quality", TrackerKind::Scale);
    v.save_tracker(&tracker).unwrap();
    let start = json!({
        "goal": "Sleep better",
        "question": "Does magnesium improve my sleep?",
        "measures": [tracker.id.to_string()],
        "baseline": { "kind": "window", "from": "2026-08-01", "to": "2026-09-01" },
        "check_by": "2026-09-30",
    });
    let made = call(&v, "start_experiment", start.clone());
    assert_eq!(made["action"], "started experiment");
    let id = made["id"].as_str().unwrap().to_string();
    assert!(id.starts_with('x') && id.len() == 9, "{id}");
    let goal = v.goal(g.id).unwrap();
    assert_eq!(goal.experiments.len(), 1);
    assert_eq!(goal.experiments[0].question, "Does magnesium improve my sleep?");

    let unattended = ctx(&v).with_unattended(true);
    let err = tools::dispatch(&unattended, "start_experiment", &start).unwrap_err().to_string();
    assert!(err.contains("conversation") || err.contains("theirs"), "{err}");

    let numbers =
        call(&v, "experiment_numbers", json!({ "goal": "Sleep better", "experiment": id }));
    assert_eq!(numbers["experiment_id"], id);
    assert_eq!(numbers["measures"].as_array().unwrap().len(), 1);
    assert_eq!(numbers["before"]["from"], "2026-08-01");

    let dream = ctx_drafting(&v, a_run(vec!["conclude_experiment"]));
    let refused = tools::dispatch(
        &dream,
        "conclude_experiment",
        &json!({
            "goal": "Sleep better",
            "experiment": id,
            "outcome": "helped",
            "text": "It clearly helped.",
            "why": "the numbers are in",
        }),
    )
    .unwrap_err()
    .to_string();
    assert!(refused.contains("inconclusive"), "{refused}");
    let done = tools::dispatch(
        &dream,
        "conclude_experiment",
        &json!({
            "goal": "Sleep better",
            "experiment": id,
            "outcome": "inconclusive",
            "text": "Too few days to tell.",
            "why": "the numbers are in",
        }),
    )
    .unwrap();
    assert_eq!(done["status"], "concluded");
    assert_eq!(done["outcome"], "inconclusive");
    let mut stored = v.goal(g.id).unwrap();
    let continued = stored.experiments.remove(0);
    assert_eq!(continued.status, jatayu_core::plan::ExperimentStatus::Concluded);
    assert_eq!(
        continued.verdict.as_ref().unwrap().outcome,
        jatayu_core::plan::ExperimentOutcome::Inconclusive
    );
    assert!(continued.decision.is_none(), "the person's decision is never the assistant's");
    let p = call(&v, "goal_progress", json!({ "goal": "Sleep better" }));
    assert_eq!(p["experiments"][0]["status"], "concluded");
    let changes = v.changes(&Default::default()).unwrap();
    assert!(changes.iter().any(|c| c.tool == "conclude_experiment"));
}

#[test]
fn calculate_works_through_the_tool_and_refuses_division_by_zero() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let out = call(&v, "calculate", json!({ "expression": "round((5 + 7) / 3, 2)" }));
    assert_eq!(out["value"], 4.0);
    let out = call(&v, "calculate", json!({ "expression": "min(4, 2, 7) + max(1, 3)" }));
    assert_eq!(out["value"], 5.0);
    let said = call_err(&v, "calculate", json!({ "expression": "10 / (2 - 2)" }));
    assert!(said.contains("division by zero"), "{said}");
}
