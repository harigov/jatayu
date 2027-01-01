//! What is known of one application: where to click to get somewhere in it,
//! and which of its shortcuts have been seen to do the same.
//!
//! It is facts about the application and never what was in it: no person, no
//! chat, no picture. It is kept on the computer it describes, since shortcuts
//! follow the keyboard, the version and what the person has changed, and a map
//! being there at all is their leave to go places in that application.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::names::{is, is_part, plain, same_kind, same_sort};
use super::{Line, Rect, keys};

/// What is known of one application.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppMap {
    /// The application as the system names it, for good.
    pub id: String,
    /// As people name it.
    pub app: String,
    /// When they let Jatayu in.
    pub since: Option<Timestamp>,
    /// Its window has been looked at: what follows is what was found.
    pub looked: bool,
    pub lists: Vec<List>,
    pub parts: Vec<Part>,
    /// Where the name of what is open in it is written.
    pub heading: Option<Spot>,
    /// The system has said, at least once, that a field in it has the
    /// keyboard. Until it has, its saying that none does is not believed: some
    /// applications never tell it.
    pub tells: bool,
    /// Shortcuts that did not do what was said of them, and are not offered
    /// again.
    pub dropped: Vec<String>,
}

/// A list of names in it: its workspaces, its chats, its tabs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct List {
    /// What is in it, one of them: "workspace".
    pub of: String,
    /// What to click for a field to look a name up in.
    pub finder: Option<Spot>,
    /// The shortcut for the same.
    pub key: Option<Key>,
    /// Where its names are on show without looking one up.
    pub strip: Option<Strip>,
    pub next: Option<Key>,
    pub previous: Option<Key>,
}

/// A part of the window the keyboard can be put in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Part {
    /// "message box".
    pub name: String,
    pub spot: Option<Spot>,
    pub key: Option<Key>,
    /// It is where people write, and where to end up in this application.
    pub main: bool,
}

/// Somewhere in the window to click: by the words on it, and, for when they
/// are not there -- an icon has none, and a draft hides those of a message
/// box -- by what it is next to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    /// The words on it. With "\u{2026}" at the end they are only how it begins: a
    /// message box that says who it is for.
    #[serde(default)]
    pub words: Option<String>,
    pub by: By,
    /// How far it is from that, in the desktop's units.
    pub across: f32,
    pub down: f32,
}

/// What a [`Spot`] is measured from: a corner, which holds when the window is
/// another size, or a label of the application's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum By {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Label { words: String },
}

/// Part of the window from top to bottom, this far in from one side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Strip {
    pub right: bool,
    pub from: f32,
    pub to: f32,
}

/// A shortcut, who said so, and how far it is trusted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Key {
    pub keys: Vec<String>,
    /// The website it was read on, "its own list", or "you".
    pub from: String,
    /// They said it may be used.
    pub allowed: bool,
    /// It has been seen to do what was said of it.
    pub proved: bool,
}

/// What a shortcut is said to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "of", rename_all = "camelCase")]
pub enum Does {
    /// Look a name up: what kind of name.
    Find(String),
    /// Put the keyboard in this part.
    Land(String),
    Next(String),
    Previous(String),
}

impl Does {
    /// "finds a channel", "goes to the message box".
    pub fn said(&self) -> String {
        match self {
            Does::Find(of) => format!("finds a {of}"),
            Does::Land(part) => format!("goes to the {part}"),
            Does::Next(of) => format!("goes to the next {of}"),
            Does::Previous(of) => format!("goes to the previous {of}"),
        }
    }
}

/// Somebody says this shortcut does this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    pub does: Does,
    pub keys: Vec<String>,
    pub from: String,
}

/// What a look at the window found.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Looked {
    pub lists: Vec<List>,
    pub parts: Vec<Part>,
    pub heading: Option<Spot>,
}

impl AppMap {
    pub fn new(id: &str, app: &str, since: Timestamp) -> Self {
        Self { id: id.into(), app: app.into(), since: Some(since), ..Self::default() }
    }

