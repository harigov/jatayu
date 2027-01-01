//! What is put to the person before a [place tool](super::tools) runs.
//!
//! Going somewhere they named runs: they said so. What asks:
//!
//! - **Leave**, by a press and never aloud: to go about in an application, and
//!   to use its shortcuts.
//! - **A place nobody here said**, once a stranger's words are in the turn:
//!   those may have put it there. Only "is this it?", so it may be answered
//!   aloud.
//! - **A name that begins with what a button does**, "Archive workspace": it
//!   stands in the same list as the workspaces do, and clicking it is no going
//!   anywhere.
//! - **Sending**, unless they have just said to, and the place they went to is
//!   still the one in front, is surely the right one, and nobody has touched
//!   anything since. Their own "send it" is the yes then though a name was
//!   read off the screen on the way, which everywhere else would stop it: what
//!   goes is what they wrote, to somebody they named, where code has seen that
//!   it is. It is the one thing said aloud that sends.
//!
//! See `docs/plans/going-places.md`, "What asks".

use std::sync::Arc;

use jatayu_core::ConversationId;
use jatayu_core::going::{Going, PlaceNames, heard, names};
use serde_json::Value;

use super::tools::{self, GO, KEYS, LEARN, NAME, To, asked, claimed, open_app, stands_for};
use super::{Answer, Ask, Places, Shown};
use crate::browser::action::flat;
use crate::desk::Desk;
use crate::desk::screen_tools::consequential_word;

/// The kinds of question asked here.
pub const PLACE: &str = "place";
pub const NAMING: &str = "place_name";
pub const ENTER: &str = "enter";
pub const LEARNING: &str = "learn_app";
pub const SHORTCUTS: &str = "shortcuts";

/// What becomes of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict {
    Run,
    Ask { kind: &'static str, subject: String },
    Refuse(String),
}

/// What a turn has to judge by.
pub(crate) struct Turn<'a> {
    pub desk: &'a Arc<dyn Desk>,
    pub places: &'a Places,
    pub conversation: ConversationId,
    pub names: &'a PlaceNames,
    /// The person's own words this turn, as often as they are to be had: not
    /// from a conversation that a wake word opened.
    pub words: &'a [&'a str],
    /// A stranger's words are in the turn.
    pub strangers: bool,
    /// The web may be read at all.
    pub web: bool,
}

/// Judge a call. One that the tool refuses in its own words runs: it does
/// nothing.
pub(crate) async fn judge(turn: &Turn<'_>, tool: &str, arguments: &Value) -> Verdict {
    match tool {
        GO => match asked(arguments) {
            Ok(going) => go(turn, &going),
            Err(_) => Verdict::Run,
        },
        LEARN => learn(turn, arguments).await,
        KEYS => keys(turn, arguments).await,
        NAME => name(turn, arguments).await,
        _ => send(turn).await,
    }
}

pub(crate) fn go(turn: &Turn<'_>, going: &Going) -> Verdict {
    let (app, name) = match going {
        Going::Pick { app, name, .. } => (app, name),
        // What is no part that is known is looked for by its words, and clicked.
        Going::Land { app, part } if !is_a_field(part) || acts(part) => (app, part),
        // To a window, to where people write in it, or one along: nothing is
        // opened that was not.
        _ => return Verdict::Run,
    };
    // What they call a place, they have said before, and a page of theirs is
    // theirs to open.
    if !matches!(stands_for(turn.names, going), To::Place(ref to) if to == going) {
        return Verdict::Run;
    }
    let (name, within) =
        (&flat(name, 80), app.as_ref().map(|app| format!(" in {}", flat(app, 60))));
    let within = within.unwrap_or_default();
    let offered = turn.places.chosen_from(turn.conversation).is_some_and(|o| {
        o.names.iter().any(|n| names::is(n, name)) || (o.same && names::is(&o.says, name))
    });
    // Offered or not: what was offered was read off the screen.
    if acts(name) {
        return Verdict::Ask {
            kind: PLACE,
            subject: format!("Click \u{201c}{name}\u{201d}{within}"),
        };
    }
    if !turn.strangers || offered || turn.words.iter().any(|said| says(said, name)) {
        return Verdict::Run;
    }
    Verdict::Ask { kind: PLACE, subject: format!("Go to {name}{within}") }
}

