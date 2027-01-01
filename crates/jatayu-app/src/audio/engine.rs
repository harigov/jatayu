//! A microphone, a speaker, or both, for whatever talks and listens.
//!
//! One thread, "audio-engine", opens the default input and output devices at
//! their default configurations -- only the ones asked for -- plays and
//! records through them and drops them, as `capture/` does and for the same
//! reasons: `cpal::Stream` is not reliably `Send`, and some backends are
//! thread-affine. Everything else here is plain data moving through bounded
//! channels. The engine knows nothing of what it is used for: it is given
//! speech to play, and calls a sink with what the microphone heard and what
//! finished playing.
//!
//! ```text
//!  microphone callback ──▶ Event::Mic ────┐
//!  speaker callback ─────▶ Event::Reference ─┤   engine thread
//!       ▲  (what it just wrote)            ├─▶ resample ─▶ cleaner ─▶ EngineEvent::Microphone
//!       │                                  │
//!   PlaybackQueue ◀── Control::Play ◀──────┘ (resampled to the device's rate here)
//! ```
//!
//! The microphone is always cleaned of rumble, hum and steady hiss
//! ([`Cleaning::Noise`]). The reference, and cancelling echo against it
//! ([`Cleaning::Echo`]), exist only when both devices are open and echo
//! cancellation was asked for.
//!
//! # Other voices and stronger noise
//!
//! What listens for the person can ask for more ([`Cleanup`]): another
//! person's voice taken out, or a stronger noise filter, both models from
//! `jatayu_service::speech::cleanup`. They run on a thread of their own,
//! "mic-cleanup", after everything above, so that a model taking its time
//! never holds up the echo canceller, which has to see the reference and the
//! microphone in step:
//!
//! ```text
//!  cleaner ─▶ batch ─▶ (bounded) ─▶ mic-cleanup: models ─▶ EngineEvent::Microphone
//! ```
//!
//! Loading them takes a second or two, and the sample of the person's voice
//! may have to come from another computer first ([`VOICE_WITHIN`]). All of
//! that is that thread's too: what the microphone hears meanwhile waits for it
//! and is cleaned when they are ready, so the first words are late, not lost.
//! A computer that cannot keep up with them gets them turned off for the rest
//! of that microphone, audio passed on as the ordinary filter left it, and
//! Settings says so ([`cleanup_trouble`]).
//!
//! The noise filter takes the canceller's own noise suppression's place,
//! which stands aside from the start and comes back if the filter would not
//! load or the models are turned off. Each model is loaded on its own, so one
//! that fails leaves the other.
//!
//! [`AudioEngine::finish`] waits for the models to hand over everything they
//! hold, for something that wants the last words; [`AudioEngine::stop`] and
//! dropping the engine tell their thread to stop at once.
//!
//! # Realtime rules
//!
//! The callbacks neither block nor allocate in steady state. They talk to the
//! engine thread through a bounded channel with `try_send` (a full channel
//! drops a block, which is a click, not a stall) and recycle their buffers
//! through a pool the engine thread refills -- see `input.rs`. The playback
//! queue is shared behind a mutex the callback only `try_lock`s: if the engine
//! thread happens to hold it, that callback plays silence, and the silence is
//! what is reported as the reference, since it is what was played.
//!
//! # Echo
//!
//! Whatever the output callback wrote, silence included, is copied out
//! downmixed, brought to 16 kHz and handed to the canceller as the reference
//! for the microphone. See `echo.rs`. Silence is not all it can be: the working
//! sound and the listening sound are mixed into the block before it is
//! copied, so the canceller hears them as it hears speech, and a chime the
//! microphone picks up is taken out of it like any other echo.
//!
//! # Failures
//!
//! A device that goes away or breaks mid-session is not reopened: the sink is
//! told which one it was, in [`EngineEvent::Failed`], and the engine closes
//! both. A new one is one press of the microphone button away.
//!
//! Unless the engine was asked to get them back ([`EngineOptions::recovers`]),
//! as a conversation is: a phone call, or another app that takes the audio,
//! stops an iPhone's microphone without a word -- cpal follows the
//! interruption, and restarts the stream only if iOS says it may, and tells
//! nobody either way -- Android hands an app a call has priority over
//! silence, and a computer's microphone can be pulled out or rerouted. So the
//! microphone is watched ([`MicWatch`]): nothing at all from it for a moment
//! ([`STALLED`]), or on Android nothing but exact zeros ([`SILENCED`]), or a
//! stream that dies, and the sink is told it was taken
//! ([`EngineEvent::Interrupted`]). A stream that stopped is opened again, the
//! default devices with the same queue, every [`OPENING`] until one hears
//! something, and the sink is told it is back. Nothing ends the engine but
//! being told to.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, SupportedStreamConfig};
use jatayu_service::speech::SAMPLE_RATE;
use jatayu_service::voice::cue::{Bed, listening_chime};

use super::AudioError;
use super::cleanup::{MicCleanup, NoiseFilter, VoiceIsolation};
use super::echo::{Canceller, Cleaning};
use super::input;
use super::platform;
use super::playback::PlaybackQueue;
use super::resample::{PieceResampler, ResampleError, StreamResampler};
#[cfg(mobile)]
use crate::phone::player::Quiet;

/// Blocks in flight between a callback and the engine thread, per stream and
/// the pool each draws from. Dropping the odd one is a click.
const CHANNEL_CAPACITY: usize = 64;

/// How microphone audio is batched for the sink: about 30 ms.
const BATCH_SAMPLES: usize = (SAMPLE_RATE as usize * 30) / 1000;

/// How long the engine thread waits for audio before looking at its control
/// queue again. Pause and Clear take effect within this.
const POLL: Duration = Duration::from_millis(5);

/// How long a reading may stay paused before a phone is let go of: see
/// [`Rest`].
const REST_AFTER: Duration = Duration::from_secs(60);

/// How long a running microphone may send nothing at all before it is taken
/// to have been taken from us: its callbacks come every few milliseconds.
const STALLED: Duration = Duration::from_millis(1500);

/// How long a microphone just opened has to send its first block, and so how
/// often one that was taken is tried again. Longer than [`STALLED`]: a
/// Bluetooth headset switching to its microphone takes a second or two.
const OPENING: Duration = Duration::from_secs(3);

/// How long nothing but exact zeros means the microphone was taken, where it
/// does: see [`platform::ZEROS_MEAN_TAKEN`].
const SILENCED: Duration = Duration::from_secs(2);

/// The audio session, shared by the engine and its thread.
type Session = Arc<Mutex<Option<platform::Hold>>>;

/// Most events handled in one turn of the loop, so a backlog cannot starve
/// the control queue.
const MAX_EVENTS_PER_TURN: usize = 32;

/// How often the echo delay hint is recomputed from the device latencies.
const DELAY_REFRESH: Duration = Duration::from_millis(500);

/// The delay hint when the devices say nothing about their latency. The
/// canceller finds the remainder itself; this only has to start it near.
const FALLBACK_DELAY_MS: i32 = 60;

/// How long something that wants the last words waits for them in
/// [`AudioEngine::finish`]: the models' whole backlog, worked off at twice
/// real time or more, and some.
pub const FINISH_WITHIN: Duration = Duration::from_secs(6);

/// Microphone batches waiting for the models (about 30 ms each): room for
/// them to load and prime, about two seconds, and some.
const CLEANUP_BACKLOG: usize = 256;

/// How long the models' thread waits for the sample of the person's voice,
/// with a microphone already listening. A connection that takes longer than
/// this leaves other voices in for that microphone; what was said is kept
/// either way.
const VOICE_WITHIN: Duration = Duration::from_secs(5);

/// How often, meanwhile, it takes in what the microphone has heard.
const VOICE_POLL: Duration = Duration::from_millis(20);

/// How much audio the models' pace is judged over, and the share of real
/// time past which they are falling behind: see [`Pace`].
const PACE_WINDOW: Duration = Duration::from_secs(10);
const PACE_LIMIT: f64 = 0.9;

/// Why the models were last turned off part-way, for Settings: see the
/// module doc.
static CLEANUP_TROUBLE: Mutex<Option<String>> = Mutex::new(None);