    /// Take in what a look at the window found. What was known of places is
    /// replaced; the shortcuts are kept.
    pub fn look(&mut self, looked: Looked) {
        let before = std::mem::take(&mut self.lists);
        self.lists = looked.lists;
        for old in before {
            match self.nearest(&old.of).map(|at| &mut self.lists[at]) {
                Some(list) => {
                    list.key = list.key.take().or(old.key);
                    list.next = list.next.take().or(old.next);
                    list.previous = list.previous.take().or(old.previous);
                }
                None if old.key.is_some() || old.next.is_some() || old.previous.is_some() => {
                    self.lists.push(List { finder: None, strip: None, ..old });
                }
                None => {}
            }
        }
        let before = std::mem::take(&mut self.parts);
        self.parts = looked.parts;
        for old in before {
            if let Some(part) = self.parts.iter_mut().find(|p| same_kind(&p.name, &old.name)) {
                part.key = old.key;
            }
        }
        self.heading = looked.heading;
        self.looked = true;
    }

    /// Take in what somebody says a shortcut does, not yet to be used. Says
    /// whether it is anything new: one that could do more than go somewhere,
    /// one that was tried and did not, and one there is a better answer for
    /// already are left out. What the person says of their own keys is the
    /// better answer, whatever a page said and whatever came of it before.
    pub fn claim(&mut self, claim: Claim, mac: bool) -> bool {
        if !keys::may_go(&claim.keys, mac) {
            return false;
        }
        let theirs = claim.from == FROM_THEM;
        let its_own = claim.from == ITS_OWN_LIST;
        let written = keys::written(&claim.keys);
        if theirs {
            self.dropped.retain(|keys| *keys != written);
        }
        if self.dropped.contains(&written) {
            return false;
        }
        let key = Key { keys: claim.keys, from: claim.from, allowed: false, proved: false };
        let slot = match &claim.does {
            Does::Find(of) => {
                // Whatever a page calls what it finds, it is looked up where the
                // window has the one place to look things up.
                let only = match self.lists.as_slice() {
                    [only] => only.finder.is_some() && only.key.is_none(),
                    _ => false,
                };
                if only { &mut self.lists[0].key } else { &mut self.list_of(of).key }
            }
            Does::Next(of) => &mut self.list_of(of).next,
            Does::Previous(of) => &mut self.list_of(of).previous,
            Does::Land(name) => {
                let part = match self.parts.iter().position(|p| is_part(&p.name, name)) {
                    Some(part) => &mut self.parts[part],
                    // A part nothing was seen of cannot be proved.
                    None => return false,
                };
                &mut part.key
            }
        };
        // The application's own list is over a page's word, but not over what has
        // been seen to work.
        let stays = |known: &Key| known.allowed && !theirs && (known.proved || !its_own);
        let better = |known: &Key| known.keys == key.keys || stays(known);
        if slot.as_ref().is_some_and(better) {
            return false;
        }
        *slot = Some(key);
        true
    }

    /// The list of these: of the same kind, or else of the same sort.
    fn nearest(&self, of: &str) -> Option<usize> {
        let by = |same: fn(&str, &str) -> bool| self.lists.iter().position(|l| same(&l.of, of));
        by(same_kind).or_else(|| by(same_sort))
    }

    /// The list of these, made if there is none.
    fn list_of(&mut self, of: &str) -> &mut List {
        let at = self.nearest(of);
        let at = at.unwrap_or_else(|| {
            self.lists.push(List { of: plain(of), ..List::default() });
            self.lists.len() - 1
        });
        &mut self.lists[at]
    }

    /// The list of `of`, or the one to look in when nothing was said of it or
    /// none is known by that word: the first that can be looked in.
    pub fn list(&self, of: Option<&str>) -> Option<&List> {
        let said = of.and_then(|of| self.nearest(of)).map(|at| &self.lists[at]);
        said.or_else(|| self.lists.iter().find(|l| l.can_find())).or(self.lists.first())
    }

    /// The list that has this `key`, for the next of its names or the one
    /// before: that of `of`, or the first that has one when nothing was said.
    pub fn stepping(&self, of: Option<&str>, key: fn(&List) -> &Option<Key>) -> Option<&List> {
        let has = |list: &&List| key(list).is_some();
        if let Some(of) = of {
            return self.nearest(of).map(|at| &self.lists[at]).filter(has);
        }
        self.lists.iter().find(has)
    }

    pub fn part(&self, said: &str) -> Option<&Part> {
        let parts = || self.parts.iter();
        parts()
            .find(|p| same_kind(&p.name, said))
            .or_else(|| parts().find(|p| is_part(&p.name, said)))
    }

    /// Where people write in it.
    pub fn main(&self) -> Option<&Part> {
        self.parts.iter().find(|p| p.main)
    }

