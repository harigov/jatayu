//! Words from a stream of audio, as they are said.
//!
//! A [`LiveTranscription`] is a detector and a transcriber joined up. Audio goes
//! in through a [`LiveControl`], in whatever pieces the device hands it over;
//! what comes out is a stream of [`LiveEvent`]s, one utterance after another,
//! each with where in the stream it was said. Nothing here knows where the audio
//! comes from or what is done with the words, so one stream serves a voice
//! conversation and a transcript alike, and a caller with two sources (a
//! microphone and what comes out of a call, say) starts one for each.
//!
//! # What a caller sees
//!
//! Utterances are numbered from 1, in the order they began. For each:
//!
//! 1. [`LiveEvent::Started`] at once, while the person is still talking, so a
//!    caller can react without waiting for any words.
//! 2. [`LiveEvent::Ended`] at once when they stop, with where it began and
//!    ended.
//! 3. [`LiveEvent::Transcribed`] when the words are ready, with how sure the
//!    recogniser was of them when it says
//!    ([`UtteranceTranscriber::hear_scored`]).
//!
//! Transcription is one utterance at a time, in the order they ended, so
//! `Transcribed` events arrive in utterance order however long each took: a
//! short "yes" after a long answer waits for the answer. An utterance with
//! nothing in it is `Transcribed` with `Ok("")`, in its place in that order,
//! without asking the recogniser. A recogniser that panics is an `Err` for that
//! utterance and the next one carries on, and so is one reached over a
//! connection ([`UtteranceTranscriber::may_hang`]) that takes too long: more
//! than [`HEAR_FLOOR`] and twice the utterance's length, so that one that
//! hangs does not hold every utterance after it. One on this computer is
//! waited for: it may be loading, and stopping waiting would not stop it.
//!
//! # Words before the end of an utterance
//!
//! [`LiveTranscription::start_hearing_early`] also hears an utterance while it
//! is still being said, for a caller that shows the words as they come. The
//! recognisers here take audio whole, so what has been said so far is given to
//! one from its beginning, again and again as it grows, and each answer is a
//! [`LiveEvent::Hearing`]: a guess at the words up to now, of which the last
//! few often change with the next one, and all of which the utterance's
//! `Transcribed` replaces.
//!
//! It never makes the real words wait for long. A guess is made only when
//! nothing else is being heard, never about an utterance that has ended, no
//! sooner after the last than that one took to make, and not at all on a
//! recogniser that has shown itself too slow for it ([`TOO_SLOW`]) or that is
//! reached over a connection ([`UtteranceTranscriber::hears_early`]).
//!
//! # Words at a pause
//!
//! A detector that judges whether a turn is over holds it a little longer
//! than it takes to be sure, in case there is more ([`Detected::Paused`]). The
//! wait is spent working the words out: they are heard from the pause on, and
//! if nothing more is said they are the utterance's, ready when it ends. They
//! are also told to the caller there and then, as a [`LiveEvent::Hearing`]
//! that stands for everything said so far.
//!
//! An utterance that turns out to have no words in it is ended at that pause,
//! not held to see whether more of it follows. A caller that can tell there
//! is nothing in them for it -- an "um" over a reply it is holding -- asks for
//! the same with [`LiveControl::let_go`].
//!
//! A recogniser reached over a connection is asked only at a pause that sounds
//! like the end, so that a turn with five pauses in it is not sent five times.
//! So is one on this computer that has shown itself slow at it ([`TOO_SLOW`]).
//! One on this computer also cannot be stopped once it has begun, and hears one
//! thing at a time: at a pause that comes while it is still on an earlier one
//! it is not asked again, or the turn's own words would wait behind both.
//!
//! # Times
//!
//! `start_ms` and `end_ms` are milliseconds of audio fed to the stream, from the
//! first sample or from the last [`LiveControl::reset`], not wall-clock time.
//! A caller that keeps one transcript across resets keeps its own offset.
//!
//! # Reset
//!
//! [`LiveControl::reset`] forgets what is half heard: the detector's state, and
//! the audio it was holding for an utterance not yet over. What has already
//! ended is not forgotten. Its `Ended` has been announced, so a caller expects
//! its words, and they still arrive.
//!
//! An utterance that had started and not ended when the reset happened is
//! closed by it, so nobody is left waiting for an end that will not come: it is
//! given an `Ended` with no length, then a `Transcribed` of `Ok("")`, in order
//! with the rest. Its times are those of the last thing heard before the reset
//! and mean nothing else.
//!
//! # Stopping
//!
//! Drop every [`LiveControl`] and the stream is over: what was heard is still
//! transcribed and delivered, then `events` yields `None`. Drop `events` and the
//! work stops at once, apart from the detector's thread, which notices at the
//! next thing it finds or the next [`LiveControl::feed`] after that.

use super::detect::{self, Detected, DetectorMode, Heard, ListenerInput, SpeechDetector};
use super::utterance::{HeardWords, UtteranceTranscriber};
use super::{SAMPLE_RATE, pcm};
use crate::error::{CommandError, CommandResult, codes};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::{JoinError, JoinHandle};

/// What a [`LiveTranscription`] reports, in the order things happened. See the
/// module doc for what a caller can rely on.
#[derive(Debug)]
pub enum LiveEvent {
    /// Somebody has begun talking.
    Started { utterance: u64 },
    /// What they seem to have said so far, while they are still talking (only
    /// from a stream begun with [`LiveTranscription::start_hearing_early`]),
    /// or at a pause they may go on from (see the module doc). `finished` says
    /// that it is a pause, and that what they had said by then sounds like all
    /// of it.
    Hearing { utterance: u64, text: String, finished: bool },
    /// They have stopped; their words are being worked out.
    Ended { utterance: u64, start_ms: u64, end_ms: u64 },
    /// What they said. Empty when it turned out to be nothing.
    Transcribed {
        utterance: u64,
        start_ms: u64,
        end_ms: u64,
        result: CommandResult<String>,
        /// How sure the recogniser was of the words, from 0 to 1, when it
        /// says (see [`HeardWords::confidence`]). `None` -- not known -- for
        /// a recogniser that does not, for nothing heard and for a failure.
        confidence: Option<f32>,
    },
}

/// The sending side, which can be cloned and handed to whatever has the audio.
///
/// Every method returns at once and never fails: if the stream has ended, what
/// is sent is dropped, which the caller finds out from `events` closing.
#[derive(Clone)]
pub struct LiveControl {
    input: mpsc::UnboundedSender<ListenerInput>,
    /// The recogniser this stream listens with, for what it is told next:
    /// see [`UtteranceTranscriber::remember`].
    transcriber: Arc<dyn UtteranceTranscriber>,
    /// What the task that has the words is told: see [`Self::let_go`].
    nothing_in: mpsc::UnboundedSender<Nothing>,
}

/// There was nothing for the caller in these words of this utterance.
struct Nothing {
    utterance: u64,
    text: String,
}

