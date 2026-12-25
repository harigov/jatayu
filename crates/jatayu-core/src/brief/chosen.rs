//! What a brief is made of: the entries chosen for it, the kind of day it is
//! for, and the house rules and taps that steer the choice.
//!
//! Records only. `jatayu_assistant::brief` finds and chooses the entries; the
//! model words them and `jatayu_assistant::brief::check` holds it to them. See
//! `docs/plans/whole-life-briefs.md`.

use jiff::Span;
use jiff::civil::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::id::{EventId, ItemId, TaskId, ThreadId};
use crate::routine::Weekday;

/// What sort of day a brief is about, which decides what may be in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DayKind {
    #[default]
    Working,
    /// One of theirs off, a festival they keep, or a holiday. Work appears only
    /// if it cannot wait.
    Off,
    /// A hard one: a funeral, an operation. What has to be done, when to leave,
    /// no suggestions, and never the reason.
    Quiet,
}

/// What an entry is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    /// Somebody waits for an answer from them.
    Reply,
    /// They wait for something from somebody.
    Nudge,
    /// Something to do.
    Task,
    /// News they have not seen: mail that asks nothing.
    News,
    /// A birthday, a festival, a trip, a renewal: something to start in time.
    Occasion,
    /// Somebody to get in touch with.
    Person,
    /// Small things to do in one go.
    Errands,
}

/// One thing a brief says. Chosen in code; worded by the model, and by
/// [`BriefEntry::title`] where the model's words do not hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefEntry {
    /// What its line is tagged with in the model's answer: "n1", "w2".
    pub id: String,
    /// What it is from one day to the next: "thread:…", "task:…", "person:…",
    /// "occasion:…". What a tap is kept under, and how a suggestion that has been
    /// made is known.
    pub key: String,
    pub kind: EntryKind,
    /// The plain fact, as the app would say it.
    pub title: String,
    /// Who it is with, by name.
    #[serde(default)]
    pub who: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<EventId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<ItemId>,
    /// Where it was answered outside the app: a message, a document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// What is known of it, a line each: what the model words it from, and what
    /// its words are held to.
    #[serde(skip)]
    pub facts: Vec<String>,
    /// What they wrote, where that says it best.
    #[serde(skip)]
    pub quote: String,
    /// It cannot be left out, whatever the model would pick.
    #[serde(skip)]
    pub must: bool,
    /// It is somebody else's to do, and they wait for it.
    #[serde(skip)]
    pub waits: bool,
}

impl BriefEntry {
    pub fn new(kind: EntryKind, key: impl Into<String>, title: impl Into<String>) -> BriefEntry {
        BriefEntry {
            id: String::new(),
            key: key.into(),
            kind,
            title: title.into(),
            who: String::new(),
            by: None,
            by_time: None,
            thread_id: None,
            task_id: None,
            event_id: None,
            item_id: None,
            link: None,
            facts: Vec::new(),
            quote: String::new(),
            must: false,
            waits: false,
        }
    }
}

// ---- house rules ----------------------------------------------------------

/// The most festivals, and the most people who come first, somebody may list.
pub const MAX_HOUSE_LINES: usize = 40;

/// The longest name of a festival or of somebody.
const MAX_HOUSE_CHARS: usize = 80;

/// What somebody told their briefs about their life.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct HouseRules {
    /// The days they do not work.
    pub days_off: Vec<Weekday>,
    /// The festivals they keep, by the name a calendar gives them.
    pub festivals: Vec<String>,
    /// Who comes before anybody else, by name.
    pub first: Vec<String>,
    /// The evenings they keep for themselves.
    pub evenings: Vec<Weekday>,
    /// Whether a brief may look in the connected services that scheduled runs may
    /// use, for what has moved on of the things on its list.
    pub connections: bool,
}

impl Default for HouseRules {
    fn default() -> Self {
        HouseRules {
            days_off: vec![Weekday::Sat, Weekday::Sun],
            festivals: Vec::new(),
            first: Vec::new(),
            evenings: Vec::new(),
            connections: false,
        }
    }
}

impl HouseRules {
    /// The same, made acceptable: names trimmed, blanks and repeats left out, days in
    /// the order of the week.
    pub fn tidied(mut self) -> Self {
        for days in [&mut self.days_off, &mut self.evenings] {
            let named = std::mem::take(days);
            days.extend(Weekday::ALL.into_iter().filter(|d| named.contains(d)));
        }
        for list in [&mut self.festivals, &mut self.first] {
            let mut seen = std::collections::HashSet::new();
            for line in list.iter_mut() {
                *line = crate::text::one_line(line);
            }
            list.retain(|line| !line.is_empty() && seen.insert(line.to_lowercase()));
        }
        self
    }

