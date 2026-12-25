//! What a run working unasked may move on its own -- the owner's own tasks
//! planned time blocks and events nobody else is in -- and which journals it
//! may read, against a real vault. The rules are `direct_when` on
//! `update_task`, `create_time_block`, `update_time_block`, `create_event` and
//! `update_event`, and the journal gate in the journal tools; see
//! `docs/plans/understanding.md` and `docs/plans/doing-not-asking.md`.

mod support;

use jatayu_assistant::tools::{self, Drafting};
use jatayu_core::agent::changes::{ChangeArea, ChangeQuery};
use jatayu_core::plan::Attention;
use jatayu_core::proposal::ProposalSource;
use jatayu_core::task::{BlockKind, BlockSubject, Session, TimeBlock};
use jatayu_core::{Area, Goal, Journal, RoutineRunId, Task, Vault};
use serde_json::{Value, json};
use support::{ctx_drafting, vault};

/// The run limit, `tools::tasks::MAX_DIRECT_MOVES`, which is not exported.
const MAX_DIRECT_MOVES: usize = 12;
const DAY: &str = "2030-06-03";

fn a_run() -> (Drafting, RoutineRunId) {
    let run_id = RoutineRunId::new();
    let drafting = Drafting {
        source: Some(ProposalSource::Run { run_id }),
        direct: Vec::new(),
        max_proposals: None,
        pass: None,
        moves_directly: true,
    };
    (drafting, run_id)
}

fn a_task(v: &Vault, title: &str, due: &str) -> Task {
    let mut t = Task::new(title);
    t.due_date = Some(due.parse().unwrap());
    v.save_task(&t).unwrap();
    t
}

fn call(v: &Vault, drafting: &Drafting, tool: &str, args: Value) -> Result<Value, String> {
    tools::dispatch(&ctx_drafting(v, drafting.clone()), tool, &args).map_err(|e| e.to_string())
}

fn schedule_changes(v: &Vault, run_id: RoutineRunId) -> usize {
    v.changes(&ChangeQuery {
        area: Some(ChangeArea::Schedule),
        run_id: Some(run_id),
        include_undone: true,
        ..Default::default()
    })
    .unwrap()
    .len()
}

#[test]
fn a_due_date_move_is_applied_and_logged() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let task = a_task(&v, "Draft the Q1 plan", "2030-06-04");

    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": task.id.to_string(), "due_date": "2030-06-06", "why": "Tuesday is full" }),
    )
    .unwrap();
    assert_eq!(out["action"], "updated", "{out}");
    assert_eq!(v.task(task.id).unwrap().due_date, Some("2030-06-06".parse().unwrap()));

    let changes = v.changes(&ChangeQuery { run_id: Some(run_id), ..Default::default() }).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].area, ChangeArea::Schedule);
    assert_eq!(changes[0].why, "Tuesday is full");
    assert!(changes[0].summary.contains("Draft the Q1 plan"), "{}", changes[0].summary);
    assert!(changes[0].summary.contains("Thursday 6 June"), "{}", changes[0].summary);
}

#[test]
fn a_title_change_is_a_proposal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let task = a_task(&v, "Draft the plan", "2030-06-04");

    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": task.id.to_string(), "title": "Draft the Q1 plan" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
    assert_eq!(v.task(task.id).unwrap().title, "Draft the plan");
    assert_eq!(schedule_changes(&v, run_id), 0);
}

#[test]
fn a_move_with_anything_else_in_the_call_is_a_proposal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, _) = a_run();
    let task = a_task(&v, "Draft the plan", "2030-06-04");

    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": task.id.to_string(), "due_date": "2030-06-06", "priority": "high" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
    assert_eq!(v.task(task.id).unwrap().due_date, Some("2030-06-04".parse().unwrap()));

    // Finishing a task is never a move.
    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": task.id.to_string(), "status": "done" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
}

#[test]
fn a_task_of_the_assistants_is_not_moved_directly() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, _) = a_run();
    let mut task = Task::new("Check the flight");
    task.assignee = jatayu_core::task::Assignee::Assistant;
    v.save_task(&task).unwrap();
    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": task.id.to_string(), "due_date": "2030-06-06" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
}

