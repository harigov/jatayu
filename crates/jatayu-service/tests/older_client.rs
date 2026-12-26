//! A client older than a field saves a whole record without it. What the vault
//! keeps from the stored copy all the same is listed in [`KEPT`], one row a
//! field: each record is stored with every one of its rows set, saved through
//! the command layer with those fields taken out, and read back.
//!
//! An event is not here: no client saves one whole. It is changed by a draft of
//! what the person changed (`update_event`).

use jatayu_core::filing::{FiledInto, FilingMark, FilingOutcome};
use jatayu_core::health::{BodyCheckin, Dose, MedStatus, Medication};
use jatayu_core::id::{BodyCheckinId, DoseId, MedicationId, ProjectId, WorkoutId};
use jatayu_core::plan::{Baseline, ExperimentDraft, PlanEdit};
use jatayu_core::purpose::{Forecast, GoalReview};
use jatayu_core::task::{Session, TaskOrigin};
use jatayu_core::{Area, Goal, Project, Routine, Task, Trigger, Vault};
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jiff::Timestamp;
use jiff::civil::{date, time};
use serde_json::{Value, json};
use std::sync::Arc;

#[allow(dead_code)]
mod support;

/// The command that saves a record, and a field it keeps, as the wire spells
/// it. A field protected later is a row here, with a value for it where that
/// record is stored below.
const KEPT: &[(&str, &str)] = &[
    ("save_task", "/origin"),
    ("save_task", "/nudgedAt"),
    ("save_task", "/deferrals"),
    ("save_task", "/deferredFrom"),
    ("save_task", "/filed"),
    ("save_task", "/series"),
    ("save_task", "/seriesStart"),
    ("save_task", "/session/workoutId"),
    ("save_task", "/session/unlinked"),
    ("save_task", "/session/placeholder"),
    ("save_project", "/filed"),
    // A goal's legacy `drive` is kept the same way; nothing writes one now, so
    // there is none to store here.
    ("save_goal", "/plan"),
    ("save_goal", "/reviews"),
    ("save_goal", "/experiments"),
    ("save_routine", "/lastRunAt"),
    // A medication's history of status and schedule.
    ("save_medication", "/terms"),
    // These two hold while the rest of what they describe is as stored: the
    // dose's times, the check-in's number.
    ("log_dose", "/offsetMin"),
    ("save_body_checkin", "/bodyFatFrom"),
];

fn service() -> (Arc<Service>, Arc<Vault>, tempfile::TempDir) {
    let (svc, dir) = support::vault::service(None);
    let vault = svc.require().unwrap();
    (svc, vault, dir)
}

