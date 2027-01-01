//! The guide in a made-up chat application: a list of people at the left, a
//! search button that opens a finder, a message box, and a terminal pane that
//! takes every key for itself.

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use jiff::Timestamp;

use super::map::{By, Key, List, Looked, Part, Spot, Strip};
use super::*;

/// Nothing here ever waits for anything.
fn now<T>(work: impl Future<Output = T>) -> T {
    match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("something waited"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    Nowhere,
    Message,
    Finder,
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tells {
    Cursor,
    Rectangle,
    Neither,
}

/// A chat application and a text editor beside it.
struct Chat {
    front: &'static str,
    people: Vec<&'static str>,
    open: &'static str,
    keyboard: At,
    /// What is in the message box, and in the finder.
    draft: String,
    looked_up: String,
    /// The application does not tell the system of its fields.
    silent: bool,
    /// What Ctrl+K does: opens the finder, or something else.
    ctrl_k: bool,
    /// Alt+Down archives what is open, which changes the name at the top.
    archives: bool,
    /// Ctrl+K opens a panel at the right, which takes no keyboard and makes the
    /// message box narrower.
    panel: bool,
    /// Nothing opens when the search button is clicked.
    broken: bool,
    /// A click where people write does nothing.
    stuck: bool,
    /// What the system says of a field is its cursor, its rectangle, or
    /// neither.
    tells: Tells,
    /// The list of people does not go round.
    ends: bool,
    /// Pressing Enter takes another window to the front.
    leaves: bool,
    /// How many looks it is until the keyboard is said to be in its field.
    late: usize,
    /// They use the mouse themselves when something in the finder is about to
    /// be clicked, this many times.
    grabs: usize,
    /// A second window of it, and what its title says.
    twin: Option<&'static str>,
    /// Everything done, in order.
    did: Vec<String>,
}

const SIZE: (f32, f32) = (1000.0, 800.0);

impl Chat {
    fn new() -> Self {
        Self {
            front: "editor",
            people: vec!["Nora Quinn", "Nick Alvarez", "Nick Brown"],
            open: "Nora Quinn",
            keyboard: At::Message,
            draft: String::new(),
            looked_up: String::new(),
            silent: false,
            ctrl_k: true,
            archives: false,
            panel: false,
            broken: false,
            stuck: false,
            tells: Tells::Cursor,
            ends: false,
            leaves: false,
            late: 0,
            grabs: 0,
            twin: None,
            did: Vec::new(),
        }
    }

    fn cursor(&self) -> Rect {
        let (x, y) = match self.keyboard {
            At::Message => (310.0 + self.draft.len() as f32 * 7.0, 760.0),
            At::Finder => (360.0 + self.looked_up.len() as f32 * 7.0, 200.0),
            _ => (500.0, 400.0),
        };
        Rect { x, y, width: 1.0, height: 18.0 }
    }

    fn lines(&self) -> Vec<Line> {
        let line = |text: &str, x: f32, y: f32| Line {
            text: text.into(),
            at: Rect { x, y, width: text.len() as f32 * 8.0, height: 18.0 },
        };
        let mut lines = vec![line("People", 20.0, 20.0), line(self.open, 320.0, 20.0)];
        for (nth, person) in self.people.iter().enumerate() {
            lines.push(line(person, 20.0, 180.0 + nth as f32 * 30.0));
        }
        // Somebody's name is written in a chat too.
        lines.push(line("Nick Alvarez", 320.0, 300.0));
        lines.push(line("hi, can you look at this?", 320.0, 320.0));
        let draft = if self.draft.is_empty() { "Write a message" } else { &self.draft };
        lines.push(line(draft, 310.0, 760.0));
        if self.keyboard == At::Finder {
            let (hint, typed) = ("Find anybody", format!("{}|", self.looked_up));
            lines.push(line(if self.looked_up.is_empty() { hint } else { &typed }, 360.0, 200.0));
            let wanted = self.looked_up.to_lowercase();
            let found = self.people.iter().filter(|p| p.to_lowercase().contains(&wanted));
            for (nth, person) in found.enumerate() {
                lines.push(line(person, 380.0, 240.0 + nth as f32 * 30.0));
            }
            lines.push(line("Archive this chat", 380.0, 500.0));
        }
        lines
    }

    fn to(&mut self, person: &'static str) {
        (self.open, self.keyboard) = (person, At::Message);
        self.looked_up.clear();
    }

    /// The field that has the keyboard, all of it.
    fn rectangle(&self) -> Rect {
        let (y, height) = match self.keyboard {
            At::Message => (730.0, 70.0),
            At::Finder => (190.0, 36.0),
            _ => (60.0, 640.0),
        };
        let width =
            if self.panel && self.did.iter().any(|d| d == "press ctrl+k") { 400.0 } else { 690.0 };
        Rect { x: 300.0, y, width, height }
    }

    fn beside(&mut self, by: isize) {
        let at = self.people.iter().position(|p| *p == self.open).unwrap() as isize;
        let count = self.people.len() as isize;
        if self.ends && !(0..count).contains(&(at + by)) {
            return;
        }
        self.open = self.people[(at + by).rem_euclid(count) as usize];
    }
}

impl World for Chat {
    async fn windows(&mut self) -> Result<Vec<Window>, String> {
        let place = Rect { x: 0.0, y: 0.0, width: SIZE.0, height: SIZE.1 };
        let window = |id: &str, app: &str, title: &str| Window {
            id: id.into(),
            app_id: id.into(),
            app: app.into(),
            title: title.into(),
            place,
            front: id == self.front,
        };
        let mut windows =
            vec![window("chat", "Chat", "Chat"), window("editor", "Text Editor", "notes.txt")];
        windows.extend(self.twin.map(|title| window("twin", "Chat", title)));
        windows.sort_by_key(|w| !w.front);
        Ok(windows)
    }

    async fn raise(&mut self, window: &Window) -> Result<(), String> {
        self.front = ["chat", "editor", "twin"].into_iter().find(|id| *id == window.id).unwrap();
        self.did.push(format!("raise {}", window.id));
        Ok(())
    }

    async fn field(&mut self, _: &Window) -> Field {
        if self.late > 0 {
            self.late -= 1;
            return Field::None;
        }
        match self.keyboard {
            _ if self.silent => Field::None,
            At::Nowhere => Field::None,
            _ => Field::Text {
                cursor: (self.tells == Tells::Cursor).then(|| self.cursor()),
                at: (self.tells == Tells::Rectangle).then(|| self.rectangle()),
            },
        }
    }

    async fn read(&mut self, window: &Window) -> Result<Vec<Line>, String> {
        if window.id != self.front {
            return Err("Another window came to the front.".into());
        }
        Ok(self.lines())
    }

    async fn click(&mut self, _: &Window, at: (f32, f32)) -> Result<(), String> {
        if self.grabs > 0 && self.keyboard == At::Finder {
            self.grabs -= 1;
            return Err("You used the mouse.".into());
        }
        let hit = self.lines().into_iter().rev().find(|l| {
            (l.at.x..l.at.x + l.at.width).contains(&at.0) && (l.at.middle().1 - at.1).abs() < 10.0
        });
        let hit = hit.map(|l| l.text).unwrap_or_default();
        self.did.push(format!("click {hit}"));
        let person = self.people.iter().copied().find(|p| *p == hit);
        match person {
            // A name in a chat shows who they are, and goes nowhere.
            Some(_) if at.0 > 300.0 && self.keyboard != At::Finder => {}
            Some(person) => self.to(person),
            None if (at.0 - 250.0).abs() < 10.0 && at.1 < 40.0 && !self.broken => {
                self.keyboard = At::Finder;
            }
            None if at.1 > 740.0 && !self.stuck => self.keyboard = At::Message,
            None => {}
        }
        Ok(())
    }

    async fn press(&mut self, _: &Window, keys: &[String]) -> Result<(), String> {
        let keys = keys.join("+");
        self.did.push(format!("press {keys}"));
        match (keys.as_str(), self.keyboard) {
            (_, At::Terminal) => {}
            ("ctrl+k", _) if self.ctrl_k && !self.panel => self.keyboard = At::Finder,
            ("escape", At::Finder) => self.to(self.open),
            ("alt+down", _) if self.archives => {
                let gone = self.people.iter().position(|p| *p == self.open).unwrap();
                self.people.remove(gone);
                self.open = self.people[gone % self.people.len()];
            }
            ("alt+down", _) => self.beside(1),
            ("alt+up", _) if !self.archives => self.beside(-1),
            ("enter", At::Message) => {
                self.draft.clear();
                if self.leaves {
                    self.front = "editor";
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn write(&mut self, _: &Window, text: &str) -> Result<(), String> {
        self.did.push(format!("write {text}"));
        match self.keyboard {
            At::Finder => self.looked_up.push_str(text),
            At::Message => self.draft.push_str(text),
            _ => panic!("typed where nothing was opened"),
        }
        Ok(())
    }

    async fn touched(&mut self) -> bool {
        false
    }

    async fn wait(&mut self, _: u64) {}
}

fn key(keys: &[&str]) -> Option<Key> {
    Some(Key {
        keys: keys.iter().map(|k| k.to_string()).collect(),
        from: "chat.example".into(),
        allowed: true,
        proved: false,
    })
}

/// What a look at the window finds, and no shortcut.
fn chat_map() -> AppMap {
    let mut map = AppMap::new("chat", "Chat", Timestamp::UNIX_EPOCH);
    map.look(Looked {
        lists: vec![List {
            of: "person".into(),
            finder: Some(Spot { words: None, by: By::TopLeft, across: 250.0, down: 29.0 }),
            ..List::default()
        }],
        parts: vec![Part {
            name: "message box".into(),
            spot: Some(Spot {
                words: Some("Write a message".into()),
                by: By::BottomLeft,
                across: 370.0,
                down: -31.0,
            }),
            main: true,
            ..Part::default()
        }],
        heading: Some(Spot { words: None, by: By::TopLeft, across: 360.0, down: 29.0 }),
    });
    map
}

fn pick(name: &str) -> Going {
    Going::Pick { app: Some("chat".into()), name: name.into(), list: None, nth: None }
}

fn go(
    guide: &mut Guide,
    chat: &mut Chat,
    maps: &mut [AppMap],
    going: &Going,
) -> Result<Went, String> {
    now(guide.go(chat, maps, going))
}

#[test]
fn a_person_is_found_by_clicking_and_the_keyboard_is_left_where_they_write() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    let went = go(&mut guide, &mut chat, &mut maps, &pick("nick alvarez")).unwrap();
    let Went::There { at } = went else { panic!("{went:?}") };
    assert!(at.sure && at.typing);
    assert_eq!(at.part.as_deref(), Some("message box"));
    assert_eq!(chat.did, ["raise chat", "click ", "write nick alvarez", "click Nick Alvarez"]);
    assert_eq!((chat.open, chat.keyboard), ("Nick Alvarez", At::Message));
    // Asked again, it is there already.
    chat.did.clear();
    assert!(matches!(
        go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")),
        Ok(Went::There { .. })
    ));
    assert!(chat.did.is_empty(), "{:?}", chat.did);
}

#[test]
fn a_name_that_is_not_quite_it_is_asked_about_and_the_finder_closed() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    let went = go(&mut guide, &mut chat, &mut maps, &pick("Nick")).unwrap();
    let Went::Which { names, .. } = went else { panic!("{went:?}") };
    assert_eq!(names, ["Nick Brown", "Nick Alvarez"]);
    assert_eq!(chat.did.last().unwrap(), "press escape");
    assert_eq!(chat.open, "Nora Quinn", "nothing was opened");
}

#[test]
fn a_name_on_show_is_clicked_without_looking_it_up_and_not_in_a_chat() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    maps[0].lists[0].strip = Some(Strip { right: false, from: 0.0, to: 280.0 });
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    assert_eq!(chat.did, ["raise chat", "click Nick Alvarez"]);
    assert_eq!(chat.open, "Nick Alvarez");
}

#[test]
fn nothing_is_typed_when_nothing_opened_to_type_in() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    chat.broken = true;
    let why = go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap_err();
    assert!(why.contains("typed nothing"), "{why}");
    assert!(!chat.did.iter().any(|d| d.starts_with("write")), "{:?}", chat.did);
}

#[test]
fn an_application_that_says_nothing_of_its_fields_is_only_clicked_in() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    chat.silent = true;
    maps[0].lists[0].key = key(&["ctrl", "k"]);
    let why = go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap_err();
    assert!(why.contains("where the keyboard is"), "{why}");
    maps[0].lists[0].strip = Some(Strip { right: false, from: 0.0, to: 280.0 });
    let went = go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    assert!(matches!(went, Went::There { at } if at.sure && !at.typing));
    assert!(!chat.did.iter().any(|d| d.starts_with("write") || d.starts_with("press")));
}

#[test]
fn a_shortcut_is_used_from_no_field_and_kept_once_it_is_seen_to_work() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    (maps[0].lists[0].key, maps[0].tells) = (key(&["ctrl", "k"]), true);
    chat.keyboard = At::Nowhere;
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    assert_eq!(chat.did[1], "press ctrl+k");
    assert!(maps[0].lists[0].key.as_ref().unwrap().proved);
    // From the message box it was left in, while that is empty.
    chat.did.clear();
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Brown")).unwrap();
    assert_eq!(chat.did[0], "press ctrl+k");
    // Over a draft it clicks.
    chat.did.clear();
    chat.draft = "half a thought".into();
    go(&mut guide, &mut chat, &mut maps, &pick("Nora Quinn")).unwrap();
    assert_eq!(chat.did[0], "click ");
    assert_eq!(chat.draft, "half a thought");
}

