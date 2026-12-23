//! When there was a voice: a track's speech as a list of how long it was
//! quiet and how long it was not.

use serde::{Deserialize, Serialize};

/// How fine an outline is.
pub const FRAME_MS: u64 = 20;

/// When there was a voice on one track, in frames of [`FRAME_MS`]: quiet for
/// the first number, a voice for the second, quiet for the third, and so on.
/// An hour's call is a few thousand small numbers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(transparent)]
pub struct SpeechOutline(pub Vec<u32>);

impl SpeechOutline {
    /// The stretches with a voice in them, as `(start_ms, end_ms)`.
    pub fn voiced(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        let mut at = 0u64;
        self.0.iter().enumerate().filter_map(move |(i, frames)| {
            let start = at;
            at += u64::from(*frames) * FRAME_MS;
            (i % 2 == 1 && *frames > 0).then_some((start, at))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.voiced().next().is_none()
    }
}
