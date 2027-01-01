//! Finding speech in a stream of audio.
//!
//! Silero, the voice detector the meeting notes use, wrapped so that whatever
//! is listening hears two things from it -- that somebody has started
//! ([`Detected::Started`], soon enough to react to) and that they have finished
//! ([`Detected::Ended`], with everything they said and when they began). How
//! long a pause ends a turn, and how long a turn may run before it is cut, is
//! a [`Tuning`] chosen by the caller: conversation wants the pause people leave
//! when they are done, a dictation or a long reading may want something else.
//!
//! # Two layers
//!
//! `Turns` decides what is a start and what is an end. It is pure: it takes a
//! `RawVad`, four things any voice detector can say, and so is tested here
//! with a scripted one and no model. `SileroVad` is the real `RawVad`, behind
//! feature `speech` like everything else that loads a native model; a build
//! without it has [`super::rnnvad`].
//!
//! # Where an utterance began
//!
//! `Detected::Ended`'s `start_ms` counts from when the detector was made or last
//! [reset](SpeechDetector::reset), in milliseconds of audio it was given, not
//! of the clock. It is the segment's own start sample, which Silero places a
//! little before the first loud window to keep the onset of the first word, so
//! a transcript built from it is timed as the audio was heard. A stream that is
//! reset has a new zero, so a caller that needs times across a reset must keep
//! its own offset.
//!
//! # How soon a start counts
//!
//! A start needs speech to have gone on for a little while, and how little
//! depends on [`DetectorMode`]. With nothing playing ([`DetectorMode::Open`])
//! 120 ms will do. While this application's own voice is audible
//! ([`DetectorMode::Guarded`]) it takes 350 ms, and a segment that ends before
//! reaching that is thrown away: a click, a cough or what echo cancellation
//! left of the application's own voice is usually shorter than a word, and
//! being wrong about it means cutting the reply off for nothing.
//!
//! # Whether it is a voice at all
//!
//! Silero is sure of speech now and then over the sound of typing, a knock or
//! a chair, and a start that pauses the assistant's reply and a segment that
//! a recogniser then writes words for are too much to give to a keyboard. So
//! `Turns` asks [`voicing`] as well, window by window: does this sound have a
//! pitch, the way every vowel does? A start also needs some voiced sound in
//! the speech it has heard -- 64 ms of it when open, 128 ms when guarded, since
//! what is left of the assistant's own voice is the likelier thing to be
//! wrong about, and each counted afresh for every utterance -- and a segment
//! that ends with less than the tuning's
//! [`Tuning::min_voiced_seconds`] of it is dropped. If its start had been
//! reported it is closed with an empty [`Detected::Ended`], as below, so no
//! listener is left waiting. Voiced sound is counted the way [`voicing`]
//! counts it: a voiced window beside another voiced window, not one alone. A
//! `min_voiced_seconds` of zero turns all of this off, and nothing is measured
//! at all; so does `Turns::new`, which the tests of the rest use.
//!
//! # Where the detector is tuned for a turn rather than a word
//!
//! Silero itself keeps calling it speech through the quiet that ends a turn, so
//! `RawVad::speaking` is true for that tail too. A sound shorter than the
//! detector's own minimum is therefore a `Started` with no segment after it. It
//! is closed with an [`Detected::Ended`] holding no samples rather than left
//! open, since a listener that heard `Started` and then nothing would wait for
//! ever; hearing no words in it, it carries on as if nothing had happened. Its
//! `start_ms` is where the sound began.
//!
//! # When a pause is the end of a turn
//!
//! A pause alone cannot say whether somebody has finished, and so a turn used
//! to end only after [`Tuning::end_of_turn_seconds`] of quiet, 1.2 s. A
//! [`Tuning::judged`] detector asks a [`Judge`] instead -- Smart Turn, see
//! [`super::turn`] -- whether the turn *sounds* finished: Silero ends a
//! segment at the first pause of [`JUDGED_PAUSE_SECONDS`], and the judge hears
//! the turn so far.
//!
//! The turn is held whatever the judge says: the `Started` stays open, and
//! everything heard is kept, the pauses with it. Speech that follows is more
//! of the same turn, and the judge is asked again at its next pause. What the
//! judge said is how long the quiet has to last:
//!
//! - [`SETTLED_SECONDS`] when it is sure enough that the turn is finished
//!   ([`FINISHED`]), half the wait there would have been. Not at once: people
//!   say a finished sentence and then another, and ending at the pause between
//!   them answered the first half (seven of nine recorded turns with a pause
//!   between two sentences).
//! - The tuning's own pause while it is unsure, as before there was a judge.
//! - [`LONGEST_PAUSE_SECONDS`] when it is sure the turn is unfinished
//!   ([`SURELY_UNFINISHED`]), which is somebody thinking mid-sentence -- but
//!   no longer than the tuning's own while the assistant is audible, since a
//!   reply is being held for it.
//!
//! What is reported then ends with the last speech and the bit of quiet after
//! it, not the wait.
//!
//! - The wait is not wasted: each pause is reported as it is noticed
//!   ([`Detected::Paused`]), with everything said up to it, which is what the
//!   turn will end with if nothing follows. A listener can have the words
//!   ready by the time the turn is over -- and, when there turn out to be none
//!   in it, can have the turn [let go](SpeechDetector::let_go) of there and
//!   then.
//! - A held turn that grows to [`Tuning::max_turn_seconds`], pauses and all,
//!   is reported to its last pause, and what is being said then goes on as a
//!   turn of its own.
//!
//! Without the judge's model on this computer a judged tuning ends turns on
//! the pause alone, as before.

use crate::error::CommandResult;
use crate::speech::{SAMPLE_RATE, pcm, voicing};
use tokio::sync::mpsc;

/// What a [`SpeechDetector`] noticed.
#[derive(Debug, Clone, PartialEq)]
pub enum Detected {
    /// Somebody has begun talking.
    Started,
    /// A pause in a turn that may go on, and everything said up to it: what
    /// the `Ended` that follows will hold if nothing more is said. Only from a
    /// judged detector. See the module doc.
    Paused {
        samples: Vec<i16>,
        /// Whether what was said sounds finished ([`FINISHED`]).
        finished: bool,
    },
    /// They have stopped, and this is everything they said.
    Ended {
        samples: Vec<i16>,
        /// Where it began, in milliseconds since the detector started or was
        /// last reset. See the module doc.
        start_ms: u64,
    },
}

/// How much it takes to count as somebody talking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectorMode {
    /// Nothing is playing.
    Open,
    /// Something this application is playing is audible, so a short sound is
    /// more likely to be what echo cancellation left behind.
    Guarded,
}

/// How a stream is cut into utterances: the three numbers that differ between
/// one use of the detector and another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    /// How long the quiet must last before a turn is over, in seconds. Longer
    /// than the pause somebody leaves between two clauses, or a sentence is
    /// cut in half; shorter, and the answer is slower than it need be.
    pub end_of_turn_seconds: f32,
    /// The shortest speech the detector will report at all, in seconds. Below
    /// this it is a click, whatever the mode.
    pub min_speech_seconds: f32,
    /// A turn this long is cut and a new one begun, in seconds. Somebody
    /// reading aloud does not pause, and a recogniser is better handed thirty
    /// seconds now than five minutes later.
    pub max_turn_seconds: f32,
    /// The least voiced sound -- the pitch of a vowel, see
    /// [`crate::speech::voicing`] -- an utterance must hold to be reported,
    /// in seconds, and what decides that a start is somebody talking rather
    /// than a keyboard or a knock. `0.0` reports anything Silero calls speech.
    pub min_voiced_seconds: f32,
    /// Whether a [`Judge`] decides when a turn is over, with
    /// [`Tuning::end_of_turn_seconds`] the most quiet it waits for when it
    /// is unsure (see the module doc). For a conversation, where every
    /// second of the wait is heard; not for a stream that runs all day, which
    /// would spend a judgement on every pause of a television.
    pub judged: bool,
}

impl Tuning {
    /// Talking with somebody: 1.2 s of quiet before the turn is over. People
    /// leave about 0.7 s when they are done, but they leave that much to
    /// think mid-sentence too, and 0.7 s answered them before they had
    /// finished. Half a second more on every answer is the lesser cost.
    ///
    /// One run of two voiced windows (64 ms) is enough voice: a bare "yes"
    /// may hold no more, and 0.12 s dropped most of a recorded one.
    ///
    /// Judged: a turn that sounds finished ends after 0.6 s
    /// ([`SETTLED_SECONDS`]), and the 1.2 s is for one the judge is unsure of.
    pub const CONVERSATION: Tuning = Tuning {
        end_of_turn_seconds: 1.2,
        min_speech_seconds: 0.15,
        max_turn_seconds: 30.0,
        min_voiced_seconds: 0.064,
        judged: true,
    };

    /// Dictating: people pause to think mid-sentence here too, though less
    /// rides on it -- an utterance only decides where the recogniser is
    /// handed audio, not where the text breaks. The same pause as
    /// [`Tuning::CONVERSATION`]; only the shortest sound that counts differs.
    pub const DICTATION: Tuning = Tuning {
        end_of_turn_seconds: 1.2,
        min_speech_seconds: 0.2,
        max_turn_seconds: 30.0,
        min_voiced_seconds: 0.064,
        judged: false,
    };

    /// What the voice detector itself is tuned for: with a judge, the short
    /// pause after which the judge is asked rather than the turn's own.
    pub(crate) fn for_silero(self, judged: bool) -> Tuning {
        if judged { Tuning { end_of_turn_seconds: JUDGED_PAUSE_SECONDS, ..self } } else { self }
    }
}

