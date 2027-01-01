//! "Find Nick on Slack", read without a model.
//!
//! Going somewhere is quick only when nothing has to think about it, and the
//! ways to ask for it are few. What is read here is acted on only when it
//! leads somewhere known; anything else, and any other language, is the
//! assistant's to understand, so it is no loss to read too little.

use super::Going;
use super::names::plain;

/// Something short that was said to move the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// Go there. An application and a name cannot be told apart by their
    /// words: see [`Heard::To`].
    Go(Going),
    /// To something that may be an application, a name or a part of the
    /// window.
    To(String),
    /// Send what was written.
    Send,
    /// Type what is said from here on.
    Dictate,
}

/// What begins a request to go somewhere.
const TO: &[&str] = &[
    "go to",
    "go over to",
    "switch to",
    "switch over to",
    "jump to",
    "take me to",
    "move to",
    "focus on",
    "focus",
    "find",
    "open",
    "bring up",
    "show me",
    "pull up",
];

/// Those of [`TO`] that mean no more than going there. The rest are as often
/// asked of the assistant: "open the blinds", "find a dentist".
const ONLY_TO: usize = 9;

const BACK: &[&str] = &["back", "go back", "take me back", "switch back", "jump back"];

const SEND: &[&str] =
    &["send", "send it", "send that", "send this", "ok send it", "okay send it", "yes send it"];

const DICTATE: &[&str] =
    &["dictate", "start dictating", "start dictation", "let me dictate", "take this down"];

/// Words in front that change nothing.
const PLEASE: &[&str] = &["please", "can you", "could you", "hey", "ok", "okay", "now"];

/// The longest name there is likely to be, in words. Longer is a sentence.
const NAME: usize = 6;

pub fn heard(said: &str) -> Option<Heard> {
    let said = plain(said);
    let said = said.trim_end_matches(['.', '!', '?', ',']).replace(',', "");
    let said = said.strip_suffix(" please").unwrap_or(&said);
    if SEND.contains(&said) {
        return Some(Heard::Send);
    }
    let mut said = said;
    while let Some(rest) = PLEASE.iter().find_map(|p| said.strip_prefix(p)?.strip_prefix(' ')) {
        said = rest;
    }
    if DICTATE.contains(&said) {
        return Some(Heard::Dictate);
    }
    if BACK.contains(&said) {
        return Some(Heard::Go(Going::Back));
    }
    let begun = TO.iter().position(|to| said.strip_prefix(to).is_some_and(|r| r.starts_with(' ')));
    let rest = match begun {
        Some(at) => said[TO[at].len()..].trim(),
        None => said,
    };
    if let Some(step) = step(rest) {
        return Some(Heard::Go(step));
    }
    let at = begun?;
    let (name, app) = match split(rest) {
        Some((name, app)) => (name, Some(app)),
        None => (rest, None),
    };
    let name = without_the(name);
    if name.is_empty() || name.split(' ').count() > NAME {
        return None;
    }
    match app {
        Some(app) if app.split(' ').count() <= 3 => {
            let app = Some(without_the(app).to_string());
            Some(Heard::Go(match part(name) {
                true => Going::Land { app, part: name.into() },
                false => Going::Pick { app, name: name.into(), list: None, nth: None },
            }))
        }
        Some(_) => None,
        None if part(name) => Some(Heard::Go(Going::Land { app: None, part: name.into() })),
        None => (at < ONLY_TO).then(|| Heard::To(name.into())),
    }
}

/// "next tab", "previous workspace on Paseo".
fn step(said: &str) -> Option<Going> {
    let said = without_the(said);
    let (way, rest) = said.split_once(' ')?;
    let back = match way {
        "next" => false,
        "previous" | "last" => true,
        _ => return None,
    };
    let (list, app) = match split(rest) {
        Some((list, app)) => (list, Some(without_the(app).to_string())),
        None => (rest, None),
    };
    // "Next week" is no list. One word, and one that lists are made of.
    const LISTS: &[&str] = &[
        "tab",
        "chat",
        "channel",
        "workspace",
        "conversation",
        "agent",
        "thread",
        "message",
        "file",
        "person",
        "pane",
        "window",
        "session",
        "project",
        "document",
        "one",
    ];
    let list = list.trim();
    LISTS.contains(&list).then(|| Going::Step {
        app,
        list: (list != "one").then(|| list.to_string()),
        back,
    })
}

