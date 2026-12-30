//! Practice, end to end through the dispatcher: a topic and its cards, a card
//! from kept to stuck, a round of questions, a case that keeps its answers to
//! itself until it is marked, and one question each to a fake Medium model on
//! loopback.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::PracticeItemId;
use jatayu_core::practice::{
    CardOffer, CaseFact, CaseMode, Counterpart, GapPart, GapQuestion, PracticeBody, PracticeCase,
    PracticeContent, PracticeGaps, PracticeItem, PracticeOrigin, PracticePhase, PracticeQuestion,
    PracticeSet, Rung, SetFrom, SetLine, SetPart, SetStage,
};
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jatayu_service::error::CommandError;
use jiff::Timestamp;
use serde_json::{Value, json};

const TODAY: &str = "2026-12-22";
/// Long enough after [`TODAY`] for anything answered then to be due again.
const LATER: &str = "2027-06-01";

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

async fn refused(svc: &Arc<Service>, name: &str, args: Value) -> CommandError {
    svc.call(Ctx::local(), name, args).await.expect_err(name)
}

async fn keep(svc: &Arc<Service>, statement: &str, topic: &Value) -> Value {
    call(svc, "keep_practice_card", json!({ "statement": statement, "topicId": topic })).await
}

async fn save_topic(svc: &Arc<Service>, name: &str) -> Value {
    let mut topic = call(svc, "new_practice_topic", json!({})).await;
    topic["name"] = json!(name);
    call(svc, "save_practice_topic", json!({ "topic": topic })).await
}

async fn item(svc: &Arc<Service>, id: &Value) -> Value {
    call(svc, "practice_item", json!({ "id": id })).await
}

async fn rows(svc: &Arc<Service>, topic: &Value) -> Vec<Value> {
    let rows = call(svc, "list_practice_items", json!({ "topicId": topic })).await;
    rows.as_array().unwrap().clone()
}

async fn session(svc: &Arc<Service>, today: &str) -> Vec<Value> {
    let cards = call(svc, "practice_session", json!({ "today": today })).await;
    cards.as_array().unwrap().clone()
}

async fn answer(svc: &Arc<Service>, id: &Value, grade: &str) -> Value {
    call(
        svc,
        "answer_practice_card",
        json!({ "id": id, "rung": "explain", "grade": grade, "said": "so", "today": TODAY }),
    )
    .await
}

/// Put an item straight into the vault, as the background pass would have left
/// it: nothing here runs that pass.
fn seed(svc: &Service, body: PracticeBody) -> PracticeItemId {
    let item = PracticeItem::new(None, PracticeOrigin::Prepared, body, Timestamp::now());
    svc.get().unwrap().add_practice_item(&item).unwrap();
    item.id
}

fn decision() -> PracticeCase {
    let fact = |label: &str, body: &str| CaseFact {
        label: label.into(),
        body: PracticeContent::text(body),
        revealed: false,
    };
    let mut case = PracticeCase::new(CaseMode::Decide, "selling");
    case.title = "The offer".into();
    case.brief = PracticeContent::text("Somebody wants to buy the company.");
    case.facts =
        vec![fact("money left", "Nine months."), fact("SECRET-LABEL", "SECRET-OTHER-FACT")];
    case.guide = PracticeContent::text("SECRET-GUIDE");
    case.judged_on = vec!["Asks before deciding".into()];
    case.phase = PracticePhase::Ready;
    case
}

fn talk() -> PracticeCase {
    let mut case = decision();
    case.mode = CaseMode::Talk;
    case.facts.clear();
    case.counterpart = Some(Counterpart {
        name: "Sam".into(),
        who: "An engineer".into(),
        wants: "SECRET-WANTS".into(),
        hides: "SECRET-HIDES".into(),
    });
    case
}

fn keeps_its_secrets(shown: &Value) {
    let text = shown.to_string();
    assert!(!text.contains("SECRET"), "{text}");
}

// ---- a model ---------------------------------------------------------------

