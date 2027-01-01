//! Going somewhere without asking a model.
//!
//! Somebody going from one agent to the next says a few words every time, and
//! a model's second or two between each is what makes that slow. So words
//! that plainly say where to go, and that lead somewhere known -- an
//! application that is open, a place they have a name for, one of the names
//! just put to them -- are acted on as they are. Everything else, and every
//! other language, is the model's to understand, as it was.
//!
//! The same tools do it, judged by the same [`judge`](super::judge): this only
//! writes the call. `crate::agent` runs it, and keeps it in the thread as it
//! keeps a model's.

use jatayu_core::agent::{Message, Role};
use jatayu_core::going::heard::{Heard, heard};
use jatayu_core::going::{Going, names};
use serde_json::{Value, json};

use super::tools::{GO, Here, NAME, SEND, moved_away, open_apps, place_names};
use crate::agent::TYPE_TEXT;
use crate::voice::DICTATE_TOOL as START_DICTATION;
use crate::voice::confirm::agrees;

/// A call to make.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Quick {
    Go(Value),
    Send,
    Dictate,
}

/// Whether the last thing the assistant did in this thread was to take them
/// somewhere or to type there, so that "send it" and "the second one" are about
/// that.
pub(crate) fn just_went(thread: &[Message]) -> bool {
    let last = thread.iter().rev().find(|m| m.role == Role::Assistant);
    last.is_some_and(|m| {
        let about_it = |name: &str| [GO, SEND, NAME, START_DICTATION, TYPE_TEXT].contains(&name);
        !m.tool_calls.is_empty() && m.tool_calls.iter().all(|call| about_it(&call.name))
    })
}

/// The call that `said` is, if it needs no model to tell. `went` is
/// [`just_went`]; `types`, whether what they say can be typed where they are.
pub(crate) async fn read(here: &Here, said: &str, went: bool, types: bool) -> Option<Quick> {
    let places = &here.service.state.places;
    if went
        && let Some(offered) = places.offered(here.conversation).filter(|o| o.open)
        && let Some(at) = chosen(said, &offered.names)
    {
        return Some(Quick::Go(match (&offered.app, offered.same) {
            (app, true) => json!({ "app": app, "name": offered.says, "nth": at + 1 }),
            (Some(app), false) => json!({ "app": app, "name": offered.names[at] }),
            (None, false) => json!({ "app": offered.names[at] }),
        }));
    }
    match heard(said)? {
        Heard::Send => (went && places.last(here.conversation).is_some()).then_some(Quick::Send),
        // Where the keyboard is no longer where they went, that has to be said.
        Heard::Dictate => {
            let clear =
                types && moved_away(&here.service, &here.desk, here.conversation).await.is_none();
            clear.then_some(Quick::Dictate)
        }
        Heard::Go(Going::Back) => {
            places.last(here.conversation).is_some().then(|| Quick::Go(json!({ "back": true })))
        }
        Heard::Go(Going::Step { app, list, back }) => {
            let way = if back { "previous" } else { "next" };
            Some(Quick::Go(json!({ "step": way, "app": app, "of": list })))
        }
        Heard::Go(Going::Land { app, part }) => {
            Some(Quick::Go(json!({ "app": app, "part": part })))
        }
        Heard::Go(Going::Pick { app: Some(app), name, .. }) => {
            let open = open_apps(&here.desk).await.ok()?;
            let there = open.0.iter().any(|a| names::is_app(a, &app));
            there.then(|| Quick::Go(json!({ "app": app, "name": name })))
        }
        Heard::Go(_) => None,
        Heard::To(to) => {
            if place_names(&here.vault).await.ok()?.find(&to, None).is_some() {
                return Some(Quick::Go(json!({ "name": to })));
            }
            let open = open_apps(&here.desk).await.ok()?;
            let there = open.0.iter().any(|a| names::is_app(a, &to));
            there.then(|| Quick::Go(json!({ "app": to })))
        }
    }
}

/// How each of the first few is said.
const NUMBERED: &[&[&str]] = &[
    &["1", "one", "first", "1st"],
    &["2", "two", "second", "2nd"],
    &["3", "three", "third", "3rd"],
    &["4", "four", "fourth", "4th"],
    &["5", "five", "fifth", "5th"],
];

/// Words around a choice that change nothing.
const AROUND: &[&str] = &["the", "number", "please", "one", "that", "i", "mean"];

/// Which of `names` is chosen by `said`, a short answer to "which one?".
fn chosen(said: &str, names: &[String]) -> Option<usize> {
    if names.len() == 1 && agrees(said) {
        return Some(0);
    }
    let plain = names::plain(said);
    let all: Vec<&str> = plain
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .collect();
    if all.is_empty() || all.len() > 6 {
        return None;
    }
    let words: Vec<&str> = all.iter().copied().filter(|word| !AROUND.contains(word)).collect();
    let number = match words.as_slice() {
        // "One", and "number one".
        [] => all.contains(&"one").then_some("one").filter(|_| !all.contains(&"that")),
        [only] => Some(*only),
        _ => None,
    };
    if let Some(number) = number
        && let Some(at) = NUMBERED.iter().position(|ways| ways.contains(&number))
    {
        return (at < names.len()).then_some(at);
    }
    if words.is_empty() {
        return None;
    }
    let mut holding = names.iter().enumerate().filter(|(_, name)| {
        let name = names::plain(name);
        let parts: Vec<&str> = name.split(|c: char| !(c.is_alphanumeric() || c == '\'')).collect();
        words.iter().all(|word| parts.contains(word))
    });
    let (at, _) = holding.next()?;
    holding.next().is_none().then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_to_which_one_is_read_by_name_or_by_number() {
        let names = ["Nick Alvarez".to_string(), "Nick Brown".into(), "nick-standup".into()];
        for (said, which) in [
            ("The first one.", Some(0)),
            ("Alvarez", Some(0)),
            ("Nick Brown, please", Some(1)),
            ("number two", Some(1)),
            ("3", Some(2)),
            ("I mean the standup one", Some(2)),
            ("one", Some(0)),
            ("that one", None),
            ("Nick", None),
            ("five", None),
            ("yes", None),
            ("What's the weather like in Nick Brown's town?", None),
            ("", None),
        ] {
            assert_eq!(chosen(said, &names), which, "{said:?}");
        }
        assert_eq!(chosen("Yes.", &names[..1]), Some(0));
        assert_eq!(chosen("No", &names[..1]), None);
    }

    #[test]
    fn send_it_is_about_a_place_only_right_after_going_there() {
        use jatayu_core::ConversationId;
        use jatayu_core::agent::ToolCall;
        let conversation = ConversationId::new();
        let did = |names: &[&str]| {
            let mut message = Message::assistant(conversation, "Done.");
            message.tool_calls = names
                .iter()
                .map(|name| ToolCall { id: "1".into(), name: (*name).into(), arguments: json!({}) })
                .collect();
            message
        };
        assert!(just_went(&[did(&[GO])]));
        assert!(just_went(&[did(&[GO]), did(&[START_DICTATION])]));
        assert!(!just_went(&[did(&[GO]), did(&["write_draft"])]), "it is the draft that is sent");
        assert!(!just_went(&[did(&[GO]), did(&[])]), "they have talked of something else");
        assert!(!just_went(&[]));
    }
}
