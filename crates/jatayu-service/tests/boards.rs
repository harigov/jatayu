//! The commands for the pages of cards: reading them, saving an arranged
//! page, keeping an omitted `introduced` list, refusing a repeated card id,
//! resetting a page to its default, and the `board` change each write raises.

#[allow(dead_code)]
mod support;

use std::sync::{Arc, Mutex};

use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jatayu_service::error::codes;
use jatayu_service::events::{Change, EventSink, Kind, Op};
use jiff::Timestamp;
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
    fn take(&self) -> Vec<Change> {
        std::mem::take(&mut *self.changes.lock().unwrap())
    }
}

fn service() -> (Arc<Service>, tempfile::TempDir) {
    support::vault::service(None)
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn card(id: &str, kind: &str) -> Value {
    json!({ "id": id, "type": kind, "size": "medium", "subject": null, "days": null })
}

fn stamp(v: &Value) -> Timestamp {
    v.as_str().unwrap_or_else(|| panic!("not a time: {v}")).parse().unwrap()
}

#[tokio::test]
async fn boards_is_empty_on_a_new_vault() {
    let (svc, _dir) = service();
    assert_eq!(call(&svc, "boards", json!({})).await, json!({}));
}

#[tokio::test]
async fn save_board_stores_the_page_and_stamps_it() {
    let (svc, _dir) = service();
    let now: Timestamp = "2026-12-20T12:00:00Z".parse().unwrap();
    svc.set_clock(Arc::new(support::clock::FakeClock::at(now)));

    let page = call(
        &svc,
        "save_board",
        json!({ "board": "overview", "cards": [card("brief:1", "brief")] }),
    )
    .await;
    assert_eq!(page["cards"][0]["id"], "brief:1");
    assert_eq!(page["introduced"], json!([]));
    assert_eq!(stamp(&page["updatedAt"]), now);

    let boards = call(&svc, "boards", json!({})).await;
    assert_eq!(boards["overview"]["cards"][0]["id"], "brief:1");
    assert_eq!(stamp(&boards["overview"]["updatedAt"]), now);
}

#[tokio::test]
async fn a_second_save_without_introduced_keeps_the_first_one() {
    let (svc, _dir) = service();
    let first = call(
        &svc,
        "save_board",
        json!({
            "board": "overview",
            "cards": [card("brief:1", "brief")],
            "introduced": ["newCard"],
        }),
    )
    .await;
    assert_eq!(first["introduced"], json!(["newCard"]));

    let second = call(
        &svc,
        "save_board",
        json!({
            "board": "overview",
            "cards": [card("brief:1", "brief"), card("brief:2", "brief")],
        }),
    )
    .await;
    assert_eq!(second["introduced"], json!(["newCard"]));
    assert_eq!(second["cards"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_duplicate_card_id_is_refused_as_invalid() {
    let (svc, _dir) = service();
    let err = svc
        .call(
            Ctx::local(),
            "save_board",
            json!({
                "board": "overview",
                "cards": [card("brief:1", "brief"), card("brief:1", "brief")],
            }),
        )
        .await
        .expect_err("a repeated card id is refused");
    assert_eq!(err.code, codes::INVALID);
}

#[tokio::test]
async fn reset_board_removes_the_page() {
    let (svc, _dir) = service();
    let events = Arc::new(Collector::default());
    svc.set_events(events.clone());

    call(&svc, "save_board", json!({ "board": "overview", "cards": [card("brief:1", "brief")] }))
        .await;
    events.take();

    let out = call(&svc, "reset_board", json!({ "board": "overview" })).await;
    assert!(out.is_null());

    let boards = call(&svc, "boards", json!({})).await;
    assert!(boards.get("overview").is_none());

    let changes = events.take();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, Kind::Board);
    assert_eq!(changes[0].op, Op::Updated);
    assert_eq!(changes[0].id.as_deref(), Some("overview"));
}

#[tokio::test]
async fn save_board_raises_a_board_change() {
    let (svc, _dir) = service();
    let events = Arc::new(Collector::default());
    svc.set_events(events.clone());

    call(&svc, "save_board", json!({ "board": "mail", "cards": [card("brief:1", "brief")] })).await;

    let changes = events.take();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, Kind::Board);
    assert_eq!(changes[0].op, Op::Updated);
    assert_eq!(changes[0].id.as_deref(), Some("mail"));
}