/// A Medium model on loopback that answers what it is asked by what it is
/// told it is doing. A quick question may take more than one request, so the
/// answer goes by the request and not by their order.
async fn fake_model(play: Value, check: Value) -> (String, tokio::sync::watch::Sender<bool>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                r = listener.accept() => r,
                _ = stopped.changed() => break,
            };
            let Ok((mut socket, _)) = accepted else { break };
            let (play, check) = (play.clone(), check.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = vec![0u8; 64 * 1024];
                let request = loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    let Some(head_end) = text.find("\r\n\r\n") else { continue };
                    let length = text[..head_end]
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if buf.len() >= head_end + 4 + length {
                        break String::from_utf8_lossy(&buf[head_end + 4..]).into_owned();
                    }
                };
                let arguments =
                    if request.contains("answered a question from memory") { check } else { play };
                let reply = json!({
                    "id": "chatcmpl-test",
                    "object": "chat.completion",
                    "created": 0,
                    "model": "scripted",
                    "choices": [{
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": null,
                            "tool_calls": [{
                                "id": "call_1",
                                "type": "function",
                                "function": {
                                    "name": "submit",
                                    "arguments": arguments.to_string(),
                                },
                            }],
                        },
                        "finish_reason": "tool_calls",
                    }],
                    "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 },
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });
    (format!("http://127.0.0.1:{port}/v1"), stop)
}

fn use_model(svc: &Service, endpoint: &str) {
    let mut models = jatayu_core::llm::ModelSettings::default();
    models.medium.connection.base_url = Some(endpoint.to_string());
    models.medium.model.model = "scripted".into();
    svc.get().unwrap().save_model_settings(&models).unwrap();
}

// ---- tests -----------------------------------------------------------------

#[tokio::test]
async fn an_empty_vault_has_an_empty_page() {
    let (svc, _dir) = support::vault::service(None);
    let home = call(&svc, "practice_home", json!({ "today": TODAY })).await;
    assert_eq!(home["session"]["cards"], 0);
    assert_eq!(home["open"], json!([]));
    assert_eq!(home["topics"], json!([]));
    assert_eq!(home["unsorted"]["cards"], 0);
    assert!(session(&svc, TODAY).await.is_empty());
}

#[tokio::test]
async fn a_topic_is_saved_renamed_and_deleted_with_what_is_in_it() {
    let (svc, _dir) = support::vault::service(None);
    let mut topic = save_topic(&svc, "Rust").await;
    topic["name"] = json!("Rust async");
    call(&svc, "save_practice_topic", json!({ "topic": topic })).await;
    let topics = call(&svc, "list_practice_topics", json!({})).await;
    assert_eq!(topics.as_array().unwrap().len(), 1);
    assert_eq!(topics[0]["name"], "Rust async");

    let card = keep(&svc, "A dropped future runs its destructors.", &topic["id"]).await;
    assert_eq!(rows(&svc, &topic["id"]).await.len(), 1);
    call(&svc, "delete_practice_topic", json!({ "id": topic["id"] })).await;
    assert_eq!(call(&svc, "list_practice_topics", json!({})).await, json!([]));
    let gone = refused(&svc, "practice_item", json!({ "id": card["id"] })).await;
    assert_eq!(gone.code, "not_found");
}

#[tokio::test]
async fn a_card_is_kept_asked_answered_and_comes_back_later() {
    let (svc, _dir) = support::vault::service(None);
    let card = keep(&svc, "A dropped future runs its destructors.", &Value::Null).await;
    assert_eq!(card["work"], "prepare");
    let asked = session(&svc, TODAY).await;
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["item"]["id"], card["id"]);
    let question = asked[0]["question"]["ask"]["text"].as_str().unwrap();
    assert!(question.contains("In your own words"), "{question}");

    let answered = answer(&svc, &card["id"], "gotIt").await;
    assert_eq!(answered["body"]["log"][0]["grade"], "gotIt");
    assert!(session(&svc, TODAY).await.is_empty(), "not again today");
    assert_eq!(session(&svc, LATER).await.len(), 1);
}