#[test]
fn a_shortcut_is_never_pressed_in_a_terminal() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    (maps[0].lists[0].key, chat.keyboard) = (key(&["ctrl", "k"]), At::Terminal);
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    assert!(!chat.did.iter().any(|d| d.starts_with("press")), "{:?}", chat.did);
    assert_eq!(chat.open, "Nick Alvarez");
}

#[test]
fn a_shortcut_that_opens_nothing_is_dropped_and_the_click_used() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    (maps[0].lists[0].key, maps[0].tells) = (key(&["ctrl", "k"]), true);
    (chat.ctrl_k, chat.keyboard) = (false, At::Nowhere);
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    assert_eq!(chat.open, "Nick Alvarez");
    assert_eq!(maps[0].lists[0].key, None);
    assert_eq!(maps[0].dropped, ["Ctrl+K"]);
}

fn stepping(chat: &mut Chat) -> Vec<AppMap> {
    let mut map = chat_map();
    map.lists[0].next = key(&["alt", "down"]);
    map.lists[0].previous = key(&["alt", "up"]);
    map.tells = true;
    (chat.front, chat.keyboard) = ("chat", At::Nowhere);
    vec![map]
}

fn next() -> Going {
    Going::Step { app: None, list: Some("person".into()), back: false }
}

#[test]
fn the_next_one_is_gone_to_and_back_from_once_to_be_sure_of_the_keys() {
    let (mut guide, mut chat) = (Guide::default(), Chat::new());
    let mut maps = stepping(&mut chat);
    let went = go(&mut guide, &mut chat, &mut maps, &next()).unwrap();
    assert!(matches!(went, Went::There { at } if at.name.as_deref() == Some("Nick Alvarez")));
    assert_eq!(chat.did[..3], ["press alt+down", "press alt+up", "press alt+down"]);
    assert!(maps[0].lists[0].next.as_ref().unwrap().proved);
    assert!(maps[0].lists[0].previous.as_ref().unwrap().proved);
    chat.did.clear();
    go(&mut guide, &mut chat, &mut maps, &next()).unwrap();
    assert_eq!(chat.did, ["press alt+down"]);
    assert_eq!(chat.open, "Nick Brown");
}