    fn keys(&self) -> impl Iterator<Item = (Does, &Key)> {
        let lists = self.lists.iter().flat_map(|l| {
            [
                l.key.as_ref().map(|k| (Does::Find(l.of.clone()), k)),
                l.next.as_ref().map(|k| (Does::Next(l.of.clone()), k)),
                l.previous.as_ref().map(|k| (Does::Previous(l.of.clone()), k)),
            ]
        });
        let parts =
            self.parts.iter().map(|p| p.key.as_ref().map(|k| (Does::Land(p.name.clone()), k)));
        lists.chain(parts).flatten()
    }

    fn keys_mut(&mut self) -> impl Iterator<Item = &mut Option<Key>> {
        let lists = self.lists.iter_mut().flat_map(|l| [&mut l.key, &mut l.next, &mut l.previous]);
        lists.chain(self.parts.iter_mut().map(|p| &mut p.key))
    }

    /// The shortcuts they have not been asked about yet.
    pub fn offered(&self) -> Vec<Claim> {
        self.claims(|key| !key.allowed)
    }

    fn claims(&self, which: impl Fn(&Key) -> bool) -> Vec<Claim> {
        self.keys()
            .filter(|(_, key)| which(key))
            .map(|(does, key)| Claim { does, keys: key.keys.clone(), from: key.from.clone() })
            .collect()
    }

    /// They said these may be used. Only the ones they were shown.
    pub fn allow(&mut self, shown: &[Claim]) {
        let offered = self.offered();
        let shown: Vec<_> = offered.into_iter().filter(|c| shown.contains(c)).collect();
        for key in self.keys_mut().flatten() {
            if shown.iter().any(|c| c.keys == key.keys && c.from == key.from) {
                key.allowed = true;
            }
        }
    }

    /// This shortcut did what was said of it.
    pub fn prove(&mut self, keys: &[String]) {
        for key in self.keys_mut().flatten().filter(|k| k.keys == keys) {
            key.proved = true;
        }
    }

    /// This one did not: it is not used again, nor offered.
    pub fn drop_key(&mut self, keys: &[String]) {
        for key in self.keys_mut().filter(|k| k.as_ref().is_some_and(|k| k.keys == keys)) {
            *key = None;
        }
        self.dropped.push(super::keys::written(keys));
    }

    /// What is known, in plain words, a line each.
    pub fn said(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for list in self.lists.iter().filter(|l| l.finder.is_some() || l.strip.is_some()) {
            lines.push(match &list.finder {
                Some(Spot { words: Some(words), .. }) => {
                    format!(
                        "To find a {}, click \u{201c}{words}\u{201d} and type its name",
                        list.of
                    )
                }
                Some(_) => {
                    format!("To find a {}, click its search button and type its name", list.of)
                }
                None => format!("A {} is clicked in the list at the side", list.of),
            });
        }
        for part in self.parts.iter().filter(|p| p.spot.is_some()) {
            lines.push(format!("Where the {} is", part.name));
        }
        for (does, key) in self.keys() {
            let state = match (key.allowed, key.proved) {
                (false, _) => "not used: you haven\u{2019}t said it may be",
                (true, false) => "not tried yet",
                (true, true) => "seen to work",
            };
            let (keys, from) = (super::keys::written(&key.keys), &key.from);
            lines.push(format!("{keys} {}, from {from}: {state}", does.said()));
        }
        lines
    }
}

/// Who says what a shortcut does, when it is no page.
pub const FROM_THEM: &str = "you";
pub const ITS_OWN_LIST: &str = "its own list";

impl List {
    /// Whether a name can be looked up in it.
    pub fn can_find(&self) -> bool {
        self.finder.is_some() || self.key.as_ref().is_some_and(|k| k.allowed)
    }
}

impl Spot {
    /// The spot at `at` in a window of `size`, by the words on it if it has
    /// any, and by `label`, or the nearest corner.
    pub fn at(at: Rect, words: Option<&str>, label: Option<&Line>, size: (f32, f32)) -> Self {
        let (x, y) = at.middle();
        let words = words.map(str::to_string);
        if let Some(label) = label {
            let (from_x, from_y) = label.at.middle();
            let by = By::Label { words: label.text.clone() };
            return Self { words, by, across: x - from_x, down: y - from_y };
        }
        let (right, low) = (x > size.0 / 2.0, y > size.1 / 2.0);
        let by = match (right, low) {
            (false, false) => By::TopLeft,
            (true, false) => By::TopRight,
            (false, true) => By::BottomLeft,
            (true, true) => By::BottomRight,
        };
        let (from_x, from_y) = by.corner(size);
        Self { words, by, across: x - from_x, down: y - from_y }
    }