/// Why the microphone's models were last turned off part-way, if they were.
pub fn cleanup_trouble() -> Option<String> {
    CLEANUP_TROUBLE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Forget it: something about them has changed.
pub fn clear_cleanup_trouble() {
    *CLEANUP_TROUBLE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn cleanup_failed(why: String) {
    tracing::warn!(%why, "audio: the microphone's models are off");
    *CLEANUP_TROUBLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
}

/// How much of a latency a callback reports is believed. Anything longer is a
/// backend guessing, and a wrong hint is worse than the fallback.
const MAX_LATENCY_US: u128 = 500_000;

/// Which devices an engine opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineOptions {
    /// Listen: the default microphone, as [`EngineEvent::Microphone`].
    pub microphone: bool,
    /// Play: the default speaker, for [`AudioEngine::play`].
    pub speaker: bool,
    /// Take what the speaker played out of what the microphone hears. It
    /// needs both devices, and does nothing without them.
    pub echo_cancellation: bool,
    /// Get the devices back when the microphone is taken or goes away,
    /// rather than fail: see the module doc, "Failures". For a microphone
    /// open for as long as somebody is talking; nothing without one.
    pub recovers: bool,
}

impl EngineOptions {
    /// Whether the canceller runs: it has nothing to cancel, or nothing to
    /// cancel it from, unless both devices are open.
    fn cancels_echo(self) -> bool {
        self.echo_cancellation && self.microphone && self.speaker
    }
}

/// What to run over a microphone besides what always is: see the module doc,
/// "Other voices and stronger noise". A phone never asks for any.
#[derive(Default)]
#[cfg_attr(mobile, allow(dead_code))]
pub struct Cleanup {
    /// The stronger noise filter, in place of the ordinary noise suppression.
    pub strong_noise: bool,
    /// Take out every voice but the one whose sample comes here. It may still
    /// be on its way when the microphone opens: nothing waits for it but the
    /// models. A sender dropped without sending means there is none.
    pub voice: Option<Receiver<Vec<i16>>>,
}

/// What an engine reports, from its own thread.
#[derive(Debug)]
pub enum EngineEvent {
    /// The microphone has given its first sound. Sent once, ahead of any
    /// [`Microphone`](EngineEvent::Microphone): an open device can hand over
    /// nothing, or exact zeros, for a second or two first -- a Bluetooth
    /// headset changing over to its microphone does -- and what is said then
    /// is not heard. One that is muted never sends it.
    Hearing,
    /// About 30 ms of the microphone, mono 16-bit at [`SAMPLE_RATE`], cleaned
    /// of rumble and steady noise, and with the speaker's echo taken out if it
    /// was asked to.
    Microphone(Vec<i16>),
    /// The speaker has finished playing this utterance. One that was cleared
    /// before the end is never reported.
    Played(u64),
    /// A device failed and the engine has stopped, in words for the person.
    /// The last event there will be.
    Failed(String),
    /// The microphone was taken -- a phone call, another app -- or went
    /// away (`true`), and the engine is getting it back; then it is back
    /// (`false`). Only from an engine that [`recovers`](EngineOptions::recovers).
    /// What was queued to play is still queued.
    Interrupted(bool),
}

/// Where an engine's events go. Called on the engine thread, so it must not
/// block: hand the event on and return.
pub type EngineSink = Arc<dyn Fn(EngineEvent) + Send + Sync>;

/// What the pump asks of the engine thread, in order.
enum Control {
    Play {
        utterance: u64,
        samples: Vec<i16>,
        sample_rate: u32,
        more: bool,
    },
    Pause,
    Resume,
    Clear,
    Working(bool),
    Chime,
    Stop,
    /// Stop, once everything heard has reached the sink; then say so.
    Finish(tokio::sync::oneshot::Sender<()>),
}

/// A running audio engine. Dropping it asks the thread to stop and lets a
/// short-lived helper thread reap it, so nothing waits on the audio thread
/// from wherever the drop happens (an async worker, mid-lock).
pub struct AudioEngine {
    control: Sender<Control>,
    join: Option<std::thread::JoinHandle<()>>,
    /// The audio session, held while the engine runs, and let go of by its
    /// thread while a reading stays paused. See `platform` and [`REST_AFTER`].
    session: Session,
    /// Keeps the phone's own player paused while a microphone is open.
    #[cfg(mobile)]
    quiet: Option<Quiet>,
}

impl AudioEngine {
    /// Open the devices `options` asks for and start. Fails, saying which
    /// device and why, if any cannot be opened; nothing is left running then.
    ///
    /// `sink` is called from the engine thread with what the microphone hears
    /// and what the speaker has finished playing. A device failing sends
    /// [`EngineEvent::Failed`] and closes both.
    ///
    /// `cleanup`, for a microphone, is what to take out of it besides what is
    /// always taken out: see the module doc.
    pub async fn start(
        options: EngineOptions,
        cleanup: Option<Cleanup>,
        sink: EngineSink,
    ) -> Result<AudioEngine, AudioError> {
        if !options.microphone && !options.speaker {
            return Err(AudioError("no audio device was asked for".into()));
        }
        let (control, control_rx) = std::sync::mpsc::channel();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        // Ahead of the session, so that a start that fails lets go of it
        // first.
        #[cfg(mobile)]
        let quiet = options.microphone.then(Quiet::take);
        // Before any device opens: an iPhone records only in a category that
        // allows it. Given back when the engine drops, or if it fails to start.
        let session: Session =
            Arc::new(Mutex::new(Some(platform::Hold::take(options.microphone, options.speaker))));
        let held = session.clone();
        let join = std::thread::Builder::new()
            .name("audio-engine".into())
            .spawn(move || run(options, cleanup, sink, ready_tx, control_rx, held))
            .map_err(|e| AudioError(format!("couldn’t start the audio thread: {e}")))?;
        // From here a failure drops `engine`, which reaps the thread.
        let engine = AudioEngine {
            control,
            join: Some(join),
            session,
            #[cfg(mobile)]
            quiet,
        };
        match ready_rx.await {
            Ok(Ok(())) => Ok(engine),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(AudioError("the audio thread ended before it was ready".into())),
        }
    }

    /// Queue speech to be played after whatever is queued: the whole of an
    /// utterance, or the next piece of one with `more` to come. Nothing is
    /// played, or reported, by an engine without a speaker.
    pub fn play(&self, utterance: u64, samples: Vec<i16>, sample_rate: u32, more: bool) {
        let _ = self.control.send(Control::Play { utterance, samples, sample_rate, more });
    }

    pub fn pause(&self) {
        let _ = self.control.send(Control::Pause);
    }

    pub fn resume(&self) {
        let _ = self.control.send(Control::Resume);
    }

    pub fn clear(&self) {
        let _ = self.control.send(Control::Clear);
    }

    /// Play the sound of the assistant working while nothing else is
    /// playing, or stop it. See `jatayu_service::voice::cue`.
    pub fn working(&self, on: bool) {
        let _ = self.control.send(Control::Working(on));
    }

    /// Play the listening sound (`jatayu_service::voice::cue::listening_chime`)
    /// once, now. Not speech: nothing is reported when it has played, and it
    /// is heard by the echo canceller as everything played is. Nothing is
    /// played by an engine without a speaker.
    ///
    /// It is mixed over whatever is playing rather than queued behind it, so
    /// it never waits on speech nor cuts any off, and [`clear`](Self::clear)
    /// ends it.
    pub fn chime(&self) {
        let _ = self.control.send(Control::Chime);
    }

    /// Close the devices. Does not wait for it; safe to say twice.
    pub fn stop(&self) {
        let _ = self.control.send(Control::Stop);
    }

    /// Close the devices once all the microphone has heard has reached the
    /// sink -- the models' backlog and what they hold back, if any run -- or
    /// `within` has passed, whichever is first. For something that wants the
    /// last words before it moves on.
    pub async fn finish(&self, within: Duration) {
        let (done, finished) = tokio::sync::oneshot::channel();
        if self.control.send(Control::Finish(done)).is_err() {
            return;
        }
        let _ = tokio::time::timeout(within, finished).await;
    }
}

#[cfg(test)]
impl AudioEngine {
    /// An engine with no thread and no devices, for the tests of what holds
    /// one. Everything said to it is dropped.
    pub fn detached() -> AudioEngine {
        let (control, _unheard) = std::sync::mpsc::channel();
        AudioEngine {
            control,
            join: None,
            session: Session::default(),
            #[cfg(mobile)]
            quiet: None,
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Stop);
        // The session is given back once the thread has closed its streams:
        // iOS refuses to deactivate one that still has a stream running, and
        // the music it interrupted is then never told it may carry on.
        let session = self.session.clone();
        // The player is let go on only after that, or giving the session back
        // would take it from under the player just started.
        #[cfg(mobile)]
        let quiet = self.quiet.take();
        if let Some(join) = self.join.take() {
            let _ = std::thread::Builder::new().name("audio-engine-join".into()).spawn(move || {
                let _ = join.join();
                drop(lock(&session).take());
                #[cfg(mobile)]
                drop(quiet);
            });
        }
    }
}

// ---- what the callbacks hand over ---------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Device {
    Microphone,
    Speaker,
}

impl Device {
    fn name(self) -> &'static str {
        match self {
            Device::Microphone => "microphone",
            Device::Speaker => "speaker",
        }
    }

    /// The same, to begin a sentence with.
    fn title(self) -> &'static str {
        match self {
            Device::Microphone => "The microphone",
            Device::Speaker => "The speaker",
        }
    }
}

enum Event {
    /// A block of the microphone, mono, at the microphone's own rate.
    Mic(Vec<f32>),
    /// A block of what the speaker was just given, mono, at the speaker's rate.
    /// Only sent when there is a canceller to use it.
    Reference(Vec<f32>),
    Fault {
        device: Device,
        kind: cpal::ErrorKind,
        message: String,
    },
}

impl Event {
    /// The order a batch of events is handled in: what was played before what
    /// was heard, so the canceller has the reference before the microphone it
    /// could have leaked into.
    fn rank(&self) -> u8 {
        match self {
            Event::Reference(_) => 0,
            Event::Mic(_) => 1,
            Event::Fault { .. } => 2,
        }
    }
}

/// Whether a `cpal` error means the stream is dead, as opposed to a reroute it
/// recovered from on its own (`DeviceChanged`) or a hiccup (`Xrun`).
fn is_fatal(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::DeviceNotAvailable
            | cpal::ErrorKind::StreamInvalidated
            | cpal::ErrorKind::HostUnavailable
            | cpal::ErrorKind::BackendError
    )
}

/// How long a sound takes between the speaker callback and the air, and
/// between the air and the microphone callback, as the devices last said.
#[derive(Default)]
struct Latencies {
    output_us: AtomicU32,
    input_us: AtomicU32,
}

fn micros(d: Duration) -> u32 {
    d.as_micros().min(MAX_LATENCY_US) as u32
}