#[tokio::test]
async fn a_card_missed_four_times_is_stuck_until_it_is_split_or_started_again() {
    let (svc, _dir) = support::vault::service(None);
    let split = keep(&svc, "Two things at once.", &Value::Null).await;
    let rewritten = keep(&svc, "Something badly put.", &Value::Null).await;
    for card in [&split, &rewritten] {
        for _ in 0..3 {
            assert_eq!(answer(&svc, &card["id"], "missed").await["body"]["state"], "learning");
        }
        assert_eq!(answer(&svc, &card["id"], "missed").await["body"]["state"], "stuck");
    }
    assert!(session(&svc, LATER).await.is_empty());
    let home = call(&svc, "practice_home", json!({ "today": TODAY })).await;
    assert_eq!(home["unsorted"]["stuck"], 2);

    call(
        &svc,
        "split_practice_card",
        json!({ "id": split["id"], "statements": ["One thing.", "The other."] }),
    )
    .await;
    let gone = refused(&svc, "practice_item", json!({ "id": split["id"] })).await;
    assert_eq!(gone.code, "not_found");

    let afresh = call(
        &svc,
        "save_practice_card",
        json!({
            "id": rewritten["id"], "statement": "Put better.", "questions": [], "restart": true,
        }),
    )
    .await;
    assert_eq!(afresh["body"]["state"], "learning");
    assert_eq!(afresh["body"]["misses"], 0);
    assert_eq!(afresh["body"]["log"], json!([]));
    assert!(afresh["body"]["memory"].is_null());
    assert_eq!(rows(&svc, &Value::Null).await.len(), 3);
}

#[tokio::test]
async fn cards_are_moved_and_retired() {
    let (svc, _dir) = support::vault::service(None);
    let topic = save_topic(&svc, "Vocabulary").await;
    let card = keep(&svc, "Laconic: using few words.", &Value::Null).await;
    call(&svc, "move_practice_items", json!({ "ids": [card["id"]], "topicId": topic["id"] })).await;
    assert!(rows(&svc, &Value::Null).await.is_empty());
    assert_eq!(rows(&svc, &topic["id"]).await.len(), 1);

    call(&svc, "set_practice_card_state", json!({ "ids": [card["id"]], "state": "retired" })).await;
    assert!(session(&svc, TODAY).await.is_empty());
    let home = call(&svc, "practice_home", json!({ "today": TODAY })).await;
    assert_eq!(home["topics"][0]["counts"]["cards"], 0);
    let stuck = json!({ "ids": [card["id"]], "state": "stuck" });
    assert_eq!(refused(&svc, "set_practice_card_state", stuck).await.code, "invalid");
}

#[tokio::test]
async fn a_case_shows_nothing_it_holds_back_until_it_is_marked() {
    let (endpoint, _stop) =
        fake_model(json!({ "facts": [0], "reply": "" }), json!({ "grade": "missed" })).await;
    let (svc, _dir) = support::vault::service(None);
    use_model(&svc, &endpoint);
    let id = json!(seed(&svc, PracticeBody::Case(decision())));
    let other = json!(seed(&svc, PracticeBody::Case(talk())));
    keeps_its_secrets(&item(&svc, &id).await);
    keeps_its_secrets(&item(&svc, &other).await);
    keeps_its_secrets(&call(&svc, "practice_home", json!({ "today": TODAY })).await);
    keeps_its_secrets(&json!(rows(&svc, &Value::Null).await));

    let said =
        call(&svc, "say_in_practice_case", json!({ "id": id, "text": "What's the runway?" })).await;
    keeps_its_secrets(&said);
    assert_eq!(said["body"]["phase"], "open");
    assert_eq!(said["body"]["turns"][1]["facts"], json!([0]));
    assert_eq!(said["body"]["facts"][0]["body"]["text"], "Nine months.");

    let finished =
        call(&svc, "finish_practice_case", json!({ "id": id, "answer": "Decline." })).await;
    keeps_its_secrets(&finished);
    assert_eq!(
        (&finished["body"]["phase"], &finished["work"]),
        (&json!("marking"), &json!("mark"))
    );

    let marked = call(&svc, "mark_practice_case_yourself", json!({ "id": id })).await;
    assert_eq!(marked["body"]["phase"], "done");
    assert_eq!(marked["body"]["guide"]["text"], "SECRET-GUIDE");
    assert_eq!(marked["body"]["result"]["bySelf"], true);
    assert!(marked["work"].is_null());
    let settled = call(
        &svc,
        "set_practice_mark",
        json!({ "id": id, "mark": 0, "shown": "shown", "struck": true }),
    )
    .await;
    assert_eq!(settled["body"]["result"]["marks"][0]["shown"], "shown");
    assert_eq!(settled["body"]["result"]["marks"][0]["struck"], true);

    let again = call(&svc, "try_practice_case_again", json!({ "id": id })).await;
    keeps_its_secrets(&again);
    assert_eq!(again["body"]["phase"], "ready");
    assert_eq!(again["body"]["turns"], json!([]));
}

