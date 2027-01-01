//! What everything that listens or talks shares: samples and files of them,
//! the text a voice is handed and how it is said, and the two traits every
//! recogniser and voice is behind.
//!
//! Beneath both the models that run on this computer (`jatayu-models`) and
//! the clients of the providers' (`jatayu-service-engines`), so that neither
//! needs the other.

pub mod delivery;
pub mod numbers;
pub mod pace;
pub mod pcm;
pub mod script;
pub mod synth;
pub mod text;
pub mod transcribe;
pub mod wav;

/// The rate of everything that is listened to: 16 kHz mono, as every speech
/// model here wants it.
pub const SAMPLE_RATE: u32 = jatayu_core::meeting::SAMPLE_RATE;
