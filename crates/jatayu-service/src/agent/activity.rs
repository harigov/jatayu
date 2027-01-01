//! What a chat and another AI tool did, written down as rows of the record of
//! what happened. See `docs/plans/activity.md`.
//!
//! The catalogue's sentences are the assistant crate's
//! ([`tools::activity_line`]); the tools the service declares have theirs
//! here. A routine's turn and a job's write nothing here: what they did is on
//! the run's row and the job's.

use super::*;
use crate::agent::own_tools::{LIST_CHANGES, UNDO_CHANGE};
use crate::browser::action as browser;
use crate::connections::tools as connections;
use crate::desk::places::tools as places;
use crate::desk::screen_tools as screen;
use crate::desk::tools as desk;
use crate::images::tools as images;
use crate::notices::tools as notices;
use crate::tab;
use jatayu_assistant::tools::{ActivityLine, activity_line};
use jatayu_core::activity::{Activity, ActivityKind, ActivityOutcome, ActivityPart, clip};
use jiff::Timestamp;

/// One thing a turn did, as its ledger keeps it: the raw result is not held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Did {
    pub(crate) part: ActivityPart,
    pub(crate) weighty: bool,
}

/// The sentence for one finished call of any tool, or `None` for a read.
fn line(vault: &Vault, tool: &str, args: &Value, result: &Value) -> Option<ActivityLine> {
    if tools::find(tool).is_none() {
        return service_line(vault, tool, args, result);
    }
    // A send's result names its subject. Who it went to is on the draft.
    let to: Vec<String> = match tool {
        "send_draft" => args
            .get("draft_id")
            .and_then(Value::as_str)
            .and_then(|id| id.trim().parse().ok())
            .and_then(|id| vault.draft(id).ok())
            .map(|draft| {
                let all = draft.to.iter().chain(&draft.cc).chain(&draft.bcc);
                all.map(|a| if a.name.is_empty() { a.email.clone() } else { a.name.clone() })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    if to.is_empty() {
        return activity_line(tool, args, result);
    }
    let mut result = result.clone();
    if let Some(map) = result.as_object_mut() {
        map.insert("to".into(), serde_json::json!(to));
    }
    activity_line(tool, args, &result)
}

/// [`line`] for a tool the service declares. Never what was typed, copied or
/// told: only that it was, and to whom.
fn service_line(vault: &Vault, tool: &str, args: &Value, result: &Value) -> Option<ActivityLine> {
    let spec = service_tools::spec(tool)?;
    if spec.effect == Effect::Read
        || result.get("ok").and_then(Value::as_bool) == Some(false)
        || (tool == connections::USE && connections::declared_read_only(vault, args))
    {
        return None;
    }
    let word = |from: &Value, key: &str| {
        let said = from.get(key).and_then(Value::as_str).unwrap_or_default();
        clip(&jatayu_core::hidden::strip_hidden(said), 80)
    };
    let said = |key: &str| word(result, key);
    let named = |says: &str, name: String| {
        if name.is_empty() { says.to_string() } else { format!("{says}, “{name}”") }
    };
    let on = |says: &str, joint: &str, place: String| {
        if place.is_empty() { says.to_string() } else { format!("{says} {joint} {place}") }
    };
    let (text, app) = match tool {
        LIST_CHANGES => return None,
        UNDO_CHANGE => (named("Undid a change", said("name")), "assistant"),
        SAVE_MY_LINE => (named("Saved a line to follow", said("name")), "assistant"),
        REACH_OWNER => ("Sent you a message".into(), "assistant"),
        // Nothing of theirs is changed by either.
        END_VOICE_MODE | START_DICTATION => return None,
        // Nor by being taken to a window, many times an hour.
        places::GO => return None,
        places::LEARN => (on("Learned how to get", "around", said("app")), "assistant"),
        places::KEYS => (on("Started using shortcuts", "in", said("app")), "assistant"),
        places::NAME => (named("Learned what you call a place", word(args, "says")), "assistant"),
        places::SEND => ("Pressed Enter where you were writing".into(), ""),
        REMEMBER_PRONUNCIATION => (named("Learned how to say a word", said("word")), "assistant"),
        TYPE_TEXT | WRITE_MESSAGE => {
            if said("typed").is_empty() {
                return None;
            }
            ("Typed where you were working".into(), "")
        }
        REWRITE_SELECTION => {
            if result.get("replaced").and_then(Value::as_bool) != Some(true) {
                return None;
            }
            ("Rewrote what you had selected".into(), "")
        }
        images::GENERATE_IMAGE => (named("Made a picture", said("name")), "files"),
        images::DRAW_ILLUSTRATION => (named("Drew an illustration", said("name")), "files"),
        images::DRAW_INFOGRAPHIC => (named("Drew an infographic", said("name")), "files"),
        connections::USE => (on(&named("Used", said("tool")), "on", said("connection")), ""),
        notices::ANSWER_NOTICE => ("Sent your answer".into(), "assistant"),
        notices::KEEP_INFORMED => (named("Added Keep me posted", said("name")), "assistant"),
        notices::STOP_STANDING_REQUEST => {
            (named("Stopped Keep me posted", said("name")), "assistant")
        }
        notices::SET_AWAY => (on("Set you as away", "until", said("until")), "assistant"),
        notices::END_AWAY => ("Marked you as back".into(), "assistant"),
        notices::TELL_HELPER => ("Sent a message to a helper".into(), "assistant"),
        notices::FOLLOW_HELPERS => (on("Started following", "", said("connection")), "assistant"),
        desk::OPEN => {
            let opened = said("opened");
            let text = if opened.contains("://") {
                "Opened a web page".into()
            } else {
                named("Opened", opened)
            };
            (text, "")
        }
        desk::SEARCH_SITE => (on("Searched", "on", word(args, "site")), ""),
        desk::CONTROL_MEDIA => ("Controlled what was playing".into(), ""),
        desk::SET_VOLUME => ("Changed the volume".into(), ""),
        desk::DESKTOP_SETTING => ("Changed a computer setting".into(), ""),
        desk::LOCK_SCREEN => ("Locked the screen".into(), ""),
        desk::COPY_TO_CLIPBOARD => ("Copied to the clipboard".into(), ""),
        desk::SET_TIMER => (named("Set a timer", said("name")), ""),
        desk::CANCEL_TIMER => (named("Canceled a timer", said("name")), ""),
        screen::USE => (on("Used the mouse and keyboard", "in", said("app")), ""),
        browser::CLICK | tab::CLICK => (on("Clicked", "on", said("site")), ""),
        browser::TYPE | tab::FILL => (on("Typed", "on", said("site")), ""),
        browser::SELECT => (on("Made a choice", "on", said("site")), ""),
        browser::PRESS => (on("Pressed a key", "on", said("site")), ""),
        tab::PAGE_TOOL => (on("Used a page’s own action", "on", said("site")), ""),
        _ => return None,
    };
    // `on` with no joint leaves two spaces.
    let text = text.replace("  ", " ");
    let weighty = matches!(spec.effect, Effect::Destructive | Effect::Outward);
    Some(ActivityLine { text, app, record: None, weighty })
}

/// What the ledger keeps of a call that worked: `None` when it only read.
pub(super) fn did(
    vault: &Vault,
    tool: &str,
    args: &Value,
    result: &Value,
    at: Timestamp,
) -> Option<Did> {
    let line = line(vault, tool, args, result)?;
    let mut part = ActivityPart::new(at, line.text);
    part.app = line.app.into();
    part.record = line.record;
    Some(Did { part, weighty: line.weighty })
}

/// The row of one turn a person asked for, or `None` when it wrote and sent
/// nothing.
pub(super) fn chat_row(
    ran: &[Ran],
    conversation: ConversationId,
    spoken: bool,
    began: Timestamp,
    ended: Timestamp,
) -> Option<Activity> {
    let did: Vec<&Did> = ran.iter().filter_map(|r| r.did.as_ref()).collect();
    let first = did.first()?;
    let text = match did.len() {
        1 => first.part.text.clone(),
        n if spoken => format!("Did {n} things while you talked"),
        n => format!("Did {n} things in a chat"),
    };
    let mut row = Activity::new(ActivityKind::Chat, began, text);
    row.until = Some(ended);
    if did.iter().all(|d| d.part.app == first.part.app) {
        row.app = first.part.app.clone();
    }
    row.weighty = did.iter().any(|d| d.weighty);
    row.source = "chat".into();
    row.conversation = Some(conversation);
    row.opens = Some(jatayu_core::notice::chat_address(conversation));
    for thing in did {
        row.add(thing.part.clone());
    }
    Some(row)
}

/// The row of one call another AI tool made through `run_tool`: what it did,
/// or with `failed`, why it could not. `None` for a read.
pub(crate) fn tool_row(
    vault: &Vault,
    client: &str,
    tool: &str,
    args: &Value,
    outcome: std::result::Result<&Value, &str>,
    weighty: bool,
    at: Timestamp,
) -> Option<Activity> {
    let mut row = match outcome {
        Ok(result) => {
            let done = did(vault, tool, args, result, at)?;
            let mut row = Activity::new(ActivityKind::Tool, at, &done.part.text);
            row.app = done.part.app.clone();
            // A send left for them to approve has sent nothing yet.
            let proposed = result.get("action").and_then(Value::as_str) == Some("proposed");
            row.weighty = done.weighty || (weighty && !proposed);
            row.add(done.part);
            row
        }
        Err(why) => {
            // What it would have said had it worked, for the app it is about.
            let would = line(vault, tool, args, &Value::Null);
            let title = tool.replace('_', " ");
            let mut row =
                Activity::new(ActivityKind::Tool, at, format!("Couldn’t finish: {title}"));
            row.app = would.map(|l| l.app.to_string()).unwrap_or_default();
            row.outcome = ActivityOutcome::Failed;
            row.weighty = weighty;
            // A reason that quotes an id is written for the model.
            let quotes_an_id = why
                .split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
                .any(|word| word.len() == 36 && word.parse::<uuid::Uuid>().is_ok());
            let why = if quotes_an_id { "What it named couldn’t be found." } else { why };
            row.with_detail(why)
        }
    };
    // No door tells this side what the tool calls itself.
    row = row.by("Another AI tool");
    row.source = format!("tool:{client}");
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::tests::test_vault;
    use serde_json::json;

    #[test]
    fn every_tool_of_ours_that_writes_has_a_sentence() {
        let (vault, _dir) = test_vault();
        // Full enough for the tools that say nothing when nothing was done.
        let result = json!({ "typed": "words", "replaced": true });
        let silent = [END_VOICE_MODE, START_DICTATION, places::GO];
        let without: Vec<&str> = service_tools::all()
            .filter(|t| t.effect != Effect::Read && !silent.contains(&t.name))
            .filter(|t| line(&vault, t.name, &json!({}), &result).is_none())
            .map(|t| t.name)
            .collect();
        assert!(without.is_empty(), "no line in `service_line` for {without:?}");
    }

    #[test]
    fn a_chat_that_wrote_is_one_row_of_its_parts() {
        let (vault, _dir) = test_vault();
        let conversation = ConversationId::new();
        let at = Timestamp::from_second(1_798_000_000).unwrap();
        let call = |name: &str, result: Value| Ran {
            call: ToolCall { id: name.into(), name: name.into(), arguments: json!({}) },
            outcome: Some(Ok(String::new())),
            ids: Vec::new(),
            saved_kind: None,
            mail_link: None,
            files: Vec::new(),
            links: Vec::new(),
            did: did(&vault, name, &json!({}), &result, at),
        };
        let read = call("list_tasks", json!({ "count": 2 }));
        assert!(chat_row(std::slice::from_ref(&read), conversation, false, at, at).is_none());

        let added = call("create_task", json!({ "name": "Call the bank" }));
        let row = chat_row(&[read.clone(), added.clone()], conversation, false, at, at).unwrap();
        assert_eq!(row.text, "Added a task, “Call the bank”");
        assert_eq!((row.app.as_str(), row.source.as_str()), ("todo", "chat"));

        let binned = call("delete_note", json!({ "name": "Trip to Kyoto" }));
        let row = chat_row(&[added, read, binned], conversation, true, at, at).unwrap();
        assert_eq!(row.text, "Did 2 things while you talked");
        assert_eq!((row.parts.len(), row.app.as_str(), row.weighty), (2, "", true));

        vault.record_activity(row.clone());
        assert_eq!(vault.activity(row.id).unwrap(), row);
    }
}