/// A case out of a book is somebody else's words the second time as well, and
/// so is a card it gives rise to.
#[tokio::test]
async fn what_comes_of_an_imported_case_is_still_imported() {
    let (svc, _dir) = support::vault::service(None);
    let mut case = decision();
    case.finish("Decline.").unwrap();
    case.mark_by_self(Timestamp::now()).unwrap();
    let origin = PracticeOrigin::Imported { from: "A book".into() };
    let mut book = PracticeItem::new(None, origin, PracticeBody::Case(case), Timestamp::now());
    book.offers =
        vec![CardOffer { statement: "Cash is time.".into(), question: None, taken: false }];
    svc.get().unwrap().add_practice_item(&book).unwrap();

    let imported = json!({ "type": "imported", "from": "A book" });
    let again = call(&svc, "try_practice_case_again", json!({ "id": book.id })).await;
    assert_eq!(again["origin"], imported);
    call(&svc, "take_practice_offers", json!({ "id": book.id, "offers": [0] })).await;
    let card = rows(&svc, &Value::Null).await;
    let card = card.iter().find(|row| row["kind"] == "card").unwrap();
    assert_eq!(item(&svc, &card["id"]).await["origin"], imported);
}

#[tokio::test]
async fn saving_a_card_leaves_the_questions_nobody_edited() {
    let (svc, _dir) = support::vault::service(None);
    let question = json!({
        "rung": "recall",
        "ask": { "text": "What is cash?" },
        "answer": { "text": "Time." },
    });
    let kept = call(
        &svc,
        "keep_practice_card",
        json!({ "topicId": null, "statement": "Cash is time.", "question": question }),
    )
    .await;
    let save = |statement: &str, questions: Value| {
        json!({
            "id": kept["id"], "topicId": null, "statement": statement,
            "questions": questions, "restart": false,
        })
    };
    let saved = call(&svc, "save_practice_card", save("Cash buys time.", Value::Null)).await;
    assert_eq!(saved["body"]["statement"], "Cash buys time.");
    assert_eq!(saved["body"]["questions"][0]["ask"]["text"], "What is cash?");
    let saved = call(&svc, "save_practice_card", save("Cash buys time.", json!([]))).await;
    assert_eq!(saved["body"]["questions"], json!([]));
}

#[tokio::test]
async fn an_answer_is_checked_and_nothing_is_written() {
    let (endpoint, _stop) = fake_model(
        json!({ "reply": "Go on." }),
        json!({ "grade": "partly", "missing": "You left out when drop runs." }),
    )
    .await;
    let (svc, _dir) = support::vault::service(None);
    use_model(&svc, &endpoint);
    let card = keep(&svc, "A dropped future runs its destructors.", &Value::Null).await;
    let check =
        call(&svc, "check_practice_answer", json!({ "id": card["id"], "said": "They run." })).await;
    assert_eq!(check, json!({ "grade": "partly", "missing": "You left out when drop runs." }));
    assert_eq!(item(&svc, &card["id"]).await["body"]["log"], json!([]));

    let id = json!(seed(&svc, PracticeBody::Case(talk())));
    let said =
        call(&svc, "say_in_practice_case", json!({ "id": id, "text": "Got a minute?" })).await;
    keeps_its_secrets(&said);
    assert_eq!(said["body"]["turns"][1]["text"], "Go on.");
}

