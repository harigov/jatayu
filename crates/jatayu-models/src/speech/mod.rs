//! The recognisers and the voices that run on this computer, and the small
//! audio parts everything that listens needs.
//!
//! ```text
//!   local        the recognisers, and the speech kit: turns, speakers
//!   on_llama     the recognisers llama.cpp runs: qwen, cohere
//!   tiny         TinyASR, a pack for each group of languages
//!   hotwords     how Parakeet is told the words to expect
//!   transcribe   a recogniser as a [`Transcriber`](transcribe::Transcriber)
//!   recording    a whole recording, its speech cut out and heard in pieces
//!   synth        the voices
//!   record       long text said, and the file it is kept in
//!
//!   detect       where speech starts and ends; turn: whether a turn is over
//!   cleanup      noise and other voices out of a microphone
//!   spotter      the wake word
//!   decode, opus, resample, tempo, voicing   audio read, converted, measured
//! ```
//!
//! What the two traits say, and the text a voice is handed, are beneath this
//! in [`jatayu_service_base::speech`].

pub use jatayu_service_base::speech::{SAMPLE_RATE, delivery, numbers, pcm, script, text, wav};

#[cfg(feature = "speech")]
pub mod cleanup;
mod cohere;
pub mod decode;
pub mod detect;
pub mod hotwords;
#[cfg(feature = "speech")]
pub mod local;
pub mod on_llama;
#[cfg(feature = "speech")]
pub mod opus;
mod qwen;
pub mod record;
pub mod recording;
pub mod resample;
#[cfg_attr(feature = "speech", allow(dead_code))]
mod rnnvad;
#[cfg(feature = "speech")]
pub mod spotter;
pub mod synth;
pub mod tempo;
pub mod tiny;
pub mod transcribe;
#[cfg(feature = "speech")]
pub mod turn;
pub mod voicing;