    pub fn validate(&self) -> Result<()> {
        let too = |what: String| Err(crate::Error::Invalid(what));
        for (list, what) in [(&self.festivals, "festivals"), (&self.first, "people who come first")]
        {
            if list.len() > MAX_HOUSE_LINES {
                return too(format!("at most {MAX_HOUSE_LINES} {what} can be listed"));
            }
            if let Some(long) = list.iter().find(|l| l.chars().count() > MAX_HOUSE_CHARS) {
                return too(format!("\"{long}\" is longer than {MAX_HOUSE_CHARS} characters"));
            }
        }
        Ok(())
    }

    pub fn is_day_off(&self, day: Date) -> bool {
        self.days_off.contains(&Weekday::of(day))
    }
}

/// How long a tap is kept: an occasion said to be in hand comes round again next
/// year, and "not them" does not.
const MARK_DAYS: i64 = 300;

/// Something said to be in hand, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefMark {
    /// [`BriefEntry::key`].
    pub key: String,
    pub on: Date,
}

/// What briefs are steered by, kept once for the vault: the house rules, and what
/// has been tapped on a brief.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BriefBook {
    pub rules: HouseRules,
    /// What has been said to be in hand. Not raised again.
    pub in_hand: Vec<BriefMark>,
    /// Who is not to be suggested, for good.
    pub not_them: Vec<ItemId>,
    /// Days they asked to be left quiet.
    pub quiet: Vec<Date>,
}

/// A tap on a brief, or its undoing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "what")]
pub enum BriefTap {
    /// This is in hand: do not raise it.
    InHand { key: String, on: bool },
    /// Do not suggest this person.
    NotThem { item_id: ItemId, on: bool },
    /// Keep this day quiet.
    Quiet { day: Date, on: bool },
}

impl BriefBook {
    pub fn tap(&mut self, tap: BriefTap, today: Date) {
        match tap {
            BriefTap::InHand { key, on } => {
                self.in_hand.retain(|m| m.key != key);
                if on {
                    self.in_hand.push(BriefMark { key, on: today });
                }
            }
            BriefTap::NotThem { item_id, on } => {
                self.not_them.retain(|id| *id != item_id);
                if on {
                    self.not_them.push(item_id);
                }
            }
            BriefTap::Quiet { day, on } => {
                self.quiet.retain(|d| *d != day);
                if on {
                    self.quiet.push(day);
                }
            }
        }
        self.prune(today);
    }

    /// Without the taps that have had their day.
    fn prune(&mut self, today: Date) {
        if let Ok(oldest) = today.checked_sub(Span::new().days(MARK_DAYS)) {
            self.in_hand.retain(|m| m.on >= oldest);
        }
        self.quiet.retain(|d| *d >= today);
    }

    pub fn is_in_hand(&self, key: &str) -> bool {
        self.in_hand.iter().any(|m| m.key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn house_rules_are_tidied_and_a_weekend_is_off_until_somebody_says_otherwise() {
        let rules = HouseRules::default();
        assert!(rules.is_day_off(date(2026, 11, 15)) && !rules.is_day_off(date(2026, 11, 16)));
        let rules = HouseRules {
            days_off: vec![Weekday::Wed, Weekday::Sun, Weekday::Wed],
            festivals: vec![" Diwali ".into(), "diwali".into(), String::new()],
            ..Default::default()
        }
        .tidied();
        assert_eq!(rules.days_off, [Weekday::Wed, Weekday::Sun]);
        assert_eq!(rules.festivals, ["Diwali"]);
        rules.validate().unwrap();
        let long = HouseRules { first: vec!["a".repeat(81)], ..Default::default() };
        assert!(long.validate().is_err());
    }

    #[test]
    fn a_tap_is_kept_undone_and_forgotten_when_its_day_has_been() {
        let mut book = BriefBook::default();
        let today = date(2026, 11, 15);
        let in_hand = |on| BriefTap::InHand { key: "occasion:amma".into(), on };
        book.tap(in_hand(true), today);
        book.tap(in_hand(true), today);
        assert_eq!(book.in_hand.len(), 1);
        assert!(book.is_in_hand("occasion:amma"));
        book.tap(BriefTap::Quiet { day: date(2026, 11, 18), on: true }, today);
        // The day has been, and next year the birthday is there to raise again.
        book.tap(BriefTap::Quiet { day: date(2027, 11, 1), on: true }, date(2027, 10, 30));
        assert_eq!(book.quiet, [date(2027, 11, 1)]);
        assert!(!book.is_in_hand("occasion:amma"));
        book.tap(in_hand(true), today);
        book.tap(in_hand(false), today);
        assert!(!book.is_in_hand("occasion:amma"));
    }
}
