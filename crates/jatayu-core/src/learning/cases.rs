//! What a section is learned from: one thing Jatayu made and what became of
//! it, or something the person did alone.

use jiff::Timestamp;
use jiff::civil::Weekday;
use serde::{Deserialize, Serialize};

use super::{Learnable, MAX_CASE_CHARS};
use crate::id::{AccountId, EntryId, ItemId, LearningCaseId, LessonId, MailMessageId, NoteId};

/// What the person did with it. Always the person's own doing: a suggestion
/// that ran out of time, or that could no longer be made, is not a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Act {
    /// Kept as it was made.
    Kept,
    /// Kept, once they had changed it.
    Changed,
    /// Turned down.
    Dismissed,
    /// Put back as it was before Jatayu changed it.
    PutBack,
    /// Moved by hand to another time.
    Moved,
    /// Left out by a line of the section, and wanted after all.
    BroughtBack,
    /// Theirs from the start: Jatayu made nothing.
    Wrote,
}

impl Act {
    /// How the case is told to a model.
    pub fn words(self) -> &'static str {
        match self {
            Act::Kept => "kept as it was",
            Act::Changed => "changed it",
            Act::Dismissed => "dismissed it",
            Act::PutBack => "put it back as it was before",
            Act::Moved => "moved it by hand",
            Act::BroughtBack => "you had left it out, and they made a task of it",
            Act::Wrote => "wrote it themselves, with nothing from you",
        }
    }
}

/// What a case came from. It is deleted with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CaseSource {
    /// A meeting's note.
    Meeting { note: NoteId },
    /// The message they replied to, and the account it came to.
    Mail { account: AccountId, message: MailMessageId },
    /// A plan's page in the journal of plans.
    Plan { entry: EntryId },
}

/// Which part of the day, from the hour something begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PartOfDay {
    Morning,
    Afternoon,
    Evening,
    Night,
}

impl PartOfDay {
    pub const ALL: [PartOfDay; 4] =
        [PartOfDay::Morning, PartOfDay::Afternoon, PartOfDay::Evening, PartOfDay::Night];

    pub fn of_hour(hour: i8) -> PartOfDay {
        match hour {
            5..=11 => PartOfDay::Morning,
            12..=16 => PartOfDay::Afternoon,
            17..=21 => PartOfDay::Evening,
            _ => PartOfDay::Night,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            PartOfDay::Morning => "morning",
            PartOfDay::Afternoon => "afternoon",
            PartOfDay::Evening => "evening",
            PartOfDay::Night => "night",
        }
    }
}

/// What kind of mail, step or suggestion a case is about, from this list and
/// no other. The first model labels a case with one, which is how the second
/// can judge *when* a line applies without reading the mail: a word from a
/// fixed list cannot carry an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum CaseKind {
    Accepting,
    Declining,
    Scheduling,
    Thanking,
    FollowingUp,
    Asking,
    Answering,
    Sending,
    Reviewing,
    Deciding,
    Making,
    Exercise,
    Focus,
    Errand,
    Other,
}

impl CaseKind {
    pub const ALL: [CaseKind; 15] = [
        CaseKind::Accepting,
        CaseKind::Declining,
        CaseKind::Scheduling,
        CaseKind::Thanking,
        CaseKind::FollowingUp,
        CaseKind::Asking,
        CaseKind::Answering,
        CaseKind::Sending,
        CaseKind::Reviewing,
        CaseKind::Deciding,
        CaseKind::Making,
        CaseKind::Exercise,
        CaseKind::Focus,
        CaseKind::Errand,
        CaseKind::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            CaseKind::Accepting => "accepting",
            CaseKind::Declining => "declining",
            CaseKind::Scheduling => "scheduling",
            CaseKind::Thanking => "thanking",
            CaseKind::FollowingUp => "following up",
            CaseKind::Asking => "asking",
            CaseKind::Answering => "answering",
            CaseKind::Sending => "sending something",
            CaseKind::Reviewing => "reviewing",
            CaseKind::Deciding => "deciding",
            CaseKind::Making => "making something",
            CaseKind::Exercise => "exercise",
            CaseKind::Focus => "focus time",
            CaseKind::Errand => "errand",
            CaseKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<CaseKind> {
        CaseKind::ALL.into_iter().find(|k| k.as_str() == s.trim().to_lowercase())
    }
}

/// What code knows of a case, for judging when and to whom a line applies.
/// Nothing here is anybody's words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct CaseFacts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<CaseKind>,
    /// Monday is 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekday: Option<i8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_of_day: Option<PartOfDay>,
    /// Whether more than one other person was in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<bool>,
    /// The card of who it was with. Told to a model as a number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<ItemId>,
    /// The circle they are in.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub circle: String,
    /// Whether it was made with a date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dated: Option<bool>,
    /// How long it was planned for, in minutes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
}

impl CaseFacts {
    /// The facts of something that begins at `at`.
    pub fn at(at: &jiff::Zoned) -> Self {
        CaseFacts {
            weekday: Some(at.weekday().to_monday_one_offset()),
            part_of_day: Some(PartOfDay::of_hour(at.hour())),
            ..CaseFacts::default()
        }
    }

