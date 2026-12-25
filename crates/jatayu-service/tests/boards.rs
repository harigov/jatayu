//! The commands for the pages of cards: reading them, saving an arranged
//! page, keeping an omitted `introduced` list, refusing a repeated card id,
//! resetting a page to its default, the `board` change each write raises, and
//! the assistant naming the tracker a card is about. And the custom cards': what
//! is written is kept and what is drawn is clean, and a delete takes one off the
//! pages.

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

#[tokio::test]
async fn the_assistant_puts_a_chart_about_a_tracker_it_names_and_not_one_that_is_not_there() {
    let (svc, _dir) = service();
    let made = call(
        &svc,
        "run_tool",
        json!({ "name": "create_tracker", "arguments": { "name": "Weight", "kind": "amount" } }),
    )
    .await;
    let id = made["id"].as_str().expect("the new tracker's id").to_string();

    // By its name, in whatever case: stored as the tracker's id, which is
    // what the card draws from.
    let added = call(
        &svc,
        "run_tool",
        json!({ "name": "arrange_board", "arguments": {
            "board": "overview", "action": "add", "card": "trackerChart", "subject": "weight"
        } }),
    )
    .await;
    assert_eq!(added["ok"], true);
    let boards = call(&svc, "boards", json!({})).await;
    let chart = boards["overview"]["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["type"] == "trackerChart")
        .expect("the chart was added");
    assert_eq!(chart["subject"], id.as_str());

    let e = svc
        .call(
            Ctx::local(),
            "run_tool",
            json!({ "name": "arrange_board", "arguments": {
                "board": "overview", "action": "add", "card": "habitHeatmap", "subject": "Steps"
            } }),
        )
        .await
        .unwrap_err();
    assert!(e.message.contains("no tracker is called"), "{}", e.message);
}

const HOSTILE: &str =
    "<style>p { margin: 0 }</style><p onclick=\"x()\">Be here.</p><script>x()</script>";

async fn a_custom_card(svc: &Arc<Service>, name: &str, html: &str) -> Value {
    call(svc, "save_custom_card", json!({ "name": name, "html": html, "heading": false })).await
}

/// What was written comes back to be edited; what is drawn has been through the
/// allow-list, each time it is read.
#[tokio::test]
async fn a_custom_card_is_kept_as_written_and_drawn_clean() {
    let (svc, _dir) = service();
    let made = a_custom_card(&svc, " Morning quote ", HOSTILE).await;
    assert_eq!(made["card"]["name"], "Morning quote");
    assert_eq!(made["card"]["html"], HOSTILE);
    assert_eq!(made["body"], "<p>Be here.</p>");
    assert_eq!(made["style"], "p { margin: 0 }");

    let id = made["card"]["id"].clone();
    let changed = call(
        &svc,
        "save_custom_card",
        json!({ "id": id, "name": "Quote", "html": "<b>Now</b>", "heading": true }),
    )
    .await;
    assert_eq!(changed["card"]["id"], id);
    assert_eq!(changed["card"]["createdAt"], made["card"]["createdAt"]);

    let cards = call(&svc, "custom_cards", json!({})).await;
    assert_eq!(cards, json!([changed]));

    let tried = call(&svc, "draw_custom_card", json!({ "html": HOSTILE })).await;
    assert_eq!(tried["body"], "<p>Be here.</p>");
    assert_eq!(tried["problems"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_custom_card_with_no_name_is_refused_as_invalid() {
    let (svc, _dir) = service();
    let e = svc
        .call(
            Ctx::local(),
            "save_custom_card",
            json!({ "name": " ", "html": "", "heading": false }),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, codes::INVALID);
}

/// Off the page it was on, and back from Recently deleted on none.
#[tokio::test]
async fn deleting_a_custom_card_takes_it_off_the_pages() {
    let (svc, _dir) = service();
    let made = a_custom_card(&svc, "Quote", "<p>a</p>").await;
    let id = made["card"]["id"].clone();
    let mut placed = card("custom:1", "custom");
    placed["subject"] = id.clone();
    call(
        &svc,
        "save_board",
        json!({ "board": "mail", "cards": [placed, card("mailCounts:1", "mailCounts")] }),
    )
    .await;

    let sink = Arc::new(Collector::default());
    svc.set_events(sink.clone());
    call(&svc, "delete_custom_card", json!({ "id": id })).await;
    let changes = sink.take();
    assert!(
        changes.iter().any(|c| c.kind == Kind::CustomCard && c.op == Op::Deleted),
        "{changes:?}"
    );

    assert_eq!(call(&svc, "custom_cards", json!({})).await, json!([]));
    let boards = call(&svc, "boards", json!({})).await;
    let left: Vec<&str> = boards["mail"]["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap())
        .collect();
    assert_eq!(left, ["mailCounts"]);

    let trash = call(&svc, "list_trash", json!({})).await;
    assert_eq!(trash[0]["kind"], "customCard");
    assert_eq!(trash[0]["title"], "Quote");
    call(&svc, "restore_trash", json!({ "id": trash[0]["id"] })).await;
    let back = call(&svc, "custom_cards", json!({})).await;
    assert_eq!(back[0]["card"], made["card"]);
}

/// Made and placed by the assistant in one call, and announced once as a change
/// to a custom card, which is what makes a window read the pages again too.
#[tokio::test]
async fn the_assistant_makes_a_custom_card_and_puts_it_on_a_page() {
    let (svc, _dir) = service();
    let sink = Arc::new(Collector::default());
    svc.set_events(sink.clone());
    let made = call(
        &svc,
        "run_tool",
        json!({ "name": "save_custom_card", "arguments": {
            "name": "Quote of the day", "html": "<p>Be here.</p>", "board": "health", "place": "top"
        } }),
    )
    .await;
    assert_eq!(made["on"], json!(["Health's overview"]));
    let changes = sink.take();
    assert!(changes.iter().any(|c| c.kind == Kind::CustomCard), "{changes:?}");

    let boards = call(&svc, "boards", json!({})).await;
    assert_eq!(boards["health"]["cards"][0]["type"], "custom");
    assert_eq!(boards["health"]["cards"][0]["subject"], made["id"]);
}