/// Whether a turn sounds finished: Smart Turn ([`super::turn`]), or a script
/// in a test. See the module doc.
pub(crate) trait Judge: Send {
    /// How sure it is that `audio` -- the turn so far, from its first sound,
    /// scaled to -1.0..=1.0 -- is a finished turn: 0.0 to 1.0.
    fn finished(&mut self, audio: &[f32]) -> f32;
}

/// The quiet after which a judged turn's judge is asked, in seconds: what
/// Smart Turn was trained to be asked after, and Silero's tail
/// ([`TAIL_SAMPLES`] in a build with it) exactly, so that a segment ends with
/// the sample the detector has just heard.
pub(crate) const JUDGED_PAUSE_SECONDS: f32 = 0.2;

/// As sure as this that a turn is finished, and it needs only
/// [`SETTLED_SECONDS`] of quiet to be over.
pub(crate) const FINISHED: f32 = 0.5;

/// The quiet that ends a turn which sounds finished, in seconds, the pause
/// the judge is asked after included. The gap people leave between two
/// sentences of one turn is mostly shorter than this, and the wait before
/// somebody else's answer begins to feel like one is longer; the words are
/// worked out meanwhile.
pub(crate) const SETTLED_SECONDS: f32 = 0.6;

/// Less sure than this, and the judge is taken to be sure that it is not:
/// the turn is given [`LONGEST_PAUSE_SECONDS`] before quiet ends it.
pub(crate) const SURELY_UNFINISHED: f32 = 0.2;

/// The most quiet a held turn waits for, in seconds, when the judge was sure
/// it was unfinished: room to think of a word, short of making somebody who
/// had in fact finished wonder whether they were heard.
pub const LONGEST_PAUSE_SECONDS: f32 = 2.5;

/// Finds where speech begins and ends in a stream of audio.
pub trait SpeechDetector: Send {
    fn push(&mut self, samples: &[i16]) -> Vec<Detected>;
    fn set_mode(&mut self, mode: DetectorMode);
    /// There were no words in what was said up to a [`Detected::Paused`] of
    /// `heard` samples: close the turn, empty, rather than wait to see whether
    /// it goes on -- unless it has gone on already. A detector that reports no
    /// pauses has nothing to let go of.
    fn let_go(&mut self, _heard: usize) -> Vec<Detected> {
        Vec::new()
    }
    /// Forget anything half heard, and start counting
    /// `Detected::Ended`'s `start_ms` from zero again.
    fn reset(&mut self);
}

/// What a detector's thread is told.
#[derive(Debug)]
pub enum ListenerInput {
    Audio(Vec<i16>),
    Mode(DetectorMode),
    /// [`SpeechDetector::let_go`].
    LetGo {
        heard: usize,
    },
    Reset,
}

/// What a detector's thread reports, in the order it happened.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// The detector found something.
    Found(Detected),
    /// A [`ListenerInput::Reset`] has been carried out. Everything before it
    /// came from before the reset, and everything after from after, which a
    /// receiver on the far side of a channel cannot otherwise tell.
    Reset,
}

/// A detector on a thread of its own: inference never runs on the runtime.
/// Dropping `input` ends the thread.
pub struct Listener {
    pub input: mpsc::UnboundedSender<ListenerInput>,
    pub detected: mpsc::UnboundedReceiver<Detected>,
}

/// Run `detector` on a thread of its own, named so a profile shows it, and say
/// what it finds through `emit`.
///
/// `emit` is called on that thread, in order, and says whether anybody wants
/// more: when it returns `false` the thread ends. The thread also ends when the
/// returned sender and every clone of it are dropped. If the thread cannot be
/// made the sender still comes back, and sends to it fail, which a caller reads
/// as the end of its audio.
pub fn spawn_detector(
    mut detector: Box<dyn SpeechDetector>,
    mut emit: impl FnMut(Heard) -> bool + Send + 'static,
) -> mpsc::UnboundedSender<ListenerInput> {
    let (input, mut rx) = mpsc::unbounded_channel::<ListenerInput>();
    let spawned = std::thread::Builder::new().name("speech-detector".into()).spawn(move || {
        while let Some(message) = rx.blocking_recv() {
            match message {
                ListenerInput::Audio(samples) => {
                    for found in detector.push(&samples) {
                        if !emit(Heard::Found(found)) {
                            return;
                        }
                    }
                }
                ListenerInput::Mode(mode) => detector.set_mode(mode),
                ListenerInput::LetGo { heard } => {
                    for found in detector.let_go(heard) {
                        if !emit(Heard::Found(found)) {
                            return;
                        }
                    }
                }
                ListenerInput::Reset => {
                    detector.reset();
                    if !emit(Heard::Reset) {
                        return;
                    }
                }
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "could not start the speech detector's thread");
    }
    input
}

/// [`spawn_detector`] for a caller that wants only what was found, on a channel.
///
/// The thread also ends when nobody is listening to `detected` any more. If
/// the thread cannot be made the channels still come back: sends to `input`
/// fail and `detected` is closed.
pub fn spawn_listener(detector: Box<dyn SpeechDetector>) -> Listener {
    let (tx, detected) = mpsc::unbounded_channel();
    let input = spawn_detector(detector, move |heard| match heard {
        Heard::Found(found) => tx.send(found).is_ok(),
        Heard::Reset => true,
    });
    Listener { input, detected }
}

/// Silero, from the speech kit, made for `tuning` (as [`Tuning::for_silero`]
/// makes it). Needs the kit downloaded and feature `speech`. What
/// [`build_detector`] wraps, and what the engine worker makes for a stream's
/// session (`infer::worker`).
#[cfg(feature = "speech")]
pub(crate) fn silero(tuning: Tuning) -> CommandResult<SileroVad> {
    use crate::error::{CommandError, codes};
    let paths = crate::local::files::speech_kit_paths().ok_or_else(|| {
        CommandError::new(
            codes::NOT_FOUND,
            "The speech kit is not on this computer yet. Download it in Settings → Models.",
        )
    })?;
    let config = super::local::vad_config(
        &paths.vad.to_string_lossy(),
        // One window at a time, as it arrives: more threads would buy nothing.
        1,
        tuning.end_of_turn_seconds,
        tuning.min_speech_seconds,
        tuning.max_turn_seconds,
    );
    let buffer_seconds = buffer_seconds(tuning);
    SileroVad::new(config, buffer_seconds)
        .ok_or_else(|| CommandError::new(codes::INTERNAL, "could not load the voice detector"))
}

/// `vad` made into a detector for `tuning`: the voicing gate and the turn
/// logic, and `judge` when there is one, which stay in this process whatever
/// runs Silero. `vad` must have been made for
/// `tuning.for_silero(judge.is_some())`.
pub(crate) fn detector_over<V: RawVad + 'static>(
    vad: V,
    tuning: Tuning,
    judge: Option<Box<dyn Judge>>,
) -> Box<dyn SpeechDetector> {
    let voiced = voiced_samples(tuning.min_voiced_seconds);
    let turns = Turns::with_voicing(vad, voiced, voicing::is_voiced);
    match judge {
        Some(judge) => Box::new(turns.judged(judge, tuning)),
        None => Box::new(turns),
    }
}

/// Silero, from the speech kit, and Smart Turn when the tuning is judged and
/// it is downloaded. Needs the kit downloaded and feature `speech`. On a
/// server holding several people Silero runs in the engine worker, in a
/// session of its own (`infer::vad`); the detector around it is the same.
#[cfg(feature = "speech")]
pub fn build_detector(tuning: Tuning) -> CommandResult<Box<dyn SpeechDetector>> {
    let judge = if tuning.judged {
        super::turn::SmartTurn::installed().map(|j| Box::new(j) as Box<dyn Judge>)
    } else {
        None
    };
    if let Some(pool) = crate::infer::pool() {
        return crate::infer::vad::build_judged(pool, tuning, judge);
    }
    let vad = silero(tuning.for_silero(judge.is_some()))?;
    Ok(detector_over(vad, tuning, judge))
}

/// Without feature `speech`, the small detector compiled into every build
/// ([`super::rnnvad`]). Turns end on a pause alone: there is no judge.
#[cfg(not(feature = "speech"))]
pub fn build_detector(tuning: Tuning) -> CommandResult<Box<dyn SpeechDetector>> {
    Ok(detector_over(super::rnnvad::RnnVad::new(tuning), tuning, None))
}

/// Whether what [`build_detector`] needs is on disk: the speech kit with
/// feature `speech`, and nothing without it.
pub fn detector_installed() -> bool {
    !cfg!(feature = "speech") || crate::local::files::speech_kit_installed()
}

/// What the detector may hold unread, in seconds: two maximum turns, since a
/// segment is held until it is popped and a turn may be cut while another is
/// still being heard.
#[cfg(feature = "speech")]
fn buffer_seconds(tuning: Tuning) -> f32 {
    2.0 * tuning.max_turn_seconds
}

/// The samples Silero is asked about at a time, 32 ms at 16 kHz. It accepts
/// no other size.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
pub(crate) const WINDOW: usize = 512;

/// How long speech must go on before a start is reported, in samples at
/// 16 kHz, with nothing playing: 120 ms.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
const OPEN_START_SAMPLES: usize = 1_920;

/// The same while the assistant is audible: 350 ms.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
const GUARDED_START_SAMPLES: usize = 5_600;

/// How much voiced sound the speech so far must hold before a start is
/// reported, with nothing playing: two windows, 64 ms. Enough that one
/// transient that looked like a pitch cannot do it, since sound that
/// counts as voiced comes in pairs of windows at the least.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
const OPEN_VOICED_SAMPLES: usize = 2 * WINDOW;

/// The same while the assistant is audible: four windows, 128 ms. What is
/// left of its own voice after echo cancellation is the likeliest thing to be
/// taken for a person's, and wrongly is the costly mistake.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
const GUARDED_VOICED_SAMPLES: usize = 4 * WINDOW;

/// [`Tuning::min_voiced_seconds`] as samples at the speech rate.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
fn voiced_samples(seconds: f32) -> usize {
    (seconds * SAMPLE_RATE as f32).round().max(0.0) as usize
}

/// One stretch of speech a [`RawVad`] has finished.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
pub(crate) struct Segment {
    /// Where it began, in samples of audio the detector has been given since it
    /// was made or last reset.
    pub(crate) start: u64,
    /// Scaled to -1.0..=1.0.
    pub(crate) samples: Vec<f32>,
}

/// What [`Turns`] needs of a voice detector: Silero, or a script in a test.
///
/// Fed one window at a time; what it has finished is taken with [`Self::pop`]
/// after each.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
pub(crate) trait RawVad: Send {
    /// Take one window of audio. [`WINDOW`] samples, scaled to -1.0..=1.0.
    fn accept(&mut self, window: &[f32]);
    /// Whether the detector is, as of the last window, inside speech.
    fn speaking(&self) -> bool;
    /// The oldest speech it has finished, if any.
    fn pop(&mut self) -> Option<Segment>;
    /// Forget everything, including what it has finished and not been asked
    /// for, and count [`Segment::start`] from zero again.
    fn reset(&mut self);
}

/// How much of the audio after a segment Silero ended is kept on it: 200 ms.
///
/// Silero ends a segment where it stops being sure of speech, which can be
/// before the last sound of the last word has died away -- a soft final
/// syllable, a name said alone. Kokoro saying "Siri." came back as "Si"
/// without it. A segment is only finished after the quiet that ends a turn,
/// so what follows it is that quiet, and there is always this much of it.
/// [`JUDGED_PAUSE_SECONDS`] is as long, so a judged segment ends with the
/// last sample heard.
#[cfg(feature = "speech")]
const TAIL_SAMPLES: usize = 3_200;

/// How much of what was heard is kept for [`TAIL_SAMPLES`] to be taken from:
/// more than a turn's ending quiet ever is.
#[cfg(feature = "speech")]
const HEARD_SAMPLES: usize = 16_000 * 4;

/// How much of a quiet room a new Silero hears before the first window it is
/// given: half a second. It is a recurrent network, and until it has heard
/// something it is slow to call speech what it is: somebody already talking
/// at the first sample, as people are when a key starts the microphone, could
/// lose their first word.
#[cfg(feature = "speech")]
const WARM_SAMPLES: usize = WINDOW * 16;

/// Silero through sherpa-onnx.
#[cfg(feature = "speech")]
pub(crate) struct SileroVad {
    detector: sherpa_onnx::VoiceActivityDetector,
    /// What `detector` was made from, to make it again.
    config: sherpa_onnx::VadModelConfig,
    buffer_seconds: f32,
    /// The last [`HEARD_SAMPLES`] of what was accepted, for a segment's tail.
    heard: std::collections::VecDeque<f32>,
    /// Samples accepted since the detector was made or reset: where the end
    /// of `heard` is, on the clock a segment's start is read against.
    fed: u64,
}

#[cfg(feature = "speech")]
impl SileroVad {
    pub(crate) fn new(config: sherpa_onnx::VadModelConfig, buffer_seconds: f32) -> Option<Self> {
        let detector = sherpa_onnx::VoiceActivityDetector::create(&config, buffer_seconds)?;
        warm(&detector);
        Some(Self {
            detector,
            config,
            buffer_seconds,
            heard: std::collections::VecDeque::with_capacity(HEARD_SAMPLES),
            fed: 0,
        })
    }

    /// Up to [`TAIL_SAMPLES`] of what was heard from sample `from` on.
    fn after(&self, from: u64) -> impl Iterator<Item = f32> + '_ {
        let first = self.fed - self.heard.len() as u64;
        let skip = from.saturating_sub(first);
        let take = if from < first { 0 } else { TAIL_SAMPLES };
        self.heard.iter().copied().skip(skip as usize).take(take)
    }
}

