//! Speech, for everything in this application that listens or talks.
//!
//! The assistant's voice mode is one user of this layer and meeting notes are
//! another. Nothing here knows about either, or about where the audio comes
//! from or goes: a caller that has a microphone, a file or a stream of samples
//! can listen, and one that has a speaker or somewhere to put a recording can
//! talk.
//!
//! ```text
//!   listening
//!   utterance   one stretch of speech -> words
//!   live        a stream -> words as they come
//!   listen, dictate, recording   a microphone's stream, held and kept
//!   expect      the words to expect, from the vault
//!   owner       whether it is the person's own voice
//!   transcribe  chunks of a recording -> words
//!
//!   talking
//!   synth       words -> audio, by the voice chosen
//!   narrate     sentences -> audio, in order
//!   render      an article or the daily podcast, as a file
//!   squeeze     speech made small for a slow connection
//!
//!   builtin     the recogniser and voices the device came with
//!   ready       loading the chosen ones before they are needed
//! ```
//!
//! What is not here is what does not know of a vault: samples and files of
//! them, text made fit to say, and the two traits every recogniser and voice
//! is behind (`jatayu_service_base::speech`); the recognisers and voices that
//! run on this computer, and where speech starts and ends
//! (`jatayu_models::speech`); and the providers' (`jatayu_service_engines::speech`).
//!
//! [`access`] is how the rest of the application gets them: built from what is
//! chosen in Settings → Models, and refused in a sentence when something is
//! missing. See `docs/plans/voice.md`.

pub mod access;
pub mod builtin;
pub mod dictate;
pub mod expect;
pub mod listen;
pub mod live;
pub mod narrate;
pub mod owner;
pub mod ready;
pub mod recording;
pub mod render;
pub mod squeeze;
pub mod synth;
pub mod transcribe;
pub mod utterance;
pub mod wake;

// The samples, the text a voice is handed and the two traits are beneath
// both halves (`jatayu-service-base`); what runs on this computer is
// `jatayu-models`. Both under the paths they have always had here.
#[cfg(feature = "speech")]
pub use jatayu_models::speech::{cleanup, local, opus, spotter, turn};
pub use jatayu_models::speech::{decode, detect, hotwords, on_llama, resample, tempo, voicing};
pub use jatayu_service_base::speech::{SAMPLE_RATE, numbers, pcm, script, text, wav};

/// What a desktop connected from another computer says about how it listens,
/// when it opens a dictation there (`/v1/dictation`): its own Settings'
/// "only my voice" strictness, or `None` for not checking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechOpts {
    #[serde(default)]
    pub voice_check: Option<owner::Strictness>,
}
