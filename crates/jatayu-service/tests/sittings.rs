//! Sessions done step by step, through the commands: starting one, pressing
//! through it and finishing it, what each of those announces, today's sessions
//! in the list, and the tick that ends one left alone.

#[allow(dead_code)]
mod support;

use std::sync::{Arc, Mutex};

use jatayu_core::Task;
use jatayu_core::task::TaskStarts;
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jatayu_service::events::{Change, EventSink, Kind, Op};
use jatayu_service::scheduler;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

#[derive(Default)]
struct Collector {
    changes: Mutex<Vec<Change>>,
}

impl EventSink for Collector {
    fn changed(&self, change: Change) {
        self.changes.lock().unwrap().push(change);
    }
}

impl Collector {
    /// The kinds announced since the last look, each once.
    fn take(&self) -> Vec<Kind> {
        let mut kinds = Vec::new();
        for change in std::mem::take(&mut *self.changes.lock().unwrap()) {
            if !kinds.contains(&change.kind) {
                kinds.push(change.kind);
            }
        }
        kinds
    }
}

/// Well in the past, so that time logged against it is time spent.
fn then() -> Timestamp {
    "2026-03-10T12:00:00Z".parse().unwrap()
}

fn service() -> (Arc<Service>, Arc<support::clock::FakeClock>, Arc<Collector>, tempfile::TempDir) {
    let (svc, dir) = support::vault::service(None);
    let clock = Arc::new(support::clock::FakeClock::at(then()));
    svc.set_clock(clock.clone());
    let collector = Arc::new(Collector::default());
    svc.set_events(collector.clone());
    (svc, clock, collector, dir)
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

async fn saved(svc: &Arc<Service>, name: &str) -> Value {
    let mut session =
        call(svc, "new_saved_session", json!({ "name": name, "look": "focus" })).await;
    session["steps"] = json!([{ "what": "Clear the desk" }, { "what": "Write" }]);
    call(svc, "save_saved_session", json!({ "session": session })).await
}

/// Do every step, then finish.
fn all_of(sitting: &Value, at: Timestamp) -> Value {
    let mut acts: Vec<Value> = sitting["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| json!({ "type": "done", "step": step["id"] }))
        .collect();
    acts.push(json!({ "type": "finish" }));
    let acts: Vec<Value> = acts
        .into_iter()
        .enumerate()
        .map(|(i, act)| json!({ "op": format!("op{i}"), "at": at, "act": act }))
        .collect();
    json!({ "id": sitting["id"], "acts": acts })
}

#[tokio::test]
async fn a_saved_session_is_started_gone_through_and_finished() {
    let (svc, clock, events, _dir) = service();
    let session = saved(&svc, "Deep work").await;
    assert_eq!(events.take(), [Kind::SavedSession]);

    let from = json!({ "type": "saved", "id": session["id"] });
    let ready = call(&svc, "preview_sitting", json!({ "from": from })).await;
    assert_eq!(ready["name"], "Deep work");
    assert!(events.take().is_empty());

    let sitting = call(&svc, "start_sitting", json!({ "from": from })).await;
    assert_eq!(events.take(), [Kind::Sitting]);

    let later = then() + SignedDuration::from_mins(25);
    clock.set(later);
    let done = call(&svc, "act_on_sitting", all_of(&sitting, later)).await;
    assert_eq!(done["outcome"], "finished");
    let announced = events.take();
    for kind in [Kind::Sitting, Kind::SavedSession, Kind::Block] {
        assert!(announced.contains(&kind), "{kind:?} is missing from {announced:?}");
    }

    let kept = call(&svc, "saved_sessions", json!({})).await;
    assert!(kept[0]["lastDone"].is_string(), "{kept}");
    call(&svc, "delete_saved_session", json!({ "id": session["id"] })).await;
    assert_eq!(events.take(), [Kind::SavedSession]);
}

#[tokio::test]
async fn a_ready_made_workout_announces_the_workouts_it_keeps() {
    let (svc, _clock, events, _dir) = service();
    let from = json!({ "type": "kit", "id": "five-by-five" });
    let sitting = call(&svc, "start_sitting", json!({ "from": from })).await;
    assert_eq!(sitting["from"]["type"], "workout");
    let announced = events.take();
    assert!(announced.contains(&Kind::Settings), "{announced:?}");
}

#[tokio::test]
async fn one_of_todays_sessions_is_listed_and_finishing_it_does_its_task() {
    let (svc, clock, events, _dir) = service();
    let session = saved(&svc, "Morning pages").await;
    let vault = svc.require().unwrap();
    let mut task = Task::new("Write first thing");
    task.due_date = Some(then().to_zoned(vault.zone()).date());
    task.starts = Some(TaskStarts::Saved { id: session["id"].as_str().unwrap().parse().unwrap() });
    vault.save_task(&task).unwrap();

    let list = call(&svc, "sessions_overview", json!({})).await;
    assert_eq!(list["today"][0]["name"], "Write first thing");
    let sitting = call(&svc, "start_sitting", json!({ "from": list["today"][0]["from"] })).await;
    events.take();

    let later = then() + SignedDuration::from_mins(5);
    clock.set(later);
    call(&svc, "act_on_sitting", all_of(&sitting, later)).await;
    assert!(events.take().contains(&Kind::Task));
    let list = call(&svc, "sessions_overview", json!({})).await;
    assert_eq!(list["today"][0]["done"], true);
}

#[tokio::test]
async fn the_tick_ends_a_session_left_alone_and_says_so() {
    let (svc, clock, events, _dir) = service();
    let session = saved(&svc, "Deep work").await;
    let from = json!({ "type": "saved", "id": session["id"] });
    let sitting = call(&svc, "start_sitting", json!({ "from": from })).await;
    events.take();

    clock.set(then() + SignedDuration::from_hours(5));
    scheduler::tick(&svc).await;
    assert!(
        events
            .changes
            .lock()
            .unwrap()
            .iter()
            .any(|c| { c.kind == Kind::Sitting && c.op == Op::Updated })
    );
    let closed = call(&svc, "sitting", json!({ "id": sitting["id"] })).await;
    assert_eq!(closed["outcome"], "closed");
}
