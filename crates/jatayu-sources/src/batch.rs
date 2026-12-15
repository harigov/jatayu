//! What a source sends in.
//!
//! Plain records the host checks and files: it refuses a kind the source did
//! not declare in [`Writes`](crate::Writes), and owns everything after that
//! -- units made canonical, duplicates skipped, where each one is kept. A
//! kind of record is a field here; a new kind is a new field, and a source
//! built before it simply never sends any.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One fetch's or one file's worth.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    /// Health readings.
    #[serde(default)]
    pub readings: Vec<Reading>,
    /// Kinds of record in the source's data that are not sent in (insulin,
    /// notes), with how many of each: nothing disappears without being
    /// counted.
    #[serde(default)]
    pub skipped: BTreeMap<String, u64>,
    /// Entries that could not be read (no time, no value).
    #[serde(default)]
    pub rejected: u64,
}

impl Batch {
    /// Nothing to file.
    pub fn is_empty(&self) -> bool {
        self.readings.is_empty()
    }
}

/// One health reading, as the source has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    /// A metric as Health names it (`"blood_glucose"`), and one the source
    /// declared in [`Writes::readings`](crate::Writes::readings).
    pub metric: String,
    pub start: Timestamp,
    /// Equal to `start` for an instant (a glucose reading, a weight).
    pub end: Timestamp,
    pub value: f64,
    /// The unit `value` is in, as the source spells it (`mg/dL`). Empty means
    /// Health's own unit for the metric.
    #[serde(default)]
    pub unit: String,
    /// What measured it: "FreeStyle Libre 3".
    #[serde(default)]
    pub device: String,
    /// The UTC offset where it was measured, in minutes: what decides which
    /// local day it belongs to.
    #[serde(default)]
    pub offset_min: i16,
}
