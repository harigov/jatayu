//! What the first frozen generation has none of: one record of every kind
//! added since it was written, and one entry in Recently deleted of every
//! kind it keeps.
//!
//! `fixture_writer.rs` calls [`build`] on top of [`super::fixture::build`]
//! when it writes the 1.0 generation, and [`super::dump::dump_1_0`] reads it
//! back. Ids and times here are whatever they are when the fixture is
//! written: it is only ever read afterwards.
//!
//! Records are made with constructors, or from their JSON, so that a field
//! added later does not have to be named here.

#![allow(dead_code)]

use std::collections::BTreeSet;

use jatayu_core::agent::changes::{Before, ChangeArea, ChangeDraft};
use jatayu_core::agent::topics::MemoryTopic;
use jatayu_core::board::Boards;
use jatayu_core::board::custom::CustomCard;
use jatayu_core::going::named::PlaceName;
use jatayu_core::health::{DoseOrigin, MedStatus};
use jatayu_core::id::{DoseId, ItemId, ThreadId, TranscriptId, WorkoutId};
use jatayu_core::mail::{HomeState, Screener, TidyAction, TidyRun};
use jatayu_core::measure::{Access, Observation, Origin};
use jatayu_core::money::stocks::{DayPrice, Stock, StockPrices};
use jatayu_core::money::subscriptions::SubscriptionBook;
use jatayu_core::phonebook::PhoneBook;
use jatayu_core::practice::{
    PracticeBody, PracticeCard, PracticeItem, PracticeOrigin, PracticeTopic,
};
use jatayu_core::sitting::{SavedSession, SessionLook, SittingFrom};
use jatayu_core::trash::events::TrashedEvent;
use jatayu_core::trash::{TrashKind, Trashed};
use jatayu_core::writing::WritingAssist;
use jatayu_core::{
    BlockQuery, ConversationQuery, EventQuery, GoalQuery, ItemQuery, LogQuery, ReadingQuery,
    TaskQuery, Vault, WritingQuery,
};
use jiff::Timestamp;
use serde_json::{Value, json};

/// The id base and first timestamp of the records made only to be deleted.
const GEN_DELETED: u128 = 2_000_050;
const TS_DELETED: i64 = 1_750_000_000;

/// Add to a vault [`super::fixture::build`] has filled.
pub fn build(vault: &Vault) {
    // First: it writes every singleton `fixture::build` writes, and what
    // follows must not be written over.
    recently_deleted(vault);
    newer_kinds(vault);
}

/// The id of every record the dump lists.
fn listed(vault: &Vault) -> BTreeSet<String> {
    let rows: Vec<Value> = serde_json::from_str(&super::dump::dump(vault)).unwrap();
    rows.iter().filter_map(|row| row["id"].as_str().map(str::to_string)).collect()
}

/// Delete each of `all` that was not there `before`.
fn delete_made<T, I: ToString + Copy>(
    before: &BTreeSet<String>,
    all: jatayu_core::Result<Vec<T>>,
    id: impl Fn(&T) -> I,
    delete: impl Fn(I) -> jatayu_core::Result<()>,
) {
    for record in all.unwrap() {
        let id = id(&record);
        if !before.contains(&id.to_string()) {
            delete(id).unwrap_or_else(|e| panic!("deleting {}: {e}", id.to_string()));
        }
    }
}

