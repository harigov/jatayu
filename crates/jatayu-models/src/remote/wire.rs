//! What Jatayu and a model server say to each other beside OpenAI's own
//! fields, for both ends: [`super::Server`] here, and the routes in
//! `jatayu-model-server`.
//!
//! The requests are OpenAI's. What those have no room for goes in one field
//! more, `jatayu`, which a tool that is not Jatayu leaves out, and comes back in
//! one of the same name. Everything in it has a default, so that a Jatayu and a
//! server of different ages still understand each other. Status, downloads and
//! loading are not things OpenAI's API has, and are under `/v1/jatayu/`.

use crate::infer::wire::RecMode;
use serde::{Deserialize, Serialize};

/// The port a model server listens on, and the app when other tools may use its
/// models.
pub const PORT: u16 = 7396;
/// Sent with `1` by a Jatayu, which wants the model it names or to be told that
/// it is missing, never another in its place.
pub const EXACT: &str = "x-jatayu-exact";
/// The id of the model that answered.
pub const MODEL: &str = "x-jatayu-model";

/// `jatayu` in a transcription, as JSON in a form field. The words to expect as
/// sentences go in OpenAI's own `prompt`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hear {
    /// How the clip is heard. It is one clip: it is not cut at its pauses, which
    /// the asker has done.
    pub how: RecMode,
    /// Names and unusual words, for a recogniser that boosts them.
    pub boosted: Vec<String>,
}

/// What a transcription answers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub jatayu: HeardMore,
}

/// See [`crate::speech::local::Transcription`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeardMore {
    pub token_timestamps_ms: Option<Vec<u64>>,
    pub confidence: Option<f32>,
}

/// `jatayu` in a request for speech.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Say {
    /// Whether the words are in the terms of [`crate::speech::script`], with
    /// acting cues and respellings in them. A tool's are words and nothing else,
    /// whatever brackets they have.
    pub script: bool,
    /// Which of the voice's speakers, counted from 0.
    pub speaker: u32,
}

/// `jatayu` in a decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Decide {
    /// Whether a person is waiting for the answer.
    pub interactive: bool,
}

/// `POST /v1/jatayu/models/{id}/load`: have a model ready before it is asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Load {
    /// For a voice: the speaker to get ready.
    pub speaker: u32,
}

/// What loading answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Loaded {
    /// The graphics cards it is on, by name; absent on the processor.
    pub gpu: Option<String>,
}

/// `GET /v1/jatayu/status`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub version: String,
    /// Every model in the server's catalogue, downloaded or not.
    pub models: Vec<ModelStatus>,
}

impl Status {
    pub fn model(&self, id: &str) -> Option<&ModelStatus> {
        self.models.iter().find(|m| m.id == id)
    }
}

/// One model, as it is on the server.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelStatus {
    pub id: String,
    /// Whether the server was built to run it.
    pub runs: bool,
    pub installed: bool,
    /// `(done, total)` bytes while it downloads.
    pub progress: Option<(u64, u64)>,
    /// Why its last download failed.
    pub error: Option<String>,
    pub loaded: bool,
    /// Whether it is answering something now. Said of decision models.
    pub busy: bool,
    /// How long it takes over one message. Said of decision models.
    pub ms_per_message: Option<u64>,
    /// Why it failed to load a moment ago. Said of decision models.
    pub failed: Option<String>,
}

/// OpenAI's own shape for an error. `code` is one of
/// [`codes`](crate::error::codes).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Refusal {
    pub error: RefusalBody,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RefusalBody {
    pub message: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub param: Option<String>,
    pub code: Option<String>,
}