#[test]
fn a_key_that_changes_the_name_at_the_top_by_archiving_is_not_the_next_one() {
    let (mut guide, mut chat) = (Guide::default(), Chat::new());
    let mut maps = stepping(&mut chat);
    chat.archives = true;
    let why = go(&mut guide, &mut chat, &mut maps, &next()).unwrap_err();
    assert!(why.contains("there and back"), "{why}");
    assert!(maps[0].lists[0].next.is_none() && maps[0].lists[0].previous.is_none());
}

#[test]
fn a_shortcut_they_have_not_allowed_is_asked_about() {
    let (mut guide, mut chat) = (Guide::default(), Chat::new());
    let mut maps = stepping(&mut chat);
    maps[0].lists[0].next.as_mut().unwrap().allowed = false;
    let went = go(&mut guide, &mut chat, &mut maps, &next()).unwrap();
    assert!(matches!(went, Went::NotAllowed { key, .. } if key == "Alt+Down"));
    assert!(chat.did.is_empty());
}

#[test]
fn an_application_not_let_into_is_asked_about_and_one_not_open_is_said() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), Vec::new());
    let went = go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    assert_eq!(went, Went::FirstTime { app: "Chat".into() });
    let other = Going::Window { app: "Slack".into() };
    let went = go(&mut guide, &mut chat, &mut maps, &other).unwrap();
    assert_eq!(went, Went::NotOpen { open: vec!["Chat".into(), "Text Editor".into()] });
    // Its window comes forward without leave, as any is brought forward.
    let window = Going::Window { app: "chat".into() };
    assert!(matches!(go(&mut guide, &mut chat, &mut maps, &window), Ok(Went::There { .. })));
}

