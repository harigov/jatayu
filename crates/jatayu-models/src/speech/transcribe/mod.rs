//! A recogniser on this computer as a
//! [`Transcriber`](jatayu_service_base::speech::transcribe::Transcriber).

#[cfg(feature = "speech")]
pub mod local;

pub use jatayu_service_base::speech::transcribe::*;
