//! The voices that run on this computer: Gradium's Phonon 31M, run by `ptts`,
//! hexgrad's Kokoro 82M, run by sherpa-onnx ([`kokoro`]), and those that act,
//! run by llama.cpp ([`on_llama`]). Each is held in a
//! [`Resident`](crate::local::resident::Resident), so it is loaded for the
//! first sentence and let go of once nobody has needed a voice for a while.

mod kokoro;
pub mod local;
mod on_llama;

pub use jatayu_service_base::speech::synth::{HandOver, Speech, Synthesiser, nothing_to_say};
