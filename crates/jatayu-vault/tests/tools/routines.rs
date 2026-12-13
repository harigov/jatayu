//! Where the assistant's tools send a routine's result: their phone, their
//! chat, or both, as asked for.

use super::support::{call, ctx, vault};
use jatayu_core::agent::tools;
use jatayu_core::chat::{ChatLink, ChatService, ChatSettings, MatrixLink};
use jatayu_core::routine::Delivery;
use jatayu_core::{ChatLinkId, RoutineId, Vault};
use serde_json::{Value, json};

/// A routine that sends to their phone, as a routine's tool made it.
fn to_the_phone(vault: &Vault) -> RoutineId {
    let args = json!({
        "name": "Evening review",
        "instructions": "Say what is left.",
        "at": "21:00",
        "send_to_phone": true,
    });
    call(vault, "create_routine", args)["id"].as_str().unwrap().parse().unwrap()
}

fn change(vault: &Vault, id: RoutineId, mut args: Value) -> jatayu_core::Result<Delivery> {
    args["routine_id"] = json!(id.to_string());
    tools::dispatch(&ctx(vault), "update_routine", &args)?;
    Ok(vault.routine(id)?.delivery)
}

fn with_a_chat_link(vault: &Vault) -> ChatLinkId {
    let mut link = ChatLink::new_matrix();
    link.service = ChatService::Matrix(MatrixLink {
        homeserver: "http://127.0.0.1:6167".into(),
        user_id: "@bot:test".into(),
        owner: "@me:test".into(),
        trusted_devices: Vec::new(),
    });
    let id = link.id;
    vault.save_chat_settings(&ChatSettings { links: vec![link] }).unwrap();
    id
}

#[test]
fn asking_and_calling_go_through_the_phone_without_a_chat() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let id = to_the_phone(&vault);
    let delivery = change(&vault, id, json!({ "ask_in_chat": true, "call_me": true })).unwrap();
    assert!(delivery.phone && delivery.asks() && delivery.calls());
    assert_eq!(delivery.chat, None);
}

#[test]
fn the_chat_asked_for_by_name_is_added_beside_the_phone() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let id = to_the_phone(&vault);
    // With none set up, it is said rather than passed over.
    let why = change(&vault, id, json!({ "send_to_chat": true })).unwrap_err().to_string();
    assert!(why.contains("no chat link"), "{why}");
    let link = with_a_chat_link(&vault);
    let delivery = change(&vault, id, json!({ "send_to_chat": true })).unwrap();
    assert!(delivery.phone);
    assert_eq!(delivery.chat, Some(link));
    // The phone off again, and the chat is still there.
    let delivery = change(&vault, id, json!({ "send_to_phone": false })).unwrap();
    assert!(!delivery.phone);
    assert_eq!(delivery.chat, Some(link));
}