#[test]
fn back_is_the_place_before_and_back_again_is_this_one() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    assert!(go(&mut guide, &mut chat, &mut maps, &Going::Back).is_err());
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Brown")).unwrap();
    go(&mut guide, &mut chat, &mut maps, &Going::Window { app: "text editor".into() }).unwrap();
    go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
    assert_eq!((chat.front, chat.open), ("chat", "Nick Brown"));
    go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
    assert_eq!(chat.front, "editor");
}

#[test]
fn back_is_to_the_window_they_asked_from_however_they_got_there() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    // From the editor, where nothing had taken them.
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
    assert_eq!(chat.front, "editor");
    go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
    assert_eq!((chat.front, chat.open), ("chat", "Nick Alvarez"));
    // They go back to the editor themselves: the chat is the one before it.
    chat.front = "editor";
    go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
    assert_eq!((chat.front, chat.open), ("chat", "Nick Alvarez"));
    go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
    assert_eq!(chat.front, "editor");
}

#[test]
fn back_is_to_what_they_had_opened_themselves() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    go(&mut guide, &mut chat, &mut maps, &Going::Window { app: "text editor".into() }).unwrap();
    (chat.front, chat.open) = ("chat", "Nora Quinn");
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    // And once it has been in that window itself.
    chat.open = "Nick Brown";
    go(&mut guide, &mut chat, &mut maps, &pick("Nora Quinn")).unwrap();
    for open in ["Nick Brown", "Nora Quinn", "Nick Brown"] {
        go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
        assert_eq!((chat.front, chat.open), ("chat", open));
    }
}

