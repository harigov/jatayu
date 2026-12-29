//! Choosing a search engine, end to end against a real vault: whose it is to
//! choose, that a key goes in and never comes out, and what is announced.
//! What an engine is asked and how its answers are read are the core's and
//! `jatayu_service::websearch`'s, and tested there.

use jatayu_service::Service;
use jatayu_service::ctx::{Caller, Ctx, Scope};
use serde_json::{Value, json};
use std::sync::Arc;

#[allow(dead_code)]
mod support;

const KEY: &str = "brave-key-nobody-should-see-wxyz";

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[tokio::test]
async fn an_engine_is_chosen_with_its_key_and_the_key_is_never_answered() {
    let (svc, _dir) = support::vault::service(None);
    let none = call(&svc, "web_search_info", json!({})).await;
    assert_eq!(none["engine"], "duckduckgo", "{none}");

    let saved = call(&svc, "save_web_search", json!({ "engine": "brave", "braveKey": KEY })).await;
    let read = call(&svc, "web_search_info", json!({})).await;
    for info in [&saved, &read] {
        assert_eq!((&info["engine"], &info["braveKeySet"]), (&json!("brave"), &json!(true)));
        assert_eq!(info["braveKeyHint"], "wxyz");
        assert_eq!(info["exaKeySet"], json!(false));
        assert!(!info.to_string().contains(KEY), "the key itself was answered: {info}");
    }

    // Choosing another leaves the key for coming back to.
    let back = call(&svc, "save_web_search", json!({ "engine": "duckduckgo" })).await;
    assert_eq!((&back["engine"], &back["braveKeySet"]), (&json!("duckduckgo"), &json!(true)));
    let gone = call(&svc, "save_web_search", json!({ "braveKey": "" })).await;
    assert_eq!(gone["braveKeySet"], json!(false));
}

#[tokio::test]
async fn an_engine_that_needs_a_key_is_refused_without_one() {
    let (svc, _dir) = support::vault::service(None);
    for args in [
        json!({ "engine": "exa" }),
        json!({ "engine": "exa", "exaKey": "  " }),
        json!({ "engine": "exa", "exaKey": "two words" }),
    ] {
        let e = svc.call(Ctx::local(), "save_web_search", args.clone()).await.expect_err("refused");
        assert_eq!(e.code, "invalid", "{args}");
    }
    assert_eq!(call(&svc, "web_search_info", json!({})).await["engine"], "duckduckgo");
}

#[tokio::test]
async fn a_client_that_may_only_search_cannot_put_its_own_key_in() {
    let (svc, _dir) = support::vault::service(None);
    let searcher = Ctx {
        caller: Caller::Device("a-script".into()),
        scopes: vec![Scope::Web],
        proved_at: None,
        request_id: None,
        window: None,
        user: None,
        device_name: None,
    };
    let mine = json!({ "engine": "brave", "braveKey": KEY });
    let e = svc.call(searcher.clone(), "save_web_search", mine).await.expect_err("refused");
    assert_eq!(e.code, "forbidden", "{e:?}");
    let info = svc.call(searcher, "web_search_info", json!({})).await.unwrap();
    assert_eq!(info["braveKeySet"], json!(false), "a refused save stores nothing: {info}");
}
