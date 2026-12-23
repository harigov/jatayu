//! How high somebody's voice was, as a histogram that adds up over a meeting
//! where a percentile of each line would not.

use serde::{Deserialize, Serialize};

/// Frames with a pitch, counted by semitone. `counts[0]` is `lowest`, numbered
/// as MIDI numbers notes (69 is the A of 440 Hz), and each next one a semitone
/// higher.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PitchHistogram {
    pub lowest: u8,
    pub counts: Vec<u32>,
}
