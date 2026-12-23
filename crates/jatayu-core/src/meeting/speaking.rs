//! How the owner spoke in a meeting, worked out from its transcript: an
//! observation of it, by a pure function, holding nothing that is not on the
//! transcript.

use serde::{Deserialize, Serialize};

use super::Transcript;
use super::eloquence::Eloquence;
use crate::measure::{Observation, Projection};

/// The version of what is below. Raise it when a number would come out
/// different, and past meetings are worked out again.
pub const PROJECTOR: u32 = 1;

/// How pace was worked out: words over the time there was a voice, or over
/// the length of the lines for a meeting whose outline was not kept.
pub const PACE_VOICED: &str = "voiced.1";
pub const PACE_LINES: &str = "lines.1";

/// What saving `transcript` does to its observation.
pub fn project(transcript: &Transcript) -> Projection {
    let _ = transcript;
    Projection::Leave
}

/// How the owner spoke in one meeting, as its note shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingSpeaking {
    /// Their figures; `None` when there are none, and `why_none` says why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<Observation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_none: Option<String>,
    /// The owner left this meeting out of their figures.
    pub left_out: bool,
    /// How well they put it, when the meeting has been scored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eloquence: Option<Eloquence>,
    /// The meeting is one the check asks the owner to rate and they have not:
    /// its score is held back, so that they rate it blind.
    #[serde(default)]
    pub rate_first: bool,
    /// Scoring is switched on in Settings, so the note may offer it.
    pub scoring: bool,
}