#[test]
fn the_thirteenth_move_of_a_run_is_a_proposal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let tasks: Vec<Task> =
        (0..13).map(|i| a_task(&v, &format!("Task {i}"), "2030-06-04")).collect();

    for (i, task) in tasks.iter().enumerate() {
        let out = call(
            &v,
            &drafting,
            "update_task",
            json!({ "task_id": task.id.to_string(), "due_date": "2030-06-06" }),
        )
        .unwrap();
        let expected = if i < MAX_DIRECT_MOVES { "updated" } else { "proposed" };
        assert_eq!(out["action"], expected, "move {i}: {out}");
    }
    assert_eq!(schedule_changes(&v, run_id), 12);
    // Another run starts afresh.
    let (other, _) = a_run();
    let out = call(
        &v,
        &other,
        "update_task",
        json!({ "task_id": tasks[12].id.to_string(), "due_date": "2030-06-07" }),
    )
    .unwrap();
    assert_eq!(out["action"], "updated", "{out}");
}

#[test]
fn planned_blocks_are_made_directly_and_logged_but_recorded_time_is_proposed() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();

    let out = call(
        &v,
        &drafting,
        "create_time_block",
        json!({ "date": DAY, "start_time": "08:00", "end_time": "09:30", "label": "Long run",
                "why": "Saturday morning is free" }),
    )
    .unwrap();
    assert_eq!(out["action"], "created", "{out}");
    let changes = v.changes(&ChangeQuery { run_id: Some(run_id), ..Default::default() }).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].created.len(), 1);
    assert!(changes[0].summary.contains("Long run"), "{}", changes[0].summary);
    assert!(changes[0].summary.contains("1 h 30 min"), "{}", changes[0].summary);

    // Time already spent is the person's to say.
    let out = call(
        &v,
        &drafting,
        "create_time_block",
        json!({ "date": "2026-01-05", "start_time": "08:00", "end_time": "09:00",
                "label": "Ran" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
    assert_eq!(schedule_changes(&v, run_id), 1);
}

#[test]
fn a_block_is_moved_directly_only_when_the_call_is_about_time() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let made = call(
        &v,
        &drafting,
        "create_time_block",
        json!({ "date": DAY, "start_time": "08:00", "end_time": "09:00", "label": "Reading" }),
    )
    .unwrap();
    let id = made["id"].as_str().unwrap().to_string();

    let out = call(
        &v,
        &drafting,
        "update_time_block",
        json!({ "block_id": id, "start_time": "10:00", "end_time": "11:00", "why": "clash" }),
    )
    .unwrap();
    assert_eq!(out["action"], "updated", "{out}");
    assert_eq!(schedule_changes(&v, run_id), 2);

    let out = call(
        &v,
        &drafting,
        "update_time_block",
        json!({ "block_id": id, "label": "Something else" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
}

/// A block of their own, an hour long, `days` from today (before it, when
/// negative) at ten.
fn a_block(v: &Vault, title: &str, days: i64) -> TimeBlock {
    let day = day_from_now(v, days);
    let start = day.at(10, 0, 0, 0).to_zoned(jiff::tz::TimeZone::UTC).unwrap().timestamp();
    let mut b = TimeBlock::new(BlockSubject::Adhoc, start, 60, "UTC");
    b.title = title.into();
    b.local_date = day;
    v.save_block(&b).unwrap();
    v.block(b.id).unwrap()
}

fn day_from_now(v: &Vault, days: i64) -> jiff::civil::Date {
    jiff::Timestamp::now()
        .to_zoned(v.zone())
        .date()
        .checked_add(jiff::Span::new().days(days))
        .unwrap()
}

#[test]
fn a_planned_block_moved_into_the_past_is_a_proposal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let block = a_block(&v, "Long run", 3);

    let out = call(
        &v,
        &drafting,
        "update_time_block",
        json!({ "block_id": block.id.to_string(), "date": day_from_now(&v, -2).to_string() }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "that would be time they never said they spent: {out}");
    assert_eq!(v.block(block.id).unwrap().start, block.start);
    assert_eq!(schedule_changes(&v, run_id), 0);
}

#[test]
fn a_session_missed_this_week_is_moved_ahead_and_an_old_one_is_proposed() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let missed = a_block(&v, "Long run", -1);
    assert_eq!(missed.kind, BlockKind::Actual, "the clock has settled it as time spent");

    let ahead = day_from_now(&v, 2).to_string();
    let out = call(
        &v,
        &drafting,
        "update_time_block",
        json!({ "block_id": missed.id.to_string(), "date": ahead, "why": "no run recorded" }),
    )
    .unwrap();
    assert_eq!(out["action"], "updated", "{out}");
    let moved = v.block(missed.id).unwrap();
    assert_eq!((moved.kind, moved.local_date.to_string()), (BlockKind::Planned, ahead.clone()));

    // Put back, it is the record it was.
    let change =
        v.changes(&ChangeQuery { run_id: Some(run_id), ..Default::default() }).unwrap().remove(0);
    v.undo_change(change.id).unwrap();
    let back = v.block(missed.id).unwrap();
    assert_eq!((back.kind, back.start), (BlockKind::Actual, missed.start));

    let old = a_block(&v, "Long run", -20);
    let out = call(
        &v,
        &drafting,
        "update_time_block",
        json!({ "block_id": old.id.to_string(), "date": ahead }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
}

#[test]
fn an_unattended_edit_is_logged_as_what_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let routine = support::ctx(&v).with_unattended(true);
    let task = a_task(&v, "Draft the plan", "2030-06-04");
    let block = a_block(&v, "Reading", 3);
    let summary = |tool: &str, args: Value| {
        tools::dispatch(&routine, tool, &args).unwrap();
        v.changes(&ChangeQuery::default()).unwrap().remove(0).summary
    };

    let id = task.id.to_string();
    let said = summary("update_task", json!({ "task_id": id, "title": "Draft the Q1 plan" }));
    assert_eq!(said, "Renamed \u{201c}Draft the plan\u{201d} to \u{201c}Draft the Q1 plan\u{201d}");
    let said = summary("update_task", json!({ "task_id": id, "priority": "high" }));
    assert_eq!(said, "Edited \u{201c}Draft the Q1 plan\u{201d}");
    let said = summary("update_task", json!({ "task_id": id, "status": "done" }));
    assert_eq!(said, "Finished \u{201c}Draft the Q1 plan\u{201d}");

    let id = block.id.to_string();
    let said = summary("update_time_block", json!({ "block_id": id, "end_time": "12:00" }));
    assert!(said.starts_with("Changed \u{201c}Reading\u{201d}"), "{said}");
    let said = summary("update_time_block", json!({ "block_id": id, "label": "Writing" }));
    assert!(said.starts_with("Changed what the time"), "{said}");
}

#[test]
fn undoing_a_move_puts_the_task_back() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let task = a_task(&v, "Draft the Q1 plan", "2030-06-04");
    call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": task.id.to_string(), "due_date": "2030-06-06" }),
    )
    .unwrap();
    let change =
        v.changes(&ChangeQuery { run_id: Some(run_id), ..Default::default() }).unwrap().remove(0);
    v.undo_change(change.id).unwrap();
    assert_eq!(v.task(task.id).unwrap().due_date, Some("2030-06-04".parse().unwrap()));
}

// ---- pins, sessions and attention -----------------------------------------

fn a_goal(v: &Vault, title: &str, attention: Attention) -> Goal {
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let mut g = Goal::new(area.id, title);
    g.attention = attention;
    v.save_goal(&g).unwrap();
    g
}

#[test]
fn a_pinned_task_or_time_sensitive_task_is_not_moved_directly() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, _) = a_run();

    let pinned = a_task(&v, "Pinned plan", "2030-06-04");
    let mut pinned = v.task(pinned.id).unwrap();
    pinned.pins.time = true;
    v.save_task(&pinned).unwrap();
    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": pinned.id.to_string(), "due_date": "2030-06-06" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");

    let mut sensitive = a_task(&v, "File taxes", "2030-04-15");
    sensitive.time_sensitive = true;
    v.save_task(&sensitive).unwrap();
    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({
            "task_id": sensitive.id.to_string(),
            "due_date": "2030-04-18",
            "deadline_changed": true,
        }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
}

