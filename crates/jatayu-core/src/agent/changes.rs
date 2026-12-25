//! What the assistant changed on its own, kept so it can be undone.
//!
//! While it dreams or runs during the day, most of what the assistant wants
//! done is a proposal the person accepts or declines. A few things it now
//! does directly, because asking each time was the annoyance:
//!
//! - **Its own memory**: filing, merging, retiring, rewriting a topic's
//!   summary, remembering what it worked out. Organising what it knows is
//!   its job, and the person sees what changed and can put it back.
//! - **Their schedule**: moving when a task is due or starts, creating or
//!   moving their own time blocks, and creating or moving an event nobody
//!   else is in. Never an event with other people, never a deletion, never
//!   what a task *is* -- those are still proposals, or theirs to do. The
//!   person is told of each (`jatayu_service::told`).
//! - **A goal it is helping with**: updating its plan facts, writing sessions
//!   that follow the approved plan on a Nudge or Push goal, adding a weekly
//!   review, and drafting an experiment's verdict. The goal's attention, the
//!   plan's versions, its facts, sessions and experiments all live on the goal
//!   record, so each change keeps the goal as it was and can be put back in one
//!   tap. A strategy change and an experiment's keep or drop are never made
//!   here: they need the person.
//!
//! Each is one [`Change`]: what was done and why, the records as they were
//! before ([`Before`]), the records it made ([`RecordRef`]), and each touched
//! record's `updated_at` right after ([`Stamp`]). Undo puts the before-images
//! back and removes what was made -- refused, record by record, when one has
//! been changed since, the same guard an accepted proposal uses.
//!
//! An event is on its account's server, not in the vault, so the vault cannot
//! put one back: [`Change::touches_events`] is how the service knows to do it
//! through the calendar instead.
//!
//! Kept for [`CHANGE_DAYS`], then purged.

use crate::agent::Memory;
use crate::agent::topics::MemoryTopic;
use crate::calendar::Event;
use crate::id::{
    BlockId, ChangeId, EventId, GoalId, MemoryId, MemoryTopicId, NoteId, RoutineRunId, TaskId,
};
use crate::note::Note;
use crate::purpose::Goal;
use crate::task::{Task, TimeBlock};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// One change the assistant made on its own.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: ChangeId,
    pub at: Timestamp,
    /// The run that made it -- a dream, or a daytime run of one. `None` for a
    /// change made in some other unattended turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RoutineRunId>,
    /// The tool that made it, as the model called it.
    pub tool: String,
    pub area: ChangeArea,
    /// What was done, in a line the person reads: "Moved “Draft the Q1
    /// plan” to Thursday", "Merged 3 memories about films", "Set squat to
    /// 140 kg on Run a marathon", "Planned 3 sessions for Run a marathon",
    /// "Reviewed Run a marathon: on track", "Drafted a verdict for
    /// Magnesium and sleep".
    pub summary: String,
    /// Why, in the assistant's words: the `why` it gave the tool, or empty.
    #[serde(default)]
    pub why: String,
    /// The records as they were before, to put back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<Before>,
    /// Records this change made, to remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub created: Vec<RecordRef>,
    /// Each touched or made record's `updated_at` right after the change.
    /// Undo refuses a record whose `updated_at` has moved on since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<Stamp>,
    /// When it was undone; `None` while it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_at: Option<Timestamp>,
}

impl Change {
    /// Every record it changed or made, each once.
    pub fn records(&self) -> Vec<RecordRef> {
        let mut out: Vec<RecordRef> = Vec::new();
        for record in self.before.iter().map(Before::record).chain(self.created.iter().copied()) {
            if !out.contains(&record) {
                out.push(record);
            }
        }
        out
    }

    /// Whether undoing it is a change on a calendar's server.
    pub fn touches_events(&self) -> bool {
        self.records().iter().any(|r| matches!(r, RecordRef::Event(_)))
    }
}

/// What a change was about, for grouping: the Memory view shows `Memory`
/// changes as "Changed last night"; What it did shows the rest -- `Schedule`
/// for their tasks and time blocks, `Goal` for attention, plan versions,
/// facts, sessions, reviews and experiment verdicts.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeArea {
    Memory,
    Schedule,
    Goal,
}

/// A record as it was before a change.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum Before {
    Memory(Box<Memory>),
    MemoryTopic(Box<MemoryTopic>),
    Task(Box<Task>),
    Block(Box<TimeBlock>),
    Note(Box<Note>),
    Goal(Box<Goal>),
    Event(Box<Event>),
}

impl Before {
    /// Which record this is the before-image of.
    pub fn record(&self) -> RecordRef {
        match self {
            Before::Memory(m) => RecordRef::Memory(m.id),
            Before::MemoryTopic(t) => RecordRef::MemoryTopic(t.id),
            Before::Task(t) => RecordRef::Task(t.id),
            Before::Block(b) => RecordRef::Block(b.id),
            Before::Note(n) => RecordRef::Note(n.id),
            Before::Goal(g) => RecordRef::Goal(g.id),
            Before::Event(e) => RecordRef::Event(e.id),
        }
    }
}

/// Which record, of which kind.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
pub enum RecordRef {
    Memory(MemoryId),
    MemoryTopic(MemoryTopicId),
    Task(TaskId),
    Block(BlockId),
    Note(NoteId),
    Goal(GoalId),
    Event(EventId),
}

/// A record's `updated_at` right after a change; `None` when the change
/// removed it. An event keeps no such time, so its stamp is when it starts:
/// one moved again since is one the person has decided about.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    pub record: RecordRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Timestamp>,
}

/// What a tool hands the vault to record, after it has made the change:
/// [`crate::vault::Vault::record_change`] reads each record's stamp itself.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeDraft {
    pub tool: String,
    pub area: ChangeArea,
    pub summary: String,
    pub why: String,
    pub before: Vec<Before>,
    pub created: Vec<RecordRef>,
}

/// Which changes to list. Newest first.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeQuery {
    /// Only changes made at or after this.
    #[serde(default)]
    pub since: Option<Timestamp>,
    #[serde(default)]
    pub area: Option<ChangeArea>,
    #[serde(default)]
    pub run_id: Option<RoutineRunId>,
    /// Whether undone changes are listed too.
    #[serde(default)]
    pub include_undone: bool,
    /// At most this many; 0 means [`MAX_CHANGES_LISTED`].
    #[serde(default)]
    pub limit: u32,
}

/// How long a change is kept, and so how long it can be undone.
pub const CHANGE_DAYS: i64 = 30;

/// The most changes one listing returns.
pub const MAX_CHANGES_LISTED: u32 = 300;

/// The longest a change's summary may be.
pub const MAX_CHANGE_SUMMARY_CHARS: usize = 200;