/// Let `detector`, just made, hear [`WARM_SAMPLES`] of nothing much.
#[cfg(feature = "speech")]
fn warm(detector: &sherpa_onnx::VoiceActivityDetector) {
    for window in super::pcm::quiet_room(WARM_SAMPLES).chunks(WINDOW) {
        detector.accept_waveform(window);
    }
}

/// A segment as sherpa counts it, from before the detector was warmed, on the
/// clock of what it was given: where it starts, and how much of its beginning
/// is [`warm`]'s and not the microphone's.
#[cfg(feature = "speech")]
fn since_warm(start: u64) -> (u64, usize) {
    let warm = WARM_SAMPLES as u64;
    (start.saturating_sub(warm), warm.saturating_sub(start) as usize)
}

#[cfg(feature = "speech")]
impl RawVad for SileroVad {
    fn accept(&mut self, window: &[f32]) {
        self.detector.accept_waveform(window);
        self.heard.extend(window.iter().copied());
        let over = self.heard.len().saturating_sub(HEARD_SAMPLES);
        self.heard.drain(..over);
        self.fed += window.len() as u64;
    }

    fn speaking(&self) -> bool {
        self.detector.detected()
    }

    fn pop(&mut self) -> Option<Segment> {
        let front = self.detector.front()?;
        // Sherpa counts a segment's start in samples since the detector was
        // made, and the C++ it comes from does not say that a reset begins
        // the count again. A new detector does, for certain, and is a small
        // model, so a reset is a new one.
        let (start, ours) = since_warm(u64::try_from(front.start()).unwrap_or(0));
        let mut samples = front.samples().get(ours..).unwrap_or_default().to_vec();
        samples.extend(self.after(start + samples.len() as u64));
        self.detector.pop();
        Some(Segment { start, samples })
    }

    fn reset(&mut self) {
        self.heard.clear();
        self.fed = 0;
        match sherpa_onnx::VoiceActivityDetector::create(&self.config, self.buffer_seconds) {
            Some(fresh) => self.detector = fresh,
            None => {
                // Forgetting is what matters; the times after it may be off.
                tracing::warn!("could not make the voice detector again; clearing it instead");
                self.detector.reset();
                self.detector.clear();
            }
        }
        warm(&self.detector);
    }
}

/// Starts and ends of speech, from a [`RawVad`]. See the module doc.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
struct Turns<V: RawVad> {
    vad: V,
    mode: DetectorMode,
    /// Audio not yet a whole window.
    pending: Vec<f32>,
    /// How much speech, in samples, there has been without a break.
    run: usize,
    /// Whether this turn's `Started` has been sent.
    started: bool,
    /// Samples handed to the detector since it was made or last reset: the
    /// clock [`Segment::start`] is read against.
    fed: u64,
    /// Where on that clock the speech now going on began.
    began_at: u64,
    /// Whether a window of audio is voiced: [`voicing::is_voiced`], or in a
    /// test a script.
    voiced: fn(&[f32]) -> bool,
    /// The least voiced sound, in samples, a segment must hold to be
    /// reported. `0` reports anything the detector calls speech.
    min_voiced: usize,
    /// How much of the speech now going on, up to its start, has been voiced.
    /// Counted afresh whenever a run of speech begins and whenever a segment
    /// is finished, never carried from one utterance to the next.
    sustained: voicing::Sustained,
    /// What decides whether a pause ends the turn, for a judged tuning.
    judge: Option<Box<dyn Judge>>,
    /// The turn the judge said was not over yet, if one is.
    held: Option<Held>,
    /// The quiet that ends a held turn that sounds finished, in samples after
    /// the pause the judge was asked after.
    settled_wait: usize,
    /// The same for one the judge was unsure of.
    unsure_wait: usize,
    /// The same for one it was sure was unfinished.
    unfinished_wait: usize,
    /// The longest a held turn grows, in samples.
    max_turn: usize,
    /// [`JUDGED_PAUSE_SECONDS`] in samples: the quiet kept after speech.
    pause: usize,
}

/// A turn the judge said was not over yet. See the module doc.
struct Held {
    /// Everything heard since the turn's first segment began, the pauses
    /// with it, up to the window just heard.
    samples: Vec<f32>,
    /// Where it began, on the clock [`Segment::start`] is read on.
    start: u64,
    /// How much of `samples` runs to the end of the last segment Silero
    /// finished and the pause after it: where a turn that grew too long is
    /// cut, since what follows is a segment of Silero's still to come.
    finished_to: usize,
    /// How much runs to the end of the last voiced speech and the pause
    /// after it, which may not all be heard yet: what is reported when quiet
    /// ends the turn. Past `finished_to` when somebody said a word too short
    /// for Silero to finish as a segment of its own.
    spoken_to: usize,
    /// Quiet since the last voiced speech, in samples. A keyboard Silero
    /// calls speech does not end it.
    quiet: usize,
    /// How much quiet ends the turn after all.
    wait: usize,
}

/// Every window is voiced: for a [`Turns`] with no gate.
#[cfg(test)]
fn every_window(_: &[f32]) -> bool {
    true
}

#[cfg_attr(not(feature = "speech"), allow(dead_code))]
impl<V: RawVad> Turns<V> {
    /// Starts and ends as `vad` finds them, with nothing asked of how the
    /// sound is voiced. For the tests of everything else; [`build_detector`]
    /// always has a gate, if only one of nothing.
    #[cfg(test)]
    fn new(vad: V) -> Self {
        Self::with_voicing(vad, 0, every_window)
    }

