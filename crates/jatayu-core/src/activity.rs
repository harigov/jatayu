//! What happened: one record of what Jatayu did, what it told the person, and
//! when the app was used and by which device. See `docs/plans/activity.md`.
//!
//! An [`Activity`] is a line somebody reads a year later, so it keeps words,
//! not references: the name a thing had, the device's name then. It never keeps
//! contents, and it outlives what it is about. It is written as the thing
//! happens, by whoever does it ([`crate::vault::Vault::record_activity`]), and
//! is never what an act waits for or fails by.
//!
//! What lends its own id -- a notice, a run, a job, a change -- can be written
//! again as it goes on, and is one row however often. [`Activity::at`] never
//! moves once written.

pub mod events;
mod from;

pub use events::{HeldEvent, SecurityEvent};

use crate::id::{ActivityId, ChangeId, ConversationId, JobId, RoutineRunId};
use crate::notice::Channel;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

pub use crate::record::aad::activity::{activity_aad, activity_book_aad};

/// The most parts one row keeps; [`Activity::more`] counts the rest.
pub const MAX_PARTS: usize = 100;

/// The longest a row's sentence, and each part's, may be, in characters.
pub const MAX_TEXT_CHARS: usize = 300;

/// The longest its detail and its reason may be.
pub const MAX_DETAIL_CHARS: usize = 1_000;

/// The most rows one reading opens before it answers how far it got.
pub const MAX_LOOKED_THROUGH: u32 = 2_000;

/// What sort of thing a row is. In the clear, so a view reads only its own.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityKind {
    /// Something the person was told.
    Notice,
    /// A routine's run or a piece of background work, finished; or a change
    /// Jatayu made outside one.
    Work,
    /// What one turn of a chat wrote or sent.
    Chat,
    /// What another AI tool wrote or sent.
    Tool,
    /// Mail a rule moved.
    MailRule,
    /// A stretch of somebody using the app on one device.
    Use,
    /// Something that decides who can get in or what leaves.
    Security,
    /// A kind a later version writes.
    #[default]
    #[serde(other)]
    Other,
}

impl ActivityKind {
    pub const ALL: [ActivityKind; 8] = [
        ActivityKind::Notice,
        ActivityKind::Work,
        ActivityKind::Chat,
        ActivityKind::Tool,
        ActivityKind::MailRule,
        ActivityKind::Use,
        ActivityKind::Security,
        ActivityKind::Other,
    ];

    /// The clear column, and the wire. Never respelled.
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityKind::Notice => "notice",
            ActivityKind::Work => "work",
            ActivityKind::Chat => "chat",
            ActivityKind::Tool => "tool",
            ActivityKind::MailRule => "mailRule",
            ActivityKind::Use => "use",
            ActivityKind::Security => "security",
            ActivityKind::Other => "other",
        }
    }
}

/// How it ended.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityOutcome {
    #[default]
    Done,
    Failed,
    /// Stopped by the person, or never started: its reason is in the detail.
    Stopped,
    #[serde(other)]
    Other,
}

/// Which record a part is about, for its Open: a kind as change events spell
/// it (`"task"`), and its id.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRecord {
    pub kind: String,
    pub id: String,
}

/// One thing done within a row. In a [`ActivityKind::Use`] row, one with no
/// text is an app on screen from `at` until `until`.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPart {
    pub at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The app, as the interface names its sections: `"mail"`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<ActivityRecord>,
    /// The change it is, while that is kept: what Undo undoes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<ChangeId>,
}

impl ActivityPart {
    pub fn new(at: Timestamp, text: impl AsRef<str>) -> Self {
        Self {
            at,
            until: None,
            text: clip(text.as_ref(), MAX_TEXT_CHARS),
            app: String::new(),
            record: None,
            change: None,
        }
    }
}

/// Where the person was told, and when.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityTold {
    pub channel: Channel,
    pub at: Timestamp,
    pub ok: bool,
}