/// The delay to tell the canceller, in milliseconds: from a frame being
/// handed over as reference to the same sound arriving in a frame of
/// microphone.
///
/// The devices' latencies are the bulk. The resamplers matter by their
/// difference: the microphone's delays what is heard, which makes the echo
/// later, and the reference's delays what is handed over, which makes it
/// earlier. With no latency from either device the delay is a constant that
/// does for most desktops.
fn stream_delay_ms(
    output_us: u32,
    input_us: u32,
    microphone_resampler_ms: u32,
    reference_resampler_ms: u32,
) -> i32 {
    let devices_ms = ((output_us as u64 + input_us as u64) / 1000) as i32;
    if devices_ms == 0 {
        return FALLBACK_DELAY_MS;
    }
    (devices_ms + microphone_resampler_ms as i32 - reference_resampler_ms as i32).clamp(0, 500)
}

// ---- opening the devices -----------------------------------------------

/// One open device: the stream, which must be dropped on this thread, the rate
/// it runs at, and where spent buffers go back to its callback.
struct Side {
    stream: cpal::Stream,
    rate: u32,
    pool: SyncSender<Vec<f32>>,
}

/// Everything `open` leaves running, which the loop needs and which must be
/// dropped on this thread. A side is there only if it was asked for.
struct Opened {
    speaker: Option<Side>,
    microphone: Option<Side>,
    events: Receiver<Event>,
    queue: Arc<Mutex<PlaybackQueue>>,
    /// Raised by the speaker callback when an utterance has finished, so the
    /// loop takes the queue's lock only then.
    finished: Arc<AtomicBool>,
    latencies: Arc<Latencies>,
    /// Where the streams send their events: kept for streams opened again.
    tx: SyncSender<Event>,
    /// The rate what is in the queue was made for: the speaker's.
    queue_rate: Option<u32>,
}

/// A default device and the configuration it runs at.
type Found = Option<(cpal::Device, SupportedStreamConfig)>;

/// The default microphone and speaker, each only if asked for.
fn devices(host: &cpal::Host, options: EngineOptions) -> Result<(Found, Found), AudioError> {
    let microphone = if options.microphone {
        let device =
            host.default_input_device().ok_or_else(|| AudioError("no microphone found".into()))?;
        let config = device
            .default_input_config()
            .map_err(|e| AudioError(format!("microphone config: {e}")))?;
        Some((device, config))
    } else {
        None
    };
    let speaker = if options.speaker {
        let device =
            host.default_output_device().ok_or_else(|| AudioError("no speaker found".into()))?;
        let config = device
            .default_output_config()
            .map_err(|e| AudioError(format!("speaker config: {e}")))?;
        Some((device, config))
    } else {
        None
    };
    Ok((microphone, speaker))
}

fn open(host: &cpal::Host, options: EngineOptions) -> Result<Opened, AudioError> {
    let (microphone, speaker) = devices(host, options)?;
    let queue_rate = speaker.as_ref().map(|(_, config)| config.sample_rate());
    let (tx, events) = std::sync::mpsc::sync_channel::<Event>(CHANNEL_CAPACITY);
    // A speaker can play the sound of working and the listening sound, made
    // now for its rate rather than when first wanted, under the lock its
    // callback tries for. One with no speaker has neither to play.
    let queue = Arc::new(Mutex::new(match &speaker {
        Some((_, config)) => {
            let rate = config.sample_rate();
            PlaybackQueue::with_working_sound(Bed::new(rate))
                .with_chime(listening_chime(rate))
                .with_lead(rate)
        }
        None => PlaybackQueue::new(),
    }));
    let finished = Arc::new(AtomicBool::new(false));
    let latencies = Arc::new(Latencies::default());

    let speaker = speaker
        .map(|(device, config)| {
            let reference = options.cancels_echo();
            build_speaker(
                &device,
                &config,
                &Playing { queue: &queue, finished: &finished, latencies: &latencies, reference },
                tx.clone(),
            )
        })
        .transpose()?;
    let microphone = microphone
        .map(|(device, config)| build_microphone(&device, &config, &latencies, tx.clone()))
        .transpose()?;

    Ok(Opened { speaker, microphone, events, queue, finished, latencies, tx, queue_rate })
}

/// Close the devices and open the defaults again, playing on from the same
/// queue, for a microphone that was taken or went away.
///
/// The session is taken again before the old hold is given back, so it is
/// never let go of between: on an iPhone taking it is what makes it active
/// again once a call has let go of it, and letting go would tell the music
/// it interrupted to carry on.
fn reopen(
    host: &cpal::Host,
    options: EngineOptions,
    opened: &mut Opened,
    session: &Session,
) -> Result<(), AudioError> {
    // The old streams first: a phone has one microphone to give.
    opened.microphone = None;
    opened.speaker = None;
    // What they sent last was at their rates, which may be gone.
    while opened.events.try_recv().is_ok() {}
    let held = platform::Hold::take(options.microphone, options.speaker);
    drop(lock(session).replace(held));

    let (microphone, speaker) = devices(host, options)?;
    if let Some((device, config)) = speaker {
        let rate = config.sample_rate();
        if let Some(from) = opened.queue_rate
            && from != rate
        {
            lock(&opened.queue).retime(from, rate, Bed::new(rate), listening_chime(rate));
        }
        opened.queue_rate = Some(rate);
        let playing = Playing {
            queue: &opened.queue,
            finished: &opened.finished,
            latencies: &opened.latencies,
            reference: options.cancels_echo(),
        };
        opened.speaker = Some(build_speaker(&device, &config, &playing, opened.tx.clone())?);
    }
    if let Some((device, config)) = microphone {
        opened.microphone =
            Some(build_microphone(&device, &config, &opened.latencies, opened.tx.clone())?);
    }
    Ok(())
}

/// The microphone: every callback downmixed to mono and pushed through `tx`,
/// by the same stream `capture/` opens, with this module's own event.
fn build_microphone(
    device: &cpal::Device,
    config: &SupportedStreamConfig,
    latencies: &Arc<Latencies>,
    tx: SyncSender<Event>,
) -> Result<Side, AudioError> {
    let tx_err = tx.clone();
    let latencies = latencies.clone();
    let (stream, pool) = input::open_input(
        device,
        config,
        "microphone",
        CHANNEL_CAPACITY,
        move |samples, info| {
            let stamp = info.timestamp();
            latencies
                .input_us
                .store(micros(stamp.callback.duration_since(stamp.capture)), Ordering::Relaxed);
            // Never blocks the realtime callback: a full channel is a
            // dropped block, not a stall.
            let _: Result<(), TrySendError<Event>> = tx.try_send(Event::Mic(samples));
        },
        move |e: cpal::Error| {
            let _ = tx_err.try_send(Event::Fault {
                device: Device::Microphone,
                kind: e.kind(),
                message: e.to_string(),
            });
        },
    )?;
    Ok(Side { stream, rate: config.sample_rate(), pool })
}

/// What a speaker's callback shares with the engine thread.
struct Playing<'a> {
    queue: &'a Arc<Mutex<PlaybackQueue>>,
    finished: &'a Arc<AtomicBool>,
    latencies: &'a Arc<Latencies>,
    /// Whether to send back a copy of what was written. A canceller is the
    /// only thing that wants it.
    reference: bool,
}