impl LiveControl {
    /// More audio at [`SAMPLE_RATE`](super::SAMPLE_RATE).
    pub fn feed(&self, samples: Vec<i16>) {
        let _ = self.input.send(ListenerInput::Audio(samples));
    }

    /// How much it takes to count as somebody talking, from here on.
    pub fn set_mode(&self, mode: DetectorMode) {
        let _ = self.input.send(ListenerInput::Mode(mode));
    }

    /// There is nothing in `text`, what `utterance` had said at a pause
    /// ([`LiveEvent::Hearing`]): end it there, with no words, unless they have
    /// said more since.
    pub fn let_go(&self, utterance: u64, text: &str) {
        let _ = self.nothing_in.send(Nothing { utterance, text: text.to_string() });
    }

    /// Forget anything half heard. See the module doc for what that leaves.
    pub fn reset(&self) {
        let _ = self.input.send(ListenerInput::Reset);
    }

    /// Remember a turn of the conversation for its unusual words, so the
    /// recogniser expects them the next time it listens.
    pub fn remember(&self, text: &str) {
        self.transcriber.remember(text);
    }
}

/// A stream of audio being turned into words.
pub struct LiveTranscription {
    pub control: LiveControl,
    pub events: mpsc::UnboundedReceiver<LiveEvent>,
}

impl LiveTranscription {
    /// Start, on the current Tokio runtime: the detector on a thread of its own,
    /// and one task that numbers what it finds and has it transcribed.
    pub fn start(
        detector: Box<dyn SpeechDetector>,
        transcriber: Arc<dyn UtteranceTranscriber>,
    ) -> Self {
        Self::start_with(detector, transcriber, None)
    }

    /// [`Self::start`], with [`LiveEvent::Hearing`] while somebody is talking
    /// (see the module doc) -- when `transcriber` can: with one that cannot,
    /// it is `start`.
    pub fn start_hearing_early(
        detector: Box<dyn SpeechDetector>,
        transcriber: Arc<dyn UtteranceTranscriber>,
    ) -> Self {
        if !transcriber.hears_early() {
            return Self::start(detector, transcriber);
        }
        let so_far = Arc::new(Mutex::new(SoFar::default()));
        let detector = Box::new(Keeping { inner: detector, so_far: so_far.clone() });
        Self::start_with(detector, transcriber, Some(so_far))
    }

    fn start_with(
        detector: Box<dyn SpeechDetector>,
        transcriber: Arc<dyn UtteranceTranscriber>,
        so_far: Option<Arc<Mutex<SoFar>>>,
    ) -> Self {
        let (events_tx, events) = mpsc::unbounded_channel();
        let (heard_tx, heard) = mpsc::unbounded_channel();
        let input = detect::spawn_detector(detector, move |found| heard_tx.send(found).is_ok());
        let (nothing_in, nothing) = mpsc::unbounded_channel();
        // Weak: the detector ends when the caller's controls are dropped, not
        // when this task is.
        let detector = input.downgrade();
        let control = LiveControl { input, transcriber: transcriber.clone(), nothing_in };
        tokio::spawn(work(heard, events_tx, transcriber, so_far, Pauses { detector, nothing }));
        Self { control, events }
    }
}

/// How much sound from before somebody is noticed talking belongs to what they
/// said: the detector says so only once they have been at it for a while, and
/// the first word began before that. Half a second.
const LEAD: usize = SAMPLE_RATE as usize / 2;

/// The least an utterance must have grown for its words to be worth another
/// guess: 0.4 s, about a word.
const GROWN: usize = SAMPLE_RATE as usize * 2 / 5;

/// The least of an utterance to make a first guess at: 0.8 s with the lead. A
/// recogniser given less writes words nobody said.
const ENOUGH: usize = SAMPLE_RATE as usize * 4 / 5;

/// How often to look whether there is something new to guess at.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// A guess that takes longer than this is worth less than what it costs: the
/// words are old by then, and the utterance's own wait behind it.
const TOO_SLOW: Duration = Duration::from_millis(1500);

/// This many slow guesses in a row and no more are made for the rest of the
/// stream. More than one: the first waits for the recogniser to load.
const SLOW_IN_A_ROW: u32 = 3;

/// The audio of the utterance somebody is in the middle of, which the detector
/// itself hands over only when it ends.
#[derive(Default)]
struct SoFar {
    /// Somebody is talking, and `samples` is what they have said and
    /// [`LEAD`] before it; otherwise it is the last `LEAD` heard.
    open: bool,
    /// Which utterance this is, counted from the start of the stream, so
    /// that growth is not measured against the one before.
    number: u64,
    samples: Vec<i16>,
}

/// A detector that also keeps the utterance being said, on the detector's own
/// thread and in step with it.
struct Keeping {
    inner: Box<dyn SpeechDetector>,
    so_far: Arc<Mutex<SoFar>>,
}

impl SoFar {
    fn keep_lead(&mut self) {
        let over = self.samples.len().saturating_sub(LEAD);
        self.samples.drain(..over);
    }
}

impl SpeechDetector for Keeping {
    fn push(&mut self, samples: &[i16]) -> Vec<Detected> {
        let found = self.inner.push(samples);
        let mut so_far = self.so_far.lock().unwrap_or_else(|e| e.into_inner());
        so_far.samples.extend_from_slice(samples);
        for one in &found {
            // Still the same utterance.
            if matches!(one, Detected::Paused { .. }) {
                continue;
            }
            so_far.open = matches!(one, Detected::Started);
            if so_far.open {
                so_far.number += 1;
            }
            // At its start, what came before the lead is not part of it; at
            // its end, what is left is the lead of the next.
            so_far.keep_lead();
        }
        if !so_far.open {
            so_far.keep_lead();
        }
        found
    }

    fn set_mode(&mut self, mode: DetectorMode) {
        self.inner.set_mode(mode);
    }

    fn let_go(&mut self, heard: usize) -> Vec<Detected> {
        let found = self.inner.let_go(heard);
        if !found.is_empty() {
            let mut so_far = self.so_far.lock().unwrap_or_else(|e| e.into_inner());
            so_far.open = false;
            so_far.keep_lead();
        }
        found
    }

    fn reset(&mut self) {
        self.inner.reset();
        let mut so_far = self.so_far.lock().unwrap_or_else(|e| e.into_inner());
        so_far.open = false;
        so_far.samples.clear();
    }
}

/// When the next guess at an unfinished utterance is due.
struct Guessing {
    so_far: Arc<Mutex<SoFar>>,
    /// The utterance last guessed at, and how much of it there was.
    last: (u64, usize),
    not_before: tokio::time::Instant,
    slow: u32,
}