    /// Where it is now, in a window of `size` that says `lines`.
    pub fn find(&self, lines: &[Line], size: (f32, f32)) -> Option<(f32, f32)> {
        if let Some(line) = self.words_in(lines, size) {
            return Some(line.at.middle());
        }
        self.measured(lines, size)
    }

    /// Where it is by what it is next to.
    fn measured(&self, lines: &[Line], size: (f32, f32)) -> Option<(f32, f32)> {
        let (from_x, from_y) = match &self.by {
            By::Label { words } => one(lines, words)?.at.middle(),
            corner => corner.corner(size),
        };
        let (x, y) = (from_x + self.across, from_y + self.down);
        (x > 0.0 && y > 0.0 && x < size.0 && y < size.1).then_some((x, y))
    }

    /// The line with the words on it, when they are there to be read.
    pub fn words_in<'a>(&self, lines: &'a [Line], size: (f32, f32)) -> Option<&'a Line> {
        let words = self.words.as_deref()?;
        if let Some(line) = one(lines, words) {
            return Some(line);
        }
        let begins = plain(words.strip_suffix('\u{2026}')?);
        let (_, y) = self.measured(lines, size)?;
        lines.iter().find(|line| {
            (line.at.middle().1 - y).abs() < BESIDE
                && plain(&line.text)
                    .strip_prefix(&begins)
                    .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric()))
        })
    }

    /// Whether `at` is in the same place as this: beside it on the same line,
    /// as the cursor in a wide field is.
    pub fn is_at(&self, at: &Rect, lines: &[Line], size: (f32, f32)) -> bool {
        self.find(lines, size).is_some_and(|(_, y)| (at.middle().1 - y).abs() < BESIDE)
    }
}

/// How far apart, up and down, two things in one field can be.
const BESIDE: f32 = 36.0;

/// The one line that says `words`. `None` when several do.
fn one<'a>(lines: &'a [Line], words: &str) -> Option<&'a Line> {
    let mut found = lines.iter().filter(|line| is(&line.text, words));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

impl By {
    fn corner(&self, size: (f32, f32)) -> (f32, f32) {
        match self {
            By::TopLeft | By::Label { .. } => (0.0, 0.0),
            By::TopRight => (size.0, 0.0),
            By::BottomLeft => (0.0, size.1),
            By::BottomRight => size,
        }
    }
}