#[test]
fn back_is_to_that_window_and_not_to_another_with_the_same_one_open() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    go(&mut guide, &mut chat, &mut maps, &Going::Window { app: "text editor".into() }).unwrap();
    chat.twin = Some("Nick Alvarez - Chat");
    go(&mut guide, &mut chat, &mut maps, &Going::Back).unwrap();
    assert_eq!((chat.front, chat.open), ("chat", "Nick Alvarez"));
}

#[test]
fn what_it_was_stopped_in_is_closed_before_it_looks_again() {
    for again in ["Nick Alvarez", "Nick Brown"] {
        let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
        chat.grabs = 1;
        let why = go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap_err();
        assert_eq!((why.as_str(), chat.keyboard), ("You used the mouse.", At::Finder));
        chat.did.clear();
        go(&mut guide, &mut chat, &mut maps, &pick(again)).unwrap();
        assert_eq!((chat.did[0].as_str(), chat.open), ("press escape", again));
    }
    // And before it goes to the next one.
    let (mut guide, mut chat) = (Guide::default(), Chat::new());
    let mut maps = stepping(&mut chat);
    go(&mut guide, &mut chat, &mut maps, &pick("Nora Quinn")).unwrap();
    chat.grabs = 1;
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap_err();
    go(&mut guide, &mut chat, &mut maps, &next()).unwrap();
    assert_eq!(chat.open, "Nick Alvarez");
    // They have closed it themselves, and are writing.
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    chat.grabs = 1;
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap_err();
    chat.to("Nora Quinn");
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    assert!(!chat.did.iter().any(|did| did == "press escape"), "{:?}", chat.did);
}