    /// In words, for a model: "scheduling, one other person, contact 3 (Close),
    /// Tuesday morning". `contact` is the number this pass gives them.
    pub(crate) fn words(&self, contact: Option<usize>) -> String {
        let mut out: Vec<String> = Vec::new();
        if let Some(kind) = self.kind {
            out.push(kind.as_str().into());
        }
        if let Some(group) = self.group {
            out.push(if group { "a group" } else { "one other person" }.into());
        }
        if let Some(n) = contact {
            let circle = self.circle.trim();
            out.push(match circle.is_empty() {
                true => format!("contact {n}"),
                false => format!("contact {n} ({circle})"),
            });
        }
        let day = self.weekday.and_then(|d| Weekday::from_monday_one_offset(d).ok());
        let when = [day.map(weekday_name), self.part_of_day.map(PartOfDay::words)];
        let when: Vec<&str> = when.into_iter().flatten().collect();
        if !when.is_empty() {
            out.push(when.join(" "));
        }
        if let Some(minutes) = self.minutes {
            out.push(format!("{minutes} minutes"));
        }
        if let Some(dated) = self.dated {
            out.push(if dated { "with a date" } else { "without a date" }.into());
        }
        out.join(", ")
    }
}

/// A day of the week, in full.
pub(crate) fn weekday_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

/// One thing Jatayu made and what the person did with it, or one they did
/// alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LearningCase {
    pub id: LearningCaseId,
    pub prompt: Learnable,
    /// When they did it.
    pub at: Timestamp,
    pub act: Act,
    /// What Jatayu made. Empty when it made nothing. Written from other
    /// people's words as a rule, so it is fenced wherever a model reads it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub made: String,
    /// What it became, or what they wrote. Empty when it was turned down, or
    /// kept as it was.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub became: String,
    /// Why, if they said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// The version of the section it was made under. 0: before there was one.
    #[serde(default)]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<CaseSource>,
    #[serde(default)]
    pub facts: CaseFacts,
    /// The line that left it out, for [`Act::BroughtBack`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<LessonId>,
}

impl LearningCase {
    pub fn new(prompt: Learnable, act: Act, at: Timestamp) -> Self {
        LearningCase {
            id: LearningCaseId::new(),
            prompt,
            at,
            act,
            made: String::new(),
            became: String::new(),
            why: String::new(),
            version: 0,
            source: None,
            facts: CaseFacts::default(),
            line: None,
        }
    }

    pub fn made(mut self, text: impl AsRef<str>) -> Self {
        self.made = clip(text.as_ref());
        self
    }

    pub fn became(mut self, text: impl AsRef<str>) -> Self {
        self.became = clip(text.as_ref());
        self
    }

    pub fn why(mut self, text: impl AsRef<str>) -> Self {
        self.why = clip(text.as_ref());
        self
    }

    pub fn from(mut self, source: CaseSource) -> Self {
        self.source = Some(source);
        self
    }

    pub fn facts(mut self, facts: CaseFacts) -> Self {
        self.facts = facts;
        self
    }

    /// Whether what Jatayu made was wanted as it stood.
    pub fn accepted(&self) -> bool {
        self.act == Act::Kept
    }
}

fn clip(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= MAX_CASE_CHARS {
        return text.to_string();
    }
    text.chars().take(MAX_CASE_CHARS - 1).collect::<String>() + "\u{2026}"
}

/// How many were kept, changed and turned down. Counted by code: a number is
/// told as a number, and is never a line of a section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub kept: u32,
    pub changed: u32,
    pub dismissed: u32,
}

impl Counts {
    pub fn total(self) -> u32 {
        self.kept + self.changed + self.dismissed
    }

    fn add(&mut self, act: Act) {
        match act {
            Act::Kept => self.kept += 1,
            Act::Changed | Act::Moved => self.changed += 1,
            Act::Dismissed | Act::PutBack => self.dismissed += 1,
            // Nothing was made, or nothing was suggested.
            Act::Wrote | Act::BroughtBack => {}
        }
    }
}

/// How one version of a section has done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VersionCounts {
    pub version: u32,
    pub counts: Counts,
}

/// What became of all of `cases`.
pub fn counts(cases: &[LearningCase]) -> Counts {
    let mut out = Counts::default();
    for case in cases {
        out.add(case.act);
    }
    out
}

/// What became of `cases` under each version of the section, the earliest
/// first; versions nothing was made under are left out.
pub fn counts_by_version(cases: &[LearningCase]) -> Vec<VersionCounts> {
    let mut by: std::collections::BTreeMap<u32, Counts> = Default::default();
    for case in cases {
        by.entry(case.version).or_default().add(case.act);
    }
    by.into_iter()
        .filter(|(_, counts)| counts.total() > 0)
        .map(|(version, counts)| VersionCounts { version, counts })
        .collect()
}

/// What they took out of what was made, and what they put in, a sentence at a
/// time. The rest of a draft is Jatayu's own writing, and there is nothing to
/// learn about somebody from that.
pub fn difference(made: &str, became: &str) -> (Vec<String>, Vec<String>) {
    let (made, became) = (sentences(made), sentences(became));
    let key = |s: &String| -> String {
        s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    let (was, is): (Vec<String>, Vec<String>) =
        (made.iter().map(key).collect(), became.iter().map(key).collect());
    let gone = made.iter().zip(&was).filter(|(_, k)| !is.contains(k)).map(|(s, _)| s.clone());
    let new = became.iter().zip(&is).filter(|(_, k)| !was.contains(k)).map(|(s, _)| s.clone());
    (gone.collect(), new.collect())
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut from = 0;
        for (at, c) in line.char_indices() {
            let end = at + c.len_utf8();
            let next = line[end..].chars().next();
            if matches!(c, '.' | '!' | '?') && next.is_none_or(char::is_whitespace) {
                out.push(line[from..end].trim().to_string());
                from = end;
            }
        }
        out.push(line[from..].trim().to_string());
    }
    out.retain(|s| s.chars().any(char::is_alphanumeric));
    out
}