/// The speaker: each callback takes mono audio from the queue (silence if it
/// is contended or empty), writes it to every channel in the device's own
/// sample format, and, if there is a canceller to use it, sends a copy of the
/// mono block back as the reference.
fn build_speaker(
    device: &cpal::Device,
    config: &SupportedStreamConfig,
    playing: &Playing<'_>,
    tx: SyncSender<Event>,
) -> Result<Side, AudioError> {
    let tx_err = tx.clone();
    let on_error = move |e: cpal::Error| {
        let _ = tx_err.try_send(Event::Fault {
            device: Device::Speaker,
            kind: e.kind(),
            message: e.to_string(),
        });
    };
    let (free_tx, free_rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(CHANNEL_CAPACITY);
    let channels = config.channels().max(1) as usize;

    let stream = match config.sample_format() {
        SampleFormat::I8 => {
            build_output::<i8, _>(device, config, channels, playing, free_rx, tx, on_error)
        }
        SampleFormat::I16 => {
            build_output::<i16, _>(device, config, channels, playing, free_rx, tx, on_error)
        }
        SampleFormat::I32 => {
            build_output::<i32, _>(device, config, channels, playing, free_rx, tx, on_error)
        }
        SampleFormat::F32 => {
            build_output::<f32, _>(device, config, channels, playing, free_rx, tx, on_error)
        }
        other => return Err(AudioError(format!("unsupported speaker sample format {other}"))),
    }
    .map_err(|e| AudioError(format!("couldn’t open the speaker: {e}")))?;
    stream.play().map_err(|e| AudioError(format!("couldn’t start the speaker: {e}")))?;
    Ok(Side { stream, rate: config.sample_rate(), pool: free_tx })
}

/// [`build_speaker`] for one sample format, which is what the callback has to
/// be written against.
fn build_output<T, E>(
    device: &cpal::Device,
    config: &SupportedStreamConfig,
    channels: usize,
    playing: &Playing<'_>,
    free_rx: Receiver<Vec<f32>>,
    tx: SyncSender<Event>,
    on_error: E,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32> + 'static,
    E: FnMut(cpal::Error) + Send + 'static,
{
    let queue = playing.queue.clone();
    let finished = playing.finished.clone();
    let latencies = playing.latencies.clone();
    let reference = playing.reference;
    // Room for any callback a device is likely to ask for; one that wants more
    // grows it, once.
    let mut mono: Vec<f32> = Vec::with_capacity(8192);
    device.build_output_stream(
        (*config).into(),
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let stamp = info.timestamp();
            latencies
                .output_us
                .store(micros(stamp.playback.duration_since(stamp.callback)), Ordering::Relaxed);
            write_block::<T>(data, channels, &mut mono, &queue, &finished);
            if reference {
                let mut copy = free_rx.try_recv().unwrap_or_default();
                copy.clear();
                copy.extend_from_slice(&mono);
                let _: Result<(), TrySendError<Event>> = tx.try_send(Event::Reference(copy));
            }
        },
        on_error,
        None,
    )
}

/// One output callback's worth: fill `mono` from the queue, then write it to
/// every channel of `data`. Realtime: `mono` is reused and the lock is only
/// tried.
fn write_block<T>(
    data: &mut [T],
    channels: usize,
    mono: &mut Vec<f32>,
    queue: &Mutex<PlaybackQueue>,
    finished: &AtomicBool,
) where
    T: SizedSample + FromSample<f32>,
{
    let frames = data.len() / channels;
    mono.clear();
    mono.resize(frames, 0.0);
    if let Ok(mut queue) = queue.try_lock() {
        queue.fill(&mut mono[..]);
        if queue.has_finished() {
            finished.store(true, Ordering::Release);
        }
    }
    for (frame, &sample) in data.chunks_mut(channels).zip(mono.iter()) {
        frame.fill(<T as Sample>::from_sample(sample));
    }
}

// ---- the engine thread --------------------------------------------------

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run(
    options: EngineOptions,
    cleanup: Option<Cleanup>,
    sink: EngineSink,
    ready: tokio::sync::oneshot::Sender<Result<(), AudioError>>,
    control: Receiver<Control>,
    session: Session,
) {
    let asked = Instant::now();
    let host = cpal::default_host();
    tracing::info!(host = %host.id().name(), ?options, "audio: starting");
    let mut opened = match open(&host, options) {
        Ok(opened) => opened,
        Err(e) => {
            tracing::warn!(error = %e, "audio: could not open the devices");
            let _ = ready.send(Err(e));
            return;
        }
    };
    let opened_in = asked.elapsed();
    let mut pipeline = match Pipeline::new(
        opened.microphone.as_ref().map(|side| side.rate),
        opened.speaker.as_ref().map(|side| side.rate),
        options.cancels_echo(),
    ) {
        Ok(pipeline) => pipeline,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    pipeline.unheard = opened.microphone.is_some().then_some(Unheard { asked, opened_in });
    if let Some(cleanup) = cleanup.filter(|_| opened.microphone.is_some()) {
        pipeline.clean_with(cleanup, sink.clone());
    }
    if ready.send(Ok(())).is_err() {
        // Nobody is waiting any more; the start was abandoned.
        return;
    }
    if options.recovers && opened.microphone.is_some() {
        pipeline.recovery = Some(Recovery {
            watch: MicWatch::new(Instant::now(), platform::ZEROS_MEAN_TAKEN),
            session: session.clone(),
            options,
        });
    }
    // Only a reading rests: a microphone is open for somebody who may speak.
    if platform::RESTS && opened.microphone.is_none() {
        pipeline.rest = Some(Rest { session, paused: None, resting: false });
    }
    let failure = pipeline.run(&mut opened, &host, &sink, &control);
    pipeline.end(&sink);
    if let Some(message) = failure {
        tracing::warn!(%message, "audio: stopped");
        sink(EngineEvent::Failed(message));
    }
    // `opened` drops here, on this thread, closing the streams.
}

/// A reading left paused does not keep an iPhone awake (Android keeps its
/// service: see `platform::android::RESTS`): after [`REST_AFTER`] its
/// stream is stopped and the session given back, and both are taken again
/// when it goes on. The stream first, and last: iOS refuses to deactivate a
/// session with one running, and a stream plays only in an active one.
struct Rest {
    session: Session,
    /// Since when it has been paused.
    paused: Option<Instant>,
    resting: bool,
}

impl Rest {
    fn look(&mut self, opened: &Opened) {
        if self.resting || self.paused.is_none_or(|since| since.elapsed() < REST_AFTER) {
            return;
        }
        self.resting = true;
        if let Some(speaker) = &opened.speaker
            && let Err(e) = speaker.stream.pause()
        {
            tracing::warn!(error = %e, "audio: could not rest the speaker");
        }
        drop(lock(&self.session).take());
    }

    fn wake(&mut self, opened: &Opened) {
        self.paused = None;
        if !std::mem::take(&mut self.resting) {
            return;
        }
        *lock(&self.session) = Some(platform::Hold::take(false, true));
        if let Some(speaker) = &opened.speaker
            && let Err(e) = speaker.stream.play()
        {
            tracing::warn!(error = %e, "audio: could not wake the speaker");
        }
    }
}

/// What cancelling echo needs besides the canceller: the speaker's output
/// brought to its rate.
struct Echo {
    reference: StreamResampler,
    /// The delay last given to the canceller.
    last_delay: Option<i32>,
}

/// An utterance on its way to the speaker, a piece at a time.
struct Saying {
    utterance: u64,
    /// The rates it is converted from and to.
    rates: (u32, u32),
    resampler: PieceResampler,
}

/// A microphone that has given no sound yet, and when it was asked for: how
/// long it took is in the log, for somebody whose first words were lost.
struct Unheard {
    asked: Instant,
    /// How long the devices took to open.
    opened_in: Duration,
}

/// The engine thread's working state: everything that is not a device.
struct Pipeline {
    /// Present when there is a microphone.
    microphone: Option<StreamResampler>,
    /// Present when there is a microphone: everything it hears is cleaned
    /// here, of the speaker's echo too when `echo` is present.
    cleaner: Option<Canceller>,
    /// Present when echo is cancelled, which is when both devices are open
    /// and it was asked for.
    echo: Option<Echo>,
    /// Microphone audio waiting to make a batch.
    batch: Vec<i16>,
    /// The models' thread, when there is one: see [`Pipeline::clean_with`].
    worker: Option<Worker>,
    /// The canceller's own noise suppression is off, for the noise filter.
    noise_handed_over: bool,
    /// Present until the microphone's first sound.
    unheard: Option<Unheard>,
    /// Letting go of the phone while paused, where that is done.
    rest: Option<Rest>,
    /// Getting the devices back when the microphone is taken, where asked.
    recovery: Option<Recovery>,
    /// What is being said, while there is more of it to come.
    saying: Option<Saying>,
    /// The rates the resamplers were made for: the microphone's, the
    /// speaker's.
    rates: (Option<u32>, Option<u32>),
    /// Told to finish rather than stop: who to tell when it has.
    finishing: Option<tokio::sync::oneshot::Sender<()>>,
    /// Batches dropped because that thread had fallen this far behind.
    dropped: u64,
    // Scratch, reused so the loop allocates nothing in steady state.
    resampled: Vec<f32>,
    finished: Vec<u64>,
    spent: Vec<Vec<f32>>,
}

impl Pipeline {
    /// For devices running at these rates, `None` for one that is not open.
    /// The microphone is always cleaned of rumble and steady noise; with
    /// `echo` and both rates, of the speaker's echo as well.
    fn new(
        microphone_rate: Option<u32>,
        speaker_rate: Option<u32>,
        echo: bool,
    ) -> Result<Self, AudioError> {
        let microphone =
            microphone_rate.map(|rate| StreamResampler::new(rate, SAMPLE_RATE)).transpose()?;
        let echo = match (microphone_rate, speaker_rate) {
            (Some(_), Some(speaker)) if echo => Some(Echo {
                reference: StreamResampler::new(speaker, SAMPLE_RATE)?,
                last_delay: None,
            }),
            _ => None,
        };
        let cleaning = if echo.is_some() { Cleaning::Echo } else { Cleaning::Noise };
        let cleaner = microphone.as_ref().map(|_| Canceller::new(cleaning));
        Ok(Self {
            microphone,
            cleaner,
            echo,
            batch: Vec::with_capacity(BATCH_SAMPLES * 2),
            worker: None,
            noise_handed_over: false,
            unheard: None,
            rest: None,
            recovery: None,
            saying: None,
            rates: (microphone_rate, speaker_rate),
            finishing: None,
            dropped: 0,
            resampled: Vec::new(),
            finished: Vec::new(),
            spent: Vec::new(),
        })
    }

    /// Hand every batch to `cleanup`'s models, on a thread of their own,
    /// which give `sink` what they make of it. They are loaded there, while
    /// this thread goes on emptying the microphone. The noise filter replaces
    /// the canceller's own noise suppression. See the module doc.
    fn clean_with(&mut self, cleanup: Cleanup, sink: EngineSink) {
        clear_cleanup_trouble();
        if !cleanup.strong_noise && cleanup.voice.is_none() {
            return;
        }
        if cleanup.strong_noise {
            self.suppress_noise(false);
        }
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<i16>>(CLEANUP_BACKLOG);
        let flags = Flags::default();
        let theirs = flags.clone();
        let spawned = std::thread::Builder::new()
            .name("mic-cleanup".into())
            .spawn(move || clean(cleanup, &rx, &sink, &theirs));
        match spawned {
            Ok(join) => self.worker = Some(Worker { batches: Some(tx), join: Some(join), flags }),
            Err(e) => {
                cleanup_failed(format!("couldn’t start the microphone’s models: {e}"));
                self.suppress_noise(true);
            }
        }
    }

    /// Rebuild the canceller with its noise suppression on or off. Its echo
    /// canceller starts learning again, so this is done before anything is
    /// heard, or when the models give up.
    fn suppress_noise(&mut self, on: bool) {
        if self.noise_handed_over != on {
            return;
        }
        let cleaning = if self.echo.is_some() { Cleaning::Echo } else { Cleaning::Noise };
        self.cleaner =
            self.microphone.as_ref().map(|_| Canceller::with_noise_suppression(cleaning, on));
        self.noise_handed_over = !on;
    }

    /// A finished batch, to the models if they are running, else the sink.
    fn deliver(&mut self, audio: Vec<i16>, sink: &EngineSink) {
        if self.worker.as_ref().is_some_and(|w| w.flags.noise_back.load(Ordering::Acquire)) {
            self.suppress_noise(true);
        }
        let Some(batches) = self.worker.as_ref().and_then(|w| w.batches.as_ref()) else {
            sink(EngineEvent::Microphone(audio));
            return;
        };
        match batches.try_send(audio) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                self.dropped += 1;
                if self.dropped == 1 || self.dropped.is_multiple_of(100) {
                    tracing::warn!(
                        dropped = self.dropped,
                        "audio: the microphone's models are behind"
                    );
                }
            }
            Err(TrySendError::Disconnected(audio)) => {
                // Their thread is gone: as the ordinary filter left it.
                self.worker = None;
                self.suppress_noise(true);
                sink(EngineEvent::Microphone(audio));
            }
        }
    }

    /// The loop is over. Told to finish: what is left of a batch goes on,
    /// the models' thread is waited for while it cleans its backlog and what
    /// it holds, and whoever asked is told. Otherwise that thread is told to
    /// stop at once, and not waited for.
    fn end(&mut self, sink: &EngineSink) {
        let Some(done) = self.finishing.take() else {
            if let Some(worker) = &self.worker {
                worker.flags.cancel.store(true, Ordering::Release);
            }
            self.worker = None;
            return;
        };
        if !self.batch.is_empty() {
            let rest = std::mem::take(&mut self.batch);
            self.deliver(rest, sink);
        }
        if let Some(mut worker) = self.worker.take() {
            drop(worker.batches.take());
            if let Some(join) = worker.join.take() {
                let _ = join.join();
            }
        }
        let _ = done.send(());
    }

    /// Run until told to stop or a device fails; the last of those is
    /// returned, as words for the person.
    fn run(
        &mut self,
        opened: &mut Opened,
        host: &cpal::Host,
        sink: &EngineSink,
        control: &Receiver<Control>,
    ) -> Option<String> {
        let mut last_refresh = Instant::now() - DELAY_REFRESH;
        let mut events: Vec<Event> = Vec::with_capacity(MAX_EVENTS_PER_TURN);
        loop {
            // What was asked of us first, in the order it was asked.
            loop {
                match control.try_recv() {
                    Ok(Control::Stop) | Err(TryRecvError::Disconnected) => return None,
                    Ok(Control::Finish(done)) => {
                        self.finishing = Some(done);
                        return None;
                    }
                    Ok(message) => self.apply(message, opened),
                    Err(TryRecvError::Empty) => break,
                }
            }

            events.clear();
            match opened.events.recv_timeout(POLL) {
                Ok(event) => events.push(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
            while events.len() < MAX_EVENTS_PER_TURN {
                match opened.events.try_recv() {
                    Ok(event) => events.push(event),
                    Err(_) => break,
                }
            }
            events.sort_by_key(Event::rank);

            for event in events.drain(..) {
                match event {
                    Event::Reference(samples) => {
                        self.hear_reference(&samples);
                        give_back(&opened.speaker, samples);
                    }
                    Event::Mic(samples) => {
                        if let Some(recovery) = &mut self.recovery
                            && recovery.watch.heard(Instant::now(), &samples)
                        {
                            tracing::info!("audio: the microphone is back");
                            sink(EngineEvent::Interrupted(false));
                        }
                        self.hear_microphone(&samples, sink);
                        give_back(&opened.microphone, samples);
                    }
                    Event::Fault { device, kind, message } => {
                        tracing::warn!(device = device.name(), ?kind, %message, "audio: stream error");
                        if !is_fatal(kind) {
                            continue;
                        }
                        let Some(recovery) = &mut self.recovery else {
                            return Some(format!("{} stopped working: {message}", device.title()));
                        };
                        if recovery.watch.broke() {
                            tracing::info!(
                                device = device.name(),
                                "audio: getting the devices back"
                            );
                            sink(EngineEvent::Interrupted(true));
                        }
                    }
                }
            }

            if opened.finished.swap(false, Ordering::Acquire) {
                self.report_played(opened, sink);
            }

            if let Some(rest) = &mut self.rest {
                rest.look(opened);
            }

            match self.recovery.as_mut().and_then(|r| r.watch.look(Instant::now())) {
                Some(Step::Lost) => {
                    tracing::info!(
                        "audio: the microphone went quiet: taken by a call or another app, or gone"
                    );
                    sink(EngineEvent::Interrupted(true));
                }
                Some(Step::Reopen) => self.reopen(host, opened),
                None => {}
            }

            if last_refresh.elapsed() >= DELAY_REFRESH {
                last_refresh = Instant::now();
                self.refresh_delay(opened);
            }
        }
    }

    fn apply(&mut self, message: Control, opened: &Opened) {
        match message {
            Control::Play { utterance, samples, sample_rate, more } => {
                let Some(speaker) = &opened.speaker else {
                    tracing::debug!(utterance, "audio: speech for an engine with no speaker");
                    return;
                };
                let rates = (sample_rate, speaker.rate);
                let ready = self.convert(utterance, &samples, rates, more).unwrap_or_else(|e| {
                    // Whoever is waiting must not wait for audio that will
                    // never play, so it is queued as an empty utterance,
                    // which finishes in its turn.
                    tracing::warn!(error = %e, "audio: could not convert speech for the speaker");
                    Vec::new()
                });
                lock(&opened.queue).push(utterance, ready, more);
                // An empty one may have finished at once.
                opened.finished.store(true, Ordering::Release);
            }
            Control::Pause => {
                if let Some(rest) = &mut self.rest {
                    rest.paused.get_or_insert_with(Instant::now);
                }
                lock(&opened.queue).pause();
            }
            Control::Resume => {
                if let Some(rest) = &mut self.rest {
                    rest.wake(opened);
                }
                lock(&opened.queue).resume();
            }
            Control::Clear => {
                // Clearing ends a pause too.
                if let Some(rest) = &mut self.rest {
                    rest.wake(opened);
                }
                self.saying = None;
                lock(&opened.queue).clear();
                opened.finished.store(true, Ordering::Release);
            }
            Control::Working(on) => lock(&opened.queue).set_working(on),
            Control::Chime => lock(&opened.queue).play_chime(),
            Control::Stop | Control::Finish(_) => {}
        }
    }

    /// The next of `utterance` at the speaker's rate. Its pieces go through
    /// one converter, so that where one ends and the next begins is not heard.
    fn convert(
        &mut self,
        utterance: u64,
        samples: &[i16],
        rates: (u32, u32),
        more: bool,
    ) -> Result<Vec<f32>, ResampleError> {
        let mut saying = match self.saying.take() {
            Some(saying) if saying.utterance == utterance && saying.rates == rates => saying,
            _ => Saying { utterance, rates, resampler: PieceResampler::new(rates.0, rates.1)? },
        };
        let ready = saying.resampler.push(&to_f32(samples), !more)?;
        if more {
            self.saying = Some(saying);
        }
        Ok(ready)
    }

    /// Collect what the speaker has finished and tell the sink.
    fn report_played(&mut self, opened: &Opened, sink: &EngineSink) {
        lock(&opened.queue).take_finished(&mut self.finished, &mut self.spent);
        // Freed here, where freeing is allowed.
        self.spent.clear();
        for utterance in self.finished.drain(..) {
            sink(EngineEvent::Played(utterance));
        }
    }

    fn hear_reference(&mut self, samples: &[f32]) {
        let (Some(echo), Some(cleaner)) = (self.echo.as_mut(), self.cleaner.as_mut()) else {
            return;
        };
        self.resampled.clear();
        match echo.reference.push(samples, &mut self.resampled) {
            Ok(()) => cleaner.push_reference(&self.resampled),
            Err(e) => tracing::debug!(error = %e, "audio: could not resample the reference"),
        }
    }

    /// Clean a block of microphone and give the sink what is ready.
    fn hear_microphone(&mut self, samples: &[f32], sink: &EngineSink) {
        if let Some(Unheard { asked, opened_in }) =
            self.unheard.take_if(|_| samples.iter().any(|s| *s != 0.0))
        {
            tracing::info!(
                opened_ms = opened_in.as_millis() as u64,
                heard_ms = asked.elapsed().as_millis() as u64,
                "audio: the microphone's first sound"
            );
            sink(EngineEvent::Hearing);
        }
        let (Some(microphone), Some(cleaner)) = (self.microphone.as_mut(), self.cleaner.as_mut())
        else {
            return;
        };
        self.resampled.clear();
        if let Err(e) = microphone.push(samples, &mut self.resampled) {
            tracing::debug!(error = %e, "audio: could not resample the microphone");
            return;
        }
        cleaner.process(&self.resampled, &mut self.batch);
        if self.batch.len() >= BATCH_SAMPLES {
            let audio = std::mem::replace(&mut self.batch, Vec::with_capacity(BATCH_SAMPLES * 2));
            self.deliver(audio, sink);
        }
    }

    /// Open the devices again, for a microphone that was taken: see
    /// [`reopen`]. One that cannot be opened yet is tried again later.
    fn reopen(&mut self, host: &cpal::Host, opened: &mut Opened) {
        let Some(recovery) = &self.recovery else {
            return;
        };
        match reopen(host, recovery.options, opened, &recovery.session) {
            Ok(()) => {
                tracing::debug!("audio: the devices are open again");
                self.retune(opened);
            }
            Err(e) => tracing::debug!(error = %e, "audio: the devices cannot be opened again yet"),
        }
    }

    /// The devices were opened again, maybe others, at other rates: the
    /// resamplers are made for their rates, and the canceller starts afresh,
    /// the echo having a new way from the speaker to the microphone.
    fn retune(&mut self, opened: &Opened) {
        if let Some(rate) = opened.microphone.as_ref().map(|side| side.rate)
            && self.rates.0 != Some(rate)
        {
            match StreamResampler::new(rate, SAMPLE_RATE) {
                Ok(resampler) => {
                    self.microphone = Some(resampler);
                    self.rates.0 = Some(rate);
                }
                Err(e) => tracing::warn!(error = %e, "audio: no resampler for the microphone"),
            }
        }
        if let Some(rate) = opened.speaker.as_ref().map(|side| side.rate)
            && self.rates.1 != Some(rate)
        {
            self.rates.1 = Some(rate);
            if let Some(echo) = &mut self.echo {
                match StreamResampler::new(rate, SAMPLE_RATE) {
                    Ok(resampler) => echo.reference = resampler,
                    Err(e) => tracing::warn!(error = %e, "audio: no resampler for the speaker"),
                }
            }
        }
        if let Some(echo) = &mut self.echo {
            echo.last_delay = None;
        }
        let cleaning = if self.echo.is_some() { Cleaning::Echo } else { Cleaning::Noise };
        self.cleaner = self
            .microphone
            .as_ref()
            .map(|_| Canceller::with_noise_suppression(cleaning, !self.noise_handed_over));
    }

    fn refresh_delay(&mut self, opened: &Opened) {
        let (Some(echo), Some(microphone), Some(cleaner)) =
            (self.echo.as_mut(), self.microphone.as_ref(), self.cleaner.as_mut())
        else {
            return;
        };
        let delay = stream_delay_ms(
            opened.latencies.output_us.load(Ordering::Relaxed),
            opened.latencies.input_us.load(Ordering::Relaxed),
            microphone.delay_ms(),
            echo.reference.delay_ms(),
        );
        // Not worth disturbing the canceller for a few milliseconds.
        let worth_it = match echo.last_delay {
            Some(last) => (delay - last).abs() >= 5,
            None => true,
        };
        if worth_it {
            echo.last_delay = Some(delay);
            cleaner.set_delay_ms(delay);
        }
    }
}

// ---- a microphone taken ------------------------------------------------

/// What an engine that [`recovers`](EngineOptions::recovers) needs to.
struct Recovery {
    watch: MicWatch,
    /// Taken again with the devices: see [`reopen`].
    session: Session,
    options: EngineOptions,
}

/// What [`MicWatch::look`] says to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The microphone has just been found taken: tell the sink.
    Lost,
    /// It is taken and its stream has stopped: open the devices again.
    Reopen,
}

/// Whether the microphone is being heard, from when its blocks come and
/// what is in them. Pure, so it is tested without a device.
///
/// Taken when no block has come by the deadline -- [`STALLED`] after the last,
/// [`OPENING`] after the stream opened -- or, where [`platform::ZEROS_MEAN_TAKEN`], when
/// every block for [`SILENCED`] was exact zeros, or when a stream died (the
/// speaker's too: a phone gives both back together). While taken, a stream
/// that died or sends nothing is opened again, at most every [`OPENING`], so
/// a device that fails as it opens is not hammered; one that sends zeros is
/// alive, and only waited on. Back with the first block that is not zeros,
/// once whatever died has been opened again.
struct MicWatch {
    /// When the next block is due.
    due: Instant,
    /// Since when every block has been exact zeros, where that counts.
    zeros: Option<Instant>,
    taken: bool,
    /// A stream died and has not been opened again since.
    broken: bool,
    /// The soonest the devices may be opened again.
    next_try: Instant,
    zeros_mean_taken: bool,
}

impl MicWatch {
    fn new(now: Instant, zeros_mean_taken: bool) -> Self {
        Self {
            due: now + OPENING,
            zeros: None,
            taken: false,
            broken: false,
            next_try: now,
            zeros_mean_taken,
        }
    }

    /// A block came. Whether it brings the microphone back.
    fn heard(&mut self, now: Instant, samples: &[f32]) -> bool {
        self.due = now + STALLED;
        if self.zeros_mean_taken && samples.iter().all(|&s| s == 0.0) {
            self.zeros.get_or_insert(now);
            return false;
        }
        self.zeros = None;
        !self.broken && std::mem::take(&mut self.taken)
    }

    /// A stream died. Whether that is news, the microphone not already being
    /// taken.
    fn broke(&mut self) -> bool {
        self.broken = true;
        !std::mem::replace(&mut self.taken, true)
    }

    /// Between blocks: what to do now, if anything.
    fn look(&mut self, now: Instant) -> Option<Step> {
        if !self.taken {
            let silenced = self.zeros.is_some_and(|since| now - since >= SILENCED);
            if now >= self.due || silenced {
                self.taken = true;
                return Some(Step::Lost);
            }
            return None;
        }
        if (self.broken || now >= self.due) && now >= self.next_try {
            self.broken = false;
            self.due = now + OPENING;
            self.next_try = now + OPENING;
            return Some(Step::Reopen);
        }
        None
    }
}

// ---- the models' thread -------------------------------------------------

/// What the engine thread and the models' thread tell each other.
#[derive(Clone, Default)]
struct Flags {
    /// The engine has stopped: stop now, whatever is left.
    cancel: Arc<AtomicBool>,
    /// Nothing there takes the noise out -- the filter would not load, or the
    /// models were turned off -- so the canceller is to suppress it again.
    noise_back: Arc<AtomicBool>,
}

/// The models' thread, as the engine thread holds it.
struct Worker {
    /// Batches for it; dropped to tell it the microphone has closed.
    batches: Option<SyncSender<Vec<i16>>>,
    join: Option<std::thread::JoinHandle<()>>,
    flags: Flags,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Not finished properly ([`Pipeline::end`] takes what it waits for):
        // nothing more it makes is wanted.
        if self.join.is_some() {
            self.flags.cancel.store(true, Ordering::Release);
        }
    }
}