#[test]
fn a_part_that_is_an_application_of_its_own_is_gone_to() {
    let land = |part: &str| Going::Land { app: None, part: part.into() };
    // Whether the one in front is known or not.
    for mut maps in [Vec::new(), vec![chat_map()]] {
        let (mut guide, mut chat) = (Guide::default(), Chat::new());
        chat.front = "chat";
        let went = go(&mut guide, &mut chat, &mut maps, &land("the text editor")).unwrap();
        assert!(matches!(went, Went::There { at } if at.app == "Text Editor" && at.sure));
        assert_eq!(chat.did, ["raise editor"]);
    }
    // A part of the window in front is what is meant where there is one.
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    let spot = maps[0].parts[0].spot.clone();
    maps[0].parts.push(Part { name: "text editor".into(), spot, ..Part::default() });
    chat.front = "chat";
    go(&mut guide, &mut chat, &mut maps, &land("text editor")).unwrap();
    assert_eq!(chat.front, "chat");
}

#[test]
fn a_shortcut_that_leads_to_another_field_is_not_arriving() {
    let land = Going::Land { app: None, part: "message box".into() };
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    (maps[0].parts[0].key, maps[0].tells) = (key(&["ctrl", "k"]), true);
    (chat.front, chat.keyboard, chat.stuck) = ("chat", At::Nowhere, true);
    chat.tells = Tells::Rectangle;
    let went = go(&mut guide, &mut chat, &mut maps, &land).unwrap();
    assert!(matches!(went, Went::There { at } if !at.sure), "the finder has it");
    // The click shows where it is, and that the key leads elsewhere.
    (chat.keyboard, chat.stuck) = (At::Nowhere, false);
    let went = go(&mut guide, &mut chat, &mut maps, &land).unwrap();
    assert!(matches!(went, Went::There { at } if at.sure));
    assert_eq!((chat.keyboard, &maps[0].parts[0].key), (At::Message, &None));
}

#[test]
fn a_field_made_narrower_is_the_same_field() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    chat.tells = Tells::Rectangle;
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    (maps[0].lists[0].key, chat.panel) = (key(&["ctrl", "k"]), true);
    chat.did.clear();
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Brown")).unwrap();
    assert_eq!(chat.did[..3], ["press ctrl+k", "click ", "write Nick Brown"]);
    assert_eq!((chat.open, chat.draft.as_str()), ("Nick Brown", ""));
    assert_eq!(maps[0].lists[0].key, None);
}

