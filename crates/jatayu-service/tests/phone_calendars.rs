//! A phone's own calendars, sent to the vault: from a phone paired with this
//! computer, and what keeps anybody else out. What an event becomes is in
//! `phonecal`'s own tests.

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

fn home() -> Value {
    json!({ "remoteId": "EK-HOME", "name": "Home", "color": "#1BADF8", "account": "iCloud" })
}

fn lunch(title: &str) -> Value {
    json!({
        "uid": "L", "title": title,
        "start": "2026-12-28T20:00:00Z", "end": "2026-12-28T21:00:00Z",
    })
}

#[tokio::test]
async fn a_phone_chooses_its_calendars_and_sends_what_is_on_them() {
    let (svc, _dir) = support::vault::service(None);
    let phone = || paired("phone-1");
    let titles = || async {
        let query = json!({ "query": { "from": "2026-12-01", "to": "2026-12-31" } });
        let events = svc.call(Ctx::local(), "list_events", query).await.unwrap();
        let mut titles: Vec<String> = events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["title"].as_str().unwrap().to_string())
            .collect();
        titles.sort();
        titles
    };

    let both = json!({ "calendars": [
        home(),
        { "remoteId": "EK-WORK", "name": "Work", "account": "Exchange" },
    ] });
    let made = svc.call(phone(), "choose_phone_calendars", both).await.unwrap();
    assert_eq!(made.as_array().unwrap().len(), 2);
    assert_eq!(made[0]["color"], "#1badf8");
    assert_eq!(made[0]["provider"], "apple");
    assert_eq!(made[0]["origin"]["type"], "device");
    let id = made[0]["id"].as_str().unwrap().to_string();

    let push = json!({ "remoteId": "EK-HOME", "events": [lunch("Lunch"), lunch("Lunch")] });
    let report = svc.call(phone(), "record_phone_events", push).await.unwrap();
    assert_eq!(report["events"], 1, "one id, one row");
    assert_eq!(titles().await, ["Lunch"]);

    // What is sent is the whole of the calendar now.
    let push = json!({ "remoteId": "EK-HOME", "events": [lunch("Lunch, moved")] });
    svc.call(phone(), "record_phone_events", push).await.unwrap();
    assert_eq!(titles().await, ["Lunch, moved"]);

    // One with nothing on it is a calendar too.
    let push = json!({ "remoteId": "EK-WORK", "events": [] });
    let report = svc.call(phone(), "record_phone_events", push).await.unwrap();
    assert_eq!(report["events"], 0);

    // Read only, and nothing here can fetch it.
    let listed = svc.call(Ctx::local(), "list_calendars", json!({})).await.unwrap();
    let held = listed.as_array().unwrap().iter().find(|c| c["id"] == json!(id)).unwrap();
    assert_eq!(held["access"], "readOnly");
    assert!(held["lastSyncedAt"].is_string());
    let refused = svc.call(Ctx::local(), "sync_calendar", json!({ "id": id })).await.unwrap_err();
    assert_eq!(refused.code, "invalid");

    // Renamed here, it keeps its name when it is chosen again; the one no
    // longer named goes, with its events.
    let mut renamed = held.clone();
    renamed["name"] = json!("Ours");
    svc.call(Ctx::local(), "save_calendar", json!({ "calendar": renamed })).await.unwrap();
    let one = json!({ "calendars": [home()] });
    let kept = svc.call(phone(), "choose_phone_calendars", one.clone()).await.unwrap();
    assert_eq!((&kept[0]["id"], &kept[0]["name"]), (&json!(id), &json!("Ours")));
    let gone = json!({ "remoteId": "EK-WORK", "events": [] });
    let refused = svc.call(phone(), "record_phone_events", gone).await.unwrap_err();
    assert_eq!(refused.code, "not_found", "which tells the phone to stop sending it");

    // Paired again it is a new device here, and the same calendar.
    let again = svc.call(paired("phone-2"), "choose_phone_calendars", one).await.unwrap();
    assert_eq!(again[0]["id"], json!(id));
    assert_eq!(titles().await, ["Lunch, moved"]);

    svc.call(paired("phone-2"), "choose_phone_calendars", json!({ "calendars": [] }))
        .await
        .unwrap();
    assert!(titles().await.is_empty());
}

/// Every Android phone counts its calendars from 1, so what it calls one says
/// which phone it is, and another's is not taken for it.
#[tokio::test]
async fn two_android_phones_keep_their_own_calendars() {
    let (svc, _dir) = support::vault::service(None);
    let choose = |phone: &str| {
        let remote = format!("{phone}:1:0a1b2c3d");
        json!({ "calendars": [{ "remoteId": remote, "name": "Home", "account": "On this phone" }] })
    };
    let one = svc.call(paired("phone-1"), "choose_phone_calendars", choose("a1")).await.unwrap();
    let two = svc.call(paired("phone-2"), "choose_phone_calendars", choose("b2")).await.unwrap();
    assert_ne!(one[0]["id"], two[0]["id"]);
    let listed = svc.call(Ctx::local(), "list_calendars", json!({})).await.unwrap();
    let devices: Vec<&Value> =
        listed.as_array().unwrap().iter().filter(|c| c["origin"]["type"] == "device").collect();
    assert_eq!(devices.len(), 2);
}

#[tokio::test]
async fn only_a_phone_sends_a_phones_calendars() {
    let (svc, _dir) = support::vault::service(None);
    let socket = || Ctx { caller: Caller::Socket, ..paired("") };
    for ctx in [Ctx::local(), Ctx::window("main"), socket()] {
        let args = json!({ "calendars": [home()] });
        let refused = svc.call(ctx, "choose_phone_calendars", args).await.unwrap_err();
        assert_eq!(refused.code, "forbidden");
    }
    let args = json!({ "remoteId": "EK-HOME", "events": [] });
    let refused = svc.call(socket(), "record_phone_events", args).await.unwrap_err();
    assert_eq!(refused.code, "forbidden");
}