impl Guessing {
    /// The audio to guess at now, if there is enough that is new.
    fn due(&mut self) -> Option<Vec<i16>> {
        if self.slow >= SLOW_IN_A_ROW || tokio::time::Instant::now() < self.not_before {
            return None;
        }
        let so_far = self.so_far.lock().unwrap_or_else(|e| e.into_inner());
        let (number, len) = (so_far.number, so_far.samples.len());
        let had = if self.last.0 == number { self.last.1 } else { 0 };
        if !so_far.open || len < ENOUGH || len < had + GROWN {
            return None;
        }
        self.last = (number, len);
        Some(so_far.samples.clone())
    }

    /// A guess took `took` to make.
    fn took(&mut self, took: Duration) {
        self.slow = if took > TOO_SLOW { self.slow + 1 } else { 0 };
        if self.slow == SLOW_IN_A_ROW {
            tracing::info!(?took, "this speech model is too slow to hear words as they are said");
        }
        // As long again before the next, so that hearing early never has the
        // recogniser more than half the time. Not for longer than that is
        // worth: the first guess also waits for the recogniser to load.
        self.not_before = tokio::time::Instant::now() + took.min(TOO_SLOW);
    }
}

/// A guess being made at the words of an utterance not yet over.
struct Guess {
    utterance: u64,
    asked: tokio::time::Instant,
    task: JoinHandle<CommandResult<HeardWords>>,
}

impl Drop for Guess {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Wait for the guess being made, or for ever if there is none.
async fn guessed(guess: &mut Option<Guess>) -> Result<CommandResult<HeardWords>, JoinError> {
    match guess {
        Some(guess) => (&mut guess.task).await,
        None => std::future::pending().await,
    }
}

/// What a recogniser reached over a connection is given to answer an
/// utterance whatever its length, on top of twice the length of the audio: a
/// network request away, and slow at times without being stuck.
const HEAR_FLOOR: Duration = Duration::from_secs(30);

/// An utterance waiting its turn to be transcribed.
struct Job {
    utterance: u64,
    start_ms: u64,
    end_ms: u64,
    samples: Vec<i16>,
}

/// The utterance being transcribed now, on a task of its own so that a panic in
/// the recogniser is a result here rather than the end of everything.
struct Running {
    job: Job,
    task: JoinHandle<CommandResult<HeardWords>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Nobody is left to read the answer.
        self.task.abort();
    }
}

/// Wait for the running job, or for ever if there is none.
async fn running_result(
    running: &mut Option<Running>,
) -> Result<CommandResult<HeardWords>, JoinError> {
    match running {
        Some(running) => (&mut running.task).await,
        None => std::future::pending().await,
    }
}

/// How the task with the words tells the detector there were none, and is
/// told so by the caller.
struct Pauses {
    detector: mpsc::WeakUnboundedSender<ListenerInput>,
    nothing: mpsc::UnboundedReceiver<Nothing>,
}

impl Pauses {
    /// Nothing was said in the `heard` samples up to a pause.
    fn let_go(&self, heard: usize) {
        if let Some(detector) = self.detector.upgrade() {
            let _ = detector.send(ListenerInput::LetGo { heard });
        }
    }
}

/// The words of an utterance at a pause, being worked out while the detector
/// waits to see whether there is more. See the module doc.
struct AtPause {
    utterance: u64,
    /// How much had been said: an utterance that ends with no more than this
    /// has these words.
    heard: usize,
    /// Whether it sounded finished.
    finished: bool,
    asked: tokio::time::Instant,
    words: Words,
}

impl AtPause {
    fn is_coming(&self) -> bool {
        matches!(self.words, Words::Coming(_))
    }
}

enum Words {
    Coming(JoinHandle<CommandResult<HeardWords>>),
    Known(HeardWords),
}

impl Drop for AtPause {
    fn drop(&mut self) {
        // They have gone on: what they said is asked for whole when they stop.
        if let Words::Coming(task) = &self.words {
            task.abort();
        }
    }
}

/// Wait for the words at a pause, or for ever if none are being worked out.
async fn words_at_pause(
    at_pause: &mut Option<AtPause>,
) -> Result<CommandResult<HeardWords>, JoinError> {
    match at_pause {
        Some(AtPause { words: Words::Coming(task), .. }) => task.await,
        _ => std::future::pending().await,
    }
}

/// Have `samples` made into words on a task of their own, given up on where
/// the recogniser may hang.
fn hear(
    transcriber: Arc<dyn UtteranceTranscriber>,
    samples: Vec<i16>,
) -> JoinHandle<CommandResult<HeardWords>> {
    let deadline = transcriber
        .may_hang()
        .then(|| HEAR_FLOOR + Duration::from_millis(2 * pcm::duration_ms(samples.len())));
    tokio::spawn(async move {
        let hearing = transcriber.hear_scored(&samples);
        let Some(deadline) = deadline else { return hearing.await };
        // A recogniser that never answers would hold every utterance
        // behind this one.
        tokio::time::timeout(deadline, hearing).await.unwrap_or_else(|_| {
            tracing::warn!(?deadline, "speech recognition took too long");
            Err(CommandError::new(codes::NETWORK, "Speech recognition took too long. Try again."))
        })
    })
}

/// What a recogniser that panicked, or was cut off, leaves for the utterance.
fn failed(e: JoinError) -> CommandError {
    tracing::warn!(error = %e, "speech recognition failed");
    CommandError::new(codes::INTERNAL, "Speech recognition stopped unexpectedly. Try again.")
}