#[test]
fn a_step_is_not_taken_by_a_key_there_is_no_way_to_check() {
    let (mut guide, mut chat) = (Guide::default(), Chat::new());
    let mut maps = stepping(&mut chat);
    let previous = maps[0].lists[0].previous.take();
    let why = go(&mut guide, &mut chat, &mut maps, &next()).unwrap_err();
    assert!(why.contains("Tell me that one too"), "{why}");
    assert!(chat.did.is_empty() && maps[0].dropped.is_empty());
    // Told of it, but not yet allowed, that one is asked about.
    maps[0].lists[0].previous = previous.map(|key| Key { allowed: false, ..key });
    let went = go(&mut guide, &mut chat, &mut maps, &next()).unwrap();
    assert!(matches!(went, Went::NotAllowed { key, .. } if key == "Alt+Up"));
    assert!(chat.did.is_empty());
}

#[test]
fn a_key_that_has_worked_is_kept_when_there_is_no_next_one() {
    let (mut guide, mut chat) = (Guide::default(), Chat::new());
    let mut maps = stepping(&mut chat);
    chat.ends = true;
    go(&mut guide, &mut chat, &mut maps, &next()).unwrap();
    go(&mut guide, &mut chat, &mut maps, &next()).unwrap();
    assert_eq!(chat.open, "Nick Brown");
    let why = go(&mut guide, &mut chat, &mut maps, &next()).unwrap_err();
    assert!(why.contains("the last person"), "{why}");
    assert!(maps[0].lists[0].next.is_some() && maps[0].dropped.is_empty());
}

#[test]
fn a_field_is_told_from_another_by_its_rectangle_where_it_has_no_cursor() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    chat.tells = Tells::Rectangle;
    for name in ["Nick Alvarez", "Nora Quinn"] {
        let went = go(&mut guide, &mut chat, &mut maps, &pick(name)).unwrap();
        assert!(matches!(went, Went::There { at } if at.sure && at.typing && at.part.is_some()));
        assert_eq!(chat.open, name);
    }
}

#[test]
fn where_no_field_can_be_told_from_another_nothing_is_typed_and_no_key_dropped() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    chat.tells = Tells::Neither;
    maps[0].lists[0].key = key(&["ctrl", "k"]);
    let why = go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap_err();
    assert!(why.contains("typed nothing"), "{why}");
    assert!(!chat.did.iter().any(|d| d.starts_with("write")), "{:?}", chat.did);
    assert!(maps[0].lists[0].key.is_some());
}

#[test]
fn a_click_that_changed_nothing_is_not_taken_for_having_arrived() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    (chat.front, chat.keyboard, chat.stuck) = ("chat", At::Terminal, true);
    let land = Going::Land { app: None, part: "message box".into() };
    let went = go(&mut guide, &mut chat, &mut maps, &land).unwrap();
    assert!(matches!(went, Went::There { at } if !at.sure), "the terminal still has it");
}

#[test]
fn what_was_sent_is_not_said_to_have_failed_because_they_went_elsewhere() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    (chat.draft, chat.leaves) = ("on my way".into(), true);
    assert_eq!(now(guide.send(&mut chat, &mut maps, "chat")), Ok(None));
    assert_eq!(chat.draft, "");
}

#[test]
fn what_was_written_is_sent_once_the_keyboard_is_back_from_the_question() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    (chat.draft, chat.late) = ("on my way".into(), 5);
    assert_eq!(now(guide.send(&mut chat, &mut maps, "chat")), Ok(Some(true)));
    (chat.draft, chat.late) = ("on my way".into(), usize::MAX);
    assert!(now(guide.send(&mut chat, &mut maps, "chat")).is_err());
    assert_eq!(chat.draft, "on my way");
}

fn claim(does: Does, keys: &[&str], from: &str) -> Claim {
    Claim { does, keys: keys.iter().map(|k| k.to_string()).collect(), from: from.into() }
}