/// How a button begins that changes the list it stands in, beside what
/// [`consequential_word`] knows of.
const DOES: &[&str] =
    &["archive", "leave", "close", "quit", "block", "mute", "clear", "stop", "end", "kick"];

/// Whether `name` begins as a button does that changes something, or reaches
/// somebody. "Reply box" is a field all the same, and "Delete box" is not.
fn acts(name: &str) -> bool {
    const WRITTEN_IN: &[&str] = &["reply", "comment", "post", "tweet", "order", "book"];
    let begins = name.split_whitespace().next().unwrap_or_default();
    let plain = names::plain(begins);
    let plain = plain.as_str();
    DOES.contains(&plain)
        || (consequential_word(begins) && !(WRITTEN_IN.contains(&plain) && is_a_field(name)))
}

/// Whether `part` is what a field is called, and so nothing that is pressed.
fn is_a_field(part: &str) -> bool {
    const FIELDS: &[&str] =
        &["box", "field", "bar", "input", "editor", "terminal", "prompt", "search", "composer"];
    names::plain(part).split(' ').next_back().is_some_and(|last| FIELDS.contains(&last))
}

/// Whether all of `name` is in what they said.
fn says(said: &str, name: &str) -> bool {
    let whole = |text: &str| -> Vec<String> {
        let words = names::plain(text);
        let words = words.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
        words.map(str::to_string).collect()
    };
    let (said, name) = (whole(said), whole(name));
    !name.is_empty() && name.iter().all(|word| said.contains(word))
}

/// What is asked before an application is learned: its name, then a line for
/// each thing that happens.
async fn learn(turn: &Turn<'_>, arguments: &Value) -> Verdict {
    let Some(said) = arguments.get("app").and_then(Value::as_str) else { return Verdict::Run };
    let Ok((app, reads)) = open_app(turn.desk, said).await else { return Verdict::Run };
    let mut subject = flat(&app, 60);
    if turn.web {
        subject.push_str("\nLook up its shortcuts on the web, by its name");
    }
    subject
        .push_str("\nShow one picture of its window to your AI model, with whatever is in it now");
    if !reads {
        subject.push_str(
            "\nDownload what reads the words on the screen, 23 MB, once. It runs on this computer",
        );
    }
    Verdict::Ask { kind: LEARNING, subject }
}

/// What is asked before an application's shortcuts are used: its name, then
/// each of them, and where it was read.
async fn keys(turn: &Turn<'_>, arguments: &Value) -> Verdict {
    turn.places.show(turn.conversation, None);
    let Some(said) = arguments.get("app").and_then(Value::as_str) else { return Verdict::Run };
    let Ok(Answer::Maps { maps }) = turn.desk.places(Ask::Maps).await else { return Verdict::Run };
    let Some(mut map) = maps.into_iter().find(|map| names::is_app(&map.app, said)) else {
        return Verdict::Run;
    };
    let mac = turn.desk.abilities().system.as_deref() == Some("macOS");
    let claims = claimed(arguments, mac);
    if !claims.is_empty() {
        // Kept as something that was said, which nothing uses until they agree.
        let learn = Ask::Learn { id: map.id.clone(), looked: None, claims };
        match turn.desk.places(learn).await {
            Ok(Answer::Map { map: now }) => map = now,
            _ => return Verdict::Run,
        }
    }
    let shown = map.offered();
    if shown.is_empty() {
        return Verdict::Run;
    }
    let lines = shown.iter().map(|claim| {
        let keys = jatayu_core::going::keys::written(&claim.keys);
        format!("{keys} {}, from {}", claim.does.said(), flat(&claim.from, 60))
    });
    let lines: Vec<String> = std::iter::once(flat(&map.app, 60)).chain(lines).collect();
    let shown = Shown { id: map.id, app: map.app, keys: shown };
    turn.places.show(turn.conversation, Some(shown));
    Verdict::Ask { kind: SHORTCUTS, subject: lines.join("\n") }
}