/// Number what the detector finds, tell the caller at once, and have each
/// utterance transcribed in turn.
async fn work(
    mut heard: mpsc::UnboundedReceiver<Heard>,
    events: mpsc::UnboundedSender<LiveEvent>,
    transcriber: Arc<dyn UtteranceTranscriber>,
    so_far: Option<Arc<Mutex<SoFar>>>,
    mut pauses: Pauses,
) {
    let mut at_pause: Option<AtPause> = None;
    // How many in a row took too long to be worth asking for at every pause.
    let mut slow_at_pauses = 0;
    let mut guessing = so_far.map(|so_far| Guessing {
        so_far,
        last: (0, 0),
        not_before: tokio::time::Instant::now(),
        slow: 0,
    });
    let mut guess: Option<Guess> = None;
    let mut look = tokio::time::interval(LOOK_EVERY);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut next_id = 1_u64;
    // Started, and not yet ended.
    let mut open: Option<u64> = None;
    // How far into the stream the last thing heard reached.
    let mut clock_ms = 0_u64;
    let mut waiting: VecDeque<Job> = VecDeque::new();
    let mut running: Option<Running> = None;
    let mut audio_over = false;

    loop {
        // The next job, if the last has finished. One that is empty is answered
        // here and now, in its place in the order, and the one after it looked
        // at straight away.
        while running.is_none() {
            let Some(job) = waiting.pop_front() else { break };
            if job.samples.is_empty() {
                if !send_transcribed(&events, &job, Ok(HeardWords::default())) {
                    return;
                }
                continue;
            }
            let mut job = job;
            let samples = std::mem::take(&mut job.samples);
            // Worked out already, or being worked out, if nothing was said
            // after the pause it was heard at.
            let mut early =
                at_pause.take_if(|p| p.utterance == job.utterance && p.heard == samples.len());
            let words = early.as_mut().map(|early| {
                std::mem::replace(&mut early.words, Words::Known(HeardWords::default()))
            });
            let task = match words {
                Some(Words::Known(words)) => {
                    if !send_transcribed(&events, &job, Ok(words)) {
                        return;
                    }
                    continue;
                }
                Some(Words::Coming(task)) => task,
                None => hear(transcriber.clone(), samples),
            };
            running = Some(Running { job, task });
        }
        if audio_over && running.is_none() {
            return;
        }
        // Only when there is nothing to hear that has been said.
        let may_guess = guessing.is_some()
            && guess.is_none()
            && at_pause.is_none()
            && running.is_none()
            && open.is_some()
            && !audio_over;

        tokio::select! {
            _ = events.closed() => return,
            _ = look.tick(), if may_guess => {
                if let (Some(utterance), Some(guessing)) = (open, &mut guessing)
                    && let Some(samples) = guessing.due()
                {
                    let transcriber = transcriber.clone();
                    let task = tokio::spawn(async move { transcriber.hear_scored(&samples).await });
                    guess = Some(Guess { utterance, asked: tokio::time::Instant::now(), task });
                }
            }
            done = guessed(&mut guess) => {
                if let Some(finished) = guess.take() {
                    if let Some(guessing) = &mut guessing {
                        guessing.took(finished.asked.elapsed());
                    }
                    match done {
                        // Of an utterance that ended meanwhile, the words
                        // themselves are on their way.
                        Ok(Ok(words)) if open == Some(finished.utterance) => {
                            let utterance = finished.utterance;
                            let hearing = LiveEvent::Hearing {
                                utterance,
                                text: words.text,
                                finished: false,
                            };
                            if events.send(hearing).is_err() {
                                return;
                            }
                        }
                        Ok(Ok(_)) => {}
                        // Said once the utterance is over, if it fails again.
                        Ok(Err(e)) => tracing::debug!(error = %e.message, "a guess failed"),
                        Err(e) => {
                            tracing::debug!(error = %e, "a guess failed; making no more");
                            guessing = None;
                        }
                    }
                }
            }
            done = words_at_pause(&mut at_pause) => match done {
                Ok(Ok(words)) => {
                    let Some(early) = &mut at_pause else { continue };
                    let (utterance, heard) = (early.utterance, early.heard);
                    let finished = early.finished;
                    let slow = early.asked.elapsed() > TOO_SLOW;
                    slow_at_pauses = if slow { slow_at_pauses + 1 } else { 0 };
                    let text = words.text.trim().to_string();
                    early.words = Words::Known(words);
                    if open == Some(utterance) {
                        if text.is_empty() {
                            pauses.let_go(heard);
                        }
                        let hearing = LiveEvent::Hearing { utterance, text, finished };
                        if events.send(hearing).is_err() {
                            return;
                        }
                    }
                }
                // Asked again, and said, once the utterance is over.
                Ok(Err(e)) => {
                    tracing::debug!(error = %e.message, "hearing at a pause failed");
                    at_pause = None;
                }
                Err(e) => {
                    tracing::debug!(error = %e, "hearing at a pause failed");
                    at_pause = None;
                }
            },
            Some(Nothing { utterance, text }) = pauses.nothing.recv() => {
                if let Some(early) = &at_pause
                    && let Words::Known(words) = &early.words
                    && early.utterance == utterance
                    && words.text.trim() == text
                {
                    pauses.let_go(early.heard);
                }
            }
            found = heard.recv(), if !audio_over => match found {
                None => audio_over = true,
                Some(Heard::Found(Detected::Paused { samples, finished })) => {
                    // Still on an earlier pause, and not to be stopped.
                    if !transcriber.may_hang()
                        && at_pause.as_ref().is_some_and(AtPause::is_coming)
                    {
                        continue;
                    }
                    // They have said more since the last pause, whatever its
                    // words were. Not while an earlier utterance is being
                    // worked out: one at a time, and that one is over.
                    at_pause = None;
                    let at_any = transcriber.hears_early() && slow_at_pauses < SLOW_IN_A_ROW;
                    if let Some(utterance) = open
                        && running.is_none()
                        && (finished || at_any)
                    {
                        // A guess at less of it is worth nothing now.
                        guess = None;
                        let heard = samples.len();
                        let words = Words::Coming(hear(transcriber.clone(), samples));
                        let asked = tokio::time::Instant::now();
                        at_pause = Some(AtPause { utterance, heard, finished, asked, words });
                    }
                }
                Some(Heard::Found(Detected::Started)) => {
                    if open.is_none() {
                        let utterance = next_id;
                        next_id += 1;
                        open = Some(utterance);
                        if events.send(LiveEvent::Started { utterance }).is_err() {
                            return;
                        }
                    }
                }
                Some(Heard::Found(Detected::Ended { samples, start_ms })) => {
                    // A detector that ends what it never started has still
                    // heard somebody: say so, so that every end has a start.
                    let utterance = match open.take() {
                        Some(utterance) => utterance,
                        None => {
                            let utterance = next_id;
                            next_id += 1;
                            if events.send(LiveEvent::Started { utterance }).is_err() {
                                return;
                            }
                            utterance
                        }
                    };
                    let end_ms = start_ms + pcm::duration_ms(samples.len());
                    clock_ms = clock_ms.max(end_ms);
                    let ended = LiveEvent::Ended { utterance, start_ms, end_ms };
                    if events.send(ended).is_err() {
                        return;
                    }
                    waiting.push_back(Job { utterance, start_ms, end_ms, samples });
                }
                Some(Heard::Reset) => {
                    if let Some(utterance) = open.take() {
                        let ended =
                            LiveEvent::Ended { utterance, start_ms: clock_ms, end_ms: clock_ms };
                        if events.send(ended).is_err() {
                            return;
                        }
                        waiting.push_back(Job {
                            utterance,
                            start_ms: clock_ms,
                            end_ms: clock_ms,
                            samples: Vec::new(),
                        });
                    }
                    // The detector counts from zero again.
                    clock_ms = 0;
                }
            },
            done = running_result(&mut running) => {
                if let Some(finished) = running.take() {
                    let result = match done {
                        Ok(result) => result,
                        Err(e) => Err(failed(e)),
                    };
                    if !send_transcribed(&events, &finished.job, result) {
                        return;
                    }
                }
            }
        }
    }
}

