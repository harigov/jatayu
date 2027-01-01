//! What a voice is, to everything that talks: words in, one stretch of audio
//! out. The voices are `jatayu-models`' (on this computer, or a model server)
//! and `jatayu-service-engines`' (a provider's); `jatayu_service::speech::synth`
//! builds the one Settings names.

use super::transcribe::BoxFuture;
use crate::error::{CommandError, CommandResult, codes};
use jatayu_core::speech::Cue;

/// A stretch of synthesised speech, mono.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
}

/// Turns words into speech.
///
/// A voice says what it is handed in one go, up to
/// [`MAX_CLIP`](crate::speech::text::MAX_CLIP) characters: where speech is
/// cut is the narrator (`jatayu_service::speech::narrate`)'s to decide, since a voice
/// starts afresh wherever it is cut -- the same pitch and the same fall, like
/// a list being read out -- and the narrator hands over as much at once as
/// there is time to make. A voice whose engine cuts text into pieces of its
/// own is told not to below that: Phonon's `ptts` makes pieces of about one
/// long sentence unless told otherwise, and Kokoro's run of phonemes is cut
/// only past what a clip comes to.
pub trait Synthesiser: Send + Sync {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>>;

    /// How many characters a second this voice has been making into speech
    /// on this computer, once it has been timed: what the narrator sizes a
    /// clip by. A voice from [`build_synthesiser`] times itself; any other
    /// answers `None`, and one that wraps another answers for it.
    fn rate(&self) -> Option<f64> {
        None
    }

    /// Whether what it makes now is made by another voice than the one
    /// chosen, standing in while that one is failing ([`Steady`]): not to be
    /// kept as the chosen voice's. One that wraps another answers for it.
    fn standing_in(&self) -> bool {
        false
    }

    /// What it can be asked to do besides say words, which is what the
    /// assistant is told it may write for it
    /// ([`SynthesiserConfig::cues`]). A voice from [`build_synthesiser`]
    /// answers for its own; one that wraps another answers for it.
    fn cues(&self) -> &'static [Cue] {
        &[]
    }
}

/// What every voice answers to words with nothing in them.
pub fn nothing_to_say() -> CommandError {
    CommandError::new(codes::INVALID, "there is nothing to say")
}
