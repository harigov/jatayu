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
    /// Nothing opens when the search button is clicked.
    broken: bool,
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
            broken: false,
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
            lines.push(line(
                if self.looked_up.is_empty() { "Find anybody" } else { &self.looked_up },
                360.0,
                200.0,
            ));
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

    fn beside(&mut self, by: isize) {
        let at = self.people.iter().position(|p| *p == self.open).unwrap() as isize;
        let count = self.people.len() as isize;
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
        windows.sort_by_key(|w| !w.front);
        Ok(windows)
    }

    async fn raise(&mut self, window: &Window) -> Result<(), String> {
        self.front = if window.id == "chat" { "chat" } else { "editor" };
        self.did.push(format!("raise {}", window.id));
        Ok(())
    }

    async fn field(&mut self, _: &Window) -> Field {
        match self.keyboard {
            _ if self.silent => Field::None,
            At::Nowhere => Field::None,
            _ => Field::Text { cursor: Some(self.cursor()) },
        }
    }

    async fn read(&mut self, _: &Window) -> Result<Vec<Line>, String> {
        Ok(self.lines())
    }

    async fn click(&mut self, _: &Window, at: (f32, f32)) -> Result<(), String> {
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
            None if at.1 > 740.0 => self.keyboard = At::Message,
            None => {}
        }
        Ok(())
    }

    async fn press(&mut self, _: &Window, keys: &[String]) -> Result<(), String> {
        let keys = keys.join("+");
        self.did.push(format!("press {keys}"));
        match (keys.as_str(), self.keyboard) {
            (_, At::Terminal) => {}
            ("ctrl+k", _) if self.ctrl_k => self.keyboard = At::Finder,
            ("escape", At::Finder) => self.to(self.open),
            ("alt+down", _) if self.archives => {
                let gone = self.people.iter().position(|p| *p == self.open).unwrap();
                self.people.remove(gone);
                self.open = self.people[gone % self.people.len()];
            }
            ("alt+down", _) => self.beside(1),
            ("alt+up", _) if !self.archives => self.beside(-1),
            ("enter", At::Message) => self.draft.clear(),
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
    maps: &mut Vec<AppMap>,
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
