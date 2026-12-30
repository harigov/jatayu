//! Practice through the tools a model actually has: the topics, the cards and
//! what is due among them, adding cards and cases, writing down an answer, and
//! the tutor skill that uses them.

use super::support::{TODAY, call, call_err, ctx, ctx_drafting, vault};
use jatayu_assistant::tools::{self, Drafting, ToolContext};
use jatayu_core::Vault;
use jatayu_core::practice::{
    PracticeBody, PracticeItem, PracticeOrigin, PracticePhase, PracticeTopic,
};
use jatayu_core::store::practice::PracticeQuery;
use serde_json::{Value, json};

fn card(statement: &str) -> Value {
    json!({ "statement": statement })
}

fn add(vault: &Vault, topic: &str, statement: &str) -> Value {
    call(vault, "add_practice_cards", json!({ "topic": topic, "cards": [card(statement)] }))
}

fn items(vault: &Vault) -> Vec<PracticeItem> {
    vault.practice_items(&PracticeQuery::default()).unwrap()
}

fn due(vault: &Vault) -> Value {
    call(vault, "list_practice_cards", json!({ "due_only": true }))
}

#[test]
fn a_topic_is_made_once_however_its_name_is_spelled() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let first = add(&vault, "Rust async", "A future does nothing until it is polled.");
    assert_eq!(first["topic"]["created"], true, "{first}");
    assert_eq!(first["ids"].as_array().unwrap().len(), 1);

    let second = add(&vault, "  rust ASYNC ", "A waker says when to poll again.");
    assert_eq!(second["topic"]["created"], false, "{second}");
    assert_eq!(second["topic"]["id"], first["topic"]["id"]);
    // By id too, and an id that names nothing does not become a topic's name.
    let by_id = add(&vault, first["topic"]["id"].as_str().unwrap(), "Pinning keeps it in place.");
    assert_eq!(by_id["topic"]["id"], first["topic"]["id"]);
    let nowhere = jatayu_core::PracticeTopicId::new().to_string();
    let args = json!({ "topic": nowhere, "cards": [card("x")] });
    assert!(call_err(&vault, "add_practice_cards", args).contains("no topic"));
    assert_eq!(vault.practice_topics().unwrap().len(), 1);

    let topics = call(&vault, "list_practice_topics", json!({}));
    assert_eq!(topics["count"], 1, "{topics}");
    assert_eq!(topics["topics"][0]["name"], "Rust async");
    assert_eq!(topics["topics"][0]["cards"], 3);
    assert_eq!(topics["topics"][0]["origin"], "own");
    assert_eq!(topics["today"]["cards"], 2, "no more than two new ones: {topics}");

    let listed = call(&vault, "list_practice_cards", json!({ "topic": "RUST ASYNC" }));
    assert_eq!(listed["count"], 3, "{listed}");
    let row = &listed["cards"][0];
    assert_eq!(row["topic"], "Rust async");
    assert_eq!(row["state"], "learning");
    assert_eq!(row["origin"], "assistant");
    assert_eq!(row["question"]["rung"], "explain", "unprepared, it is put in their own words");
    assert!(row["question"]["answer"].as_str().unwrap().contains("polled"), "{row}");
    assert!(row.get("due").is_none(), "never asked: {row}");

    let found = call(&vault, "list_practice_cards", json!({ "search": "WAKER" }));
    assert_eq!(found["count"], 1, "{found}");
    assert!(call_err(&vault, "list_practice_cards", json!({ "topic": "Poker" })).contains("Poker"));
}

#[test]
fn a_call_with_one_bad_card_saves_nothing_and_a_long_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let args = json!({ "topic": "Music", "cards": [card("A fermata holds a note."), card(" ")] });
    let err = call_err(&vault, "add_practice_cards", args);
    assert!(err.contains("card 2"), "{err}");
    let many: Vec<Value> = (0..21).map(|n| card(&format!("card {n}"))).collect();
    let args = json!({ "topic": "Music", "cards": many });
    assert!(call_err(&vault, "add_practice_cards", args).contains("20"));
    assert!(vault.practice_topics().unwrap().is_empty() && items(&vault).is_empty());

    // A model writes `null` for what it has nothing to say about.
    let args = json!({ "cards": [{ "statement": "x", "passage": null, "questions": null }] });
    let made = call(&vault, "add_practice_cards", args);
    assert!(made["topic"].is_null(), "no topic is Unsorted: {made}");
    let topics = call(&vault, "list_practice_topics", json!({}));
    assert_eq!(topics["unsorted"]["cards"], 1, "{topics}");
}

