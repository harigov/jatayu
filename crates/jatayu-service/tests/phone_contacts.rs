//! A phone's contacts, put on the Contacts shelf: from a phone paired with
//! this computer, and what keeps anybody else out. How a contact is matched
//! and merged is in `jatayu_core::phonebook`'s own tests.

use std::sync::Arc;

use jatayu_service::Service;
use jatayu_service::ctx::{Caller, Ctx, Scope};
use serde_json::{Value, json};

#[allow(dead_code)]
mod support;

fn paired(device: &str) -> Ctx {
    Ctx {
        caller: Caller::Device(device.to_string()),
        scopes: vec![Scope::All],
        proved_at: None,
        request_id: None,
        device_name: None,
        window: None,
        user: None,
    }
}

fn phone() -> Ctx {
    paired("phone-1")
}

fn rafa() -> Value {
    json!({
        "id": "R1", "name": "Rafa Kumar",
        "emails": ["rafa@example.com"], "phones": ["+1 415 555 0100"],
        "company": "Acme",
    })
}

/// A vault with the built-in shelves, as unlocking one leaves it.
fn service() -> (Arc<Service>, tempfile::TempDir) {
    let (svc, dir) = support::vault::service(None);
    svc.require().unwrap().seed_library().unwrap();
    (svc, dir)
}

async fn send(svc: &Arc<Service>, contacts: Value) -> Value {
    svc.call(phone(), "record_phone_contacts", json!({ "contacts": contacts })).await.unwrap()
}

fn counts(report: &Value) -> [u64; 4] {
    ["added", "updated", "unchanged", "skipped"].map(|k| report[k].as_u64().unwrap())
}

async fn shelf(svc: &Arc<Service>) -> Value {
    let kinds = svc.call(Ctx::local(), "list_kinds", json!({})).await.unwrap();
    let kinds = kinds.as_array().unwrap();
    kinds.iter().find(|k| k["slug"] == "contact").unwrap()["id"].clone()
}

/// Everybody on the shelf, by name.
async fn people(svc: &Arc<Service>) -> Vec<Value> {
    let query = json!({ "query": { "kindId": shelf(svc).await } });
    let items = svc.call(Ctx::local(), "list_items", query).await.unwrap();
    let mut items = items.as_array().unwrap().clone();
    items.sort_by_key(|i| i["title"].as_str().unwrap().to_string());
    items
}

async fn save(svc: &Arc<Service>, item: &Value) {
    svc.call(Ctx::local(), "save_item", json!({ "item": item })).await.unwrap();
}

/// A card somebody typed in by hand.
async fn typed(svc: &Arc<Service>, name: &str, facts: Value) -> Value {
    let kind = shelf(svc).await;
    let added = json!({ "kindId": kind, "title": name, "lookup": false });
    let mut item = svc.call(Ctx::local(), "add_item", added).await.unwrap()["item"].clone();
    item["facts"] = facts;
    save(svc, &item).await;
    item
}

#[tokio::test]
async fn only_a_phone_sends_a_phones_contacts() {
    let (svc, _dir) = service();
    let robot = Ctx { caller: Caller::Assistant("run".into()), ..Ctx::local() };
    let socket = Ctx { caller: Caller::Socket, ..Ctx::local() };
    for ctx in [Ctx::local(), Ctx::window("main"), socket, robot, paired("mcp:client")] {
        let args = json!({ "contacts": [rafa()] });
        let refused = svc.call(ctx.clone(), "record_phone_contacts", args).await.unwrap_err();
        assert_eq!(refused.code, "forbidden");
        let refused = svc.call(ctx, "remove_phone_contacts", json!({})).await.unwrap_err();
        assert_eq!(refused.code, "forbidden");
    }
    assert!(people(&svc).await.is_empty());
}

#[tokio::test]
async fn a_contact_is_added_once_and_follows_the_phone_where_nobody_has_edited() {
    let (svc, _dir) = service();
    assert_eq!(counts(&send(&svc, json!([rafa()])).await), [1, 0, 0, 0]);
    let made = people(&svc).await.remove(0);
    assert_eq!(made["source"], "phone");
    assert_eq!(made["status"], "active");
    assert_eq!(made["facts"]["phone"], "+1 415 555 0100");
    assert_eq!(counts(&send(&svc, json!([rafa()])).await), [0, 0, 1, 0]);

    // The person changes where they work and clears the telephone.
    let mut edited = made.clone();
    edited["facts"] = json!({ "email": "rafa@example.com", "company": "Initech" });
    save(&svc, &edited).await;
    let mut newer = rafa();
    newer["name"] = json!("Rafa K");
    newer["emails"] = json!(["rafa@new.example.com"]);
    newer["company"] = json!("Globex");
    newer["phones"] = json!(["+1 415 555 0111"]);
    assert_eq!(counts(&send(&svc, json!([newer])).await), [0, 1, 0, 0]);
    let now = people(&svc).await.remove(0);
    assert_eq!(now["title"], "Rafa K");
    assert_eq!(now["facts"]["email"], "rafa@new.example.com", "still the phone’s");
    assert_eq!(now["facts"]["company"], "Initech", "the person’s edit stays");
    assert!(now["facts"].get("phone").is_none(), "a cleared field stays cleared");
}