#[tokio::test]
async fn a_case_is_not_edited_as_a_card() {
    let (svc, _dir) = support::vault::service(None);
    let id = seed(&svc, PracticeBody::Case(decision()));
    let before = svc.get().unwrap().practice_item(id).unwrap();
    let error = refused(
        &svc,
        "save_practice_card",
        json!({ "id": id, "statement": "Mine now.", "questions": [] }),
    )
    .await;
    assert_eq!(error.code, "invalid");
    assert_eq!(svc.get().unwrap().practice_item(id).unwrap(), before);
}

#[tokio::test]
async fn a_round_offers_cards_and_each_is_taken_once() {
    let (svc, _dir) = support::vault::service(None);
    let mut gaps = PracticeGaps::new("Rust");
    gaps.phase = PracticePhase::Ready;
    gaps.parts = vec![GapPart {
        name: "Ownership".into(),
        questions: ["Who frees it?", "When?"]
            .map(|ask| GapQuestion {
                question: PracticeQuestion {
                    rung: Rung::Recall,
                    ask: PracticeContent::text(ask),
                    answer: PracticeContent::text("The owner."),
                    mistakes: Vec::new(),
                },
                statement: format!("What to learn: {ask}"),
                said: String::new(),
                grade: None,
            })
            .to_vec(),
    }];
    let id = json!(seed(&svc, PracticeBody::Gaps(gaps)));
    let mut round = Value::Null;
    for question in 0..2 {
        round = call(
            &svc,
            "answer_practice_gap",
            json!({ "id": id, "part": 0, "question": question, "grade": "missed" }),
        )
        .await;
    }
    assert_eq!(round["body"]["phase"], "done");
    assert_eq!(round["offers"].as_array().unwrap().len(), 2);

    for _ in 0..2 {
        let round = call(&svc, "take_practice_offers", json!({ "id": id, "offers": [0] })).await;
        assert_eq!(round["offers"][0]["taken"], true);
    }
    let rows = rows(&svc, &Value::Null).await;
    let cards: Vec<&Value> = rows.iter().filter(|r| r["kind"] == "card").collect();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0]["state"], "waiting");
}

#[tokio::test]
async fn cards_another_program_wrote_are_brought_in() {
    let (svc, _dir) = support::vault::service(None);
    let text = r#"[{ "ask": "What is the capital of France?", "answer": "Paris." }]"#;
    let brought = call(&svc, "import_practice_text", json!({ "text": text })).await;
    assert_eq!(brought, json!({ "cards": 1, "cases": 0 }));
    assert_eq!(rows(&svc, &Value::Null).await.len(), 1);

    for nonsense in ["not a file", "{}"] {
        let error = refused(&svc, "import_practice_text", json!({ "text": nonsense })).await;
        assert_eq!(error.code, "invalid", "{nonsense}");
    }
    assert_eq!(rows(&svc, &Value::Null).await.len(), 1);
}

/// Wait for a deck that is being brought in.
async fn deck(svc: &Arc<Service>, args: Value) -> Value {
    let job = call(svc, "add_practice_deck", args).await;
    for _ in 0..2_000 {
        let at = call(svc, "practice_deck_progress", json!({ "job": job })).await;
        if at["stage"] == "done" || at["stage"] == "failed" {
            return at;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("it never finished");
}

#[tokio::test]
async fn a_pasted_list_is_shown_added_asked_as_it_is_and_taken_out_again() {
    let (svc, _dir) = support::vault::service(None);
    let source = json!({ "text": "hola\thello\nadiós\tgoodbye\n" });
    let shown = call(&svc, "preview_practice_deck", json!({ "source": source })).await;
    assert_eq!((&shown["kind"], &shown["cards"]), (&json!("table"), &json!(2)), "{shown}");
    assert_eq!(shown["sample"][0]["front"], "hola");
    assert_eq!(shown["again"], Value::Null);
    let pace = json!({ "newADay": 10, "mostADay": 100 });
    let args = json!({ "source": source, "name": "Spanish", "pace": pace, "flip": true });
    let at = deck(&svc, args).await;
    assert_eq!(at["added"]["added"], 2, "{at}");

    let topic = &at["added"]["topicId"];
    let topics = call(&svc, "list_practice_topics", json!({})).await;
    assert_eq!(topics[0]["pace"], pace);
    let asked = session(&svc, TODAY).await;
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0]["question"]["ask"]["text"], "hola");
    assert_eq!(asked[0]["question"]["answer"]["text"], "hello");
    assert_eq!(asked[0]["flip"], true);
    let days = asked[0]["days"].as_array().unwrap();
    assert!(days.len() == 3 && days[0] == 1 && days[2].as_u64() >= days[1].as_u64(), "{days:?}");

    // Bringing it again into the topic says so, and adds nothing.
    let again = json!({ "source": source, "topicId": topic });
    let shown = call(&svc, "preview_practice_deck", again).await;
    assert_eq!(shown["again"], json!({ "fresh": 0, "changed": 0, "same": 2 }));

    let args = json!({ "batch": at["added"]["batch"], "undo": true });
    assert_eq!(call(&svc, "remove_practice_batch", args).await, 2);
    assert!(session(&svc, TODAY).await.is_empty());
    assert_eq!(call(&svc, "list_practice_topics", json!({})).await, json!([]));
}