#[test]
fn waiting_cards_are_kept_and_not_asked() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let args = json!({ "topic": "Words", "cards": [card("Sonder.")], "waiting": true });
    let made = call(&vault, "add_practice_cards", args);
    assert_eq!(made["waiting"], true);
    assert!(items(&vault)[0].work.is_none(), "nothing is written for it until it is begun");
    assert_eq!(due(&vault)["count"], 0);
    let all = call(&vault, "list_practice_cards", json!({}));
    assert_eq!(all["cards"][0]["state"], "waiting", "{all}");
    let args = json!({ "card_id": made["ids"][0], "grade": "gotIt" });
    assert!(call_err(&vault, "record_practice_answer", args).contains("not been begun"));

    add(&vault, "Words", "Petrichor.");
    assert_eq!(due(&vault)["count"], 1);
    assert!(items(&vault).iter().any(|i| i.work.is_some()), "its questions are still to write");
}

#[test]
fn an_answer_moves_when_the_card_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let id = add(&vault, "Words", "Petrichor is the smell of rain.")["ids"][0].clone();
    assert_eq!(due(&vault)["cards"][0]["id"], id);

    let args = json!({ "card_id": id, "grade": "gotIt", "said": "the smell after rain" });
    let recorded = call(&vault, "record_practice_answer", args);
    assert_eq!(recorded["action"], "recorded", "{recorded}");
    let back: jiff::civil::Date = recorded["due"].as_str().unwrap().parse().unwrap();
    assert!(back > TODAY, "{recorded}");
    assert_eq!(due(&vault)["count"], 0);
    let item = &items(&vault)[0];
    let log = &item.card().unwrap().log;
    assert_eq!((log.len(), log[0].said.as_str()), (1, "the smell after rain"));
    assert_eq!(log[0].on, TODAY);

    // On the day it comes back it is due again, and the topic says so.
    let later = ToolContext { today: back, ..ctx(&vault) };
    let topics = tools::dispatch(&later, "list_practice_topics", &json!({})).unwrap();
    assert_eq!(topics["topics"][0]["due"], 1, "{topics}");

    let args = json!({ "card_id": id, "grade": "nearly" });
    assert!(call_err(&vault, "record_practice_answer", args).contains("gotIt"));
}

#[test]
fn words_that_are_somebody_elses_are_marked_as_theirs() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let args = json!({
        "topic": "Rust",
        "cards": [card("Pin is a promise not to move.")],
        "source": "Rust for Rustaceans, chapter 8",
    });
    call(&vault, "add_practice_cards", args);
    let item = &items(&vault)[0];
    assert!(matches!(&item.origin, PracticeOrigin::Imported { from } if from.contains("Rust for")));
    let listed = call(&vault, "list_practice_cards", json!({}));
    assert_eq!(listed["cards"][0]["origin"], "web", "{listed}");
    assert_eq!(listed["cards"][0]["source"], "Rust for Rustaceans, chapter 8");

    // What the assistant noticed in a topic is its own writing, and says so.
    let mut topic: PracticeTopic = vault.practice_topics().unwrap().remove(0);
    topic.notice("Unsure what moves a value.");
    vault.save_practice_topic(&topic).unwrap();
    let topics = call(&vault, "list_practice_topics", json!({}));
    assert_eq!(topics["topics"][0]["origin"], "assistant", "{topics}");
}

#[test]
fn nobody_answers_for_them_while_working_unasked_and_new_cards_wait() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let id = add(&vault, "Words", "Petrichor.")["ids"][0].clone();
    let routine = ToolContext { unattended: true, ..ctx(&vault) };
    let follow_up = ToolContext { follow_up: true, ..ctx(&vault) };
    let dream = ctx_drafting(&vault, Drafting::default());

    let answer = json!({ "card_id": id, "grade": "gotIt" });
    let case = json!({ "mode": "decide", "title": "t", "brief": "b", "guide": "g" });
    for context in [&routine, &follow_up, &dream] {
        for (tool, args) in [("record_practice_answer", &answer), ("add_practice_case", &case)] {
            assert!(tools::dispatch(context, tool, args).is_err(), "{tool}");
        }
    }
    let new_topic = json!({ "topic": "Poker", "cards": [card("x")] });
    let no_topic = json!({ "cards": [card("x")] });
    for args in [&new_topic, &no_topic] {
        let err = tools::dispatch(&routine, "add_practice_cards", args).unwrap_err().to_string();
        assert!(err.contains("already there"), "{err}");
    }
    let there = json!({ "topic": "words", "cards": [card("Sonder.")] });
    assert!(tools::dispatch(&dream, "add_practice_cards", &there).is_err());
    assert_eq!(items(&vault).len(), 1);
    assert_eq!(vault.practice_topics().unwrap().len(), 1);

    let made = tools::dispatch(&routine, "add_practice_cards", &there).unwrap();
    assert_eq!(made["waiting"], true, "{made}");
    assert_eq!(due(&vault)["count"], 1, "only the one they had");
    assert!(items(&vault)[0].card().unwrap().log.is_empty());
}

