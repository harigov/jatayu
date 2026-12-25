//! Where the assistant's tools send a routine's result: their phone, and
//! whether it asks or calls there.

use super::support::{call, ctx, vault};
use jatayu_assistant::tools::{self, Caller, ToolContext};
use jatayu_core::brief::{Brief, BriefEntry, BriefKind, BriefPart, BriefSection, EntryKind};
use jatayu_core::id::ThreadId;
use jatayu_core::routine::{Delivery, Outcome, RoutineRun};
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

/// A morning brief already written: what needs them, from mail when `from_mail`, a
/// section on their goals, and what was spent.
fn written(vault: &Vault, from_mail: bool) {
    let routine = vault.set_brief(BriefKind::Morning, true).unwrap();
    let mut entry = BriefEntry::new(EntryKind::Reply, "thread:1", "Answer Petra on the lease");
    entry.thread_id = from_mail.then(ThreadId::new);
    let part = |section, title: &str, body: &str| {
        let mut part = BriefPart::new(section, title, body);
        part.private = title == "Upkeep";
        part
    };
    let day = jiff::civil::date(2026, 11, 20);
    let mut digest = jatayu_core::brief::BriefDigest { day: Some(day), ..Default::default() };
    digest.needs = vec![entry];
    let brief = Brief {
        kind: BriefKind::Morning,
        day,
        headline: "Petra needs the lease back by noon.".into(),
        parts: vec![
            part(Some(BriefSection::Tasks), "Needs you", "Petra needs the lease signed."),
            part(Some(BriefSection::Goals), "Your goals", "Two runs so far this week."),
            part(None, "Upkeep", "$312 went on groceries."),
        ],
        spoken: String::new(),
        script: None,
        audio: None,
        digest,
    };
    let mut run = RoutineRun::new(&routine, None);
    run.finish(Outcome::Done, brief.markdown());
    run.brief = Some(Box::new(brief));
    vault.save_run(&run).unwrap();
}

#[test]
fn a_past_brief_keeps_mail_and_money_from_whoever_may_not_read_them() {
    let read = |from_mail: bool, tool: &str| {
        let dir = tempfile::tempdir().unwrap();
        let vault = vault(dir.path());
        written(&vault, from_mail);
        let caller = Some(Caller::Mcp { client: "device-1".into() });
        let context = ToolContext { caller, ..ctx(&vault) };
        tools::dispatch(&context, tool, &json!({})).unwrap().to_string()
    };
    // The log of runs says no more than the brief does.
    for tool in ["get_brief", "list_runs"] {
        let shown = read(true, tool);
        assert!(!shown.contains("Petra") && !shown.contains("$312"), "{tool}: {shown}");
        assert!(shown.contains("Two runs so far this week"), "{tool}: {shown}");
        // Nothing in this one came from mail, so there is nothing to keep back but money.
        let shown = read(false, tool);
        assert!(shown.contains("Petra needs the lease signed"), "{tool}: {shown}");
        assert!(!shown.contains("$312"), "{tool}: {shown}");
    }
    assert!(read(true, "get_brief").contains("mail, which is not shared with you"));
}