#[test]
fn a_pinned_block_is_not_moved_directly() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let block = a_block(&v, "Reading", 3);
    let mut pinned = block.clone();
    pinned.pinned = true;
    v.save_block(&pinned).unwrap();
    let out = call(
        &v,
        &drafting,
        "update_time_block",
        json!({ "block_id": block.id.to_string(), "date": day_from_now(&v, 4).to_string() }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
    assert_eq!(v.block(block.id).unwrap().start, block.start);
    assert_eq!(schedule_changes(&v, run_id), 0);
}

#[test]
fn a_quiet_sessions_time_is_not_moved_directly() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, _) = a_run();
    let goal = a_goal(&v, "Rest", Attention::Quiet);
    let mut task = Task::new("Quiet session");
    task.due_date = Some("2030-06-04".parse().unwrap());
    task.session = Some(Session::new(goal.id));
    v.save_task(&task).unwrap();
    let out = call(
        &v,
        &drafting,
        "update_task",
        json!({ "task_id": task.id.to_string(), "due_date": "2030-06-06" }),
    )
    .unwrap();
    assert_eq!(out["action"], "proposed", "{out}");
}

#[test]
fn plan_sessions_are_written_and_moved_directly_on_nudge_and_on_push() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());

    let nudge = a_goal(&v, "Nudge goal", Attention::Nudge);
    let (nudge_run, nudge_id) = a_run();
    let nudge_drafting = Drafting { direct: vec!["plan_sessions"], ..nudge_run };
    let out = call(
        &v,
        &nudge_drafting,
        "plan_sessions",
        json!({
            "goal": nudge.id.to_string(),
            "sessions": [
                { "title": "Session one", "date": DAY },
                { "title": "Session two", "date": "2030-06-04" },
            ],
            "planned_through": "2030-06-10",
            "why": "the plan's next two",
        }),
    )
    .unwrap();
    assert_eq!(out["action"], "planned sessions", "{out}");
    assert_eq!(schedule_changes(&v, nudge_id), 2, "one move per session");
    let session_id = out["written"][0]["id"].as_str().unwrap().to_string();
    let out = call(
        &v,
        &nudge_drafting,
        "update_task",
        json!({ "task_id": session_id, "due_date": "2030-06-05" }),
    )
    .unwrap();
    assert_eq!(out["action"], "updated", "it wrote the session, so it may move it: {out}");
    assert_eq!(schedule_changes(&v, nudge_id), 3, "and the person can see that it did");

    let push = a_goal(&v, "Push goal", Attention::Push);
    let (push_run, push_id) = a_run();
    let push_drafting = Drafting { direct: vec!["plan_sessions"], ..push_run };
    let out = call(
        &v,
        &push_drafting,
        "plan_sessions",
        json!({
            "goal": push.id.to_string(),
            "sessions": [{ "title": "Push session", "date": DAY }],
            "planned_through": "2030-06-10",
            "why": "the plan's next one",
        }),
    )
    .unwrap();
    assert_eq!(out["action"], "planned sessions", "{out}");
    let session_id = out["written"][0]["id"].as_str().unwrap().to_string();
    let out = call(
        &v,
        &push_drafting,
        "update_task",
        json!({ "task_id": session_id, "due_date": "2030-06-05", "why": "clashes with work" }),
    )
    .unwrap();
    assert_eq!(out["action"], "updated", "a plan session on Push moves directly: {out}");
    assert!(schedule_changes(&v, push_id) >= 2);
}