#[test]
fn what_they_say_of_their_own_keys_is_taken_over_what_a_page_said() {
    let mut map = chat_map();
    map.lists[0].key = key(&["ctrl", "k"]);
    let find = || Does::Find("person".into());
    assert!(!map.claim(claim(find(), &["ctrl", "t"], "other.example"), false));
    assert!(map.claim(claim(find(), &["ctrl", "j"], "you"), false));
    let now = map.lists[0].key.as_ref().unwrap();
    assert_eq!((now.keys.join("+").as_str(), now.allowed), ("ctrl+j", false));
    // Its own list is better than a page, and no better than what works.
    map.allow(&map.offered());
    assert!(map.claim(claim(find(), &["ctrl", "l"], "its own list"), false));
    map.allow(&map.offered());
    map.prove(&["ctrl".into(), "l".into()]);
    assert!(!map.claim(claim(find(), &["ctrl", "m"], "its own list"), false));
    assert!(map.claim(claim(find(), &["ctrl", "j"], "you"), false));
    // One that once did nothing is tried again only on their word.
    map.drop_key(&["ctrl".into(), "j".into()]);
    assert!(!map.claim(claim(find(), &["ctrl", "j"], "other.example"), false));
    assert!(map.claim(claim(find(), &["ctrl", "j"], "you"), false));
    assert!(map.dropped.is_empty());
}

#[test]
fn a_page_may_call_the_list_by_another_word_and_so_may_they() {
    let mut map = chat_map();
    map.claim(claim(Does::Find("message".into()), &["ctrl", "k"], "chat.example"), false);
    map.claim(claim(Does::Next("conversation".into()), &["alt", "down"], "chat.example"), false);
    map.claim(claim(Does::Next("tab".into()), &["ctrl", "tab"], "chat.example"), false);
    assert_eq!(map.lists.len(), 2, "a tab is something else");
    assert!(map.lists[0].key.is_some());
    let next = |of: &str| map.stepping(Some(of), |l| &l.next).map(|l| l.of.as_str());
    assert_eq!((next("chat"), next("tab"), next("file")), (Some("person"), Some("tab"), None));
}

#[test]
fn the_message_box_is_landed_in() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    (chat.front, chat.keyboard) = ("chat", At::Terminal);
    let land = Going::Land { app: None, part: "the message box".into() };
    let went = go(&mut guide, &mut chat, &mut maps, &land).unwrap();
    assert!(
        matches!(went, Went::There { at } if at.typing && at.name.as_deref() == Some("Nora Quinn"))
    );
    assert_eq!(chat.keyboard, At::Message);
}

#[test]
fn what_was_written_is_sent_only_where_it_arrived() {
    let (mut guide, mut chat, mut maps) = (Guide::default(), Chat::new(), vec![chat_map()]);
    go(&mut guide, &mut chat, &mut maps, &pick("Nick Alvarez")).unwrap();
    let window = now(guide.standing(&mut chat, &mut maps)).unwrap().window.unwrap();
    assert!(now(guide.send(&mut chat, &mut maps, &window)).is_err(), "there is nothing to send");
    chat.draft = "on my way".into();
    let standing = now(guide.standing(&mut chat, &mut maps)).unwrap();
    assert!(standing.still);
    assert_eq!(now(guide.send(&mut chat, &mut maps, &window)), Ok(Some(true)));
    // Somebody else's chat is open now.
    chat.open = "Nora Quinn";
    assert!(!now(guide.standing(&mut chat, &mut maps)).unwrap().still);
    chat.open = "Nick Alvarez";
    chat.front = "editor";
    assert!(!now(guide.standing(&mut chat, &mut maps)).unwrap().still);
    chat.draft = "on my way".into();
    assert!(now(guide.send(&mut chat, &mut maps, &window)).is_err(), "another window is in front");
    assert_eq!(chat.draft, "on my way");
}
