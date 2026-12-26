//! What Jatayu has learned, through the commands: its switch, the person's own
//! lines, striking a lesson out and bringing it back, undoing, and forgetting.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::LessonId;
use jatayu_core::learning::{Change, Learnable, Lesson, LessonChange, Rewrite};
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jiff::Timestamp;
use serde_json::{Value, json};

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Two new lines in force for the day's plan, as version `told`.
fn seed(svc: &Service, texts: [&str; 2]) {
    let now = Timestamp::now();
    let vault = svc.get().unwrap();
    vault
        .change_learned(Learnable::DayPlan, |learned| {
            let new: Vec<Lesson> = texts
                .into_iter()
                .map(|text| Lesson {
                    id: LessonId::new(),
                    text: text.into(),
                    why: "You moved them.".into(),
                    since: now,
                    cases: Vec::new(),
                    from: Vec::new(),
                })
                .collect();
            let changes = new
                .iter()
                .map(|line| LessonChange {
                    kind: Change::New,
                    before: Vec::new(),
                    after: Some(line.clone()),
                    said: line.text.clone(),
                    why: line.why.clone(),
                    undone_at: None,
                })
                .collect();
            let mut lines = learned.lines.clone();
            lines.extend(new);
            learned.offer(Rewrite { lines, changes, same: 0 }, None, now);
            assert!(learned.tell(now, now));
            Ok(())
        })
        .unwrap();
}

/// The words of a list of lines on the page.
fn texts(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|l| l["text"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn every_prompt_is_answered_and_switched() {
    let (svc, _dir) = support::vault::service(None);
    let all = call(&svc, "learned", json!({})).await;
    let prompts: Vec<&str> =
        all.as_array().unwrap().iter().map(|v| v["prompt"].as_str().unwrap()).collect();
    assert_eq!(prompts, Learnable::ALL.map(Learnable::as_str));

    let off = call(&svc, "switch_learning", json!({ "prompt": "weekPlan", "on": false })).await;
    assert_eq!(off["on"], false);
    let on = call(&svc, "switch_learning", json!({ "prompt": "weekPlan", "on": true })).await;
    assert_eq!(on["on"], true);
    let unknown = json!({ "prompt": "cooking", "on": true });
    assert!(svc.call(Ctx::local(), "switch_learning", unknown).await.is_err());
}

#[tokio::test]
async fn a_line_of_theirs_is_added_changed_and_removed() {
    let (svc, _dir) = support::vault::service(None);
    let added = json!({ "prompt": "dayPlan", "text": "Keep Friday afternoons clear" });
    let view = call(&svc, "save_own_line", added).await;
    assert_eq!(texts(&view["own"]), ["Keep Friday afternoons clear"]);
    let id = view["own"][0]["id"].clone();
    let changed = json!({ "prompt": "dayPlan", "id": id, "text": "Keep Fridays clear" });
    let view = call(&svc, "save_own_line", changed).await;
    assert_eq!(texts(&view["own"]), ["Keep Fridays clear"]);
    let view = call(&svc, "remove_own_line", json!({ "prompt": "dayPlan", "id": id })).await;
    assert!(texts(&view["own"]).is_empty());
}

#[tokio::test]
async fn a_lesson_is_struck_out_brought_back_and_undone() {
    let (svc, _dir) = support::vault::service(None);
    seed(&svc, ["Focus in the morning", "Short sessions"]);
    let all = call(&svc, "learned", json!({})).await;
    let day = all.as_array().unwrap().iter().find(|v| v["prompt"] == "dayPlan").unwrap();
    let id = day["lines"][0]["id"].clone();

    let line = json!({ "prompt": "dayPlan", "id": id });
    let view = call(&svc, "strike_lesson", line.clone()).await;
    assert_eq!(texts(&view["lines"]), ["Short sessions"]);
    assert_eq!(texts(&view["struck"]), ["Focus in the morning"]);
    let view = call(&svc, "unstrike_lesson", line).await;
    assert_eq!(texts(&view["lines"]), ["Short sessions", "Focus in the morning"]);

    // One change of a version, counted from 0.
    seed(&svc, ["Nothing after six", "Lunch at one"]);
    let one = json!({ "prompt": "dayPlan", "version": 2, "change": 1 });
    let view = call(&svc, "undo_lesson", one).await;
    assert!(!texts(&view["lines"]).contains(&"Lunch at one"));
    assert!(texts(&view["lines"]).contains(&"Nothing after six"));
    // And then the rest of it.
    let view = call(&svc, "undo_lesson", json!({ "prompt": "dayPlan", "version": 2 })).await;
    assert_eq!(texts(&view["lines"]), ["Short sessions", "Focus in the morning"]);
}

#[tokio::test]
async fn forgetting_keeps_their_own_lines() {
    let (svc, _dir) = support::vault::service(None);
    seed(&svc, ["Focus in the morning", "Short sessions"]);
    let added = json!({ "prompt": "dayPlan", "text": "Keep Fridays clear" });
    call(&svc, "save_own_line", added).await;
    let view = call(&svc, "forget_learned", json!({ "prompt": "dayPlan" })).await;
    assert!(texts(&view["lines"]).is_empty());
    assert!(view["versions"].as_array().unwrap().is_empty());
    assert_eq!(texts(&view["own"]), ["Keep Fridays clear"]);
}

#[tokio::test]
async fn a_lesson_put_in_their_words_is_theirs() {
    let (svc, _dir) = support::vault::service(None);
    seed(&svc, ["Focus in the morning", "Short sessions"]);
    let all = call(&svc, "learned", json!({})).await;
    let day = all.as_array().unwrap().iter().find(|v| v["prompt"] == "dayPlan").unwrap();
    let id = day["lines"][1]["id"].clone();
    let change = json!({ "prompt": "dayPlan", "id": id, "text": "Forty minutes at most" });
    let view = call(&svc, "change_lesson", change).await;
    assert_eq!(texts(&view["lines"]), ["Focus in the morning"]);
    assert_eq!(texts(&view["own"]), ["Forty minutes at most"]);
}