#[tokio::test]
async fn a_card_already_there_is_filled_in_by_email_number_or_name() {
    let (svc, _dir) = service();
    typed(&svc, "Mum", json!({ "email": "asha@example.com" })).await;
    typed(&svc, "Lena", json!({ "phone": "07911 123456" })).await;
    typed(&svc, "Petra Raman", json!({ "company": "Initech" })).await;
    let report = send(
        &svc,
        json!([
            { "id": "1", "name": "Asha Rao", "emails": ["ASHA@example.com"] },
            { "id": "2", "name": "Lena Ortiz", "phones": ["+44 7911 123456"], "company": "Acme" },
            { "id": "3", "name": "petra raman", "company": "Globex", "url": "petra.example.com" },
        ]),
    )
    .await;
    assert_eq!(counts(&report), [0, 2, 1, 0]);
    let all = people(&svc).await;
    let titles: Vec<&str> = all.iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Lena", "Mum", "Petra Raman"], "nobody twice, nothing renamed");
    assert_eq!(all[0]["facts"]["phone"], "07911 123456", "what was there is not written over");
    assert_eq!(all[0]["facts"]["company"], "Acme");
    assert_eq!(all[2]["facts"]["company"], "Initech");
    assert_eq!(all[2]["facts"]["url"], "petra.example.com");
}

#[tokio::test]
async fn two_people_with_one_name_are_not_merged_into_the_wrong_one() {
    let (svc, _dir) = service();
    typed(&svc, "John Smith", json!({ "email": "john@work.example.com" })).await;
    typed(&svc, "Sam Lee", json!({})).await;
    typed(&svc, "Sam Lee", json!({})).await;
    let report = send(
        &svc,
        json!([
            { "id": "1", "name": "John Smith", "emails": ["jsmith@home.example.com"] },
            { "id": "2", "name": "Sam Lee", "phones": ["912345678"] },
        ]),
    )
    .await;
    assert_eq!(counts(&report), [2, 0, 0, 0]);
    assert_eq!(people(&svc).await.len(), 5);
}

#[tokio::test]
async fn somebody_deleted_stays_deleted_even_under_a_new_id() {
    let (svc, _dir) = service();
    send(&svc, json!([rafa()])).await;
    let id = people(&svc).await[0]["id"].clone();
    svc.call(Ctx::local(), "delete_item", json!({ "id": id })).await.unwrap();
    assert_eq!(counts(&send(&svc, json!([rafa()])).await), [0, 0, 0, 1]);
    let mut moved = rafa();
    moved["id"] = json!("R2");
    assert_eq!(counts(&send(&svc, json!([moved.clone()])).await), [0, 0, 0, 1]);
    // And is still known by that one.
    moved["name"] = json!("Rafa Kumar Jr");
    assert_eq!(counts(&send(&svc, json!([moved])).await), [0, 0, 0, 1]);
    assert!(people(&svc).await.is_empty());
}

#[tokio::test]
async fn a_shelf_that_has_been_deleted_is_not_made_again() {
    let (svc, _dir) = service();
    let kind = shelf(&svc).await;
    svc.call(Ctx::local(), "delete_kind", json!({ "id": kind })).await.unwrap();
    let args = json!({ "contacts": [rafa()] });
    let refused = svc.call(phone(), "record_phone_contacts", args).await.unwrap_err();
    assert_eq!(refused.code, "not_found");
}

#[tokio::test]
async fn turning_contacts_off_removes_only_what_nobody_has_touched() {
    let (svc, _dir) = service();
    let named = |id: &str, name: &str| json!({ "id": id, "name": name });
    typed(&svc, "Typed by hand", json!({})).await;
    let everybody = json!([
        rafa(),
        named("2", "In a circle"),
        named("3", "Caught up with"),
        named("4", "Written about"),
        named("5", "Typed by hand"),
    ]);
    send(&svc, everybody.clone()).await;
    let cards = people(&svc).await;
    let card = |title: &str| cards.iter().find(|c| c["title"] == title).unwrap().clone();

    let mut circled = card("In a circle");
    circled["facts"] = json!({ "circle": "Close" });
    save(&svc, &circled).await;
    let mut noted = card("Written about");
    noted["notes"] = json!("met at the allotment");
    save(&svc, &noted).await;
    let args = json!({ "itemId": card("Caught up with")["id"], "event": "contact" });
    let log = svc.call(Ctx::local(), "new_log", args).await.unwrap();
    svc.call(Ctx::local(), "save_log", json!({ "log": log })).await.unwrap();

    let removed = svc.call(phone(), "remove_phone_contacts", json!({})).await.unwrap();
    assert_eq!(removed["removed"], 1);
    let left = people(&svc).await;
    assert!(left.iter().all(|c| c["title"] != "Rafa Kumar"));
    assert_eq!(left.len(), 4);

    // Turned on again it is added again, and a card put back is not a second one.
    assert_eq!(counts(&send(&svc, everybody.clone()).await)[0], 1);
    svc.call(phone(), "remove_phone_contacts", json!({})).await.unwrap();
    let trash = svc.call(Ctx::local(), "list_trash", json!({})).await.unwrap();
    let trashed = trash.as_array().unwrap().iter().find(|t| t["title"] == "Rafa Kumar").unwrap();
    svc.call(Ctx::local(), "restore_trash", json!({ "id": trashed["id"] })).await.unwrap();
    let report = send(&svc, everybody).await;
    assert_eq!(counts(&report)[0], 0);
    assert_eq!(people(&svc).await.len(), 5);
    // Another phone that has nothing new asks with nothing, and hears that
    // cards were taken away since it last sent its own.
    assert_eq!(report["cleared"], 2);
    assert_eq!(send(&svc, json!([])).await["cleared"], 2);
}

#[tokio::test]
async fn too_many_at_once_are_refused() {
    let (svc, _dir) = service();
    let many: Vec<Value> =
        (0..501).map(|n| json!({ "id": n.to_string(), "name": format!("P{n}") })).collect();
    let args = json!({ "contacts": many });
    let refused = svc.call(phone(), "record_phone_contacts", args).await.unwrap_err();
    assert_eq!(refused.code, "too_large");
}