/// "nick on slack" is "nick" and "slack". The last such word divides them, as
/// a name can have one in it.
fn split(said: &str) -> Option<(&str, &str)> {
    let at = [" on ", " in "].iter().filter_map(|w| Some((said.rfind(w)?, w.len()))).max()?;
    let (name, app) = (said[..at.0].trim(), said[at.0 + at.1..].trim());
    (!name.is_empty() && !app.is_empty()).then_some((name, app))
}

fn without_the(said: &str) -> &str {
    said.strip_prefix("the ").or_else(|| said.strip_prefix("my ")).unwrap_or(said).trim()
}

/// Whether `said` is a part of a window by its last word: "message box".
fn part(said: &str) -> bool {
    matches!(said.rsplit(' ').next(), Some("box" | "field" | "sidebar" | "editor" | "terminal"))
        || matches!(said, "search" | "search bar" | "address bar")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(name: &str, app: &str) -> Option<Heard> {
        Some(Heard::Go(Going::Pick {
            app: Some(app.into()),
            name: name.into(),
            list: None,
            nth: None,
        }))
    }

    #[test]
    fn a_name_in_an_application_is_read() {
        assert_eq!(heard("Find Nick on Slack."), pick("nick", "slack"));
        assert_eq!(heard("Switch to the browser on Paseo"), pick("browser", "paseo"));
        assert_eq!(
            heard("please go to login on mobile in Paseo"),
            pick("login on mobile", "paseo")
        );
    }

    #[test]
    fn what_may_be_an_application_or_a_name_is_left_open() {
        assert_eq!(heard("Go to Slack"), Some(Heard::To("slack".into())));
        assert_eq!(heard("switch to Nick, please"), Some(Heard::To("nick".into())));
        assert_eq!(heard("Open the blinds"), None);
        assert_eq!(heard("find a dentist"), None);
    }

    #[test]
    fn a_part_and_a_step_are_read() {
        let land = |app: Option<&str>, part: &str| {
            Some(Heard::Go(Going::Land { app: app.map(str::to_string), part: part.into() }))
        };
        assert_eq!(heard("Go to the message box"), land(None, "message box"));
        assert_eq!(heard("focus the search box in Slack"), land(Some("slack"), "search box"));
        let step = |app: Option<&str>, list: Option<&str>, back| {
            Some(Heard::Go(Going::Step {
                app: app.map(str::to_string),
                list: list.map(str::to_string),
                back,
            }))
        };
        assert_eq!(heard("Next tab"), step(None, Some("tab"), false));
        assert_eq!(
            heard("go to the previous workspace on Paseo"),
            step(Some("paseo"), Some("workspace"), true)
        );
        assert_eq!(heard("next one"), step(None, None, false));
        assert_eq!(heard("next week"), None);
    }

    #[test]
    fn back_and_send_are_the_whole_of_what_was_said() {
        assert_eq!(heard("Back."), Some(Heard::Go(Going::Back)));
        assert_eq!(heard("Go back"), Some(Heard::Go(Going::Back)));
        assert_eq!(heard("Send it!"), Some(Heard::Send));
        assert_eq!(heard("send it to Nora tomorrow"), None);
        assert_eq!(heard("Okay, dictate"), Some(Heard::Dictate));
        assert_eq!(heard("dictate a reply to Nora"), None);
        assert_eq!(heard("call me back"), None);
    }

    #[test]
    fn a_sentence_is_the_assistants_to_understand() {
        for said in [
            "",
            "What did Nick say on Slack?",
            "go to the meeting notes from last week and tell me what we decided in them",
            "open a new note about the trip",
        ] {
            let read = heard(said);
            assert!(read.is_none(), "{said:?}: {read:?}");
        }
    }
}