#[tokio::test]
async fn an_answer_is_taken_back() {
    let (svc, _dir) = support::vault::service(None);
    let card = keep(&svc, "A dropped future runs its destructors.", &Value::Null).await;
    let back = json!({ "id": card["id"], "memory": null, "misses": 0, "state": "learning" });
    assert_eq!(refused(&svc, "undo_practice_answer", back.clone()).await.code, "invalid");
    answer(&svc, &card["id"], "missed").await;
    assert!(session(&svc, TODAY).await.is_empty());
    let undone = call(&svc, "undo_practice_answer", back).await;
    assert_eq!(undone["body"]["log"], json!([]));
    assert_eq!(session(&svc, TODAY).await.len(), 1);
}

#[tokio::test]
async fn a_set_is_planned_changed_written_and_added_once() {
    let (svc, _dir) = support::vault::service(None);
    for bad in [json!({ "about": "  " }), json!({ "about": "poker", "wanted": 4 })] {
        assert_eq!(refused(&svc, "new_practice_set", bad.clone()).await.code, "invalid", "{bad}");
    }
    let set = call(&svc, "new_practice_set", json!({ "about": "poker", "wanted": 40 })).await;
    assert_eq!((&set["body"]["stage"], &set["work"]), (&json!("plan"), &json!("prepare")));
    let id = &set["id"];
    let early = refused(&svc, "write_practice_set", json!({ "id": id })).await;
    assert_eq!(early.code, "invalid", "there is no plan yet");
    let home = call(&svc, "practice_home", json!({ "today": TODAY })).await;
    assert_eq!(
        (&home["open"][0]["kind"], &home["open"][0]["stage"]),
        (&json!("set"), &json!("plan"))
    );

    // As the background pass leaves it.
    let set = PracticeSet {
        title: "Poker".into(),
        stage: SetStage::Planned,
        parts: vec![SetPart {
            name: "Odds".into(),
            lines: vec![SetLine { text: "Nine outs are 35%.".into(), ..SetLine::default() }],
            ..SetPart::default()
        }],
        ..PracticeSet::new("poker", SetFrom::Nothing)
    };
    let id = json!(seed(&svc, PracticeBody::Set(set)));
    let parts = json!([{ "name": "Odds", "lines": [
        { "text": "Nine outs are 35%." }, { "text": "Four outs are 17%." }, { "text": " " },
    ] }]);
    let plan = json!({ "id": id, "title": "Poker odds", "parts": parts });
    let changed = call(&svc, "save_practice_plan", plan.clone()).await;
    let lines = changed["body"]["parts"][0]["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2, "an empty line is no card");
    assert!(lines[0]["theirs"].is_null() && lines[1]["theirs"] == true, "{lines:?}");
    let going = call(&svc, "write_practice_set", json!({ "id": id })).await;
    assert_eq!((&going["body"]["stage"], &going["work"]), (&json!("write"), &json!("prepare")));
    assert_eq!(refused(&svc, "save_practice_plan", plan).await.code, "invalid");
    assert_eq!(refused(&svc, "add_practice_set", json!({ "id": id })).await.code, "invalid");
    // Nothing of it can be asked before it is added.
    assert!(session(&svc, TODAY).await.is_empty());
}
