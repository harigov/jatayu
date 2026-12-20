//! Where the assistant's tools send a routine's result: their phone, and
//! whether it asks or calls there.

use super::support::{call, ctx, vault};
use jatayu_core::agent::tools;
use jatayu_core::routine::Delivery;
use jatayu_core::{RoutineId, Vault};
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

#[test]
fn asking_and_calling_go_through_the_phone() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let id = to_the_phone(&vault);
    let delivery = change(&vault, id, json!({ "ask_in_chat": true, "call_me": true })).unwrap();
    assert!(delivery.phone && delivery.asks() && delivery.calls());
}

#[test]
fn asking_or_calling_alone_turns_the_phone_on_and_off_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let args = json!({
        "name": "Evening review",
        "instructions": "Say what is left.",
        "at": "21:00",
    });
    let id: RoutineId =
        call(&vault, "create_routine", args)["id"].as_str().unwrap().parse().unwrap();
    let delivery = change(&vault, id, json!({ "ask_in_chat": true })).unwrap();
    assert!(delivery.phone && delivery.asks() && !delivery.calls());
    // The phone off clears asking there too, since there is nowhere else.
    let delivery = change(&vault, id, json!({ "send_to_phone": false })).unwrap();
    assert!(!delivery.phone && !delivery.asks() && !delivery.calls());
    // Asking or calling beside an explicit switch-off leaves the phone off.
    let delivery = change(&vault, id, json!({ "send_to_phone": false, "call_me": true })).unwrap();
    assert!(!delivery.phone && !delivery.calls());
}