#[test]
fn plan_sessions_refuse_more_than_the_run_can_move() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let goal = a_goal(&v, "Nudge goal", Attention::Nudge);
    let (run, _) = a_run();
    let drafting = Drafting { direct: vec!["plan_sessions"], ..run };
    let sessions: Vec<Value> = (0..=MAX_DIRECT_MOVES)
        .map(|i| json!({ "title": format!("Session {i}"), "date": DAY }))
        .collect();
    let err = call(
        &v,
        &drafting,
        "plan_sessions",
        json!({ "goal": goal.id.to_string(), "sessions": sessions, "planned_through": DAY }),
    )
    .unwrap_err();
    assert!(err.contains(&MAX_DIRECT_MOVES.to_string()), "{err}");
}

// ---- events -----------------------------------------------------------------

#[test]
fn an_event_nobody_else_is_in_is_made_directly_and_logged() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();

    let out = call(
        &v,
        &drafting,
        "create_event",
        json!({ "title": "Dentist", "date": DAY, "start_time": "15:00",
                "why": "the only free hour that week" }),
    )
    .unwrap();
    assert_eq!(out["action"], "created", "{out}");
    let changes = v.changes(&ChangeQuery { run_id: Some(run_id), ..Default::default() }).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].area, ChangeArea::Schedule);
    assert_eq!(changes[0].summary, "Added \u{201c}Dentist\u{201d} on Monday 3 June at 15:00");
    assert_eq!(changes[0].why, "the only free hour that week");

    v.undo_change(changes[0].id).unwrap();
    assert!(v.blocks(&Default::default()).unwrap().is_empty(), "undone, it is gone");
}

