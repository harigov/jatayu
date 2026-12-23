//! How well the owner put it in a meeting, from one to ten in four areas, as
//! a model judges a sample of their words against described marks.
//!
//! Off until switched on, for the owner alone, and never brought up unasked
//! (`MeasureInfo::unprompted` is false for all of it).

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::Transcript;
use crate::id::NoteId;

/// The rubric's version, part of the method every score is kept under.
pub const RUBRIC: u32 = 1;

/// One area, with the words it was judged on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AreaScore {
    /// 1 to 10, to half a mark.
    pub score: f64,
    /// A line of the owner's, word for word, that the score rests on.
    pub quote: String,
    /// Why, in a sentence.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
}

/// A meeting's scores. Kept on the transcript, which is what they are of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Eloquence {
    pub clarity: AreaScore,
    pub concision: AreaScore,
    pub structure: AreaScore,
    pub wording: AreaScore,
    /// One thing to try next time.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub suggestion: String,
    /// The model that judged, as its settings name it.
    pub model: String,
    pub rubric: u32,
    /// A digest of the owner's lines it was judged from: when they change, it
    /// no longer stands.
    pub judged_from: String,
    pub judged_at: Timestamp,
}

impl Eloquence {
    /// The mean of the four areas.
    pub fn overall(&self) -> f64 {
        (self.clarity.score + self.concision.score + self.structure.score + self.wording.score)
            / 4.0
    }

    /// How it was judged: scores by two models, or two rubrics, are never put
    /// into one number.
    pub fn method(&self) -> String {
        method(&self.model, self.rubric)
    }
}

pub fn method(model: &str, rubric: u32) -> String {
    format!("{model}/rubric.{rubric}")
}

/// A digest of the owner's lines in `transcript`: what a score is of. It
/// changes when a word of theirs does, or when a line becomes theirs or stops
/// being, and not when somebody else is named.
pub fn judged_from(transcript: &Transcript) -> String {
    let mut hash = blake3::Hasher::new();
    if let Some(owner) = transcript.owner() {
        for line in transcript.segments.iter().filter(|s| s.speaker == owner.key) {
            hash.update(line.text.trim().as_bytes());
            hash.update(b"\n");
        }
    }
    hash.finalize().to_hex()[..16].to_string()
}

/// What checking the scores keeps beside them, on the transcript.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct EloquenceCheck {
    /// The same meeting judged a second time: clarity, concision, structure,
    /// word choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub again: Option<[f64; 4]>,
    /// What the owner gave it, 1 to 10, without having seen the score.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<u8>,
}

/// Settings › Meetings › Eloquence.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct EloquenceSettings {
    pub enabled: bool,
    /// Its own model, so that changing the one that writes the notes does not
    /// break the line. `None` is the assistant's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<crate::llm::LLMConfig>,
    /// The [`method`] whose scores passed the check, or that the owner chose to
    /// use without it. Until it is the one in use, scores are on the meeting's
    /// note and nowhere else: no tracker is offered for them and no chart
    /// draws them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trusted: Option<String>,
}

/// Whether the scores mean anything, worked out from meetings scored twice
/// and rated by the owner without having seen the scores.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EloquenceReport {
    /// Meetings scored twice.
    pub meetings: u32,
    /// Of those, how many the owner rated.
    pub rated: u32,
    /// How far apart meetings are, one from another.
    pub spread: f64,
    /// How far apart two scorings of one meeting are.
    pub repeat: f64,
    /// How well the order of the scores agrees with the order of the owner's
    /// own ratings, -1 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement: Option<f64>,
    /// The share of meetings whose four areas are all one number.
    pub all_one_number: f64,
    pub passed: bool,
    /// What it fell short on, in sentences; empty when it passed.
    #[serde(default)]
    pub short_on: Vec<String>,
}

/// One meeting of the check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EloquenceCheckMeeting {
    pub note_id: NoteId,
    pub title: String,
    pub started_at: Timestamp,
    /// Scored twice with the model and rubric in use.
    pub scored: bool,
    /// The owner's own mark, when they have given it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<u8>,
}

/// Settings › Meetings › Eloquence: how checking the scores is going.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EloquenceCheckView {
    /// The model and rubric in use; `None` when no model is set up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// The newest meetings with enough of the owner's words to score, up to
    /// thirty.
    pub meetings: Vec<EloquenceCheckMeeting>,
    /// Being scored now.
    pub running: bool,
    /// What went wrong the last time, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Once there are enough meetings scored and rated to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<EloquenceReport>,
    /// The scores in use are drawn, and trackers offered for them.
    pub trusted: bool,
}
