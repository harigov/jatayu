//! What the page of what was learned shows of one prompt.

use jiff::Timestamp;
use serde::Serialize;

use super::told::change_line;
use super::{
    Counts, Learnable, Learned, LearningCase, Lesson, LessonChange, OwnLine, Struck, counts,
};
use crate::id::LessonId;

/// A learned line, with what it takes to say where it is from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LineView {
    pub id: LessonId,
    pub text: String,
    pub why: String,
    pub since: Timestamp,
    /// How many things they did it was learned from.
    pub cases: u32,
}

impl From<&Lesson> for LineView {
    fn from(line: &Lesson) -> Self {
        LineView {
            id: line.id,
            text: line.text.clone(),
            why: line.why.clone(),
            since: line.since,
            cases: u32::try_from(line.cases.len()).unwrap_or(u32::MAX),
        }
    }
}

/// What a pass wrote and nobody has been told of yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WaitingView {
    pub made_at: Timestamp,
    pub changes: Vec<ChangeView>,
}

/// One change, as it is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChangeView {
    /// What will be different, and why.
    pub said: String,
    /// The line it is now, for striking it out. `None` for one dropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<LineView>,
    /// The lines it was.
    pub before: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undone_at: Option<Timestamp>,
}

impl From<&LessonChange> for ChangeView {
    fn from(change: &LessonChange) -> Self {
        ChangeView {
            said: change_line(change),
            line: change.after.as_ref().map(LineView::from),
            before: change.before.iter().map(|l| l.text.clone()).collect(),
            undone_at: change.undone_at,
        }
    }
}

/// An earlier change to the section, as it was told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    pub number: u32,
    pub told_at: Timestamp,
    pub changes: Vec<ChangeView>,
    /// Lines only put in other words.
    pub same: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undone_at: Option<Timestamp>,
}

/// One prompt that learns, on the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LearnedView {
    pub prompt: Learnable,
    pub name: String,
    pub about: String,
    pub on: bool,
    pub lines: Vec<LineView>,
    pub own: Vec<OwnLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting: Option<WaitingView>,
    /// The latest first.
    pub struck: Vec<Struck>,
    /// The latest first.
    pub versions: Vec<VersionView>,
    /// What became of what was made in the last [`COUNTED_DAYS`].
    pub counts: Counts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_pass: Option<Timestamp>,
    /// Why nothing is being learned, when it is switched on and cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cannot: Option<String>,
}

/// How far back [`LearnedView::counts`] looks.
pub const COUNTED_DAYS: i64 = 30;

impl LearnedView {
    /// `recent` is the prompt's cases of the last [`COUNTED_DAYS`].
    pub fn new(learned: &Learned, recent: &[LearningCase], cannot: Option<String>) -> Self {
        let spec = learned.prompt.spec();
        LearnedView {
            prompt: learned.prompt,
            name: spec.name.into(),
            about: spec.about.into(),
            on: !learned.off,
            lines: learned.lines.iter().map(LineView::from).collect(),
            own: learned.own.clone(),
            waiting: learned.waiting.as_ref().map(|w| WaitingView {
                made_at: w.made_at,
                changes: w.changes.iter().map(ChangeView::from).collect(),
            }),
            struck: learned.struck.iter().rev().cloned().collect(),
            versions: learned
                .versions
                .iter()
                .rev()
                .filter(|v| !v.changes.is_empty())
                .map(|v| VersionView {
                    number: v.number,
                    told_at: v.told_at,
                    changes: v.changes.iter().map(ChangeView::from).collect(),
                    same: v.same,
                    undone_at: v.undone_at,
                })
                .collect(),
            counts: counts(recent),
            last_pass: learned.last_pass,
            cannot,
        }
    }
}