impl ActivityTold {
    /// Both lists as one, each telling once, in order. `new` says how one in
    /// both went.
    pub fn both(old: &[Self], new: &[Self]) -> Vec<Self> {
        let mut all = new.to_vec();
        for told in old {
            if !all.iter().any(|t| (t.channel, t.at) == (told.channel, told.at)) {
                all.push(told.clone());
            }
        }
        all.sort_by_key(|t| t.at);
        // The latest are the ones somebody looks for.
        all.split_off(all.len().saturating_sub(MAX_PARTS))
    }
}

/// One thing that happened.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: ActivityId,
    /// When it happened: work, when it ended; use, when it began. Never moved.
    pub at: Timestamp,
    /// When the last of it happened, for one that went on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Timestamp>,
    #[serde(default)]
    pub kind: ActivityKind,
    /// Who or what did it, by name: "Nightly review", "Claude Code". Empty
    /// when the kind says it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// The device's name then, for what a person did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device: String,
    /// The app it is about, as the interface names its sections; empty for
    /// none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app: String,
    /// The sentence.
    pub text: String,
    /// More of it: a notice's line, a run's own words, why it failed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ActivityPart>,
    /// Parts past [`MAX_PARTS`], counted and not kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: u32,
    #[serde(default)]
    pub outcome: ActivityOutcome,
    /// It sent, deleted, or was urgent: a list never folds it away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weighty: bool,
    /// The work a notice is about, on whose row it is drawn once that is
    /// written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<ActivityId>,
    /// Where they were told.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub told: Vec<ActivityTold>,
    /// Which domain a notice's words are about, as [`crate::notice::Notice::domain`]
    /// says it: a reader kept from that one is not shown the row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// It wanted an answer when it was told.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asks: bool,
    /// What the person answered.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    /// A notice's source ([`crate::notice::SOURCES`]), a rule, a tool: what
    /// neighbours in a list are folded by.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RoutineRunId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<JobId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<ConversationId>,
    /// Where it opens: an address of the app's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Activity {
    pub fn new(kind: ActivityKind, at: Timestamp, text: impl AsRef<str>) -> Self {
        Self {
            id: ActivityId::new(),
            at,
            until: None,
            kind,
            by: String::new(),
            device: String::new(),
            app: String::new(),
            text: clip(text.as_ref(), MAX_TEXT_CHARS),
            detail: String::new(),
            why: String::new(),
            parts: Vec::new(),
            more: 0,
            outcome: ActivityOutcome::Done,
            weighty: false,
            about: None,
            told: Vec::new(),
            domain: None,
            asks: false,
            answer: String::new(),
            source: String::new(),
            run: None,
            job: None,
            conversation: None,
            opens: None,
        }
    }

    pub fn with_detail(mut self, detail: impl AsRef<str>) -> Self {
        self.detail = clip(detail.as_ref(), MAX_DETAIL_CHARS);
        self
    }

    pub fn by(mut self, who: impl AsRef<str>) -> Self {
        self.by = clip(who.as_ref(), 120);
        self
    }

    pub fn on_device(mut self, name: impl AsRef<str>) -> Self {
        self.device = clip(name.as_ref(), 120);
        self
    }

    /// Add a part, or count it when there are enough.
    pub fn add(&mut self, part: ActivityPart) {
        if self.parts.len() < MAX_PARTS {
            self.parts.push(part);
        } else {
            self.more = self.more.saturating_add(1);
        }
    }

    pub fn failed(&self) -> bool {
        self.outcome == ActivityOutcome::Failed
    }

    /// Whether `words`, lowercased by the caller, are all somewhere in it.
    pub fn says(&self, words: &[String]) -> bool {
        if words.is_empty() {
            return true;
        }
        let mut all = String::new();
        let own = [&self.text, &self.detail, &self.why, &self.by, &self.device, &self.answer];
        for s in own.into_iter().chain(self.parts.iter().map(|p| &p.text)) {
            all.push_str(&s.to_lowercase());
            all.push('\n');
        }
        words.iter().all(|w| all.contains(w.as_str()))
    }
}