#[test]
fn a_case_is_ready_and_no_tool_gives_away_what_it_keeps_to_itself() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let made = call(
        &vault,
        "add_practice_case",
        json!({
            "mode": "decide",
            "topic": "Decisions",
            "title": "The offer",
            "role": "The CTO",
            "brief": "Somebody wants to buy the company.",
            "facts": [{ "label": "money left", "body": "Nine zeppelins." }],
            "guide": "Ask about the airship.",
            "judged_on": ["Asks before deciding"],
        }),
    );
    let item = &items(&vault)[0];
    let case = item.case().unwrap();
    assert_eq!(case.phase, PracticePhase::Ready);
    assert_eq!(case.judged_on, ["Asks before deciding"]);
    assert_eq!(case.facts.len(), 1);
    assert!(item.unseen && item.work.is_none());

    let read = [
        made,
        call(&vault, "list_practice_topics", json!({})),
        call(&vault, "list_practice_cards", json!({})),
        call(&vault, "list_practice_cards", json!({ "search": "airship" })),
    ];
    for said in read {
        let said = said.to_string();
        assert!(!said.contains("airship.") && !said.contains("zeppelins"), "{said}");
    }
    let args = json!({ "card_id": item.id.to_string(), "grade": "gotIt" });
    assert!(call_err(&vault, "record_practice_answer", args).contains("isn’t a card"));

    // A conversation needs somebody to have it with, and nothing is made for
    // one that is refused.
    let args = json!({ "mode": "talk", "topic": "Hard talks", "title": "t", "brief": "b",
        "guide": "g", "judged_on": ["Says it plainly"] });
    assert!(call_err(&vault, "add_practice_case", args).contains("somebody"));
    // Nor is one with nothing to be judged on.
    let args = json!({ "mode": "decide", "topic": "Offers", "title": "t", "brief": "b",
        "guide": "g" });
    assert!(call_err(&vault, "add_practice_case", args).contains("judged on"));
    assert_eq!(vault.practice_topics().unwrap().len(), 1);
    assert!(matches!(items(&vault)[0].body, PracticeBody::Case(_)));
}

#[test]
fn a_lesson_of_their_own_is_judged_on_its_points() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut topic = PracticeTopic::new("Rust", jiff::Timestamp::now());
    topic.skills = vec!["Asks before deciding".into()];
    vault.save_practice_topic(&topic).unwrap();
    call(
        &vault,
        "add_practice_case",
        json!({
            "mode": "teach",
            "topic": "rust",
            "title": "Futures",
            "brief": "Ana has not met async.",
            "counterpart": { "name": "Ana", "who": "A curious beginner." },
            "guide": "Polling.",
            "judged_on": ["Says what polling is"],
        }),
    );
    assert_eq!(items(&vault)[0].case().unwrap().judged_on, ["Says what polling is"]);
}

#[test]
fn a_set_is_asked_for_once_and_waits_for_its_plan() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let args = json!({ "about": "Texas hold'em, to play well in small cash games",
        "known": "the rules", "how_many": 100 });
    let made = call(&vault, "make_practice_set", args.clone());
    let kept = items(&vault);
    assert_eq!(kept.len(), 1, "{made}");
    let set = kept[0].set().unwrap();
    assert_eq!((set.wanted, set.known.as_str(), set.straight_on), (Some(100), "the rules", false));
    assert!(kept[0].work.is_some());
    let topics = call(&vault, "list_practice_topics", json!({}));
    assert_eq!(topics["sets_under_way"].as_array().unwrap().len(), 1, "{topics}");

    for bad in [
        json!({ "about": "  " }),
        json!({ "about": "poker", "how_many": 2_000 }),
        json!({ "about": "poker", "from": "file" }),
        json!({ "about": "poker", "topic": "Nothing called this" }),
    ] {
        call_err(&vault, "make_practice_set", bad);
    }
    assert_eq!(items(&vault).len(), 1);
}