/// Make one more of everything, then delete it the way the app does, so that
/// each entry in Recently deleted is the shape the app writes.
fn recently_deleted(vault: &Vault) {
    let before = listed(vault);
    super::fixture::build(vault, GEN_DELETED, TS_DELETED);
    let before = &before;
    let access = Access::everything();
    let from = Timestamp::from_second(0).unwrap();
    let to = Timestamp::from_second(4_102_444_800).unwrap();

    // An event is kept by the service, when it deletes one on its server.
    let event = vault
        .events(&EventQuery::default())
        .unwrap()
        .into_iter()
        .find(|e| !before.contains(&e.id.to_string()))
        .expect("fixture::build makes an event");
    vault
        .keep_deleted(
            event.id.to_string(),
            event.title.clone(),
            None,
            Trashed::Event(TrashedEvent { event }),
        )
        .unwrap();

    // What a source synced or a schedule made is hidden rather than kept, so
    // one workout and one dose are entered by hand first.
    vault
        .with_store_writing(|s| {
            let health = s.health().expect("health");
            let mut workout = health
                .workouts(from, to)?
                .into_iter()
                .find(|w| !before.contains(&w.id.to_string()))
                .expect("fixture::build makes a workout");
            workout.id = WorkoutId::new();
            workout.source_id = None;
            workout.external_id = String::new();
            // Never empty, and no other workout's.
            workout.key = "fixture-hand-entered-workout".into();
            workout.route = None;
            health.put_workouts(&[workout])?;
            let mut dose = health
                .doses(from, to, None)?
                .into_iter()
                .find(|d| !before.contains(&d.id.to_string()))
                .expect("fixture::build makes a dose");
            dose.id = DoseId::new();
            dose.key = String::new();
            dose.scheduled_at = None;
            dose.origin = DoseOrigin::Manual;
            health.put_doses(&[dose])
        })
        .unwrap();

    // ---- what `fixture::build` made, what hangs off something first ----
    delete_made(
        before,
        vault.readings(&access, &ReadingQuery::default()),
        |r| r.id,
        |id| vault.delete_reading(id),
    );
    delete_made(
        before,
        vault
            .routines()
            .map(|all| all.into_iter().filter(|r| !r.kind.is_owned()).collect::<Vec<_>>()),
        |r| r.id,
        |id| vault.delete_routine(id),
    );
    delete_made(
        before,
        vault.conversations(&ConversationQuery::default()),
        |c| c.id,
        |id| vault.delete_conversation(id),
    );
    delete_made(
        before,
        vault.blocks(&BlockQuery::default()),
        |b| b.id,
        |id| vault.delete_block(id),
    );
    delete_made(before, vault.tasks(&TaskQuery::default()), |t| t.id, |id| vault.delete_task(id));
    delete_made(before, vault.projects(), |p| p.id, |id| vault.delete_project(id));
    delete_made(before, vault.all_entries(), |e| e.id, |id| vault.delete_entry(id));
    delete_made(before, vault.journals(), |j| j.id, |id| vault.delete_journal(id));
    delete_made(before, vault.all_notes(), |n| n.id, |id| vault.delete_note(id));
    delete_made(before, vault.templates(), |t| t.id, |id| vault.delete_template(id));
    delete_made(
        before,
        vault.writing_assists(&WritingQuery::default()),
        |a: &WritingAssist| a.id,
        |id| vault.delete_writing_assist(id),
    );
    delete_made(before, vault.saved_skills(), |s| s.id, |id| vault.delete_skill(id));
    delete_made(before, vault.memories(), |m| m.id, |id| vault.delete_memory(id));
    delete_made(before, vault.trackers(&access), |t| t.id, |id| vault.delete_tracker(id).map(drop));
    delete_made(before, vault.goals(&GoalQuery::default()), |g| g.id, |id| vault.delete_goal(id));
    delete_made(before, vault.areas(), |a| a.id, |id| vault.delete_area(id));
    delete_made(before, vault.logs(&LogQuery::default()), |l| l.id, |id| vault.delete_log(id));
    delete_made(before, vault.items(&ItemQuery::default()), |i| i.id, |id| vault.delete_item(id));
    delete_made(before, vault.kinds(), |k| k.id, |id| vault.delete_kind(id));
    delete_made(before, vault.albums(), |a| a.album.id, |id| vault.delete_album(id));

    delete_made(
        before,
        vault.with_store(|s| s.health().expect("health").doses(from, to, None)),
        |d| d.id,
        |id| vault.delete_dose(id),
    );
    delete_made(before, vault.list_medications(), |m| m.id, |id| vault.delete_medication(id));
    delete_made(before, vault.list_allergies(), |a| a.id, |id| vault.delete_allergy(id));
    delete_made(before, vault.list_conditions(), |c| c.id, |id| vault.delete_condition(id, false));
    delete_made(before, vault.list_labs(None), |l| l.id, |id| vault.delete_lab(id));
    delete_made(before, vault.list_meals(from, to), |m| m.id, |id| vault.delete_meal(id));
    delete_made(before, vault.list_foods(""), |f| f.id, |id| vault.delete_food(id));
    delete_made(
        before,
        vault.with_store(|s| s.health().expect("health").workouts(from, to)),
        |w| w.id,
        |id| vault.delete_workout(id),
    );
    delete_made(
        before,
        vault.list_body_checkins(None, None),
        |c| c.id,
        |id| vault.delete_body_checkin(id),
    );
    delete_made(
        before,
        vault.with_store(|s| s.health().expect("health").health_entries(from, to)),
        |e| e.id,
        |id| vault.delete_health_entry(id),
    );
    delete_made(before, vault.money_rules(), |r| r.id, |id| vault.delete_money_rule(id));
    delete_made(before, vault.money_categories(), |c| c.id, |id| vault.delete_money_category(id));

    // ---- the kinds `fixture::build` does not make ----------------------
    let now = Timestamp::from_second(TS_DELETED).unwrap();
    let topic = PracticeTopic::new("Fixture deleted practice topic", now);
    vault.save_practice_topic(&topic).unwrap();
    let item = card("Fixture deleted card", now);
    vault.add_practice_item(&item).unwrap();
    vault.delete_practice_item(item.id).unwrap();
    vault.delete_practice_topic(topic.id).unwrap();
    let custom = CustomCard::new("Fixture deleted custom card", now);
    vault.save_custom_card(&custom).unwrap();
    vault.delete_custom_card(custom.id).unwrap();
    let saved = vault.save_saved_session(&saved_session("Fixture deleted session", now)).unwrap();
    vault.delete_saved_session(saved.id).unwrap();

    let kept: Vec<TrashKind> = vault.trashed().unwrap().iter().map(|s| s.kind).collect();
    let missing: Vec<&TrashKind> = TrashKind::ALL.iter().filter(|k| !kept.contains(k)).collect();
    assert!(missing.is_empty(), "nothing in Recently deleted of these kinds: {missing:?}");
}

