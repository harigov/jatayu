//! Chunks of a recording into timed segments, by whichever speech model
//! Settings names. The trait and what it is handed are
//! [`jatayu_service_base::speech::transcribe`]'s; the providers' clients are
//! `jatayu-service-engines`' and the ones that run here `jatayu-models`'.

mod build;

pub use build::{OPENAI_BASE_URL, build_transcriber, build_transcriber_for};
#[cfg(feature = "speech")]
pub use jatayu_models::speech::transcribe::local;
pub use jatayu_service_base::speech::transcribe::*;
pub use jatayu_service_engines::speech::transcribe::{gemini, openai};