impl Strip {
    /// Whether `at` is in it, in a window `wide` across.
    pub fn holds(&self, at: &Rect, wide: f32) -> bool {
        let (x, _) = at.middle();
        let x = if self.right { wide - x } else { x };
        (self.from..self.to).contains(&x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: f32, y: f32) -> Line {
        Line { text: text.into(), at: Rect { x, y, width: 100.0, height: 20.0 } }
    }

    fn claim(does: Does, keys: &[&str]) -> Claim {
        let keys = keys.iter().map(|k| k.to_string()).collect();
        Claim { does, keys, from: "chat.example".into() }
    }

    fn map() -> AppMap {
        let mut map = AppMap::new("chat", "Chat", Timestamp::UNIX_EPOCH);
        map.look(Looked {
            lists: vec![List { of: "channel".into(), ..List::default() }],
            parts: vec![Part { name: "message box".into(), main: true, ..Part::default() }],
            heading: None,
        });
        map
    }

    #[test]
    fn a_spot_is_found_by_its_words_wherever_they_have_moved() {
        let size = (1000.0, 800.0);
        let drawn = [line("Message the agent", 300.0, 760.0)];
        let spot = Spot::at(drawn[0].at, Some("Message the agent"), None, size);
        assert_eq!(spot.by, By::BottomLeft);
        let moved = [line("Message the agent", 300.0, 500.0)];
        assert_eq!(spot.find(&moved, size), Some((350.0, 510.0)));
        // A draft hides the words, and then it is where it was from the corner,
        // whatever size the window is now.
        assert_eq!(
            spot.find(&[line("half a thought", 300.0, 560.0)], (1000.0, 600.0)),
            Some((350.0, 570.0))
        );
        // Words said twice say nothing of which.
        let twice = [line("Message the agent", 0.0, 0.0), line("Message the agent", 0.0, 300.0)];
        assert_eq!(spot.find(&twice, size), Some((350.0, 770.0)));
    }

    #[test]
    fn a_box_that_says_who_it_is_for_is_known_by_how_it_begins() {
        let size = (1000.0, 800.0);
        let at = Rect { x: 300.0, y: 760.0, width: 200.0, height: 20.0 };
        let spot = Spot::at(at, Some("Message\u{2026}"), None, size);
        assert!(spot.words_in(&[line("Message #general", 300.0, 760.0)], size).is_some());
        assert!(
            spot.words_in(&[line("Message #general", 300.0, 200.0)], size).is_none(),
            "said in a chat"
        );
        assert!(spot.words_in(&[line("Messages are kept", 300.0, 760.0)], size).is_none());
        assert!(spot.is_at(&Rect { x: 310.0, y: 758.0, width: 1.0, height: 18.0 }, &[], size));
        assert!(!spot.is_at(&Rect { x: 310.0, y: 20.0, width: 1.0, height: 18.0 }, &[], size));
    }

    #[test]
    fn an_icon_is_found_by_the_label_beside_it() {
        let size = (1000.0, 800.0);
        let label = line("Workspaces", 20.0, 40.0);
        let icon = Rect { x: 200.0, y: 40.0, width: 20.0, height: 20.0 };
        let spot = Spot::at(icon, None, Some(&label), size);
        assert_eq!(spot.find(&[line("Workspaces", 20.0, 140.0)], size), Some((210.0, 150.0)));
        assert_eq!(spot.find(&[], size), None, "nothing to measure from");
    }

    #[test]
    fn a_strip_is_measured_from_its_own_side() {
        let left = Strip { right: false, from: 0.0, to: 260.0 };
        let right = Strip { right: true, from: 0.0, to: 300.0 };
        let row = Rect { x: 10.0, y: 0.0, width: 100.0, height: 10.0 };
        assert!(left.holds(&row, 1000.0) && !right.holds(&row, 1000.0));
        assert!(!left.holds(&Rect { x: 300.0, ..row }, 1000.0));
        assert!(right.holds(&Rect { x: 800.0, ..row }, 1000.0));
    }

    #[test]
    fn a_shortcut_is_offered_once_and_used_only_when_allowed() {
        let mut map = map();
        assert!(map.claim(claim(Does::Find("channel".into()), &["ctrl", "k"]), false));
        assert!(!map.claim(claim(Does::Find("channel".into()), &["ctrl", "k"]), false), "known");
        assert!(map.claim(claim(Does::Next("channels".into()), &["alt", "down"]), false));
        assert!(!map.claim(claim(Does::Next("channel".into()), &["ctrl", "w"]), false), "closes");
        assert!(!map.claim(claim(Does::Land("sidebar".into()), &["f6"]), false), "never seen");
        assert!(!map.lists[0].can_find(), "not before they say so");
        let shown = map.offered();
        assert_eq!(shown.len(), 2);
        map.allow(&shown[..1]);
        assert!(map.lists[0].can_find());
        assert_eq!(map.offered().len(), 1, "the one they were not shown waits");
        map.prove(&["ctrl".into(), "k".into()]);
        assert!(map.lists[0].key.as_ref().unwrap().proved);
    }

    #[test]
    fn a_shortcut_that_did_not_work_is_not_offered_again() {
        let mut map = map();
        let find = claim(Does::Find("channel".into()), &["ctrl", "k"]);
        assert!(map.claim(find.clone(), false));
        map.drop_key(&find.keys);
        assert_eq!(map.lists[0].key, None);
        assert!(!map.claim(find, false));
    }

    #[test]
    fn a_second_look_keeps_the_shortcuts() {
        let mut map = map();
        map.claim(claim(Does::Find("channel".into()), &["ctrl", "k"]), false);
        map.claim(claim(Does::Next("tab".into()), &["ctrl", "tab"]), false);
        let strip = Some(Strip { right: false, from: 0.0, to: 200.0 });
        let list = List { of: "channels".into(), strip, ..List::default() };
        map.look(Looked { lists: vec![list], ..Looked::default() });
        assert!(map.lists[0].key.is_some() && map.lists[0].strip == strip);
        assert!(map.list(Some("tab")).unwrap().next.is_some());
        assert!(map.parts.is_empty());
    }

    #[test]
    fn it_can_be_read_in_plain_words() {
        let mut map = map();
        map.claim(claim(Does::Find("channel".into()), &["ctrl", "k"]), false);
        let said = map.said().join("\n");
        assert!(said.contains("Ctrl+K finds a channel, from chat.example: not used"), "{said}");
    }
}