fn instant(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

fn filed(into: FiledInto) -> FilingMark {
    FilingMark::now(FilingOutcome::Filed { into, confidence: Some(0.9) })
}

/// Take the field at `path` out of `record`, which has to hold it: a row whose
/// field was never stored would prove nothing.
fn forget(record: &mut Value, path: &str) {
    let (parent, field) = path.rsplit_once('/').unwrap();
    let parent = record.pointer_mut(parent).and_then(Value::as_object_mut);
    let removed = parent.and_then(|parent| parent.remove(field));
    assert!(removed.is_some(), "the stored record has no {path} to forget");
}

/// Save `stored` with `command` as a client that knows none of the fields in
/// that command's rows, then hold what `read` finds to what was there.
async fn keeps(
    svc: &Arc<Service>,
    command: &str,
    argument: &str,
    stored: Value,
    read: impl Fn() -> Value,
) {
    let rows: Vec<&str> =
        KEPT.iter().filter(|(saves, _)| *saves == command).map(|(_, path)| *path).collect();
    assert!(!rows.is_empty(), "{command} has no rows");
    let mut sent = stored.clone();
    for path in &rows {
        forget(&mut sent, path);
    }
    let mut args = json!({});
    args[argument] = sent;
    svc.call(Ctx::local(), command, args).await.unwrap_or_else(|e| panic!("{command}: {e}"));
    let after = read();
    for path in rows {
        assert_eq!(after.pointer(path), stored.pointer(path), "{command} lost {path}");
    }
}

fn wire(record: &impl serde::Serialize) -> Value {
    serde_json::to_value(record).unwrap()
}

#[tokio::test]
async fn a_task_saved_by_an_older_client_keeps_what_it_does_not_know() {
    let (svc, vault, _dir) = service();
    let area = Area::new("Health");
    vault.save_area(&area).unwrap();
    let goal = Goal::new(area.id, "Run a marathon");
    vault.save_goal(&goal).unwrap();

    let mut task = Task::new("Long run");
    task.origin = TaskOrigin::Plan;
    task.nudged_at = Some(instant(2_000));
    task.deferrals = 2;
    task.deferred_from = vec![date(2026, 5, 1)];
    task.filed = Some(filed(FiledInto::Project { id: ProjectId::new() }));
    task.series = Some(task.id);
    task.series_start = Some(date(2026, 5, 1));
    let mut session = Session::new(goal.id);
    session.workout_id = Some(WorkoutId::new());
    session.unlinked = true;
    session.placeholder = true;
    task.session = Some(session);
    vault.save_task(&task).unwrap();

    let read = || wire(&vault.task(task.id).unwrap());
    keeps(&svc, "save_task", "task", read(), read).await;
}

#[tokio::test]
async fn a_project_saved_by_an_older_client_keeps_what_it_does_not_know() {
    let (svc, vault, _dir) = service();
    let area = Area::new("Home");
    vault.save_area(&area).unwrap();
    let mut project = Project::new("Repaint the hall");
    project.filed = Some(filed(FiledInto::Area { id: area.id }));
    vault.save_project(&project).unwrap();

    let read = || wire(&vault.project(project.id).unwrap());
    keeps(&svc, "save_project", "project", read(), read).await;
}

#[tokio::test]
async fn a_goal_saved_by_an_older_client_keeps_what_it_does_not_know() {
    let (svc, vault, _dir) = service();
    let area = Area::new("Health");
    vault.save_area(&area).unwrap();
    let goal = Goal::new(area.id, "Sleep better");
    vault.save_goal(&goal).unwrap();
    let today = date(2026, 6, 1);
    let plan = PlanEdit {
        prose: Some("Lights out by eleven".into()),
        guardrails: None,
        skill_id: None,
        reason: String::new(),
    };
    vault.write_plan(goal.id, plan, today).unwrap();
    let review = GoalReview {
        on: today,
        forecast: Forecast::OnTrack,
        summary: "Five nights of seven".into(),
        next: String::new(),
    };
    vault.add_goal_review(goal.id, review).unwrap();
    let draft = ExperimentDraft {
        question: "Does no screen after ten help?".into(),
        measures: Vec::new(),
        deciding: None,
        exposure: None,
        baseline: Baseline::Collect { days: 7 },
        check_by: date(2026, 9, 1),
        changes: Vec::new(),
    };
    vault.start_experiment(goal.id, draft, today).unwrap();

    let read = || wire(&vault.goal(goal.id).unwrap());
    keeps(&svc, "save_goal", "goal", read(), read).await;
}

#[tokio::test]
async fn a_routine_saved_by_an_older_client_keeps_when_it_last_ran() {
    let (svc, vault, _dir) = service();
    let mut routine = Routine::new(
        "Morning",
        "Say what today holds",
        Trigger::Schedule { at: time(7, 0, 0, 0), days: Vec::new(), day_of_month: None },
    );
    routine.last_run_at = Some(instant(2_000));
    vault.save_routine(&routine).unwrap();

    let read = || wire(&vault.routine(routine.id).unwrap());
    keeps(&svc, "save_routine", "routine", read(), read).await;
}

/// A medication as a client would first send it.
fn medication() -> Medication {
    serde_json::from_value(json!({
        "id": MedicationId::new(), "name": "Iron",
        "createdAt": "2026-06-01T08:00:00Z", "updatedAt": "2026-06-01T08:00:00Z",
    }))
    .unwrap()
}

#[tokio::test]
async fn a_medication_saved_by_an_older_client_keeps_its_history() {
    let (svc, vault, _dir) = service();
    let mut medication = vault.save_medication(&medication()).unwrap();
    medication.status = MedStatus::Paused;
    vault.save_medication(&medication).unwrap();

    let read = || wire(&vault.get_medication(medication.id).unwrap());
    keeps(&svc, "save_medication", "medication", read(), read).await;
}

#[tokio::test]
async fn a_dose_saved_by_an_older_client_keeps_the_clock_it_was_logged_by() {
    let (svc, vault, _dir) = service();
    let medication = vault.save_medication(&medication()).unwrap();
    let dose: Dose = serde_json::from_value(json!({
        "id": DoseId::new(), "medicationId": medication.id,
        "at": "2026-06-01T08:00:00Z", "offsetMin": 330,
        "createdAt": "2026-06-01T08:00:00Z", "updatedAt": "2026-06-01T08:00:00Z",
    }))
    .unwrap();
    vault.log_dose(&dose).unwrap();

    let read = || {
        let doses = vault.list_doses(Timestamp::MIN, Timestamp::MAX, Some(medication.id));
        wire(&doses.unwrap()[0])
    };
    keeps(&svc, "log_dose", "dose", read(), read).await;
}

#[tokio::test]
async fn a_check_in_saved_by_an_older_client_keeps_where_its_body_fat_came_from() {
    let (svc, vault, _dir) = service();
    let checkin: BodyCheckin = serde_json::from_value(json!({
        "id": BodyCheckinId::new(), "at": "2026-06-01T08:00:00Z", "offsetMin": 0,
        "source": "hand", "bodyFatPct": 22.0, "bodyFatFrom": {"type": "typed"},
        "createdAt": "2026-06-01T08:00:00Z", "updatedAt": "2026-06-01T08:00:00Z",
    }))
    .unwrap();
    vault.save_body_checkin(&checkin).unwrap();

    let read = || wire(&vault.list_body_checkins(None, None).unwrap()[0]);
    keeps(&svc, "save_body_checkin", "checkin", read(), read).await;
}
