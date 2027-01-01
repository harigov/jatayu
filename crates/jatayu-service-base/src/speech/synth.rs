//! What a voice is, to everything that talks: words in, one stretch of audio
//! out. The voices are `jatayu-models`' (on this computer, or a model server)
//! and `jatayu-service-engines`' (a provider's); `jatayu_service::speech::synth`
//! builds the one Settings names.

use super::transcribe::BoxFuture;
use crate::error::{CommandError, CommandResult, codes};
use jatayu_core::speech::Cue;
use std::time::Duration;

/// A stretch of synthesised speech, mono.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
}

/// Where the pieces of a clip go as they are made
/// ([`Synthesiser::synthesise_in_pieces`]). Called from the task that is making
/// it, which it must not hold up.
pub type HandOver<'a> = &'a (dyn Fn(Speech) + Send + Sync);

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

    /// [`Synthesiser::synthesise`], a piece at a time: every piece but the last
    /// goes to `hand_over` as it is made, and the last, which may have nothing
    /// in it, is the answer. One after another they are the clip, all at one
    /// sample rate. A voice that makes a clip all at once answers with the whole
    /// of it, which is what this does until it is said otherwise; one that wraps
    /// another passes this on.
    ///
    /// Dropping the future stops the making, for a voice that can stop: the
    /// words of a reply that has been talked over are not made for nobody, in
    /// front of the next one's.
    fn synthesise_in_pieces<'a>(
        &'a self,
        text: &'a str,
        hand_over: HandOver<'a>,
    ) -> BoxFuture<'a, CommandResult<Speech>> {
        let _ = hand_over;
        self.synthesise(text)
    }

    /// How many characters a second this voice has been making into speech
    /// on this computer, once it has been timed: what the narrator sizes a
    /// clip by. A voice from [`build_synthesiser`] times itself; any other
    /// answers `None`, and one that wraps another answers for it.
    fn rate(&self) -> Option<f64> {
        None
    }

    /// Whether it hands a clip over as it is made
    /// ([`Synthesiser::synthesise_in_pieces`]), so that how long a clip is has
    /// little to do with how soon it is heard. May change from clip to clip: a
    /// voice that is not keeping ahead of being heard is better whole. One that
    /// wraps another answers for it.
    fn in_pieces(&self) -> bool {
        false
    }

    /// How long this voice has been taking to have the first of a clip ready,
    /// where it hands clips over in pieces and has been timed at it.
    fn first_sound(&self) -> Option<Duration> {
        None
    }

    /// Whether it is on this computer and nobody else's: speech nobody may
    /// ever hear costs nothing to have ready. One that wraps another answers
    /// for it.
    fn made_here(&self) -> bool {
        false
    }

    /// What a clip of `text` can be told apart by from every other clip there
    /// is: two that say the same are the same sound, whoever asked for them,
    /// and one may be kept in place of the other. `None` for a voice that
    /// cannot say.
    fn kept_as(&self, text: &str) -> Option<String> {
        let _ = text;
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
