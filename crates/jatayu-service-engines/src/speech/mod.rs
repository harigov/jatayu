//! Speech by a provider: its recognisers and its voices, each behind the
//! trait in [`jatayu_service_base::speech`].

pub use jatayu_service_base::speech::{SAMPLE_RATE, pcm, script, wav};

pub mod synth;
pub mod transcribe;