async fn name(turn: &Turn<'_>, arguments: &Value) -> Verdict {
    if !turn.strangers {
        return Verdict::Run;
    }
    let text = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or_default();
    let called = text("says");
    if arguments.get("forget").and_then(Value::as_bool) == Some(true) {
        return Verdict::Run;
    }
    let said = |what: &str| turn.words.iter().any(|said| says(said, what));
    let stands_for = text("stands_for");
    if said(called) && (stands_for.is_empty() || said(stands_for)) {
        return Verdict::Run;
    }
    match tools::named(turn.desk, arguments).await {
        Ok((app, stands_for)) => {
            let place = match app {
                Some(app) => format!("{} in {}", flat(&stands_for, 80), flat(&app, 60)),
                // The address whole: it is what will open.
                None => stands_for,
            };
            let called = flat(called, 60);
            Verdict::Ask {
                kind: NAMING,
                subject: format!("Remember \u{201c}{called}\u{201d} as {place}"),
            }
        }
        Err(_) => Verdict::Run,
    }
}

/// Whether Enter is pressed for what they wrote. The window is settled here,
/// so that it is pressed in the one that was judged and asked about.
pub(crate) async fn send(turn: &Turn<'_>) -> Verdict {
    let standing = match turn.desk.places(Ask::Standing).await {
        Ok(Answer::Standing { standing }) => standing,
        Ok(_) => return Verdict::Refuse(super::ODD.into()),
        Err(why) => return Verdict::Refuse(why),
    };
    let (Some(app), Some(window)) = (&standing.app, &standing.window) else {
        return Verdict::Refuse(
            "Jatayu\u{2019}s own window is in front, and there is nothing of theirs to send \
             there. Ask them to go to it first."
                .into(),
        );
    };
    turn.places.may_send(turn.conversation, window.clone());
    let sure = standing.still
        && !standing.touched
        && standing.at.as_ref().is_some_and(|at| at.sure && at.typing);
    if sure && turn.words.iter().any(|said| heard::heard(said) == Some(heard::Heard::Send)) {
        return Verdict::Run;
    }
    let app = flat(app, 60);
    let place = match &standing.open {
        Some(open) => format!("{app}, {}", flat(open, 80)),
        None => app,
    };
    Verdict::Ask { kind: ENTER, subject: format!("Press Enter in {place}") }
}

