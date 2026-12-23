//! What an app wrote down about one event.

use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::id::{TranscriptId, WorkoutId};
use crate::record::RecordKind;

/// The record a number came from.
///
/// The kind is a word and not a [`RecordKind`], so an observation of a kind
/// of record this build has never heard of still reads.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    /// [`RecordKind::aad_word`].
    pub kind: String,
    pub id: String,
}

impl Origin {
    pub fn transcript(id: TranscriptId) -> Self {
        Self { kind: RecordKind::Transcript.aad_word().into(), id: id.to_string() }
    }

    pub fn workout(id: WorkoutId) -> Self {
        Self { kind: RecordKind::Workout.aad_word().into(), id: id.to_string() }
    }

    /// The observation's key: one an event, so writing it again replaces it.
    pub fn key(&self) -> String {
        format!("{}:{}", self.kind, self.id)
    }
}

/// Associated data for a sealed observation, bound to its [`Origin::key`].
pub fn observation_aad(key: &str) -> Vec<u8> {
    format!("jatayu.observation.v1:{key}").into_bytes()
}

/// One event's numbers, and what was true while they were taken.
///
/// Together in one row because they share one time, one origin and one set
/// of conditions, and are written, replaced and deleted together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub origin: Origin,
    pub at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Timestamp>,
    /// IANA name of the zone it happened in.
    pub tz: String,
    /// The day it began, where it began.
    pub local_date: Date,
    /// By measure key.
    pub values: BTreeMap<String, ObservedValue>,
    /// By a key from [`context`]. One that is absent is not known, and two
    /// things not known are never taken for the same.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub context: BTreeMap<String, Circumstance>,
    /// The version of the code that worked it out: the same record measured
    /// again by newer code replaces this, and by older code does not.
    pub projector: u32,
    /// `updated_at` of the record it was worked out from. Older than the
    /// record's own, it was missed and is due again.
    pub origin_updated_at: Timestamp,
}

impl Observation {
    /// The app that wrote it, from its values' keys: `meetings`. Clear in the
    /// store, to ask for one app's without opening the others'.
    pub fn app(&self) -> &str {
        self.values.keys().next().and_then(|k| k.split('.').next()).unwrap_or("")
    }

    /// Whether every one of `only` was true of it.
    pub fn meets(&self, only: &[Only]) -> bool {
        only.iter().all(|o| self.context.get(&o.key) == Some(&o.is))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ObservedValue {
    pub value: f64,
    /// How it was worked out, in a short word that changes when the way does:
    /// `voiced.1`. Two values may be set side by side only when it is the
    /// same.
    pub method: String,
}

/// Something that was true at the time and changes how a number is read.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Circumstance {
    Text(String),
    Flag(bool),
    /// It changed part way.
    Mixed,
}

impl From<&str> for Circumstance {
    fn from(text: &str) -> Self {
        Circumstance::Text(text.into())
    }
}

/// Follow only what this was true of.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Only {
    pub key: String,
    pub is: Circumstance,
}

/// The conditions there are, so that two apps never spell one two ways.
pub mod context {
    /// The microphone's name.
    pub const MIC: &str = "mic";
    /// The computer or phone it was recorded on.
    pub const MACHINE: &str = "machine";
    /// How many people: one of the `GROUP_*` words.
    pub const GROUP: &str = "group";
    pub const GROUP_ONE: &str = "one-to-one";
    /// Three to five, the owner among them.
    pub const GROUP_SMALL: &str = "small";
    pub const GROUP_LARGE: &str = "large";
    /// The recurring meeting it was one of.
    pub const SERIES: &str = "series";
    /// `room` or `call`.
    pub const PLACE: &str = "place";
    pub const PLACE_ROOM: &str = "room";
    pub const PLACE_CALL: &str = "call";
    pub const CALL_APP: &str = "call_app";
    pub const LANGUAGE: &str = "language";
    /// What turned the speech into text.
    pub const RECOGNISER: &str = "recogniser";
    /// A workout's activity.
    pub const ACTIVITY: &str = "activity";

    pub const ALL: [&str; 9] =
        [MIC, MACHINE, GROUP, SERIES, PLACE, CALL_APP, LANGUAGE, RECOGNISER, ACTIVITY];
}

/// Which observations to read. All filters are ANDed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObservationQuery {
    /// Inclusive bounds on `local_date`.
    pub from: Option<Date>,
    pub to: Option<Date>,
    /// [`Observation::app`].
    pub app: Option<String>,
}

impl ObservationQuery {
    pub fn between(from: Date, to: Date) -> Self {
        Self { from: Some(from), to: Some(to), app: None }
    }

    pub fn matches(&self, o: &Observation) -> bool {
        self.from.is_none_or(|from| o.local_date >= from)
            && self.to.is_none_or(|to| o.local_date <= to)
            && self.app.as_deref().is_none_or(|app| o.app() == app)
    }
}

/// What saving a record does to the observation made from it. Handed to the
/// store with the record, so both are written in one transaction.
#[derive(Debug, Clone, PartialEq)]
pub enum Projection {
    /// Not settled yet: whatever is there stays.
    Leave,
    Write(Box<Observation>),
    /// There is nothing to say about it (any more).
    Clear,
}