    /// As [`Self::new`], but a segment must hold `min_voiced_samples` of
    /// sound `voiced` says is voiced to be reported, and a start must hold
    /// some of it (see the module doc).
    fn with_voicing(vad: V, min_voiced_samples: usize, voiced: fn(&[f32]) -> bool) -> Self {
        Self {
            vad,
            mode: DetectorMode::Open,
            pending: Vec::with_capacity(WINDOW),
            run: 0,
            started: false,
            fed: 0,
            began_at: 0,
            voiced,
            min_voiced: min_voiced_samples,
            sustained: voicing::Sustained::default(),
            judge: None,
            held: None,
            settled_wait: 0,
            unsure_wait: 0,
            unfinished_wait: 0,
            max_turn: usize::MAX,
            pause: 0,
        }
    }

    /// As it is, but with `judge` deciding when a turn is over, the most
    /// quiet and the longest turn as `tuning` says (see the module doc).
    fn judged(mut self, judge: Box<dyn Judge>, tuning: Tuning) -> Self {
        let samples = |seconds: f32| (seconds * SAMPLE_RATE as f32).round().max(0.0) as usize;
        let unsure = tuning.end_of_turn_seconds;
        self.settled_wait = samples(unsure.min(SETTLED_SECONDS) - JUDGED_PAUSE_SECONDS);
        self.unsure_wait = samples(unsure - JUDGED_PAUSE_SECONDS);
        self.unfinished_wait = samples(unsure.max(LONGEST_PAUSE_SECONDS) - JUDGED_PAUSE_SECONDS);
        self.max_turn = samples(tuning.max_turn_seconds);
        self.pause = samples(JUDGED_PAUSE_SECONDS);
        self.judge = Some(judge);
        self
    }

    fn start_after(&self) -> usize {
        match self.mode {
            DetectorMode::Open => OPEN_START_SAMPLES,
            DetectorMode::Guarded => GUARDED_START_SAMPLES,
        }
    }

    /// The voiced sound the speech so far must hold for a start: what the mode
    /// asks, or nothing when the tuning asks nothing of a segment.
    fn start_voiced(&self) -> usize {
        if self.min_voiced == 0 {
            return 0;
        }
        match self.mode {
            DetectorMode::Open => OPEN_VOICED_SAMPLES,
            DetectorMode::Guarded => GUARDED_VOICED_SAMPLES,
        }
    }

    /// Feed one whole window and say what happened.
    fn window(&mut self, window: &[f32], out: &mut Vec<Detected>) {
        self.vad.accept(window);
        let speaking = self.vad.speaking();
        if speaking {
            if self.run == 0 {
                self.began_at = self.fed;
                self.sustained = voicing::Sustained::default();
            }
            self.run += window.len();
            // Once the start is out, how voiced the rest is no longer
            // matters here: the segment is measured when it is popped. And
            // with nothing asked of it there is nothing to measure.
            if !self.started && self.min_voiced > 0 {
                self.sustained.push((self.voiced)(window));
            }
        } else {
            self.run = 0;
        }
        if speaking
            && !self.started
            && self.run >= self.start_after()
            && self.sustained.windows() * WINDOW >= self.start_voiced()
        {
            self.started = true;
            out.push(Detected::Started);
        }

        // A held turn hears everything, and quiet or length ends it.
        if let Some(held) = &mut self.held {
            held.samples.extend_from_slice(window);
            if speaking && (self.min_voiced == 0 || (self.voiced)(window)) {
                held.quiet = 0;
                held.spoken_to = held.samples.len() + self.pause;
            } else {
                held.quiet += window.len();
            }
            let most = match self.mode {
                DetectorMode::Open => held.wait,
                // A reply is waiting on this one.
                DetectorMode::Guarded => held.wait.min(self.unsure_wait),
            };
            // A voice that has gone on may begin with a breath or an "s" that
            // has no pitch yet: that is not the short quiet of somebody who
            // is done.
            let most = if speaking { most.max(self.unsure_wait) } else { most };
            let quiet = held.quiet >= most;
            if quiet || held.samples.len() >= self.max_turn {
                tracing::debug!(
                    quiet_ms = pcm::duration_ms(held.quiet),
                    heard_ms = pcm::duration_ms(held.samples.len()),
                    "the held turn is over"
                );
                self.end_held(quiet, out);
            }
        }

        let mut finished = false;
        while let Some(segment) = self.vad.pop() {
            finished = true;
            // Whatever followed is a new utterance, and has to show a voice
            // of its own: a keyboard going on after one that was heard does
            // not inherit its start.
            self.sustained = voicing::Sustained::default();
            if !self.started && self.mode == DetectorMode::Guarded {
                // Never reached the threshold: a click or an echo, not a
                // person.
                continue;
            }
            if !voicing::voiced_at_least(&segment.samples, self.min_voiced, self.voiced) {
                // A keyboard in a held turn's pause is part of the pause.
                if self.held.is_some() {
                    continue;
                }
                // Sound with no voice in it: typing, a knock, a chair. If a
                // start went out for it, take it back the one way there is.
                if self.started {
                    out.push(Detected::Ended {
                        samples: Vec::new(),
                        start_ms: pcm::duration_ms(segment.start as usize),
                    });
                    self.started = false;
                }
                continue;
            }
            if !self.started {
                // A short "yes" is over before 120 ms of it has been heard
                // as it happens, and is still an answer.
                out.push(Detected::Started);
                self.started = true;
            }
            let heard_to = self.fed + window.len() as u64;
            self.finish(segment, heard_to, window, out);
        }

        // Started, and the detector let go of it without a segment: it was
        // under the detector's own minimum. Close it, empty -- unless it was
        // more of a held turn, which goes on.
        if !finished && self.started && !speaking && self.held.is_none() {
            self.started = false;
            self.sustained = voicing::Sustained::default();
            out.push(Detected::Ended {
                samples: Vec::new(),
                start_ms: pcm::duration_ms(self.began_at as usize),
            });
        }
        self.fed += window.len() as u64;
    }

    /// `segment` has finished, voiced, with the samples up to `heard_to` on
    /// its clock heard, the last of them `window`: end the turn, or with a
    /// judge, ask it whether to.
    fn finish(&mut self, segment: Segment, heard_to: u64, window: &[f32], out: &mut Vec<Detected>) {
        let Some(judge) = &mut self.judge else {
            out.push(Detected::Ended {
                samples: pcm::to_i16(&segment.samples),
                start_ms: pcm::duration_ms(segment.start as usize),
            });
            self.started = false;
            return;
        };
        let mut held = match self.held.take() {
            // Already has everything to here, this segment included.
            Some(held) => held,
            None => {
                // Silero keeps the pause after a segment on it, so it ends
                // with what was just heard; if it ends short of that, what
                // this window holds of the rest goes on it.
                let end = segment.start + segment.samples.len() as u64;
                let short = usize::try_from(heard_to.saturating_sub(end)).unwrap_or(usize::MAX);
                let mut samples = segment.samples;
                samples.extend_from_slice(&window[window.len().saturating_sub(short)..]);
                let start = segment.start;
                Held { samples, start, finished_to: 0, spoken_to: 0, quiet: 0, wait: 0 }
            }
        };
        held.finished_to = held.samples.len();
        held.spoken_to = held.samples.len();
        held.quiet = 0;
        if held.samples.len() >= self.max_turn {
            self.held = Some(held);
            self.end_held(false, out);
            return;
        }
        let asked = std::time::Instant::now();
        let finished = judge.finished(&held.samples);
        let took_ms = asked.elapsed().as_millis() as u64;
        held.wait = if finished >= FINISHED {
            self.settled_wait
        } else if finished < SURELY_UNFINISHED {
            self.unfinished_wait
        } else {
            self.unsure_wait
        };
        tracing::debug!(
            finished,
            took_ms,
            wait_ms = pcm::duration_ms(held.wait),
            "a pause; waiting to see whether there is more"
        );
        out.push(Detected::Paused {
            samples: pcm::to_i16(&held.samples),
            finished: finished >= FINISHED,
        });
        self.held = Some(held);
    }

    /// Report the held turn: when `quiet` ended it, up to its last voiced
    /// speech and the pause after it, not the wait; otherwise up to the last
    /// segment Silero finished, since what is being said when it grew too
    /// long goes on as a turn of its own.
    fn end_held(&mut self, quiet: bool, out: &mut Vec<Detected>) {
        let Some(mut held) = self.held.take() else { return };
        held.samples.truncate(if quiet { held.spoken_to } else { held.finished_to });
        out.push(Detected::Ended {
            samples: pcm::to_i16(&held.samples),
            start_ms: pcm::duration_ms(held.start as usize),
        });
        self.started = false;
    }
}

impl<V: RawVad> SpeechDetector for Turns<V> {
    fn push(&mut self, samples: &[i16]) -> Vec<Detected> {
        let mut out = Vec::new();
        self.pending.extend(pcm::to_f32(samples));
        let whole = self.pending.len() / WINDOW * WINDOW;
        if whole == 0 {
            return out;
        }
        let rest = self.pending.split_off(whole);
        let windows = std::mem::replace(&mut self.pending, rest);
        for window in windows.as_chunks::<WINDOW>().0 {
            self.window(window, &mut out);
        }
        out
    }

    fn set_mode(&mut self, mode: DetectorMode) {
        self.mode = mode;
    }

    fn let_go(&mut self, heard: usize) -> Vec<Detected> {
        // More has been said since, or is being said now.
        if self.vad.speaking() || self.held.as_ref().is_none_or(|h| h.spoken_to != heard) {
            return Vec::new();
        }
        let start = self.held.take().map_or(0, |held| held.start);
        self.started = false;
        self.sustained = voicing::Sustained::default();
        vec![Detected::Ended { samples: Vec::new(), start_ms: pcm::duration_ms(start as usize) }]
    }

