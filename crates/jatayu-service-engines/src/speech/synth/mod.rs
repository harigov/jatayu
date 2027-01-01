//! The providers' voices: OpenAI's, or anything that speaks its dialect
//! ([`remote`]), and Gemini's ([`gemini`]).

mod gemini;
mod remote;

pub use gemini::GeminiSynthesiser;
pub use jatayu_service_base::speech::synth::{Speech, Synthesiser, nothing_to_say};
pub use remote::{OpenAiSynthesiser, instructions_for};
