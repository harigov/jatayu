//! Chunks of a recording into timed segments: one trait, several backends.
//!
//! This is for anything that needs to know when each stretch of speech was
//! said, not only for meeting notes -- the meeting pipeline is its first
//! user, and a live transcript or a voice message would be handed the same
//! [`SpeechChunk`]s. Nothing here knows about speakers, meetings or where a
//! chunk was cut from; that is the caller's.
//!
//! Every backend is handed speech already cut by local VAD, in chunks under
//! its own limits, as 16 kHz mono WAV. Silence never crosses the wire.

use crate::error::{CommandResult, codes};
use jatayu_core::speech::words::Expected;
use std::future::Future;
use std::pin::Pin;

/// What a backend can take in one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_bytes: usize,
    pub max_seconds: u32,
}

/// One request's worth of speech from one track.
#[derive(Debug, Clone)]
pub struct SpeechChunk {
    /// 16 kHz mono i16 samples.
    pub samples: Vec<i16>,
    /// Where `samples[0]` sits, from the recording's start. Returned segment
    /// times are relative to the chunk; the caller adds this.
    pub offset_ms: u64,
    /// Scopes speaker hints: labels from two chunks are not comparable.
    pub scope: u32,
}

impl SpeechChunk {
    pub fn duration_ms(&self) -> u64 {
        crate::speech::pcm::duration_ms(self.samples.len())
    }

    /// A WAV file of the chunk, as uploaded.
    pub fn wav(&self) -> Vec<u8> {
        crate::speech::wav::encode(&self.samples, crate::speech::SAMPLE_RATE)
    }
}

/// How many requests of one recording a provider's own service is sent at a
/// time: an hour in a few minutes, and well inside what the smallest account
/// may ask for in a minute.
pub const CLOUD_AT_ONCE: usize = 4;

/// What a request is told besides the audio.
#[derive(Debug, Clone, Default)]
pub struct Hints {
    /// BCP-47-ish, or `None` to detect.
    pub language: Option<String>,
    /// Names, companies, the title and the person's own words, so they are
    /// spelled right. See `jatayu_core::meeting::vocab::transcriber_prompt`.
    /// What a server and Qwen read.
    pub prompt: String,
    /// The same words for a recogniser that boosts them as it decodes --
    /// Parakeet -- names and unusual words only. See
    /// `jatayu_core::speech::words::Expected::boosted`.
    pub boosted: Vec<String>,
    /// Nobody is waiting on this one request: it is one of a recording's many,
    /// asked several at a time ([`Transcriber::at_once`]). A recogniser on
    /// this computer may hear them together, and hears anybody who is
    /// talking to it first.
    pub together: bool,
}

impl Hints {
    /// Told `language` and to expect `expected`.
    pub fn new(language: Option<String>, expected: Expected) -> Self {
        Self { language, prompt: expected.prompt, boosted: expected.boosted, together: false }
    }

    /// The words to expect, as a recogniser on this computer takes them.
    pub fn expected(&self) -> Expected {
        Expected { prompt: self.prompt.clone(), boosted: self.boosted.clone() }
    }
}

/// One stretch of speech as a backend heard it. Times relative to the chunk.
#[derive(Debug, Clone, PartialEq)]
pub struct RawSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// The backend's own speaker label, if it diarises. Only ever a hint.
    pub speaker_hint: Option<String>,
    /// How sure a Whisper-style backend was that nothing was said, and its
    /// mean log-probability for the words -- the two figures
    /// `verbose_json` carries that tell a line made up over silence from
    /// real speech. `None` from every backend that does not give them. See
    /// `jatayu_core::meeting::hallucination::clean_line`.
    pub no_speech_prob: Option<f32>,
    pub avg_logprob: Option<f32>,
}

impl RawSegment {
    /// What was said, if it survives
    /// `jatayu_core::meeting::hallucination::clean_line`: lines over a
    /// faint sound, a prompt read back, noise tags and loops come back as
    /// `None`. `prompt` is what the request was given as [`Hints::prompt`],
    /// and `faint` is [`is_faint`] for the audio it was asked about. Every
    /// caller that puts a backend's words in front of a person goes through
    /// this, so that what is dropped as made up is the same everywhere.
    pub fn cleaned(&self, prompt: &str, faint: bool) -> Option<String> {
        use jatayu_core::meeting::hallucination::{self, Heard};
        let heard = Heard {
            text: &self.text,
            no_speech_prob: self.no_speech_prob,
            avg_logprob: self.avg_logprob,
        };
        hallucination::clean_line(heard, prompt, faint)
    }
}

/// Whether `samples` held almost no clearly loud sound, which is when a
/// recogniser is most likely to have made something up -- the `faint` that
/// [`RawSegment::cleaned`] asks for. `floor` is the noise floor to judge it
/// against, `jatayu_core::meeting::hallucination::noise_floor` of the
/// whole stretch the audio came from, or of the audio itself when that is
/// all there is.
pub fn is_faint(samples: &[i16], floor: f32) -> bool {
    use jatayu_core::meeting::hallucination;
    hallucination::clear_speech_ms(samples, floor) < hallucination::MIN_CLEAR_MS
}

/// Whether `code` names a failure worth retrying -- a network hiccup, a
/// timeout, a rate limit, a provider having a bad moment, or a model server
/// that is being restarted or has too much waiting -- as opposed to one
/// retrying can never fix: a refused key, a model or endpoint that does
/// not exist, a chunk too large to send, or an assistant that is not
/// configured at all. See [`codes`], and each `Transcriber`'s
/// own `status_error` (`transcribe/openai.rs`, `transcribe/gemini.rs`) for
/// what maps to which.
///
/// Not merged with `outbox::is_transient_local_failure`, despite the
/// similar name: that classifier disagrees with this one on every code
/// either of them names (see its own pinning test) -- one is about a
/// provider or the network, the other about local vault storage, and
/// unioning them would make each wrong for the other's domain. See
/// `tests::pipeline_and_outbox_classifiers_disagree_by_design` for
/// the decision, checked directly against both functions.
pub fn is_transient(code: &str) -> bool {
    matches!(
        code,
        codes::NETWORK
            | codes::UNREACHABLE
            | codes::TIMED_OUT
            | codes::RATE_LIMITED
            | codes::BUSY
            | codes::PROVIDER
    )
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A speech-to-text backend.
pub trait Transcriber: Send + Sync {
    fn limits(&self) -> Limits;
    /// Whether segments come back with speaker labels.
    fn diarises(&self) -> bool;
    /// How many requests of one recording are worth making at a time: one,
    /// unless it answers several sooner than it would one after another.
    fn at_once(&self) -> usize {
        1
    }
    fn transcribe<'a>(
        &'a self,
        chunk: &'a SpeechChunk,
        hints: &'a Hints,
    ) -> BoxFuture<'a, CommandResult<Vec<RawSegment>>>;
}

/// One that several hold is one still.
impl<T: Transcriber + ?Sized> Transcriber for std::sync::Arc<T> {
    fn limits(&self) -> Limits {
        (**self).limits()
    }

    fn diarises(&self) -> bool {
        (**self).diarises()
    }

    fn at_once(&self) -> usize {
        (**self).at_once()
    }

    fn transcribe<'a>(
        &'a self,
        chunk: &'a SpeechChunk,
        hints: &'a Hints,
    ) -> BoxFuture<'a, CommandResult<Vec<RawSegment>>> {
        (**self).transcribe(chunk, hints)
    }
}