/// The "mic-cleanup" thread: load what was asked for, then clean every batch
/// until the engine lets go of the channel, and then what the models still
/// hold. Without models -- they would not load, or could not keep up --
/// batches go on as they came. Stops as soon as the engine says so.
fn clean(cleanup: Cleanup, batches: &Receiver<Vec<i16>>, sink: &EngineSink, flags: &Flags) {
    let trouble = |e: jatayu_service::error::CommandError| cleanup_failed(e.to_string());
    let noise = cleanup.strong_noise.then(NoiseFilter::load).and_then(|filter| {
        filter
            .inspect_err(|_| flags.noise_back.store(true, Ordering::Release))
            .map_err(trouble)
            .ok()
    });
    let mut kept = VecDeque::new();
    let voices = cleanup
        .voice
        .and_then(|voice| voice_sample(&voice, VOICE_WITHIN, batches, &mut kept, flags))
        .and_then(|sample| VoiceIsolation::load(&sample).map_err(trouble).ok());
    let mut models = MicCleanup::new(noise, voices);
    let mut pace = Pace::default();
    let mut out = Vec::new();
    while let Some(batch) = kept.pop_front().or_else(|| batches.recv().ok()) {
        if flags.cancel.load(Ordering::Acquire) {
            return;
        }
        let Some(running) = models.as_mut() else {
            sink(EngineEvent::Microphone(batch));
            continue;
        };
        let started = Instant::now();
        running.process(&batch, &mut out);
        if pace.behind(batch.len(), started.elapsed()) {
            cleanup_failed(
                "This computer couldn’t keep up with taking other voices and noise out of the \
                 microphone, so they were turned off until it next opens."
                    .into(),
            );
            models = None;
            flags.noise_back.store(true, Ordering::Release);
        }
        if !out.is_empty() {
            sink(EngineEvent::Microphone(std::mem::take(&mut out)));
        }
    }
    if let Some(running) = models.as_mut()
        && !flags.cancel.load(Ordering::Acquire)
    {
        running.finish(&mut out);
        if !out.is_empty() {
            sink(EngineEvent::Microphone(out));
        }
    }
}