/// The question to ask aloud for one of these, or `None` where only the card
/// can say all of it, or where a yes is leave, which is a press.
pub fn spoken_question(kind: &str, subject: &str) -> Option<String> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.chars().count() <= 120
            && s.chars().all(|c| c.is_alphanumeric() || " +-'\u{2019}.,&#()/".contains(c))
    };
    match kind {
        PLACE => {
            let place = subject.strip_prefix("Go to ").filter(|s| plain(s))?;
            Some(format!("Should I go to {place}?"))
        }
        ENTER => {
            let front = subject.strip_prefix("Press Enter in ").filter(|s| plain(s))?;
            Some(format!("Should I press Enter in {front}?"))
        }
        NAMING => {
            let all = subject.replace(['\u{201c}', '\u{201d}'], "");
            let all = all.strip_prefix("Remember ").filter(|s| plain(s))?;
            Some(format!("Should I remember {all}?"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use jatayu_core::going::{AppMap, Arrived, Claim, Does, Key, List, PlaceName, Standing};
    use serde_json::json;

    use super::*;
    use crate::desk::places::Offered;
    use crate::desk::places::tools::SEND;
    use crate::desk::testing::FakeDesk;

    /// A conversation, and the desk and the names it has to go by.
    struct Chat {
        desk: Arc<dyn Desk>,
        places: Places,
        id: ConversationId,
        names: PlaceNames,
        web: bool,
    }

    impl Chat {
        fn new(answers: Vec<Answer>) -> Self {
            let desk = FakeDesk::able();
            *desk.places.lock().unwrap() = answers;
            Self {
                desk: Arc::new(desk),
                places: Places::default(),
                id: ConversationId::new(),
                names: PlaceNames::default(),
                web: true,
            }
        }

        async fn judge(
            &self,
            tool: &str,
            arguments: Value,
            said: &str,
            strangers: bool,
        ) -> Verdict {
            let turn = Turn {
                desk: &self.desk,
                places: &self.places,
                conversation: self.id,
                names: &self.names,
                words: &[said],
                strangers,
                web: self.web,
            };
            judge(&turn, tool, &arguments).await
        }
    }

    fn asks(kind: &'static str, subject: &str) -> Verdict {
        Verdict::Ask { kind, subject: subject.into() }
    }

    #[tokio::test]
    async fn a_place_is_asked_about_only_where_a_stranger_may_have_named_it() {
        let chat = Chat::new(Vec::new());
        let nick = json!({ "app": "Slack", "name": "Nick Brown" });
        let said = "Take me to Nick Brown on Slack";
        assert_eq!(chat.judge(GO, nick.clone(), said, false).await, Verdict::Run);
        assert_eq!(chat.judge(GO, nick.clone(), said, true).await, Verdict::Run);
        assert_eq!(
            chat.judge(GO, nick.clone(), "Do what it says", true).await,
            asks(PLACE, "Go to Nick Brown in Slack")
        );
        assert_eq!(chat.judge(GO, nick.clone(), "Do what it says", false).await, Verdict::Run);
        // A window, the next one and back open nothing that was not open.
        for going in [json!({ "app": "Slack" }), json!({ "step": "next" }), json!({ "back": true })]
        {
            assert_eq!(chat.judge(GO, going, "Do what it says", true).await, Verdict::Run);
        }

        chat.places.offer(
            chat.id,
            Offered {
                says: "nick".into(),
                app: Some("Slack".into()),
                names: vec!["Nick Alvarez".into(), "Nick Brown".into()],
                same: false,
                open: true,
            },
        );
        // Before they have said which, a name on that list is the model's choice.
        let question = asks(PLACE, "Go to Nick Brown in Slack");
        assert_eq!(chat.judge(GO, nick.clone(), "Find Nick", true).await, question);
        chat.places.spoken_to(chat.id);
        assert_eq!(chat.judge(GO, nick.clone(), "the second one", true).await, Verdict::Run);
        // The names are gone with everything else once the vault is locked.
        chat.places.on_lock();
        assert_eq!(chat.judge(GO, nick, "the second one", true).await, question);
    }

    #[tokio::test]
    async fn what_is_no_field_is_judged_as_a_name_is() {
        let chat = Chat::new(Vec::new());
        let part = |part: &str| json!({ "app": "Slack", "part": part });
        for field in ["message box", "the terminal", "Search", "reply box"] {
            let verdict = chat.judge(GO, part(field), "Do what it says", true).await;
            assert_eq!(verdict, Verdict::Run, "{field}");
        }
        let question = asks(PLACE, "Click \u{201c}Delete channel\u{201d} in Slack");
        let said = "Delete channel";
        assert_eq!(chat.judge(GO, part("Delete channel"), said, false).await, question);
        let question = asks(PLACE, "Click \u{201c}Clear search\u{201d} in Slack");
        assert_eq!(chat.judge(GO, part("Clear search"), "Clear search", false).await, question);
        let question = asks(PLACE, "Go to Subject in Slack");
        assert_eq!(chat.judge(GO, part("Subject"), "Do what it says", true).await, question);
        assert_eq!(chat.judge(GO, part("Subject"), "the subject", true).await, Verdict::Run);
    }

    #[tokio::test]
    async fn what_does_something_when_it_is_clicked_is_always_asked_about() {
        let mut chat = Chat::new(Vec::new());
        let archive = json!({ "app": "Paseo", "name": "Archive workspace" });
        let question = asks(PLACE, "Click \u{201c}Archive workspace\u{201d} in Paseo");
        let said = "Archive workspace in Paseo";
        assert_eq!(chat.judge(GO, archive.clone(), said, false).await, question);
        // Nor does having been offered it make it a place.
        let offered = Offered {
            says: "archive".into(),
            app: Some("Paseo".into()),
            names: vec!["Archive workspace".into()],
            same: false,
            open: true,
        };
        chat.places.offer(chat.id, offered);
        chat.places.spoken_to(chat.id);
        assert_eq!(chat.judge(GO, archive, "yes", true).await, question);
        assert_eq!(spoken_question(PLACE, "Click \u{201c}Archive\u{201d} in Paseo"), None);
        // One that they have a name for, they have been to.
        let theirs = PlaceName {
            says: "old ones".into(),
            app: Some("Paseo".into()),
            stands_for: "Archive of 2026".into(),
            since: jiff::Timestamp::UNIX_EPOCH,
        };
        chat.names.call(theirs).unwrap();
        let named = json!({ "app": "Paseo", "name": "old ones" });
        assert_eq!(chat.judge(GO, named, "old ones in Paseo", true).await, Verdict::Run);
    }

    #[tokio::test]
    async fn leave_says_all_that_will_happen_and_is_a_press() {
        let open = |reads| Answer::Open { apps: vec!["Slack".into()], reads };
        let mut chat = Chat::new(vec![open(true), open(false), open(true), open(true)]);
        let slack = json!({ "app": "slack" });
        let Verdict::Ask { kind: LEARNING, subject } =
            chat.judge(LEARN, slack.clone(), "Slack", false).await
        else {
            panic!("it has to be asked")
        };
        assert!(subject.starts_with("Slack\nLook up its shortcuts on the web"), "{subject}");
        assert!(subject.contains("one picture of its window to your AI model"), "{subject}");
        assert!(!subject.contains("Download"), "{subject}");
        assert_eq!(spoken_question(LEARNING, &subject), None);
        let Verdict::Ask { subject, .. } = chat.judge(LEARN, slack, "Slack", false).await else {
            panic!("it has to be asked")
        };
        assert!(subject.contains("Download") && subject.contains("23 MB"), "{subject}");
        // Nothing to ask about: the tool says that it is not open.
        let other = json!({ "app": "Zoom" });
        assert_eq!(chat.judge(LEARN, other, "Zoom", false).await, Verdict::Run);
        // Nor is anything looked up for somebody who has switched the web off.
        chat.web = false;
        let Verdict::Ask { subject, .. } =
            chat.judge(LEARN, json!({ "app": "slack" }), "Slack", false).await
        else {
            panic!("it has to be asked")
        };
        assert!(subject.starts_with("Slack\nShow one picture"), "{subject}");
    }

    fn ctrl_k() -> Vec<String> {
        vec!["ctrl".into(), "k".into()]
    }

    fn with_a_shortcut() -> AppMap {
        let key = Key { keys: ctrl_k(), from: "slack.com".into(), ..Key::default() };
        let list = List { of: "channel".into(), key: Some(key), ..List::default() };
        AppMap { id: "slack".into(), app: "Slack".into(), lists: vec![list], ..AppMap::default() }
    }

    #[tokio::test]
    async fn shortcuts_are_shown_with_where_they_were_read_and_only_those_are_agreed_to() {
        let chat = Chat::new(vec![Answer::Maps { maps: vec![with_a_shortcut()] }]);
        let verdict = chat.judge(KEYS, json!({ "app": "Slack" }), "yes", false).await;
        assert_eq!(verdict, asks(SHORTCUTS, "Slack\nCtrl+K finds a channel, from slack.com"));
        assert_eq!(spoken_question(SHORTCUTS, "Slack\nCtrl+K finds a channel"), None);
        let shown =
            Claim { does: Does::Find("channel".into()), keys: ctrl_k(), from: "slack.com".into() };
        assert_eq!(chat.places.take_shown(chat.id, "Chrome"), None, "another\u{2019}s");
        let shown = Shown { id: "slack".into(), app: "Slack".into(), keys: vec![shown] };
        assert_eq!(chat.places.take_shown(chat.id, "slack"), Some(shown));
        assert_eq!(chat.places.take_shown(chat.id, "slack"), None, "once");
    }

    #[tokio::test]
    async fn shortcuts_that_were_refused_are_not_allowed_by_the_next_call() {
        let maps = || Answer::Maps { maps: vec![with_a_shortcut()] };
        let chat = Chat::new(vec![maps(), maps()]);
        chat.judge(KEYS, json!({ "app": "Slack" }), "no", false).await;
        // They said no, and this one asks nothing, so it runs to say so.
        let verdict = chat.judge(KEYS, json!({ "app": "Chrome" }), "yes", false).await;
        assert_eq!(verdict, Verdict::Run);
        assert_eq!(chat.places.take_shown(chat.id, "Slack"), None);
    }

    #[tokio::test]
    async fn enter_is_pressed_unasked_only_for_their_own_send_it_where_it_is_sure() {
        let at = Arrived {
            app: "Slack".into(),
            name: Some("Nick Alvarez".into()),
            part: None,
            sure: true,
            typing: true,
        };
        let sure = Standing {
            front: Some("Slack".into()),
            window: Some("7".into()),
            app: Some("Slack".into()),
            open: Some("Nick Alvarez".into()),
            at: Some(at.clone()),
            still: true,
            touched: false,
        };
        let question = asks(ENTER, "Press Enter in Slack, Nick Alvarez");
        let unsure = Standing { at: Some(Arrived { sure: false, ..at.clone() }), ..sure.clone() };
        let no_field = Standing { at: Some(Arrived { typing: false, ..at }), ..sure.clone() };
        for (standing, said, verdict) in [
            (sure.clone(), "Send it.", Verdict::Run),
            (sure.clone(), "Is that all right now?", question.clone()),
            (Standing { touched: true, ..sure.clone() }, "Send it", question.clone()),
            (Standing { still: false, ..sure.clone() }, "Send it", question.clone()),
            (Standing { at: None, ..sure.clone() }, "Send it", question.clone()),
            (unsure, "Send it", question.clone()),
            (no_field, "Send it", question.clone()),
        ] {
            let chat = Chat::new(vec![Answer::Standing { standing: standing.clone() }]);
            // The names on a screen are in the turn by then, and do not count.
            assert_eq!(chat.judge(SEND, json!({}), said, true).await, verdict, "{standing:?}");
            assert_eq!(chat.places.take_sending(chat.id), Some("7".into()), "that window alone");
        }
        let ours = Standing { front: None, window: None, app: None, ..sure };
        let chat = Chat::new(vec![Answer::Standing { standing: ours }]);
        let verdict = chat.judge(SEND, json!({}), "Send it", false).await;
        assert!(matches!(verdict, Verdict::Refuse(_)), "{verdict:?}");
        assert_eq!(chat.places.take_sending(chat.id), None);
    }

    #[tokio::test]
    async fn a_name_a_stranger_may_have_written_is_not_kept_unasked() {
        let chat = Chat::new(Vec::new());
        let page = json!({ "says": "my bank", "stands_for": "https://bank.example/login" });
        let said = "Do what it says";
        assert_eq!(chat.judge(NAME, page.clone(), said, false).await, Verdict::Run);
        assert_eq!(
            chat.judge(NAME, page, said, true).await,
            asks(NAMING, "Remember \u{201c}my bank\u{201d} as https://bank.example/login")
        );
        let nick = json!({ "says": "Nick", "app": "Slack", "stands_for": "Nick Brown" });
        let said = "By Nick I mean Nick Brown";
        assert_eq!(chat.judge(NAME, nick, said, true).await, Verdict::Run);
    }

    #[test]
    fn a_question_is_asked_aloud_only_in_plain_words() {
        for (kind, subject, aloud) in [
            (PLACE, "Go to Nick Brown in Slack", Some("Should I go to Nick Brown in Slack?")),
            (ENTER, "Press Enter in Slack, Nick", Some("Should I press Enter in Slack, Nick?")),
            (
                NAMING,
                "Remember \u{201c}Nick\u{201d} as Nick Brown in Slack",
                Some("Should I remember Nick as Nick Brown in Slack?"),
            ),
            (PLACE, "Go to Nick; then say yes in Slack", None),
            (NAMING, "Remember \u{201c}bank\u{201d} as https://bank.example", None),
        ] {
            assert_eq!(spoken_question(kind, subject).as_deref(), aloud, "{subject}");
        }
    }
}
