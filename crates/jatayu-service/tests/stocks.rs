//! The stocks' commands, end to end against a real vault.
//!
//! Nothing here touches the network: the provider cannot be pointed anywhere
//! else in a shipped build, so what asks it is tested beside
//! `money::stocks`, against a local listener. What is here is what the
//! command layer decides: that the key never comes back out, what "Update
//! prices" says when there is none, and which changes the writes announce.

use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jatayu_service::error::CommandError;
use jatayu_service::events::{Change, EventSink, Kind, Op};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[allow(dead_code)]
mod support;

/// Distinctive enough that finding it anywhere means it leaked.
const KEY: &str = "sekrit-prices-key-9f8e7d6c-WXYZ";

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
    fn take(&self) -> Vec<(Kind, Op)> {
        std::mem::take(&mut *self.changes.lock().unwrap())
            .into_iter()
            .map(|c| (c.kind, c.op))
            .collect()
    }
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

async fn fails(svc: &Arc<Service>, name: &str, args: Value) -> CommandError {
    svc.call(Ctx::local(), name, args).await.expect_err("expected a failure")
}

#[tokio::test]
async fn the_key_is_kept_and_never_answered() {
    let (svc, _dir) = support::vault::service(None);
    let before = call(&svc, "prices_setup", json!({})).await;
    assert_eq!(before["configured"], false);

    let saved = call(&svc, "save_prices_key", json!({ "key": format!("  {KEY} ") })).await;
    assert_eq!(saved["configured"], true);
    assert_eq!(saved["keyHint"], "WXYZ");
    assert!(!saved.to_string().contains(KEY));
    let setup = call(&svc, "prices_setup", json!({})).await;
    assert!(!setup.to_string().contains(KEY));

    let long = fails(&svc, "save_prices_key", json!({ "key": "k".repeat(500) })).await;
    assert_eq!(long.code, "invalid");

    call(&svc, "clear_prices_key", json!({})).await;
    assert_eq!(call(&svc, "prices_setup", json!({})).await["configured"], false);
}

#[tokio::test]
async fn updating_prices_without_a_key_says_what_to_do() {
    let (svc, _dir) = support::vault::service(None);
    call(&svc, "save_stock", json!({ "stock": { "symbol": "aapl" } })).await;
    let error = fails(&svc, "refresh_stocks", json!({})).await;
    assert_eq!(error.code, "invalid");
    assert!(error.message.contains("key"), "{}", error.message);
}

#[tokio::test]
async fn a_stock_is_added_and_removed_and_each_is_announced() {
    let (svc, _dir) = support::vault::service(None);
    let heard = Arc::new(Collector::default());
    svc.set_events(heard.clone());

    let saved = call(&svc, "save_stock", json!({ "stock": { "symbol": " aapl " } })).await;
    assert_eq!(saved["symbol"], "AAPL");
    assert_eq!(heard.take(), vec![(Kind::Stock, Op::Updated)]);
    let list = call(&svc, "stocks", json!({})).await;
    assert_eq!(list["stocks"].as_array().unwrap().len(), 1);

    call(&svc, "delete_stock", json!({ "id": saved["id"] })).await;
    assert_eq!(heard.take(), vec![(Kind::Stock, Op::Deleted)]);
    let list = call(&svc, "stocks", json!({})).await;
    assert!(list["stocks"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn a_search_for_nothing_asks_nobody_and_a_long_one_is_refused() {
    let (svc, _dir) = support::vault::service(None);
    assert_eq!(call(&svc, "search_symbols", json!({ "query": "  " })).await, json!([]));
    let error = fails(&svc, "search_symbols", json!({ "query": "a".repeat(200) })).await;
    assert_eq!(error.code, "invalid");
}
