//! The providers' recognisers: OpenAI's, or anything that speaks its dialect
//! ([`openai`]), and Gemini ([`gemini`]).

pub mod gemini;
pub mod openai;

pub use jatayu_service_base::speech::transcribe::*;