fn card(statement: &str, now: Timestamp) -> PracticeItem {
    PracticeItem::new(
        None,
        PracticeOrigin::Written,
        PracticeBody::Card(PracticeCard::new(statement)),
        now,
    )
}

fn saved_session(name: &str, now: Timestamp) -> SavedSession {
    let mut saved = SavedSession::new(name, SessionLook::WindDown, now);
    saved.steps = serde_json::from_value(json!([
        {"what": "Fixture breathe", "how": "In for four", "seconds": 60},
        {"what": "Fixture stretch"},
    ]))
    .unwrap();
    saved
}

fn newer_kinds(vault: &Vault) {
    let now = Timestamp::from_second(TS_DELETED + 86_400).unwrap();

    // ---- cards on pages ------------------------------------------------
    let mut custom = CustomCard::new("Fixture custom card", now);
    custom.html = "<style>p { margin: 0 }</style><p>Fixture</p>".into();
    custom.heading = true;
    vault.save_custom_card(&custom).unwrap();
    let arranged: Boards = serde_json::from_value(json!({
        "overview": {
            "cards": [{"id": "brief:1", "type": "brief", "size": "medium"}],
            "introduced": ["brief"],
            "updatedAt": now,
        },
    }))
    .unwrap();
    vault
        .update_boards(|boards| {
            *boards = arranged;
            Ok(())
        })
        .unwrap();

    // ---- the names of places -------------------------------------------
    vault
        .update_place_names(|names| {
            names.call(PlaceName {
                says: "fixture place".into(),
                app: Some("Fixture app".into()),
                stands_for: "Fixture window".into(),
                since: now,
            })
        })
        .unwrap();

    // ---- sessions and practice -----------------------------------------
    let saved = vault.save_saved_session(&saved_session("Fixture session", now)).unwrap();
    vault.start_sitting(&SittingFrom::Saved { id: saved.id }, None, now).unwrap();
    let mut topic = PracticeTopic::new("Fixture practice topic", now);
    topic.aim = "To remember the fixture.".into();
    topic.skills = vec!["Recall".into()];
    vault.save_practice_topic(&topic).unwrap();
    let mut item = card("Fixture card", now);
    item.topic_id = Some(topic.id);
    vault.add_practice_item(&item).unwrap();

    // ---- money ---------------------------------------------------------
    let mut stock = Stock::new("FIXT");
    stock.currency = "USD".into();
    stock.shares = Some(1_500_000);
    let stock = vault.save_stock(&stock).unwrap();
    let mut prices = StockPrices::new(stock.id);
    prices.closes = vec![DayPrice { day: jiff::civil::date(2025, 6, 13), close: 1_234_500 }];
    vault.save_stock_prices(&prices).unwrap();
    vault.set_results_contact("fixture@example.com").unwrap();
    vault.set_prices_key("fixture-prices-key").unwrap();
    let subscriptions: SubscriptionBook = serde_json::from_value(json!({
        "marks": [{
            "key": "fixture subscription",
            "verdict": "confirmed",
            "on": "2025-06-15",
            "updatedAt": now,
        }],
        "told": ["fixture-told"],
        "primed": true,
    }))
    .unwrap();
    vault
        .with_store_writing(|s| s.money().expect("money").put_subscription_book(&subscriptions))
        .unwrap();

    // ---- the phone's contacts ------------------------------------------
    let phone_book: PhoneBook = serde_json::from_value(json!({
        "contacts": {
            "fixture-contact": {
                "item": ItemId::new(),
                "name": "Fixture Contact",
                "facts": {"phone": "+1 555 0100"},
            },
        },
        "cleared": 1,
    }))
    .unwrap();
    vault
        .with_store_writing(|s| s.library().expect("library").put_phone_book(&phone_book))
        .unwrap();

    // ---- a measured event ----------------------------------------------
    let observation: Observation = serde_json::from_value(json!({
        "origin": Origin::transcript(TranscriptId::new()),
        "at": now,
        "tz": "UTC",
        "localDate": "2025-06-15",
        "values": {"meetings.pace": {"value": 150.0, "method": "voiced.1"}},
        "context": {"language": {"type": "text", "value": "en"}},
        "projector": 1,
        "originUpdatedAt": now,
    }))
    .unwrap();
    vault.put_observation(&observation).unwrap();

    // ---- what the assistant keeps --------------------------------------
    let memory_topic = MemoryTopic::new("Fixture memory topic", None);
    vault.save_memory_topic(&memory_topic).unwrap();
    vault
        .record_change(
            None,
            ChangeDraft {
                tool: "fixture".into(),
                area: ChangeArea::Memory,
                summary: "Fixture change".into(),
                why: "To have one.".into(),
                before: vec![Before::MemoryTopic(Box::new(memory_topic))],
                created: Vec::new(),
                event: None,
            },
        )
        .unwrap();

    // ---- mail ----------------------------------------------------------
    vault
        .save_screener(&Screener {
            on: true,
            public_domains_added: vec!["example.org".into()],
            since: Some(now),
            ..Screener::default()
        })
        .unwrap();
    let home: HomeState = serde_json::from_value(json!({
        "dismissed": [{"id": "fixture-suggestion", "at": now}],
    }))
    .unwrap();
    vault.update_mail_home(|state| *state = home).unwrap();
    let account = vault.accounts().unwrap().first().expect("fixture::build makes accounts").id;
    vault
        .save_tidy_run(&TidyRun::new(
            now,
            account,
            None,
            TidyAction::Archive,
            vec![ThreadId::new()],
        ))
        .unwrap();

    // ---- a medication with a term behind it ----------------------------
    let mut medication =
        vault.list_medications().unwrap().into_iter().next().expect("fixture::build makes one");
    medication.status =
        if medication.status == MedStatus::Paused { MedStatus::Active } else { MedStatus::Paused };
    let medication = vault.save_medication(&medication).unwrap();
    assert!(!medication.terms.is_empty(), "pausing a medication records its terms");
}