    fn reset(&mut self) {
        self.vad.reset();
        self.pending.clear();
        self.run = 0;
        self.started = false;
        self.fed = 0;
        self.began_at = 0;
        self.sustained = voicing::Sustained::default();
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// One window's worth of what a scripted detector says.
    #[derive(Clone)]
    struct Step {
        speaking: bool,
        /// A segment that finishes with this window, and where it began.
        finishes: Option<(u64, Vec<f32>)>,
    }

    fn speech() -> Step {
        Step { speaking: true, finishes: None }
    }

    fn quiet() -> Step {
        Step { speaking: false, finishes: None }
    }

    fn ends_with(samples: Vec<f32>) -> Step {
        ends_at(0, samples)
    }

    fn ends_at(start: u64, samples: Vec<f32>) -> Step {
        Step { speaking: false, finishes: Some((start, samples)) }
    }

    /// Says what the script says, one step per window, and records resets.
    struct Scripted {
        script: VecDeque<Step>,
        speaking: bool,
        done: VecDeque<Segment>,
        resets: Arc<Mutex<usize>>,
    }

    impl Scripted {
        fn new(script: Vec<Step>) -> (Self, Arc<Mutex<usize>>) {
            let resets = Arc::new(Mutex::new(0));
            let vad = Self {
                script: script.into(),
                speaking: false,
                done: VecDeque::new(),
                resets: resets.clone(),
            };
            (vad, resets)
        }
    }

    impl RawVad for Scripted {
        fn accept(&mut self, window: &[f32]) {
            assert_eq!(window.len(), WINDOW);
            let step = self.script.pop_front().unwrap_or_else(quiet);
            self.speaking = step.speaking;
            if let Some((start, samples)) = step.finishes {
                self.done.push_back(Segment { start, samples });
            }
        }

        fn speaking(&self) -> bool {
            self.speaking
        }

        fn pop(&mut self) -> Option<Segment> {
            self.done.pop_front()
        }

        fn reset(&mut self) {
            self.done.clear();
            self.script.clear();
            self.speaking = false;
            *self.resets.lock().unwrap() += 1;
        }
    }

    fn windows(n: usize) -> Vec<i16> {
        vec![100; n * WINDOW]
    }

    fn repeat(step: Step, n: usize) -> Vec<Step> {
        vec![step; n]
    }

    fn segment() -> Vec<f32> {
        vec![0.5, -0.5, 0.25]
    }

    fn run(script: Vec<Step>, mode: DetectorMode, windows_in: usize) -> Vec<Detected> {
        let (vad, _) = Scripted::new(script);
        let mut turns = Turns::new(vad);
        turns.set_mode(mode);
        turns.push(&windows(windows_in))
    }

    #[test]
    fn speech_that_goes_on_starts_after_120_ms_when_open() {
        // 4 windows is 128 ms: the third (96 ms) is not enough, the fourth is.
        let mut script = repeat(speech(), 4);
        script.push(ends_with(segment()));
        let found = run(script, DetectorMode::Open, 5);
        assert_eq!(found[0], Detected::Started);
        assert_eq!(found.iter().filter(|d| **d == Detected::Started).count(), 1);
        assert_eq!(found.len(), 2);
        assert!(matches!(found[1], Detected::Ended { .. }));
    }

    #[test]
    fn nothing_starts_before_120_ms() {
        let found = run(repeat(speech(), 3), DetectorMode::Open, 3);
        assert!(found.is_empty());
    }

    #[test]
    fn guarded_waits_for_350_ms() {
        // 350 ms is 5600 samples, which is 11 windows (352 ms).
        let found = run(repeat(speech(), 10), DetectorMode::Guarded, 10);
        assert!(found.is_empty());
        let found = run(repeat(speech(), 11), DetectorMode::Guarded, 11);
        assert_eq!(found, vec![Detected::Started]);
    }

    #[test]
    fn started_is_sent_once_per_utterance() {
        let found = run(repeat(speech(), 40), DetectorMode::Open, 40);
        assert_eq!(found, vec![Detected::Started]);
    }

    #[test]
    fn a_finished_segment_is_ended_with_its_samples() {
        let mut script = repeat(speech(), 6);
        script.push(ends_with(vec![0.5, -1.0, 0.0]));
        let found = run(script, DetectorMode::Open, 7);
        let ended = Detected::Ended { samples: vec![16384, -32768, 0], start_ms: 0 };
        assert_eq!(found, vec![Detected::Started, ended]);
    }

    #[test]
    fn a_very_short_segment_still_starts_when_open() {
        // Over before 120 ms: "yes".
        let script = vec![speech(), ends_with(segment())];
        let found = run(script, DetectorMode::Open, 2);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], Detected::Started);
        assert!(matches!(found[1], Detected::Ended { .. }));
    }

    #[test]
    fn a_very_short_segment_is_dropped_when_guarded() {
        let script = vec![speech(), speech(), ends_with(segment())];
        let found = run(script, DetectorMode::Guarded, 3);
        assert!(found.is_empty());
    }

    #[test]
    fn a_segment_after_the_guarded_threshold_is_kept() {
        let mut script = repeat(speech(), 12);
        script.push(ends_with(segment()));
        let found = run(script, DetectorMode::Guarded, 13);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], Detected::Started);
        assert!(matches!(found[1], Detected::Ended { .. }));
    }

    #[test]
    fn switching_to_open_mid_speech_starts_at_the_open_threshold() {
        let (vad, _) = Scripted::new(repeat(speech(), 10));
        let mut turns = Turns::new(vad);
        turns.set_mode(DetectorMode::Guarded);
        assert!(turns.push(&windows(5)).is_empty());
        turns.set_mode(DetectorMode::Open);
        assert_eq!(turns.push(&windows(1)), vec![Detected::Started]);
    }

    #[test]
    fn a_second_utterance_starts_again() {
        let mut script = repeat(speech(), 5);
        script.push(ends_with(segment()));
        script.extend(repeat(quiet(), 3));
        script.extend(repeat(speech(), 5));
        script.push(ends_with(segment()));
        let found = run(script, DetectorMode::Open, 15);
        let starts = found.iter().filter(|d| **d == Detected::Started).count();
        let ends = found.iter().filter(|d| matches!(d, Detected::Ended { .. })).count();
        assert_eq!((starts, ends), (2, 2));
    }

    #[test]
    fn a_start_the_detector_lets_go_of_is_closed_empty() {
        let mut script = repeat(speech(), 5);
        script.push(quiet());
        let found = run(script, DetectorMode::Open, 6);
        // Speech from the first window: it began with the stream.
        assert_eq!(
            found,
            vec![Detected::Started, Detected::Ended { samples: Vec::new(), start_ms: 0 }]
        );
    }

    #[test]
    fn a_segment_is_timed_from_its_own_start_sample() {
        // One second in, at 16 kHz.
        let mut script = repeat(speech(), 6);
        script.push(ends_at(16_000, vec![0.5]));
        let found = run(script, DetectorMode::Open, 7);
        let ended = Detected::Ended { samples: vec![16384], start_ms: 1_000 };
        assert_eq!(found, vec![Detected::Started, ended]);
    }

    #[test]
    fn an_empty_end_is_timed_from_where_the_sound_began() {
        // Four quiet windows, then five of sound the detector let go of.
        let mut script = repeat(quiet(), 4);
        script.extend(repeat(speech(), 5));
        script.push(quiet());
        let found = run(script, DetectorMode::Open, 10);
        // 4 * 512 samples is 128 ms.
        let ended = Detected::Ended { samples: Vec::new(), start_ms: 128 };
        assert_eq!(found, vec![Detected::Started, ended]);
    }

    #[test]
    fn after_a_reset_times_count_from_zero_again() {
        let (vad, _) = Scripted::new(repeat(quiet(), 4));
        let mut turns = Turns::new(vad);
        assert!(turns.push(&windows(4)).is_empty());
        turns.reset();
        let mut script = repeat(quiet(), 2);
        script.extend(repeat(speech(), 5));
        script.push(quiet());
        turns.vad.script = script.into();
        let found = turns.push(&windows(8));
        // Two windows after the reset, not six: 64 ms.
        let ended = Detected::Ended { samples: Vec::new(), start_ms: 64 };
        assert_eq!(found, vec![Detected::Started, ended]);
    }

    #[test]
    fn conversation_waits_out_a_pause_to_think() {
        let t = Tuning::CONVERSATION;
        assert_eq!(
            (t.end_of_turn_seconds, t.min_speech_seconds, t.max_turn_seconds),
            (1.2, 0.15, 30.0)
        );
    }

    #[test]
    fn a_whole_window_is_not_needed_per_push() {
        let (vad, _) = Scripted::new(repeat(speech(), 10));
        let mut turns = Turns::new(vad);
        // 100 samples at a time: nothing is fed until 512 have gathered.
        let mut found = Vec::new();
        for _ in 0..(5 * WINDOW / 100 + 1) {
            found.extend(turns.push(&[100; 100]));
        }
        assert_eq!(found, vec![Detected::Started]);
    }

    #[test]
    fn leftover_samples_carry_into_the_next_push() {
        let (vad, _) = Scripted::new(repeat(speech(), 4));
        let mut turns = Turns::new(vad);
        assert!(turns.push(&[0; WINDOW - 1]).is_empty());
        assert_eq!(turns.pending.len(), WINDOW - 1);
        turns.push(&[0; 1]);
        assert!(turns.pending.is_empty());
    }

    #[test]
    fn reset_forgets_partial_windows_and_the_utterance() {
        let (vad, resets) = Scripted::new(repeat(speech(), 20));
        let mut turns = Turns::new(vad);
        assert_eq!(turns.push(&windows(5)), vec![Detected::Started]);
        turns.push(&[0; 200]);
        turns.reset();
        assert_eq!(*resets.lock().unwrap(), 1);
        assert!(turns.pending.is_empty());
        assert_eq!(turns.run, 0);
        assert!(!turns.started);
    }

    #[test]
    fn after_a_reset_a_new_utterance_starts_again() {
        let (vad, _) = Scripted::new(Vec::new());
        let mut turns = Turns::new(vad);
        turns.started = true;
        turns.run = 9_999;
        turns.reset();
        turns.vad.script = repeat(speech(), 5).into();
        assert_eq!(turns.push(&windows(5)), vec![Detected::Started]);
    }

    /// A detector that answers each push with a scripted number of starts.
    struct Counting {
        pushed: Arc<Mutex<Vec<usize>>>,
        modes: Arc<Mutex<Vec<DetectorMode>>>,
        resets: Arc<Mutex<usize>>,
    }

    impl SpeechDetector for Counting {
        fn push(&mut self, samples: &[i16]) -> Vec<Detected> {
            self.pushed.lock().unwrap().push(samples.len());
            vec![Detected::Started, Detected::Ended { samples: samples.to_vec(), start_ms: 0 }]
        }

        fn set_mode(&mut self, mode: DetectorMode) {
            self.modes.lock().unwrap().push(mode);
        }

        fn reset(&mut self) {
            *self.resets.lock().unwrap() += 1;
        }
    }

    #[tokio::test]
    async fn the_listener_passes_audio_modes_and_resets_to_its_thread() {
        let pushed = Arc::new(Mutex::new(Vec::new()));
        let modes = Arc::new(Mutex::new(Vec::new()));
        let resets = Arc::new(Mutex::new(0));
        let detector =
            Counting { pushed: pushed.clone(), modes: modes.clone(), resets: resets.clone() };
        let mut listener = spawn_listener(Box::new(detector));

        listener.input.send(ListenerInput::Mode(DetectorMode::Guarded)).unwrap();
        listener.input.send(ListenerInput::Audio(vec![1, 2, 3])).unwrap();
        listener.input.send(ListenerInput::Reset).unwrap();
        listener.input.send(ListenerInput::Audio(vec![4])).unwrap();

        assert_eq!(listener.detected.recv().await, Some(Detected::Started));
        let first = Detected::Ended { samples: vec![1, 2, 3], start_ms: 0 };
        assert_eq!(listener.detected.recv().await, Some(first));
        assert_eq!(listener.detected.recv().await, Some(Detected::Started));
        let second = Detected::Ended { samples: vec![4], start_ms: 0 };
        assert_eq!(listener.detected.recv().await, Some(second));
        assert_eq!(*pushed.lock().unwrap(), vec![3, 1]);
        assert_eq!(*modes.lock().unwrap(), vec![DetectorMode::Guarded]);
        assert_eq!(*resets.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn dropping_the_input_ends_the_thread_and_closes_detected() {
        let detector =
            Counting { pushed: Arc::default(), modes: Arc::default(), resets: Arc::default() };
        let Listener { input, mut detected } = spawn_listener(Box::new(detector));
        drop(input);
        assert_eq!(detected.recv().await, None);
    }

    #[tokio::test]
    async fn a_reset_is_reported_in_its_place_among_what_was_found() {
        let detector =
            Counting { pushed: Arc::default(), modes: Arc::default(), resets: Arc::default() };
        let (tx, mut rx) = mpsc::unbounded_channel();
        let input = spawn_detector(Box::new(detector), move |heard| tx.send(heard).is_ok());
        input.send(ListenerInput::Audio(vec![1])).unwrap();
        input.send(ListenerInput::Reset).unwrap();
        input.send(ListenerInput::Audio(vec![2])).unwrap();
        drop(input);
        let mut heard = Vec::new();
        while let Some(h) = rx.recv().await {
            heard.push(h);
        }
        let ended = |samples| Heard::Found(Detected::Ended { samples, start_ms: 0 });
        assert_eq!(
            heard,
            vec![
                Heard::Found(Detected::Started),
                ended(vec![1]),
                Heard::Reset,
                Heard::Found(Detected::Started),
                ended(vec![2]),
            ]
        );
    }

    #[tokio::test]
    async fn the_thread_ends_when_emit_says_nobody_is_listening() {
        let resets = Arc::new(Mutex::new(0));
        let detector =
            Counting { pushed: Arc::default(), modes: Arc::default(), resets: resets.clone() };
        let input = spawn_detector(Box::new(detector), |_| false);
        input.send(ListenerInput::Audio(vec![1])).unwrap();
        // The thread returns after the first thing it found; its receiver is
        // dropped with it, so a send that arrives later fails.
        for _ in 0..200 {
            if input.is_closed() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(input.is_closed());
    }

    // What the voicing gate does, with the real `voicing::is_voiced` over
    // synthetic sound, and a scripted Silero that calls all of it speech.

    use crate::speech::voicing::signals::{noise, typing, voice};

    /// The conversation tuning's gate, in samples: what these tests are for
    /// is what the assistant really does, so it is read from the tuning.
    fn gate() -> usize {
        voiced_samples(Tuning::CONVERSATION.min_voiced_seconds)
    }

    /// A gate asking more of a segment than any mode asks of a start, to reach
    /// what happens to a start that is then not kept.
    const STRICT: usize = 4 * WINDOW;

    /// The first `n` windows of `signal`.
    fn first(signal: Vec<f32>, n: usize) -> Vec<f32> {
        assert!(signal.len() >= n * WINDOW);
        signal[..n * WINDOW].to_vec()
    }

    /// `n` windows of a voice.
    fn talking(n: usize) -> Vec<f32> {
        first(voice(150.0, Some(600.0), 2.0, 0.1, 21), n)
    }

    /// `n` windows of a keyboard.
    fn tapping(n: usize) -> Vec<f32> {
        first(typing(3.0, (2_000.0, 4_000.0), 0.3, 22), n)
    }

    /// `n` windows of room noise.
    fn hissing(n: usize) -> Vec<f32> {
        first(noise(1.0, 0.05, 23), n)
    }

    /// Feed `audio` through a gated `Turns`, over a Silero that says `script`.
    fn gated(
        script: Vec<Step>,
        audio: &[f32],
        mode: DetectorMode,
        min_voiced: usize,
    ) -> Vec<Detected> {
        let (vad, _) = Scripted::new(script);
        let mut turns = Turns::with_voicing(vad, min_voiced, voicing::is_voiced);
        turns.set_mode(mode);
        turns.push(&pcm::to_i16(audio))
    }

    /// `n` windows of speech, then a segment of `audio`, as Silero finishes
    /// one.
    fn over(audio: &[f32]) -> Vec<Step> {
        let n = audio.len() / WINDOW;
        let mut script = repeat(speech(), n - 1);
        script.push(ends_with(audio.to_vec()));
        script
    }

    fn ended_with_samples(found: &[Detected]) -> bool {
        found.iter().any(|d| matches!(d, Detected::Ended { samples, .. } if !samples.is_empty()))
    }

    #[test]
    fn typing_silero_calls_speech_never_starts_or_ends() {
        for mode in [DetectorMode::Open, DetectorMode::Guarded] {
            let audio = tapping(60);
            let found = gated(over(&audio), &audio, mode, gate());
            assert!(found.is_empty(), "{mode:?}: {found:?}");
        }
    }

    #[test]
    fn room_noise_silero_calls_speech_never_starts_or_ends() {
        let audio = hissing(30);
        assert!(gated(over(&audio), &audio, DetectorMode::Open, gate()).is_empty());
    }

    #[test]
    fn a_voice_starts_and_ends_with_its_samples() {
        for mode in [DetectorMode::Open, DetectorMode::Guarded] {
            let audio = talking(31);
            let found = gated(over(&audio), &audio, mode, gate());
            assert_eq!(found.len(), 2, "{mode:?}: {found:?}");
            assert_eq!(found[0], Detected::Started);
            assert!(
                matches!(&found[1], Detected::Ended { samples, .. } if samples.len() == audio.len())
            );
        }
    }

    #[test]
    fn a_voice_with_typing_over_it_is_still_heard() {
        let clicks = first(typing(3.0, (2_000.0, 4_000.0), 0.3, 24), 47);
        let audio: Vec<f32> = talking(47).iter().zip(&clicks).map(|(a, b)| a + b).collect();
        let found = gated(over(&audio), &audio, DetectorMode::Open, gate());
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(ended_with_samples(&found));
    }

    #[test]
    fn a_start_with_too_little_voiced_sound_is_closed_empty() {
        // Two windows of voice, then six of noise: enough to start on, not to
        // keep (this gate is stricter than the real one). The segment began one
        // second in.
        let mut audio = talking(2);
        audio.extend(hissing(6));
        let mut script = repeat(speech(), 7);
        script.push(ends_at(16_000, audio.clone()));
        let found = gated(script, &audio, DetectorMode::Open, STRICT);
        let closed = Detected::Ended { samples: Vec::new(), start_ms: 1_000 };
        assert_eq!(found, vec![Detected::Started, closed]);
    }

    #[test]
    fn a_closed_start_lets_the_next_utterance_start_again() {
        let mut audio = talking(2);
        audio.extend(hissing(6));
        let mut script = repeat(speech(), 7);
        script.push(ends_with(audio.clone()));
        script.extend(repeat(quiet(), 2));
        let spoken = talking(20);
        script.extend(over(&spoken));
        audio.extend(hissing(2));
        audio.extend(spoken.clone());
        let found = gated(script, &audio, DetectorMode::Open, STRICT);
        let starts = found.iter().filter(|d| **d == Detected::Started).count();
        assert_eq!(starts, 2, "{found:?}");
        assert!(ended_with_samples(&found));
    }

    #[test]
    fn a_short_answer_with_a_voice_in_it_starts_and_ends() {
        // "yes": over before 120 ms has been heard as it happens, but three
        // windows of it are voiced.
        let audio = talking(3);
        let script = vec![speech(), ends_with(audio.clone())];
        let found = gated(script, &audio, DetectorMode::Open, gate());
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0], Detected::Started);
        assert!(ended_with_samples(&found));
    }

    #[test]
    fn a_short_sound_with_no_voice_in_it_is_nothing_at_all() {
        let audio = tapping(4);
        let script = vec![speech(), ends_with(audio.clone())];
        assert!(gated(script, &audio, DetectorMode::Open, gate()).is_empty());
    }

    #[test]
    fn guarded_asks_for_more_voiced_sound_than_open() {
        // Twenty windows of speech: long enough for either mode. Two of them
        // are voiced, which is all open asks and half what guarded does.
        let mut two = talking(2);
        two.extend(hissing(18));
        let steps = || repeat(speech(), 20);
        assert_eq!(gated(steps(), &two, DetectorMode::Open, gate()), vec![Detected::Started]);
        assert!(gated(steps(), &two, DetectorMode::Guarded, gate()).is_empty());

        let mut four = talking(4);
        four.extend(hissing(16));
        assert_eq!(gated(steps(), &four, DetectorMode::Guarded, gate()), vec![Detected::Started]);
    }

    #[test]
    fn a_lone_voiced_window_does_not_start_anything() {
        // A voiced window with noise either side is one transient, not a
        // vowel.
        let mut audio = hissing(2);
        audio.extend(talking(1));
        audio.extend(hissing(17));
        assert!(gated(repeat(speech(), 20), &audio, DetectorMode::Open, gate()).is_empty());
    }

    #[test]
    fn a_gate_of_nothing_asks_nothing_of_a_start_and_measures_nothing() {
        fn not_looked_at(_: &[f32]) -> bool {
            panic!("a gate of nothing should not look at the sound");
        }
        for (mode, windows) in [(DetectorMode::Open, 4), (DetectorMode::Guarded, 11)] {
            let audio = hissing(20);
            let (vad, _) = Scripted::new(over(&audio));
            let mut turns = Turns::with_voicing(vad, 0, not_looked_at);
            turns.set_mode(mode);
            let found = turns.push(&pcm::to_i16(&audio));
            assert_eq!(found.len(), 2, "{mode:?}: {found:?}");
            assert_eq!(found[0], Detected::Started);
            assert!(ended_with_samples(&found));
            // The start came as soon as the run was long enough, as ever.
            let (vad, _) = Scripted::new(repeat(speech(), windows));
            let mut turns = Turns::with_voicing(vad, 0, not_looked_at);
            turns.set_mode(mode);
            assert_eq!(
                turns.push(&pcm::to_i16(&audio[..windows * WINDOW])),
                vec![Detected::Started]
            );
        }
    }

    #[test]
    fn a_keyboard_after_an_utterance_that_was_heard_does_not_inherit_its_start() {
        // Silero cuts a long turn and goes on hearing speech: the next
        // utterance is typing, and has to earn its own start.
        let spoken = talking(8);
        let mut audio = spoken.clone();
        audio.extend(tapping(8));
        let mut script = repeat(speech(), 7);
        script.push(Step { speaking: true, finishes: Some((0, spoken)) });
        script.extend(repeat(speech(), 8));
        let found = gated(script, &audio, DetectorMode::Open, gate());
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0], Detected::Started);
        assert!(ended_with_samples(&found));
    }

    #[test]
    fn a_gate_of_nothing_hears_typing_as_before() {
        let audio = tapping(40);
        let found = gated(over(&audio), &audio, DetectorMode::Open, 0);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0], Detected::Started);
        assert!(ended_with_samples(&found));
    }

    #[test]
    fn a_detector_made_without_a_gate_hears_typing_too() {
        let audio = tapping(40);
        let (vad, _) = Scripted::new(over(&audio));
        let mut turns = Turns::new(vad);
        let found = turns.push(&pcm::to_i16(&audio));
        assert_eq!(found.len(), 2, "{found:?}");
    }

    #[test]
    fn a_reset_forgets_the_voiced_sound_heard_so_far() {
        let audio = talking(3);
        let (vad, _) = Scripted::new(repeat(speech(), 3));
        let mut turns = Turns::with_voicing(vad, gate(), voicing::is_voiced);
        turns.push(&pcm::to_i16(&audio));
        assert!(turns.sustained.windows() > 0);
        turns.reset();
        assert_eq!(turns.sustained.windows(), 0);
    }

    #[test]
    fn the_tunings_gates_are_in_samples_at_the_speech_rate() {
        // One run of two 512-sample windows: the least a "yes" may hold.
        assert_eq!(voiced_samples(Tuning::CONVERSATION.min_voiced_seconds), 1_024);
        assert_eq!(voiced_samples(Tuning::DICTATION.min_voiced_seconds), 1_024);
        assert_eq!(voiced_samples(0.0), 0);
        assert_eq!(voiced_samples(-1.0), 0);
    }

    // A judged detector: whether a pause ends the turn is the judge's to say.

    /// A judge that answers from a list, finished once it runs out, and
    /// keeps how much of the turn it was given each time.
    struct Answers {
        answers: VecDeque<f32>,
        heard: Arc<Mutex<Vec<usize>>>,
    }

    impl Judge for Answers {
        fn finished(&mut self, audio: &[f32]) -> f32 {
            self.heard.lock().unwrap().push(audio.len());
            self.answers.pop_front().unwrap_or(1.0)
        }
    }

    /// A judged detector over `script`, its judge answering `answers`.
    fn judged_with(
        script: Vec<Step>,
        answers: &[f32],
        tuning: Tuning,
    ) -> (Turns<Scripted>, Arc<Mutex<Vec<usize>>>) {
        let (vad, _) = Scripted::new(script);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let judge = Answers { answers: answers.iter().copied().collect(), heard: heard.clone() };
        (Turns::new(vad).judged(Box::new(judge), tuning), heard)
    }

    fn judged(script: Vec<Step>, answers: &[f32]) -> (Turns<Scripted>, Arc<Mutex<Vec<usize>>>) {
        judged_with(script, answers, Tuning::CONVERSATION)
    }

    /// A segment of everything heard from the first window to the end of
    /// the `n`th, as Silero hands one over after the pause it keeps on it.
    fn everything(n: usize) -> Step {
        ends_at(0, vec![0.25; n * WINDOW])
    }

    /// `n` windows of speech, then the window its segment finishes in.
    fn said(n: usize) -> Vec<Step> {
        let mut script = repeat(speech(), n);
        script.push(everything(n + 1));
        script
    }

    fn ended(samples: usize) -> Detected {
        Detected::Ended { samples: vec![8192; samples], start_ms: 0 }
    }

    /// The pause the judge was asked at, which it called finished or not.
    fn paused(samples: usize, finished: bool) -> Detected {
        Detected::Paused { samples: vec![8192; samples], finished }
    }

    /// Windows of quiet that end a turn which sounds finished: 0.6 s in all,
    /// 0.2 s of it before the judge was asked, so 6 400 samples more.
    const SETTLED: usize = 13;

    /// Windows of audio a test pushes: what the judge hears of a held turn.
    fn pushed(n: usize) -> Vec<i16> {
        vec![8192; n * WINDOW]
    }

    #[test]
    fn a_turn_that_sounds_finished_ends_after_a_short_quiet() {
        let (mut turns, heard) = judged(said(5), &[0.9]);
        // Its words can be worked out from the pause on.
        let found = turns.push(&pushed(6 + SETTLED - 1));
        assert_eq!(found, vec![Detected::Started, paused(6 * WINDOW, true)]);
        // And are the turn's, exactly: nothing was said after them.
        assert_eq!(turns.push(&pushed(1)), vec![ended(6 * WINDOW)]);
        assert_eq!(*heard.lock().unwrap(), vec![6 * WINDOW]);
        assert!(!turns.started && turns.held.is_none());
    }

    #[test]
    fn a_second_sentence_joins_a_first_that_sounded_finished() {
        let mut script = said(5);
        script.extend(repeat(quiet(), SETTLED - 2));
        script.extend(repeat(speech(), 5));
        let second = 6 + SETTLED - 2;
        script.push(ends_at(second as u64 * WINDOW as u64, vec![0.25; 6 * WINDOW]));
        let (mut turns, _) = judged(script, &[0.9, 0.9]);
        let all = second + 6;
        assert_eq!(
            turns.push(&pushed(all + SETTLED)),
            vec![
                Detected::Started,
                paused(6 * WINDOW, true),
                paused(all * WINDOW, true),
                ended(all * WINDOW),
            ]
        );
    }

    #[test]
    fn a_second_sentence_that_begins_without_a_pitch_is_not_cut() {
        fn loud(window: &[f32]) -> bool {
            window.iter().any(|&x| x > 0.2)
        }
        let mut script = said(5);
        script.extend(repeat(quiet(), SETTLED - 2));
        // "S-s-so": the detector hears speech, and nothing in it is voiced.
        script.extend(repeat(speech(), 4));
        let (vad, _) = Scripted::new(script);
        let judge = Answers { answers: [0.9].into(), heard: Arc::default() };
        let mut turns = Turns::with_voicing(vad, 2 * WINDOW, loud)
            .judged(Box::new(judge), Tuning::CONVERSATION);
        turns.push(&pushed(6));
        assert!(turns.push(&[0; (SETTLED - 2 + 4) * WINDOW]).is_empty());
        assert!(turns.held.is_some(), "cut in the middle of a word");
    }

    #[test]
    fn a_pause_with_no_words_in_it_is_let_go_of() {
        let (mut turns, _) = judged(said(5), &[0.1]);
        assert_eq!(turns.push(&pushed(8)), vec![Detected::Started, paused(6 * WINDOW, false)]);
        // Said of another pause than this one: nothing.
        assert!(turns.let_go(5 * WINDOW).is_empty());
        assert_eq!(turns.let_go(6 * WINDOW), vec![ended(0)]);
        assert!(!turns.started && turns.held.is_none());
        // Once is enough, and the quiet after it ends nothing.
        assert!(turns.let_go(6 * WINDOW).is_empty());
        assert!(turns.push(&pushed(100)).is_empty());
    }

    #[test]
    fn a_pause_is_not_let_go_of_once_they_have_gone_on() {
        let mut script = said(5);
        script.extend(repeat(quiet(), 2));
        script.extend(repeat(speech(), 2));
        let (mut turns, _) = judged(script, &[0.1]);
        turns.push(&pushed(10));
        assert!(turns.let_go(6 * WINDOW).is_empty(), "they are talking");
        turns.push(&pushed(1));
        assert!(turns.let_go(6 * WINDOW).is_empty(), "they have said more");
        assert!(turns.held.is_some());
    }

    #[test]
    fn a_turn_that_sounds_unfinished_goes_on_through_the_pause() {
        let mut script = said(5);
        script.extend(repeat(quiet(), 10));
        // The second segment's own samples are not what is reported: the
        // held turn has heard everything, the pause with it.
        script.extend(repeat(speech(), 5));
        script.push(ends_at(16 * WINDOW as u64, vec![0.25; 6 * WINDOW]));
        let (mut turns, heard) = judged(script, &[0.3, 0.9]);
        let found = turns.push(&pushed(22 + SETTLED));
        let (first, second) = (paused(6 * WINDOW, false), paused(22 * WINDOW, true));
        assert_eq!(found, vec![Detected::Started, first, second, ended(22 * WINDOW)]);
        assert_eq!(*heard.lock().unwrap(), vec![6 * WINDOW, 22 * WINDOW]);
    }

    #[test]
    fn quiet_ends_a_turn_the_judge_was_unsure_of_after_the_tunings_pause() {
        // 1.2 s in all, 0.2 s of it before the judge was asked: 16 000
        // samples more, which the 32nd window of quiet reaches.
        let (mut turns, _) = judged(said(5), &[0.3]);
        let found = turns.push(&pushed(6 + 31));
        assert_eq!(found, vec![Detected::Started, paused(6 * WINDOW, false)]);
        // What is reported ends with the pause the judge was asked after.
        assert_eq!(turns.push(&pushed(1)), vec![ended(6 * WINDOW)]);
        assert!(!turns.started);
    }

    #[test]
    fn a_turn_the_judge_was_sure_was_unfinished_waits_longer() {
        // 2.5 s in all: 36 800 samples more, the 72nd window.
        let (mut turns, _) = judged(said(5), &[0.1]);
        let found = turns.push(&pushed(6 + 71));
        assert_eq!(found, vec![Detected::Started, paused(6 * WINDOW, false)]);
        assert_eq!(turns.push(&pushed(1)), vec![ended(6 * WINDOW)]);
    }

    #[test]
    fn a_reply_does_not_wait_the_longest_pause_out() {
        let (mut turns, _) = judged(said(5), &[0.1]);
        turns.push(&pushed(6));
        turns.set_mode(DetectorMode::Guarded);
        assert!(turns.push(&pushed(31)).is_empty());
        assert_eq!(turns.push(&pushed(1)), vec![ended(6 * WINDOW)]);
    }

    #[test]
    fn a_word_too_short_for_a_segment_is_kept_and_starts_the_wait_again() {
        let mut script = said(5);
        script.extend(repeat(quiet(), 20));
        // "two", under Silero's minimum: no segment, and no empty end either,
        // since the turn is held.
        script.extend(repeat(speech(), 3));
        let (mut turns, _) = judged(script, &[0.3]);
        let found = turns.push(&pushed(6 + 20 + 3 + 31));
        assert_eq!(found, vec![Detected::Started, paused(6 * WINDOW, false)]);
        // Everything to the end of the word, and the pause after it.
        let pause = voiced_samples(JUDGED_PAUSE_SECONDS);
        assert_eq!(turns.push(&pushed(1)), vec![ended(29 * WINDOW + pause)]);
    }

    #[test]
    fn a_keyboard_in_the_pause_is_part_of_the_pause() {
        fn loud(window: &[f32]) -> bool {
            window.iter().any(|&x| x > 0.2)
        }
        let mut script = said(5);
        script.extend(repeat(quiet(), 5));
        // Silero calls it speech, and finishes it; nothing in it is voiced.
        script.extend(repeat(speech(), 4));
        script.push(ends_at(11 * WINDOW as u64, vec![0.0; 5 * WINDOW]));
        let (vad, _) = Scripted::new(script);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let judge = Answers { answers: [0.3].into(), heard: heard.clone() };
        let mut turns = Turns::with_voicing(vad, 2 * WINDOW, loud)
            .judged(Box::new(judge), Tuning::CONVERSATION);
        let found = turns.push(&pushed(11));
        assert_eq!(found, vec![Detected::Started, paused(6 * WINDOW, false)]);
        // The keys: not ended, not closed empty, and not asked about.
        assert!(turns.push(&[0; 5 * WINDOW]).is_empty());
        assert!(turns.held.is_some());
        assert_eq!(heard.lock().unwrap().len(), 1);
        // Nor do they wait the quiet out again: ten windows of it so far,
        // and 16 000 samples end it in the 22nd window after.
        assert!(turns.push(&pushed(21)).is_empty());
        assert_eq!(turns.push(&pushed(1)), vec![ended(6 * WINDOW)]);
    }

    #[test]
    fn a_held_turn_that_grows_too_long_is_reported_to_its_last_pause() {
        // A second at most: 16 000 samples, which the 32nd window passes.
        let tuning = Tuning { max_turn_seconds: 1.0, ..Tuning::CONVERSATION };
        let mut script = said(5);
        script.extend(repeat(speech(), 40));
        let (mut turns, _) = judged_with(script, &[0.1], tuning);
        let found = turns.push(&pushed(6 + 27));
        // What is still being said goes on as a turn of its own, started
        // in the window after.
        let pause = paused(6 * WINDOW, false);
        assert_eq!(found, vec![Detected::Started, pause, ended(6 * WINDOW), Detected::Started]);
    }

    #[test]
    fn a_held_turn_goes_on_while_the_assistant_is_audible() {
        // Guarded drops a short segment nobody had started: not one that is
        // more of a held turn.
        let mut script = said(5);
        script.extend(repeat(quiet(), 2));
        script.extend(repeat(speech(), 2));
        script.push(ends_at(8 * WINDOW as u64, vec![0.25; 3 * WINDOW]));
        let (mut turns, _) = judged(script, &[0.3, 0.9]);
        turns.push(&pushed(6));
        turns.set_mode(DetectorMode::Guarded);
        let found = turns.push(&pushed(5 + SETTLED));
        assert_eq!(found, vec![paused(11 * WINDOW, true), ended(11 * WINDOW)]);
    }

    #[test]
    fn a_reset_forgets_a_held_turn() {
        let (mut turns, _) = judged(said(5), &[0.3]);
        turns.push(&pushed(6));
        assert!(turns.held.is_some());
        turns.reset();
        assert!(turns.held.is_none() && !turns.started);
        assert!(turns.push(&pushed(40)).is_empty());
    }

    #[test]
    fn conversation_is_judged_and_the_rest_is_not() {
        const { assert!(Tuning::CONVERSATION.judged && !Tuning::DICTATION.judged) };
        // Silero waits the short pause only for a detector with a judge.
        let silero = Tuning::CONVERSATION.for_silero(true);
        assert_eq!(silero.end_of_turn_seconds, JUDGED_PAUSE_SECONDS);
        assert_eq!(silero.max_turn_seconds, Tuning::CONVERSATION.max_turn_seconds);
        assert_eq!(Tuning::CONVERSATION.for_silero(false), Tuning::CONVERSATION);
    }

    #[cfg(feature = "speech")]
    #[test]
    fn a_judged_segment_ends_with_the_last_sample_heard() {
        assert_eq!(voiced_samples(JUDGED_PAUSE_SECONDS), TAIL_SAMPLES);
    }

    #[cfg(feature = "speech")]
    #[test]
    fn what_warms_the_detector_is_neither_counted_nor_handed_out() {
        let warm = WARM_SAMPLES as u64;
        assert_eq!(WARM_SAMPLES % WINDOW, 0, "whole windows");
        assert_eq!(since_warm(warm + 100), (100, 0));
        assert_eq!(since_warm(warm), (0, 0));
        // Somebody already talking at the first sample: the segment reaches
        // back into the warming, which is not theirs.
        assert_eq!(since_warm(warm - 300), (0, 300));
        assert_eq!(since_warm(0), (0, WARM_SAMPLES));
    }

    #[cfg(feature = "speech")]
    #[test]
    fn the_sherpa_window_is_the_one_turns_feeds() {
        let config = crate::speech::local::vad_config("model.onnx", 1, 0.7, 0.15, 30.0);
        assert_eq!(config.silero_vad.window_size, WINDOW as i32);
    }

    #[cfg(not(feature = "speech"))]
    #[test]
    fn without_the_speech_feature_silence_still_starts_nothing() {
        let mut detector = build_detector(Tuning::CONVERSATION).expect("a detector");
        assert!(detector.push(&[0; 16_000]).is_empty());
        detector.reset();
        assert!(detector.push(&[0; 16_000]).is_empty());
    }
}