/// How long what happened is kept, and whether what was here before it was
/// written down has been. One record of its own, so that no screen that saves
/// its neighbours' settings whole can carry an old copy over it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ActivityBook {
    /// Days; `None` for good.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_days: Option<u32>,
    /// When the runs, jobs, changes and notices already in the vault were
    /// written down as rows, or a clearing said not to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub begun_at: Option<Timestamp>,
    /// When it was last cleared. A notice, a run or a job from before then
    /// that is saved again does not bring its row back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleared_at: Option<Timestamp>,
}

impl ActivityBook {
    /// Whether a row of this moment is one that was let go of already.
    pub fn lets_go_of(&self, at: Timestamp, now: Timestamp) -> bool {
        self.cleared_at.is_some_and(|cleared| at < cleared)
            || self.keeps_from(now).is_some_and(|from| at < from)
    }

    /// The oldest moment still kept, or `None` for good.
    pub fn keeps_from(&self, now: Timestamp) -> Option<Timestamp> {
        let days = self.keep_days?;
        Some(now - jiff::SignedDuration::from_hours(24 * i64::from(days)))
    }
}

/// The lengths of time that may be chosen, in days, besides for good.
pub const KEEP_CHOICES: [u32; 3] = [365, 90, 30];

/// Where a reading goes on from: the last row it looked at.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCursor {
    pub at: Timestamp,
    pub id: ActivityId,
}

/// Which rows, newest first.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ActivityQuery {
    /// Only these kinds; empty for every one.
    pub kinds: Vec<ActivityKind>,
    /// Only what failed.
    pub failed: bool,
    /// Leave out a notice drawn on the row it is about.
    pub main: bool,
    /// Only one app's.
    pub app: Option<String>,
    /// Words that must all be in it.
    pub words: String,
    pub cursor: Option<ActivityCursor>,
    /// How many; 0 means 60, and never more than 200.
    pub limit: u32,
}

/// A page of rows.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPage {
    pub rows: Vec<Activity>,
    /// Where to go on from, when there is more to look through -- which is not
    /// the same as more to find.
    pub next: Option<ActivityCursor>,
}

/// `s` on one line, trimmed, at most `max` characters with an ellipsis.
pub fn clip(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= max {
        return s;
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: i64) -> Timestamp {
        Timestamp::from_second(1_798_000_000 + s).unwrap()
    }

    #[test]
    fn a_kind_is_spelled_on_the_wire_as_in_its_column() {
        for kind in ActivityKind::ALL {
            let wire = serde_json::to_value(kind).unwrap();
            assert_eq!(wire, kind.as_str());
        }
        let later: ActivityKind = serde_json::from_value("somethingNew".into()).unwrap();
        assert_eq!(later, ActivityKind::Other, "a later kind is read, not refused");
        let later: ActivityOutcome = serde_json::from_value("somethingNew".into()).unwrap();
        assert_eq!(later, ActivityOutcome::Other);
    }

    #[test]
    fn a_row_keeps_so_many_parts_and_counts_the_rest() {
        let mut row = Activity::new(ActivityKind::Work, at(0), "Nightly review");
        for i in 0..MAX_PARTS + 3 {
            row.add(ActivityPart::new(at(i as i64), format!("Moved {i}")));
        }
        assert_eq!((row.parts.len(), row.more), (MAX_PARTS, 3));
    }

    #[test]
    fn words_are_looked_for_in_the_parts_too() {
        let mut row = Activity::new(ActivityKind::Use, at(0), "Used on hari-laptop");
        row.add(ActivityPart::new(at(1), "Deleted a note, “Trip to Kyoto”"));
        let words = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert!(row.says(&words("kyoto laptop")));
        assert!(!row.says(&words("kyoto osaka")));
    }

    #[test]
    fn a_long_line_is_cut_on_one_line() {
        assert_eq!(clip(" a\n b ", 10), "a b");
        assert_eq!(clip("abcdefghij", 5), "abcd…");
    }
}