/// Report what an utterance said. False when nobody is listening.
fn send_transcribed(
    events: &mpsc::UnboundedSender<LiveEvent>,
    job: &Job,
    heard: CommandResult<HeardWords>,
) -> bool {
    let (result, confidence) = match heard {
        Ok(heard) => (Ok(heard.text), heard.confidence),
        Err(e) => (Err(e), None),
    };
    let event = LiveEvent::Transcribed {
        utterance: job.utterance,
        start_ms: job.start_ms,
        end_ms: job.end_ms,
        result,
        confidence,
    };
    events.send(event).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::transcribe::BoxFuture;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::sync::Notify;

    /// A detector that answers each push with the next thing it was told to
    /// say, whatever the audio, and records what it was asked.
    struct Scripted {
        steps: VecDeque<Vec<Detected>>,
        resets: Arc<AtomicUsize>,
        modes: Arc<Mutex<Vec<DetectorMode>>>,
        dropped: Arc<AtomicBool>,
    }

    struct Watch {
        resets: Arc<AtomicUsize>,
        modes: Arc<Mutex<Vec<DetectorMode>>>,
        dropped: Arc<AtomicBool>,
    }

    fn detector(steps: Vec<Vec<Detected>>) -> (Box<dyn SpeechDetector>, Watch) {
        let watch =
            Watch { resets: Arc::default(), modes: Arc::default(), dropped: Arc::default() };
        let detector = Scripted {
            steps: steps.into(),
            resets: watch.resets.clone(),
            modes: watch.modes.clone(),
            dropped: watch.dropped.clone(),
        };
        (Box::new(detector), watch)
    }

    impl SpeechDetector for Scripted {
        fn push(&mut self, _samples: &[i16]) -> Vec<Detected> {
            self.steps.pop_front().unwrap_or_default()
        }

        fn set_mode(&mut self, mode: DetectorMode) {
            self.modes.lock().unwrap().push(mode);
        }

        fn let_go(&mut self, heard: usize) -> Vec<Detected> {
            vec![ended(0, 0, heard as u64)]
        }

        fn reset(&mut self) {
            self.resets.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl Drop for Scripted {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::SeqCst);
        }
    }

    fn ended(first: i16, len: usize, start_ms: u64) -> Detected {
        Detected::Ended { samples: vec![first; len], start_ms }
    }

    /// Says "said N" for an utterance of N, except that 1 waits to be let go,
    /// 97 has no words in it, 98 fails and 99 panics.
    struct Fake {
        gate: Arc<Notify>,
        calls: AtomicUsize,
        running: AtomicUsize,
        peak: AtomicUsize,
    }

    impl Fake {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                gate: Arc::new(Notify::new()),
                calls: AtomicUsize::new(0),
                running: AtomicUsize::new(0),
                peak: AtomicUsize::new(0),
            })
        }
    }

    impl UtteranceTranscriber for Fake {
        fn may_hang(&self) -> bool {
            true
        }

        fn hear<'a>(&'a self, samples: &'a [i16]) -> BoxFuture<'a, CommandResult<String>> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
                self.peak.fetch_max(now, Ordering::SeqCst);
                let first = samples[0];
                if first == 1 {
                    self.gate.notified().await;
                }
                if first == 99 {
                    panic!("the recogniser blew up");
                }
                self.running.fetch_sub(1, Ordering::SeqCst);
                if first == 98 {
                    return Err(CommandError::new(codes::INTERNAL, "no good"));
                }
                Ok(if first == 97 { String::new() } else { format!("said {first}") })
            })
        }
    }

    async fn next(events: &mut mpsc::UnboundedReceiver<LiveEvent>) -> Option<LiveEvent> {
        tokio::time::timeout(Duration::from_secs(5), events.recv()).await.expect("an event")
    }

    /// The events as short strings: "S1" started, "E1 500-1500" ended, "T1
    /// 500-1500 said 1" transcribed.
    fn show(event: &LiveEvent) -> String {
        match event {
            LiveEvent::Started { utterance } => format!("S{utterance}"),
            LiveEvent::Hearing { utterance, text, .. } => format!("H{utterance} {text:?}"),
            LiveEvent::Ended { utterance, start_ms, end_ms } => {
                format!("E{utterance} {start_ms}-{end_ms}")
            }
            LiveEvent::Transcribed { utterance, start_ms, end_ms, result, .. } => {
                let said = match result {
                    Ok(text) => format!("said {text:?}"),
                    Err(e) => format!("failed {}", e.message),
                };
                format!("T{utterance} {start_ms}-{end_ms} {said}")
            }
        }
    }

    async fn take(events: &mut mpsc::UnboundedReceiver<LiveEvent>, n: usize) -> Vec<String> {
        let mut shown = Vec::new();
        for _ in 0..n {
            shown.push(show(&next(events).await.expect("an event")));
        }
        shown
    }

    fn feed_n(control: &LiveControl, n: usize) {
        for _ in 0..n {
            control.feed(vec![0]);
        }
    }

    #[tokio::test]
    async fn starts_and_ends_go_out_at_once_and_words_follow_in_order() {
        // 16 000 samples is a second; 1 600 a tenth.
        let steps = vec![
            vec![Detected::Started],
            vec![ended(1, 16_000, 500)],
            vec![Detected::Started, ended(2, 1_600, 3_000)],
        ];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let live = LiveTranscription::start(detector, fake.clone());
        let LiveTranscription { control, mut events } = live;
        feed_n(&control, 3);

        // The first is held up in the recogniser; the second, short, is not
        // transcribed ahead of it, but everything else about it is announced.
        let before = take(&mut events, 4).await;
        assert_eq!(before, ["S1", "E1 500-1500", "S2", "E2 3000-3100"]);

        fake.gate.notify_one();
        let after = take(&mut events, 2).await;
        assert_eq!(after, [r#"T1 500-1500 said "said 1""#, r#"T2 3000-3100 said "said 2""#]);
        assert_eq!(fake.peak.load(Ordering::SeqCst), 1, "never two at once");
    }

    #[tokio::test]
    async fn a_recogniser_that_never_answers_fails_that_utterance_and_the_next_carries_on() {
        let steps = vec![
            vec![Detected::Started, ended(1, 16_000, 0)],
            vec![Detected::Started, ended(2, 1_600, 2_000)],
        ];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, fake.clone());
        feed_n(&control, 2);
        // The detector is on a thread of its own: let it report before the
        // clock is left to run ahead on its own.
        assert_eq!(take(&mut events, 4).await, ["S1", "E1 0-1000", "S2", "E2 2000-2100"]);

        tokio::time::pause();
        let paused_at = tokio::time::Instant::now();
        let hung = events.recv().await.expect("an event");
        assert_eq!(show(&hung), "T1 0-1000 failed Speech recognition took too long. Try again.");
        // Not before the floor and twice its second of audio.
        assert!(paused_at.elapsed() >= Duration::from_secs(32));
        let next = events.recv().await.expect("an event");
        assert_eq!(show(&next), r#"T2 2000-2100 said "said 2""#);
    }

    fn paused(first: i16, len: usize, finished: bool) -> Detected {
        Detected::Paused { samples: vec![first; len], finished }
    }

    #[tokio::test]
    async fn the_words_at_a_pause_are_the_utterances_if_nothing_follows() {
        let steps = vec![vec![Detected::Started, paused(3, 1_600, true)], vec![ended(3, 1_600, 0)]];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, fake.clone());
        feed_n(&control, 1);
        // Told at the pause, before it is known to be the end.
        assert_eq!(take(&mut events, 2).await, ["S1", r#"H1 "said 3""#]);
        feed_n(&control, 1);
        assert_eq!(take(&mut events, 2).await, ["E1 0-100", r#"T1 0-100 said "said 3""#]);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "not worked out twice");
    }

    #[tokio::test]
    async fn an_end_before_the_words_at_the_pause_are_ready_waits_for_them() {
        let steps = vec![vec![Detected::Started, paused(1, 1_600, true)], vec![ended(1, 1_600, 0)]];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, fake.clone());
        feed_n(&control, 2);
        assert_eq!(take(&mut events, 2).await, ["S1", "E1 0-100"]);
        fake.gate.notify_one();
        assert_eq!(take(&mut events, 1).await, [r#"T1 0-100 said "said 1""#]);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn an_utterance_that_goes_on_after_a_pause_is_heard_whole() {
        let steps = vec![
            vec![Detected::Started, paused(3, 1_600, true)],
            vec![paused(4, 3_200, true), ended(4, 3_200, 0)],
        ];
        let (detector, _) = detector(steps);
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, Fake::new());
        feed_n(&control, 1);
        assert_eq!(take(&mut events, 2).await, ["S1", r#"H1 "said 3""#]);
        feed_n(&control, 1);
        assert_eq!(take(&mut events, 2).await, ["E1 0-200", r#"T1 0-200 said "said 4""#]);
    }

    #[tokio::test]
    async fn a_failure_at_a_pause_is_asked_again_at_the_end() {
        let steps =
            vec![vec![Detected::Started, paused(98, 1_600, true)], vec![ended(98, 1_600, 0)]];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, fake.clone());
        feed_n(&control, 1);
        assert_eq!(take(&mut events, 1).await, ["S1"]);
        // Said once it is over, and not before.
        while fake.calls.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        feed_n(&control, 1);
        assert_eq!(take(&mut events, 2).await, ["E1 0-100", "T1 0-100 failed no good"]);
    }

    #[tokio::test]
    async fn a_pause_with_no_words_before_it_ends_there() {
        let steps = vec![vec![Detected::Started, paused(97, 1_600, true)]];
        let (detector, _) = detector(steps);
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, Fake::new());
        feed_n(&control, 1);
        let shown = take(&mut events, 4).await;
        assert_eq!(shown, ["S1", r#"H1 """#, "E1 1600-1600", r#"T1 1600-1600 said """#]);
    }

    #[tokio::test]
    async fn a_caller_can_let_go_of_words_that_mean_nothing_to_it() {
        let steps = vec![vec![Detected::Started, paused(3, 1_600, true)]];
        let (detector, _) = detector(steps);
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, Fake::new());
        feed_n(&control, 1);
        assert_eq!(take(&mut events, 2).await, ["S1", r#"H1 "said 3""#]);
        // Said of words it has since added to: nothing.
        control.let_go(1, "said 2");
        control.let_go(1, "said 3");
        assert_eq!(take(&mut events, 2).await, ["E1 1600-1600", r#"T1 1600-1600 said """#]);
    }

    #[tokio::test]
    async fn a_recogniser_over_a_connection_is_asked_only_at_what_sounds_like_the_end() {
        let steps =
            vec![vec![Detected::Started, paused(3, 1_600, false)], vec![ended(3, 1_600, 0)]];
        let (detector, _) = detector(steps);
        let LiveTranscription { control, mut events } =
            LiveTranscription::start(detector, Fake::new());
        feed_n(&control, 2);
        // Nothing said at the pause.
        let shown = take(&mut events, 3).await;
        assert_eq!(shown, ["S1", "E1 0-100", r#"T1 0-100 said "said 3""#]);
    }

    #[tokio::test]
    async fn a_pause_says_whether_it_sounded_like_the_end() {
        for finished in [true, false] {
            let steps = vec![vec![Detected::Started, paused(3, 1_600, finished)]];
            let (detector, _) = detector(steps);
            let mut live = LiveTranscription::start(detector, Counting::new(false, true));
            feed_n(&live.control, 1);
            next(&mut live.events).await;
            let Some(LiveEvent::Hearing { finished: told, .. }) = next(&mut live.events).await
            else {
                panic!("the words at the pause");
            };
            assert_eq!(told, finished);
        }
    }

    /// [`work`], told here what the detector found.
    struct Working {
        found: mpsc::UnboundedSender<Heard>,
        events: mpsc::UnboundedReceiver<LiveEvent>,
        /// The other ends of what it is never told here.
        _detector: (mpsc::UnboundedSender<ListenerInput>, mpsc::UnboundedReceiver<ListenerInput>),
        _nothing: mpsc::UnboundedSender<Nothing>,
    }

    impl Working {
        fn with(transcriber: Arc<dyn UtteranceTranscriber>) -> Self {
            let (found, heard) = mpsc::unbounded_channel();
            let (told, events) = mpsc::unbounded_channel();
            let detector = mpsc::unbounded_channel();
            let (_nothing, nothing) = mpsc::unbounded_channel();
            let pauses = Pauses { detector: detector.0.downgrade(), nothing };
            tokio::spawn(work(heard, told, transcriber, None, pauses));
            Self { found, events, _detector: detector, _nothing }
        }

        fn find(&self, one: Detected) {
            self.found.send(Heard::Found(one)).unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_recogniser_here_is_not_asked_at_a_pause_while_it_is_on_an_earlier_one() {
        let hearing = Counting::new(true, true);
        let mut working = Working::with(hearing.clone());
        working.find(Detected::Started);
        working.find(paused(3, 1_600, false));
        working.find(paused(3, 3_200, true));
        working.find(paused(3, 4_800, true));
        assert_eq!(take(&mut working.events, 1).await, ["S1"]);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(hearing.calls.load(Ordering::SeqCst), 1, "no more behind the first");
        hearing.gate.notify_one();
        assert_eq!(take(&mut working.events, 1).await, ["H1 \"1600 from 3\""]);
        working.find(ended(3, 6_400, 0));
        assert_eq!(take(&mut working.events, 1).await, ["E1 0-400"]);
        hearing.gate.notify_one();
        assert_eq!(take(&mut working.events, 1).await, ["T1 0-400 said \"6400 from 3\""]);
        assert_eq!(hearing.calls.load(Ordering::SeqCst), 2, "the first pause, and the whole");
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_recogniser_is_asked_only_at_what_sounds_like_the_end() {
        /// Takes longer over everything than it is worth.
        struct Plodding(AtomicUsize);
        impl UtteranceTranscriber for Plodding {
            fn hear<'a>(&'a self, _samples: &'a [i16]) -> BoxFuture<'a, CommandResult<String>> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Box::pin(async {
                    tokio::time::sleep(TOO_SLOW * 2).await;
                    Ok("so".to_string())
                })
            }
            fn hears_early(&self) -> bool {
                true
            }
        }
        let plodding = Arc::new(Plodding(AtomicUsize::new(0)));
        let asked = || plodding.0.load(Ordering::SeqCst);
        let mut working = Working::with(plodding.clone());
        working.find(Detected::Started);
        next(&mut working.events).await;
        for n in 1..=SLOW_IN_A_ROW as usize {
            working.find(paused(3, n * 1_600, false));
            next(&mut working.events).await;
            assert_eq!(asked(), n);
        }
        working.find(paused(3, 16_000, false));
        tokio::time::sleep(TOO_SLOW).await;
        assert_eq!(asked(), SLOW_IN_A_ROW as usize, "not worth it any more");
        working.find(paused(3, 17_600, true));
        next(&mut working.events).await;
        assert_eq!(asked(), SLOW_IN_A_ROW as usize + 1, "but this may be the end");
    }

    #[tokio::test]
    async fn an_empty_utterance_is_nothing_and_asks_nobody() {
        let steps = vec![vec![Detected::Started], vec![ended(0, 0, 700)]];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let live = LiveTranscription::start(detector, fake.clone());
        let LiveTranscription { control, mut events } = live;
        feed_n(&control, 2);
        let shown = take(&mut events, 3).await;
        assert_eq!(shown, ["S1", "E1 700-700", r#"T1 700-700 said """#]);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn an_empty_utterance_waits_for_the_ones_before_it() {
        let steps = vec![
            vec![Detected::Started, ended(1, 1_600, 0)],
            vec![Detected::Started, ended(0, 0, 900)],
        ];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let live = LiveTranscription::start(detector, fake.clone());
        let LiveTranscription { control, mut events } = live;
        feed_n(&control, 2);
        assert_eq!(take(&mut events, 4).await, ["S1", "E1 0-100", "S2", "E2 900-900"]);
        fake.gate.notify_one();
        let after = take(&mut events, 2).await;
        assert_eq!(after, [r#"T1 0-100 said "said 1""#, r#"T2 900-900 said """#]);
    }

    #[tokio::test]
    async fn a_failure_and_a_panic_are_results_and_the_next_one_still_comes() {
        let steps = vec![
            vec![Detected::Started, ended(98, 1_600, 0)],
            vec![Detected::Started, ended(99, 1_600, 1_000)],
            vec![Detected::Started, ended(3, 1_600, 2_000)],
        ];
        let (detector, _) = detector(steps);
        let live = LiveTranscription::start(detector, Fake::new());
        let LiveTranscription { control, mut events } = live;
        feed_n(&control, 3);
        let shown = take(&mut events, 9).await;
        let transcribed: Vec<&String> = shown.iter().filter(|s| s.starts_with('T')).collect();
        assert_eq!(transcribed[0], "T1 0-100 failed no good");
        assert!(transcribed[1].starts_with("T2 1000-1100 failed "), "{}", transcribed[1]);
        assert_eq!(transcribed[2], r#"T3 2000-2100 said "said 3""#);
    }

    #[tokio::test]
    async fn a_reset_closes_an_utterance_that_has_not_ended() {
        let steps = vec![vec![Detected::Started], vec![Detected::Started, ended(4, 1_600, 250)]];
        let (detector, watch) = detector(steps);
        let live = LiveTranscription::start(detector, Fake::new());
        let LiveTranscription { control, mut events } = live;
        control.set_mode(DetectorMode::Guarded);
        control.feed(vec![0]);
        control.reset();
        control.feed(vec![0]);
        let shown = take(&mut events, 6).await;
        // Closed with no length and no words, then numbering carries on.
        assert_eq!(
            shown,
            [
                "S1",
                "E1 0-0",
                r#"T1 0-0 said """#,
                "S2",
                "E2 250-350",
                r#"T2 250-350 said "said 4""#,
            ]
        );
        assert_eq!(watch.resets.load(Ordering::SeqCst), 1);
        assert_eq!(*watch.modes.lock().unwrap(), vec![DetectorMode::Guarded]);
    }

    #[tokio::test]
    async fn a_reset_does_not_forget_what_has_already_ended() {
        let steps = vec![vec![Detected::Started, ended(1, 1_600, 400)]];
        let (detector, _) = detector(steps);
        let fake = Fake::new();
        let live = LiveTranscription::start(detector, fake.clone());
        let LiveTranscription { control, mut events } = live;
        control.feed(vec![0]);
        assert_eq!(take(&mut events, 2).await, ["S1", "E1 400-500"]);
        control.reset();
        fake.gate.notify_one();
        assert_eq!(take(&mut events, 1).await, [r#"T1 400-500 said "said 1""#]);
    }

    #[tokio::test]
    async fn dropping_every_control_ends_the_stream_after_what_was_heard() {
        let steps = vec![vec![Detected::Started, ended(5, 1_600, 0)]];
        let (detector, _) = detector(steps);
        let live = LiveTranscription::start(detector, Fake::new());
        let LiveTranscription { control, mut events } = live;
        let second = control.clone();
        control.feed(vec![0]);
        drop(control);
        drop(second);
        assert_eq!(take(&mut events, 3).await, ["S1", "E1 0-100", r#"T1 0-100 said "said 5""#]);
        assert!(next(&mut events).await.is_none());
    }

    /// Hears "yes", and was this sure of it.
    struct Sure(f32);

    impl UtteranceTranscriber for Sure {
        fn hear<'a>(&'a self, _samples: &'a [i16]) -> BoxFuture<'a, CommandResult<String>> {
            Box::pin(async { Ok("yes".to_string()) })
        }

        fn hear_scored<'a>(
            &'a self,
            _samples: &'a [i16],
        ) -> BoxFuture<'a, CommandResult<HeardWords>> {
            let confidence = Some(self.0);
            Box::pin(async move { Ok(HeardWords { text: "yes".into(), confidence }) })
        }
    }

    /// How sure each `Transcribed` among the next `n` events says the
    /// recogniser was, in order.
    async fn confidences(
        events: &mut mpsc::UnboundedReceiver<LiveEvent>,
        n: usize,
    ) -> Vec<Option<f32>> {
        let mut found = Vec::new();
        for _ in 0..n {
            if let Some(LiveEvent::Transcribed { confidence, .. }) = next(events).await {
                found.push(confidence);
            }
        }
        found
    }

    #[tokio::test]
    async fn the_words_come_with_how_sure_the_recogniser_was() {
        let steps = vec![
            vec![Detected::Started, ended(3, 1_600, 0)],
            vec![Detected::Started, ended(0, 0, 500)],
        ];
        let (listening, _) = detector(steps);
        let live = LiveTranscription::start(listening, Arc::new(Sure(0.7)));
        let LiveTranscription { control, mut events } = live;
        feed_n(&control, 2);
        // Nothing heard is not known, not unsure.
        assert_eq!(confidences(&mut events, 6).await, [Some(0.7), None]);

        // A recogniser that cannot say, and one that failed, say nothing.
        let steps = vec![
            vec![Detected::Started, ended(4, 1_600, 0)],
            vec![Detected::Started, ended(98, 1_600, 1_000)],
        ];
        let (listening, _) = detector(steps);
        let live = LiveTranscription::start(listening, Fake::new());
        let LiveTranscription { control, mut events } = live;
        feed_n(&control, 2);
        assert_eq!(confidences(&mut events, 6).await, [None, None]);
    }

    #[tokio::test]
    async fn remembering_a_turn_reaches_the_recogniser() {
        struct Recording(Mutex<Vec<String>>);
        impl UtteranceTranscriber for Recording {
            fn hear<'a>(&'a self, _samples: &'a [i16]) -> BoxFuture<'a, CommandResult<String>> {
                Box::pin(async { Ok(String::new()) })
            }
            fn remember(&self, text: &str) {
                self.0.lock().unwrap().push(text.to_string());
            }
        }
        let (listening, _) = detector(vec![]);
        let recorder = Arc::new(Recording(Mutex::new(Vec::new())));
        let live = LiveTranscription::start(listening, recorder.clone());
        live.control.remember("Ask Mireille about Zephyr.");
        assert_eq!(*recorder.0.lock().unwrap(), ["Ask Mireille about Zephyr.".to_string()]);
    }

    #[tokio::test]
    async fn dropping_the_events_stops_the_detectors_thread() {
        let steps = vec![vec![Detected::Started], vec![Detected::Started]];
        let (detector, watch) = detector(steps);
        let live = LiveTranscription::start(detector, Fake::new());
        let LiveTranscription { control, events } = live;
        drop(events);
        // The thread learns nobody is listening when it next has something to
        // say.
        for _ in 0..500 {
            control.feed(vec![0]);
            if watch.dropped.load(Ordering::SeqCst) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(watch.dropped.load(Ordering::SeqCst));
    }

    /// Says how many samples it was given, as somebody talking would be heard
    /// to say more and more. Holds each answer until it is let go when
    /// `held`.
    struct Counting {
        gate: Arc<Notify>,
        held: bool,
        early: bool,
        calls: AtomicUsize,
    }

    impl Counting {
        fn new(held: bool, early: bool) -> Arc<Self> {
            Arc::new(Self { gate: Arc::default(), held, early, calls: AtomicUsize::new(0) })
        }
    }

    impl UtteranceTranscriber for Counting {
        fn hear<'a>(&'a self, samples: &'a [i16]) -> BoxFuture<'a, CommandResult<String>> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                if self.held {
                    self.gate.notified().await;
                }
                Ok(format!("{} from {}", samples.len(), samples[0]))
            })
        }

        fn hears_early(&self) -> bool {
            self.early
        }
    }

    const SECOND: usize = SAMPLE_RATE as usize;

    #[tokio::test]
    async fn an_unfinished_utterance_is_heard_as_it_grows_and_then_whole() {
        let (detector, _) =
            detector(vec![vec![], vec![Detected::Started], vec![], vec![ended(7, 10, 0)]]);
        let mut live = LiveTranscription::start_hearing_early(detector, Counting::new(false, true));
        // A second of nothing in particular, of which half belongs to what
        // is said next.
        live.control.feed(vec![1; SECOND]);
        live.control.feed(vec![2; SECOND / 2]);
        assert_eq!(take(&mut live.events, 1).await, ["S1"], "too little to guess at yet");
        live.control.feed(vec![3; SECOND]);
        assert_eq!(take(&mut live.events, 1).await, ["H1 \"24000 from 2\""]);
        live.control.feed(vec![4; SECOND]);
        let rest = take(&mut live.events, 2).await;
        assert!(rest[0].starts_with("E1") && rest[1].ends_with("said \"10 from 7\""), "{rest:?}");
        // Nothing is guessed at once it is over.
        let more = tokio::time::timeout(Duration::from_millis(400), live.events.recv()).await;
        assert!(more.is_err(), "{more:?}");
    }

    #[tokio::test]
    async fn a_guess_that_comes_after_the_end_is_dropped() {
        let (detector, _) = detector(vec![vec![Detected::Started], vec![], vec![ended(7, 10, 0)]]);
        let hearing = Counting::new(true, true);
        let mut live = LiveTranscription::start_hearing_early(detector, hearing.clone());
        live.control.feed(vec![1; SECOND]);
        live.control.feed(vec![1; SECOND]);
        while hearing.calls.load(Ordering::SeqCst) < 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        live.control.feed(vec![1; SECOND]);
        assert_eq!(take(&mut live.events, 1).await, ["S1"]);
        assert!(take(&mut live.events, 1).await[0].starts_with("E1"));
        while hearing.calls.load(Ordering::SeqCst) < 2 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        hearing.gate.notify_waiters();
        assert!(take(&mut live.events, 1).await[0].ends_with("said \"10 from 7\""));
    }

    #[tokio::test]
    async fn a_recogniser_over_a_connection_hears_each_utterance_once() {
        let (detector, _) = detector(vec![vec![Detected::Started], vec![], vec![ended(7, 10, 0)]]);
        let hearing = Counting::new(false, false);
        let mut live = LiveTranscription::start_hearing_early(detector, hearing.clone());
        for _ in 0..3 {
            live.control.feed(vec![1; SECOND]);
            tokio::time::sleep(LOOK_EVERY * 2).await;
        }
        assert_eq!(take(&mut live.events, 3).await.len(), 3);
        assert_eq!(hearing.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn guesses_stop_on_a_recogniser_that_is_too_slow_for_them() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let _on = runtime.enter();
        let mut guessing = Guessing {
            so_far: Arc::new(Mutex::new(SoFar { open: true, number: 1, samples: vec![0; ENOUGH] })),
            last: (0, 0),
            not_before: tokio::time::Instant::now(),
            slow: 0,
        };
        assert!(guessing.due().is_some());
        assert!(guessing.due().is_none(), "nothing new since");
        guessing.took(Duration::from_secs(60));
        let rest = guessing.not_before - tokio::time::Instant::now();
        assert!(rest <= TOO_SLOW, "one that waited for the model does not silence the rest");
        guessing.slow = 0;
        for _ in 0..SLOW_IN_A_ROW {
            guessing.took(TOO_SLOW + Duration::from_millis(1));
        }
        guessing.not_before = tokio::time::Instant::now();
        guessing.so_far.lock().unwrap().samples.extend(vec![0; SECOND * 5]);
        assert!(guessing.due().is_none());
    }
}