#[test]
fn an_event_with_guests_or_that_repeats_or_is_over_is_left_to_the_person() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (drafting, run_id) = a_run();
    let event = |more: Value| {
        let mut args = json!({ "title": "Lunch", "date": DAY, "start_time": "12:00" });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        call(&v, &drafting, "create_event", args)
    };
    for more in [
        json!({ "attendees": ["sam@example.com"] }),
        json!({ "repeat": { "frequency": "weekly" } }),
        json!({ "date": "2026-01-05" }),
    ] {
        let err = event(more.clone()).unwrap_err();
        assert!(err.contains("one-off event with nobody else in it"), "{more}: {err}");
    }
    assert_eq!(schedule_changes(&v, run_id), 0);
    assert!(v.blocks(&Default::default()).unwrap().is_empty());

    // The twelve are shared with every other move of the run.
    for i in 0..MAX_DIRECT_MOVES {
        event(json!({ "title": format!("Lunch {i}") })).unwrap();
    }
    assert!(event(json!({})).unwrap_err().contains("12 changes in one run"));
}

// ---- journals ---------------------------------------------------------------

fn two_journals(v: &Vault) -> (Journal, Journal) {
    let mut open = Journal::new("Daily");
    open.assistant_learns = true;
    let closed = Journal::new("Private");
    v.save_journal(&open).unwrap();
    v.save_journal(&closed).unwrap();
    for (j, text) in [(&open, "wrote about rowing"), (&closed, "wrote about rowing secretly")] {
        let out = support::call(
            v,
            "create_entry",
            json!({ "journal_id": j.id.to_string(), "body": text, "date": "2030-06-01" }),
        );
        assert_eq!(out["ok"], true, "{out}");
    }
    (open, closed)
}

fn learning(v: &Vault, on: bool) {
    let mut s = v.agent_settings().unwrap();
    s.learn_from_journals = on;
    v.save_agent_settings(&s).unwrap();
}

#[test]
fn a_run_working_unasked_reads_only_journals_opened_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (open, closed) = two_journals(&v);
    learning(&v, true);
    let (drafting, _) = a_run();

    let listed = call(&v, &drafting, "list_journals", json!({})).unwrap();
    let names: Vec<&str> =
        listed.as_array().unwrap().iter().map(|j| j["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Daily"]);

    let entries = call(&v, &drafting, "list_entries", json!({})).unwrap();
    assert_eq!(entries["count"], 1, "{entries}");
    assert_eq!(entries["entries"][0]["journal_id"], open.id.to_string());

    let err = call(&v, &drafting, "list_entries", json!({ "journal_id": closed.id.to_string() }))
        .unwrap_err();
    assert!(err.contains("has not opened"), "{err}");

    let all = support::call(&v, "list_entries", json!({}));
    assert_eq!(all["count"], 2, "a chat is unchanged: {all}");
    let closed_entry = support::call(
        &v,
        "list_entries",
        json!({ "journal_id": closed.id.to_string() }),
    )["entries"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let err = call(&v, &drafting, "get_entry", json!({ "entry_id": closed_entry })).unwrap_err();
    assert!(err.contains("has not opened"), "{err}");

    let found = call(&v, &drafting, "search", json!({ "query": "rowing" })).unwrap();
    assert_eq!(found["count"], 1, "{found}");
    // However few are asked for, a closed journal's entries never take the
    // place of one it may read.
    for _ in 0..4 {
        support::call(
            &v,
            "create_entry",
            json!({ "journal_id": closed.id.to_string(), "body": "rowing rowing", "date": "2030-06-02" }),
        );
    }
    let found = call(&v, &drafting, "search", json!({ "query": "rowing", "limit": 1 })).unwrap();
    assert_eq!(found["count"], 1, "{found}");
}

#[test]
fn the_global_switch_closes_every_journal_to_a_run() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let (open, _) = two_journals(&v);
    learning(&v, false);
    let (drafting, _) = a_run();

    let entries = call(&v, &drafting, "list_entries", json!({})).unwrap();
    assert_eq!(entries["count"], 0, "{entries}");
    let err = call(&v, &drafting, "list_entries", json!({ "journal_id": open.id.to_string() }))
        .unwrap_err();
    assert!(err.contains("has not opened"), "{err}");
}
