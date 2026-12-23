//! What is kept of a recording once its audio is gone: the raw material that
//! how somebody spoke is worked out from.
//!
//! The audio is deleted when the notes are written, so what is not kept then
//! can never be had. What is kept is therefore not the answer but what a
//! better sum could be done with later: when there was a voice, to 20 ms, and
//! under what conditions. Times only -- no sound can be made from any of it.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::outline::SpeechOutline;
use crate::id::RecordingId;

/// The microphone a recording was made with, as the shell that made it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MicHeard {
    Named {
        name: String,
    },
    /// It changed part way.
    Mixed,
}

/// One recording's share of a transcript. A meeting somebody left and came
/// back to has two, on one clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TranscriptPart {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording_id: Option<RecordingId>,
    /// Where it begins on the transcript's clock.
    pub offset_ms: u64,
    pub started_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
    /// IANA name of the zone it was recorded in.
    pub tz: String,
    /// The words are the finished ones. Until every part's are, nothing is
    /// worked out from the transcript: a draft's are the owner's alone, or
    /// everybody's under the owner's name.
    #[serde(rename = "final")]
    pub is_final: bool,
    /// Everybody was in one room, on the one microphone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_room: bool,
    /// What turned the speech into text: `Transcript::backend`, for this part.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub recogniser: String,
    /// `Recording::app`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_app: Option<String>,
    /// The computer it was recorded on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// How many people were invited besides the owner; `None` when nobody
    /// knows, as for a call that was on no calendar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited: Option<u32>,
    /// `EventRef::series_key` of a meeting that repeats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic: Option<MicHeard>,
    /// When there was a voice on the microphone and on the computer's own
    /// sound, on this part's own clock (`offset_ms` is not in it). `None` for
    /// a meeting recorded before these were kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_speech: Option<SpeechOutline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_speech: Option<SpeechOutline>,
}