/// Wait for the sample of the person's voice, putting what the microphone
/// hears meanwhile in `kept`. `None` when there is none, when it takes longer
/// than `within`, or when the microphone closes first: whoever closed it is
/// waiting for the last words, not for the sample.
fn voice_sample(
    voice: &Receiver<Vec<i16>>,
    within: Duration,
    batches: &Receiver<Vec<i16>>,
    kept: &mut VecDeque<Vec<i16>>,
    flags: &Flags,
) -> Option<Vec<i16>> {
    let asked = Instant::now();
    loop {
        match voice.recv_timeout(VOICE_POLL) {
            Ok(sample) => return Some(sample),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
        loop {
            match batches.try_recv() {
                Ok(batch) => kept.push_back(batch),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return None,
            }
        }
        if flags.cancel.load(Ordering::Acquire) {
            return None;
        }
        if asked.elapsed() >= within {
            tracing::warn!("audio: no sample of the person's voice in time; other voices stay in");
            return None;
        }
    }
}

/// Whether the models are keeping up: the time they took over the last
/// [`PACE_WINDOW`] of audio, as a share of that audio's length, past
/// [`PACE_LIMIT`]. Judged only once a whole window has been heard, so the
/// backlog left by loading, worked off as fast as they can go, is not held
/// against them.
#[derive(Default)]
struct Pace {
    /// `(samples, time taken)` for the batches of the window.
    recent: VecDeque<(usize, Duration)>,
    samples: usize,
    spent: Duration,
}

impl Pace {
    fn behind(&mut self, samples: usize, spent: Duration) -> bool {
        self.recent.push_back((samples, spent));
        self.samples += samples;
        self.spent += spent;
        let window = (PACE_WINDOW.as_secs_f64() * f64::from(SAMPLE_RATE)) as usize;
        while self.samples > window {
            let Some((old_samples, old_spent)) = self.recent.pop_front() else { break };
            if self.samples - old_samples < window {
                self.recent.push_front((old_samples, old_spent));
                break;
            }
            self.samples -= old_samples;
            self.spent = self.spent.saturating_sub(old_spent);
        }
        let heard = self.samples as f64 / f64::from(SAMPLE_RATE);
        self.samples >= window && self.spent.as_secs_f64() > heard * PACE_LIMIT
    }
}

/// A spent block goes back to the callback it came from, if that device is
/// open, to be used again.
fn give_back(side: &Option<Side>, buffer: Vec<f32>) {
    if let Some(side) = side {
        let _ = side.pool.try_send(buffer);
    }
}

fn to_f32(samples: &[i16]) -> Vec<f32> {
    samples.iter().map(|&s| s as f32 / 32768.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::echo::FRAME;

    /// Batches of `ms` of audio, each taking `took` to clean, for `seconds`:
    /// whether the models were ever judged behind.
    fn paced(ms: u64, took: Duration, seconds: u64) -> bool {
        let mut pace = Pace::default();
        let samples = (SAMPLE_RATE as u64 * ms / 1000) as usize;
        (0..seconds * 1000 / ms).any(|_| pace.behind(samples, took))
    }

    #[test]
    fn models_that_keep_up_are_left_running() {
        assert!(!paced(30, Duration::from_millis(12), 60));
    }

    #[test]
    fn models_slower_than_real_time_are_found_out() {
        assert!(paced(30, Duration::from_millis(29), 30));
        assert!(paced(30, Duration::from_millis(40), 30));
    }

    #[test]
    fn a_slow_start_is_not_held_against_them() {
        // Loading's backlog worked off in a burst, then keeping up: never
        // judged before a whole window has been heard.
        let mut pace = Pace::default();
        let batch = (SAMPLE_RATE as usize * 30) / 1000;
        assert!(!pace.behind(batch, Duration::from_millis(2_000)));
        for _ in 0..1_000 {
            assert!(!pace.behind(batch, Duration::from_millis(10)));
        }
    }

    #[test]
    fn a_device_that_reports_no_latency_gets_the_constant() {
        assert_eq!(stream_delay_ms(0, 0, 10, 10), FALLBACK_DELAY_MS);
    }

    #[test]
    fn the_hint_is_the_two_latencies_adjusted_by_the_resamplers() {
        // 20 ms out, 30 ms in; the microphone's resampler adds 6, the
        // reference's takes 2 back.
        assert_eq!(stream_delay_ms(20_000, 30_000, 6, 2), 54);
    }

    #[test]
    fn the_hint_stays_in_the_range_the_canceller_takes() {
        assert_eq!(stream_delay_ms(400_000, 400_000, 0, 0), 500);
        assert_eq!(stream_delay_ms(1_000, 0, 0, 20), 0);
    }

    #[test]
    fn a_wild_latency_is_capped_before_it_is_stored() {
        assert_eq!(micros(Duration::from_secs(5)), MAX_LATENCY_US as u32);
        assert_eq!(micros(Duration::from_millis(12)), 12_000);
    }

    #[test]
    fn what_was_heard_is_never_handled_before_what_was_played() {
        let mut events = [
            Event::Mic(vec![0.0]),
            Event::Fault {
                device: Device::Speaker,
                kind: cpal::ErrorKind::BackendError,
                message: String::new(),
            },
            Event::Reference(vec![0.0]),
            Event::Mic(vec![0.0]),
            Event::Reference(vec![0.0]),
        ];
        events.sort_by_key(Event::rank);
        let ranks: Vec<u8> = events.iter().map(Event::rank).collect();
        assert_eq!(ranks, vec![0, 0, 1, 1, 2]);
    }

    #[test]
    fn only_a_dead_stream_ends_the_session() {
        assert!(is_fatal(cpal::ErrorKind::DeviceNotAvailable));
        assert!(is_fatal(cpal::ErrorKind::StreamInvalidated));
        assert!(!is_fatal(cpal::ErrorKind::DeviceChanged));
        assert!(!is_fatal(cpal::ErrorKind::Xrun));
    }

    #[test]
    fn a_block_is_written_to_every_channel_and_the_reference_is_what_was_written() {
        let queue = Mutex::new(PlaybackQueue::new());
        let finished = AtomicBool::new(false);
        queue.lock().unwrap().push(1, vec![0.5, -0.5, 0.25], false);

        let mut data = [0.0f32; 8]; // four stereo frames
        let mut mono = Vec::new();
        write_block::<f32>(&mut data, 2, &mut mono, &queue, &finished);

        assert_eq!(data, [0.5, 0.5, -0.5, -0.5, 0.25, 0.25, 0.0, 0.0]);
        assert_eq!(mono, vec![0.5, -0.5, 0.25, 0.0]);
        assert!(finished.load(Ordering::Acquire), "utterance 1 ended inside the block");
    }

    #[test]
    fn the_listening_sound_is_in_the_block_and_so_in_the_reference() {
        let queue = Mutex::new(PlaybackQueue::new().with_chime(vec![0.25; 3]));
        let finished = AtomicBool::new(false);
        queue.lock().unwrap().play_chime();

        let mut data = [0.0f32; 8]; // four stereo frames
        let mut mono = Vec::new();
        write_block::<f32>(&mut data, 2, &mut mono, &queue, &finished);

        assert_eq!(data, [0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.0, 0.0]);
        assert_eq!(
            mono,
            vec![0.25, 0.25, 0.25, 0.0],
            "what was played is what the canceller hears"
        );
        assert!(
            !finished.load(Ordering::Acquire),
            "it is not an utterance, so nothing is reported"
        );
    }

    #[test]
    fn a_block_converts_to_the_devices_own_sample_format() {
        let queue = Mutex::new(PlaybackQueue::new());
        let finished = AtomicBool::new(false);
        queue.lock().unwrap().push(1, vec![0.0, 1.0], false);

        let mut data = [7i16; 2];
        let mut mono = Vec::new();
        write_block::<i16>(&mut data, 1, &mut mono, &queue, &finished);
        assert_eq!(data[0], 0);
        assert!(data[1] > 30_000, "full scale, got {}", data[1]);
    }

    #[test]
    fn a_contended_queue_plays_silence_rather_than_waiting() {
        let queue = Mutex::new(PlaybackQueue::new());
        let finished = AtomicBool::new(false);
        queue.lock().unwrap().push(1, vec![0.5; 4], false);

        let _held = queue.lock().unwrap();
        let mut data = [1.0f32; 4];
        let mut mono = Vec::new();
        write_block::<f32>(&mut data, 1, &mut mono, &queue, &finished);
        assert_eq!(data, [0.0; 4]);
        assert_eq!(mono, vec![0.0; 4], "silence is what was played, so it is the reference");
    }

    #[test]
    fn a_microphone_that_goes_quiet_is_taken_and_opened_again_until_it_is_heard() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut watch = MicWatch::new(start, false);
        assert_eq!(watch.look(at(2_000)), None, "a stream just opened has a while to begin");
        assert!(!watch.heard(at(2_500), &[0.1]));
        assert_eq!(watch.look(at(3_900)), None, "blocks are coming");
        assert_eq!(watch.look(at(4_000)), Some(Step::Lost), "none for a moment and a half");
        assert_eq!(watch.look(at(4_005)), Some(Step::Reopen), "its stream stopped");
        assert_eq!(watch.look(at(5_000)), None, "the new one has a while to begin");
        assert_eq!(watch.look(at(7_005)), Some(Step::Reopen), "and is tried again");
        assert!(watch.heard(at(7_100), &[0.0, 0.2]), "back with the first block");
        assert_eq!(watch.look(at(7_200)), None);
        assert!(!watch.heard(at(7_300), &[0.1]), "back is said once");
    }

    #[test]
    fn exact_zeros_are_a_microphone_taken_only_where_they_mean_that() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut gated = MicWatch::new(start, false);
        let mut android = MicWatch::new(start, true);
        for ms in (0..=3_000).step_by(20) {
            assert!(!gated.heard(at(ms), &[0.0; 4]));
            assert!(!android.heard(at(ms), &[0.0; 4]));
            assert_eq!(gated.look(at(ms)), None, "a quiet room through a noise gate");
        }
        assert_eq!(android.look(at(3_000)), Some(Step::Lost), "a call has the microphone");
        assert_eq!(android.look(at(3_010)), None, "its stream runs: nothing to reopen");
        assert!(!android.heard(at(3_020), &[0.0; 4]), "still the call");
        assert!(android.heard(at(3_040), &[0.0, 0.01]), "the call is over");
    }

    #[test]
    fn a_stream_that_dies_is_opened_again_at_once_and_then_at_the_usual_pace() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut watch = MicWatch::new(start, false);
        assert!(!watch.heard(at(100), &[0.1]));
        assert!(watch.broke(), "news");
        assert!(
            !watch.heard(at(201), &[0.1]),
            "the microphone still sends, but the speaker died with it: not back yet"
        );
        assert_eq!(watch.look(at(205)), Some(Step::Reopen));
        assert!(!watch.broke(), "the new stream failing too is not news");
        assert_eq!(watch.look(at(300)), None, "nor hammered");
        assert_eq!(watch.look(at(3_205)), Some(Step::Reopen));
        assert!(watch.heard(at(3_300), &[0.1]), "back");
    }

    #[test]
    fn speech_is_made_ready_for_the_resampler_at_full_scale_range() {
        assert_eq!(to_f32(&[0, 16384, -32768]), vec![0.0, 0.5, -1.0]);
    }

    #[test]
    fn echo_is_cancelled_only_with_both_devices_and_only_if_asked() {
        let options = |microphone, speaker, echo_cancellation| EngineOptions {
            microphone,
            speaker,
            echo_cancellation,
            recovers: false,
        };
        assert!(options(true, true, true).cancels_echo());
        assert!(!options(true, true, false).cancels_echo());
        assert!(!options(true, false, true).cancels_echo(), "nothing is playing to cancel");
        assert!(!options(false, true, true).cancels_echo(), "nothing is listening");
    }

    #[test]
    fn the_canceller_is_built_only_when_both_devices_are_open_and_it_was_asked_for() {
        assert!(Pipeline::new(Some(48_000), Some(44_100), true).unwrap().echo.is_some());
        assert!(Pipeline::new(Some(48_000), Some(44_100), false).unwrap().echo.is_none());
        assert!(Pipeline::new(Some(48_000), None, true).unwrap().echo.is_none());
        assert!(Pipeline::new(None, Some(44_100), true).unwrap().echo.is_none());
        assert!(Pipeline::new(None, Some(44_100), true).unwrap().microphone.is_none());
    }

    #[test]
    fn every_microphone_is_cleaned_and_only_one_with_a_speaker_of_echo() {
        let cleaning = |pipeline: Pipeline| pipeline.cleaner.map(|c| c.cleaning());
        let with = |m, s, e| cleaning(Pipeline::new(m, s, e).unwrap());
        assert_eq!(with(Some(48_000), Some(44_100), true), Some(Cleaning::Echo));
        assert_eq!(with(Some(48_000), Some(44_100), false), Some(Cleaning::Noise));
        assert_eq!(with(Some(48_000), None, true), Some(Cleaning::Noise));
        assert_eq!(with(None, Some(44_100), true), None, "nothing is listening");
    }

    /// A sink that keeps what it is given.
    fn collecting() -> (EngineSink, Arc<Mutex<Vec<EngineEvent>>>) {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let kept = heard.clone();
        let sink: EngineSink = Arc::new(move |event| kept.lock().unwrap().push(event));
        (sink, heard)
    }

    #[test]
    fn a_microphone_alone_is_framed_into_batches_of_whole_frames() {
        let (sink, heard) = collecting();
        let mut pipeline = Pipeline::new(Some(SAMPLE_RATE), None, false).unwrap();

        // Less than a batch is held back.
        pipeline.hear_microphone(&vec![0.25; BATCH_SAMPLES - 1], &sink);
        assert!(heard.lock().unwrap().is_empty());
        // The rest of one is sent, in the cleaner's 10 ms frames; what does
        // not make a frame waits for the next block.
        pipeline.hear_microphone(&[0.25; 11], &sink);
        let heard = heard.lock().unwrap();
        let [EngineEvent::Microphone(batch)] = &heard[..] else {
            panic!("one batch, got {heard:?}");
        };
        assert_eq!(BATCH_SAMPLES % FRAME, 0, "a batch is whole frames");
        assert_eq!(batch.len(), BATCH_SAMPLES);
    }

    #[test]
    fn the_microphones_first_sound_is_told_once_and_zeros_are_not_one() {
        let (sink, heard) = collecting();
        let mut pipeline = Pipeline::new(Some(SAMPLE_RATE), None, false).unwrap();
        let now = Instant::now();
        pipeline.unheard = Some(Unheard { asked: now, opened_in: Duration::ZERO });
        let hearings = || {
            let heard = heard.lock().unwrap();
            heard.iter().filter(|event| matches!(event, EngineEvent::Hearing)).count()
        };
        pipeline.hear_microphone(&[0.0; BATCH_SAMPLES], &sink);
        assert_eq!(hearings(), 0, "the device is open and hears nothing yet");
        pipeline.hear_microphone(&[0.01; BATCH_SAMPLES], &sink);
        pipeline.hear_microphone(&[0.01; BATCH_SAMPLES], &sink);
        assert_eq!(hearings(), 1);
    }

    #[test]
    fn what_is_heard_while_the_voice_sample_is_on_its_way_is_kept_in_order() {
        let flags = Flags::default();
        let mut kept = VecDeque::new();
        let (batches, rx) = std::sync::mpsc::sync_channel(8);
        let (voice, sample) = std::sync::mpsc::channel();
        batches.send(vec![1]).unwrap();
        batches.send(vec![2]).unwrap();
        let sending = std::thread::spawn(move || {
            std::thread::sleep(VOICE_POLL * 4);
            voice.send(vec![9, 9]).unwrap();
        });
        let within = Duration::from_secs(30);
        assert_eq!(voice_sample(&sample, within, &rx, &mut kept, &flags), Some(vec![9, 9]));
        sending.join().unwrap();
        assert_eq!(kept, [vec![1], vec![2]]);
    }

    #[test]
    fn a_voice_sample_is_not_waited_for_once_it_cannot_matter() {
        let within = Duration::from_secs(30);
        let wait = |sample: &Receiver<Vec<i16>>, within, rx: &Receiver<Vec<i16>>, flags: &Flags| {
            let mut kept = VecDeque::new();
            let found = voice_sample(sample, within, rx, &mut kept, flags);
            (found, kept.len())
        };
        let (batches, rx) = std::sync::mpsc::sync_channel(8);
        let (voice, sample) = std::sync::mpsc::channel();

        // It is late.
        assert_eq!(wait(&sample, Duration::ZERO, &rx, &Flags::default()), (None, 0));
        // The engine was dropped.
        let cancelled = Flags::default();
        cancelled.cancel.store(true, Ordering::Release);
        assert_eq!(wait(&sample, within, &rx, &cancelled), (None, 0));
        // The microphone closed: what it heard is still there to hand on.
        batches.send(vec![1]).unwrap();
        drop(batches);
        assert_eq!(wait(&sample, within, &rx, &Flags::default()), (None, 1));
        // None was ever recorded.
        drop(voice);
        let (_batches, rx) = std::sync::mpsc::sync_channel(8);
        assert_eq!(wait(&sample, within, &rx, &Flags::default()), (None, 0));
    }

    #[test]
    fn a_microphone_at_another_rate_comes_out_at_the_speech_rate() {
        let (sink, heard) = collecting();
        let mut pipeline = Pipeline::new(Some(48_000), None, false).unwrap();
        // A second of it, in the odd pieces a device hands over.
        for piece in vec![0.1f32; 48_000].chunks(441) {
            pipeline.hear_microphone(piece, &sink);
        }
        let samples: usize = heard
            .lock()
            .unwrap()
            .iter()
            .map(|event| match event {
                EngineEvent::Microphone(batch) => batch.len(),
                other => panic!("only the microphone was open, got {other:?}"),
            })
            .sum();
        assert!(samples <= SAMPLE_RATE as usize, "{samples}");
        assert!(samples + BATCH_SAMPLES + 1024 >= SAMPLE_RATE as usize, "{samples}");
    }

    #[tokio::test]
    async fn an_engine_asked_for_no_device_is_refused_without_opening_any() {
        let (sink, _heard) = collecting();
        let options = EngineOptions {
            microphone: false,
            speaker: false,
            echo_cancellation: true,
            recovers: false,
        };
        let refused = AudioEngine::start(options, None, sink).await.err().expect("nothing to open");
        assert!(refused.0.contains("no audio device"), "{refused}");
    }

    /// The real thing, on whatever devices are the default. `#[ignore]`, and
    /// gated again, because it makes sound: run it inside a private PipeWire
    /// with `JATAYU_TEST_VOICE_DEVICES=1`, never on somebody's desktop.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "opens the default microphone and speakers"]
    async fn the_devices_play_and_listen() {
        if std::env::var("JATAYU_TEST_VOICE_DEVICES").as_deref() != Ok("1") {
            return;
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let sink: EngineSink = Arc::new(move |event| {
            let _ = tx.send(event);
        });
        let options = EngineOptions {
            microphone: true,
            speaker: true,
            echo_cancellation: true,
            recovers: false,
        };
        let engine = AudioEngine::start(options, None, sink).await.expect("the devices open");
        let tone = |seconds: f32| -> Vec<i16> {
            (0..(seconds * 24_000.0) as usize)
                .map(|i| {
                    ((i as f32 * 440.0 / 24_000.0 * std::f32::consts::TAU).sin() * 9000.0) as i16
                })
                .collect()
        };
        engine.play(1, tone(0.5), 24_000, false);
        engine.play(2, tone(5.0), 24_000, false);
        let began = std::time::Instant::now();
        let (mut samples, mut energy, mut played) = (0usize, 0f64, Vec::new());
        let mut cleared = false;
        while began.elapsed() < Duration::from_secs(3) {
            match tokio::time::timeout(Duration::from_millis(100), rx.recv()).await {
                Ok(Some(EngineEvent::Microphone(batch))) => {
                    samples += batch.len();
                    energy += batch.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
                }
                Ok(Some(EngineEvent::Played(utterance))) => played.push(utterance),
                Ok(Some(EngineEvent::Failed(message))) => panic!("trouble: {message}"),
                Ok(Some(EngineEvent::Hearing | EngineEvent::Interrupted(_))) => {}
                Err(_) => {}
                Ok(None) => break,
            }
            if !cleared && played == [1] {
                cleared = true;
                engine.clear();
            }
        }
        engine.stop();
        let seconds = began.elapsed().as_secs_f64();
        let rate = samples as f64 / seconds;
        println!("{rate:.0} samples a second, rms {:.0}", (energy / samples as f64).sqrt());
        assert_eq!(played, [1], "the first played, and the cleared one never reports");
        // At least real time: a null device has no clock and runs ahead of it.
        assert!(rate > 13_000.0, "{rate}");
    }
}
