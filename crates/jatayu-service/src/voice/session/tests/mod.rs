//! The fakes, the rig and the helpers more than one part's tests use. Each
//! part's tests are in the file named for it.

mod asking;
mod dictation;
mod filler;
mod hearing;
mod pacing;
mod playback;
mod reading;
mod turns;
mod updates;

use super::pacing::{AGAIN_AFTER, Expect};
use super::*;
use crate::agent::{ConfirmAnswer, Sink};
use crate::error::{CommandError, codes};
use crate::speech::detect::{Detected, SpeechDetector};
use crate::speech::synth::{Speech, Synthesiser};
use crate::speech::utterance::{HeardWords, UtteranceTranscriber};
use crate::voice::{BoxFuture, confirm};
use futures::StreamExt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::Notify;

// ---- the fakes ---------------------------------------------------------

/// Sentinel audio: `[1]` is somebody starting to talk, `[2]` their stopping,
/// `[3]` a pause they may go on from, and `[4]` one that sounds like the end.
/// Let go of there, what they said is over with nothing in it.
struct FakeDetector {
    modes: Arc<Mutex<Vec<DetectorMode>>>,
}

impl SpeechDetector for FakeDetector {
    fn push(&mut self, samples: &[i16]) -> Vec<Detected> {
        match samples {
            [1] => vec![Detected::Started],
            // More of it than at a pause: they went on.
            [2] => vec![Detected::Ended { samples: vec![2; 2], start_ms: 0 }],
            [3] => vec![Detected::Paused { samples: vec![3], finished: false }],
            [4] => vec![Detected::Paused { samples: vec![4], finished: true }],
            _ => Vec::new(),
        }
    }
    fn let_go(&mut self, _heard: usize) -> Vec<Detected> {
        vec![Detected::Ended { samples: Vec::new(), start_ms: 0 }]
    }
    fn set_mode(&mut self, mode: DetectorMode) {
        self.modes.lock().unwrap().push(mode);
    }
    fn reset(&mut self) {}
}

/// What [`FakeHearing`] is told to hear to fail instead.
const FAILS_TO_HEAR: &str = "<the recogniser fails>";

/// Hears what it is told to, one utterance at a time, as sure of it as
/// it is told to be -- or fails, told [`FAILS_TO_HEAR`].
struct FakeHearing(Mutex<VecDeque<HeardWords>>);

impl UtteranceTranscriber for FakeHearing {
    fn hear<'a>(&'a self, samples: &'a [i16]) -> BoxFuture<'a, CommandResult<String>> {
        Box::pin(async move { Ok(self.hear_scored(samples).await?.text) })
    }

    fn hear_scored<'a>(&'a self, _samples: &'a [i16]) -> BoxFuture<'a, CommandResult<HeardWords>> {
        let next = self.0.lock().unwrap().pop_front().unwrap_or_default();
        Box::pin(async move {
            if next.text == FAILS_TO_HEAR {
                return Err(CommandError::new(codes::NETWORK, "the recogniser went away"));
            }
            Ok(next)
        })
    }

    fn hears_early(&self) -> bool {
        true
    }
}

/// Says everything, at once, as long as a person would take to say it,
/// and remembers what it was asked to.
struct FakeSynthesiser {
    asked: Arc<Mutex<Vec<String>>>,
    /// Every sentence fails, as with a voice whose key is wrong.
    fails: Arc<AtomicBool>,
}

impl Synthesiser for FakeSynthesiser {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
        self.asked.lock().unwrap().push(text.to_string());
        let fails = self.fails.load(Ordering::SeqCst);
        Box::pin(async move {
            if fails {
                return Err(CommandError::new(codes::INVALID, "the voice is unavailable"));
            }
            // Fifteen characters a second, at a thousand samples a second.
            let samples = vec![5; text.chars().count() * 1000 / 15 + 1];
            Ok(Speech { samples, sample_rate: 1000 })
        })
    }
}

/// A voice on this computer that is heard as it is made: half of what it is
/// asked for, then the rest, once it has been let go on. Until then it makes
/// nothing whole, a phrase to be kept for later included.
struct FakeStreamer {
    whole: FakeSynthesiser,
    /// The first half of everything may be made.
    begins: AtomicBool,
    /// And the rest of it.
    ends: AtomicBool,
    /// Which goes wrong, instead.
    breaks: AtomicBool,
}

impl FakeStreamer {
    fn new(asked: Arc<Mutex<Vec<String>>>, begins: bool, ends: bool) -> Arc<Self> {
        let whole = FakeSynthesiser { asked, fails: Arc::default() };
        Arc::new(Self {
            whole,
            begins: AtomicBool::new(begins),
            ends: AtomicBool::new(ends),
            breaks: AtomicBool::new(false),
        })
    }

    async fn wait_for(may: &AtomicBool) {
        while !may.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

impl Synthesiser for FakeStreamer {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
        self.whole.synthesise(text)
    }

    fn synthesise_in_pieces<'a>(
        &'a self,
        text: &'a str,
        hand_over: crate::speech::synth::HandOver<'a>,
    ) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(async move {
            let mut speech = self.whole.synthesise(text).await?;
            Self::wait_for(&self.begins).await;
            let rest = speech.samples.split_off(speech.samples.len() / 2);
            hand_over(speech);
            Self::wait_for(&self.ends).await;
            if self.breaks.load(Ordering::SeqCst) {
                return Err(CommandError::new(codes::INTERNAL, "the voice broke off"));
            }
            Ok(Speech { samples: rest, sample_rate: 1000 })
        })
    }

    fn in_pieces(&self) -> bool {
        true
    }

    fn made_here(&self) -> bool {
        true
    }
}

/// What a scripted turn does: sends its events, optionally waits to be
/// stopped or answered, then ends.
struct Script {
    events: Vec<AgentEvent>,
    /// Wait for a cancel or an answer before ending.
    hang: bool,
    /// Send `Finished` as it ends, as a real turn does unless it failed.
    finish: Option<&'static str>,
    /// End in this error.
    error: Option<&'static str>,
}

#[derive(Default)]
struct Record {
    scripts: Mutex<VecDeque<Script>>,
    prompts: Mutex<Vec<String>>,
    cancels: AtomicUsize,
    answers: Mutex<Vec<(String, ConfirmAnswer)>>,
    cuts: Mutex<Vec<(String, String)>>,
    running: AtomicBool,
    cancelled: AtomicBool,
    release: Notify,
    /// Whether each turn's words were heard with nothing of ours audible.
    clear: Mutex<Vec<bool>>,
    /// How sure the recogniser was of each turn's words, as the turn was
    /// told (`spoken_confidence`).
    confidence: Mutex<Vec<Option<f32>>>,
    /// What the next turn asks to have read aloud.
    read_aloud: Mutex<Vec<ReadAloud>>,
    /// What opening each gives, in turn: its pieces, or why not.
    reading: Mutex<VecDeque<CommandResult<Vec<Piece>>>>,
    /// What was opened to be read, and how many of its pieces were taken.
    opened: Mutex<Vec<ReadAloud>>,
    /// Every piece of what is read fails, as a model gone wrong does.
    fail_reading: Mutex<bool>,
    pulled: Arc<AtomicUsize>,
    /// How long a turn takes between one event and the next, as a model
    /// working through its tools does. None at all unless set.
    between: Mutex<Option<Duration>>,
    /// The next turn hands the microphone over to a dictation.
    dictate: AtomicBool,
    /// Everything the session asked to have typed, in order, including
    /// what could not be.
    typed: Mutex<Vec<String>>,
    /// Typing fails with this, as with nothing to type into.
    type_fails: Mutex<Option<String>>,
    /// How long typing a stretch takes, as a paste does.
    type_takes: Mutex<Option<Duration>>,
    /// What the decision model picks for a request, when it is asked.
    errand_choice: Mutex<Option<Errand>>,
    /// Every request put to the decision model: the words, what came
    /// before them, and how long the answer is expected to take.
    errand_requests: Mutex<Vec<(String, String, Duration)>>,
}

struct FakeAssistant(Arc<Record>);

impl VoiceAssistant for FakeAssistant {
    fn turn(
        &self,
        prompt: String,
        heard_clear: bool,
        _on_screen: Option<OnScreen>,
        sink: Sink,
    ) -> BoxFuture<'static, CommandResult<TurnOutcome>> {
        let record = self.0.clone();
        record.prompts.lock().unwrap().push(prompt);
        record.clear.lock().unwrap().push(heard_clear);
        // Where the real assistant reads it: in this call.
        record.confidence.lock().unwrap().push(spoken_confidence());
        let script = record.scripts.lock().unwrap().pop_front().unwrap_or(Script {
            events: Vec::new(),
            hang: false,
            finish: Some("unscripted"),
            error: None,
        });
        record.running.store(true, Ordering::SeqCst);
        record.cancelled.store(false, Ordering::SeqCst);
        // As the real turn reads it from the calls that ran.
        let ends = script.events.iter().any(
            |e| matches!(e, AgentEvent::ToolStarted { name, .. } if name == crate::voice::END_TOOL),
        );
        let read_aloud = std::mem::take(&mut *record.read_aloud.lock().unwrap());
        let dictate = record.dictate.swap(false, Ordering::SeqCst);
        let between = *record.between.lock().unwrap();
        Box::pin(async move {
            for (at, event) in script.events.into_iter().enumerate() {
                if let Some(between) = between.filter(|_| at > 0) {
                    tokio::time::sleep(between).await;
                }
                (sink)(event);
            }
            if script.hang {
                record.release.notified().await;
            }
            let stopped = record.cancelled.load(Ordering::SeqCst);
            record.running.store(false, Ordering::SeqCst);
            if let Some(id) = script.finish {
                (sink)(AgentEvent::Finished { message_id: id.to_string() });
            }
            match script.error {
                Some(message) => Err(CommandError::new(codes::AGENT, message)),
                None => Ok(TurnOutcome {
                    stopped,
                    ended_voice: ends && !stopped,
                    read_aloud: if stopped { Vec::new() } else { read_aloud },
                    dictate: dictate && !stopped,
                }),
            }
        })
    }

    fn cancel(&self) -> bool {
        if !self.0.running.load(Ordering::SeqCst) {
            return false;
        }
        self.0.cancels.fetch_add(1, Ordering::SeqCst);
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.0.release.notify_one();
        true
    }

    fn answer(&self, call_id: &str, answer: ConfirmAnswer) -> bool {
        self.0.answers.lock().unwrap().push((call_id.to_string(), answer));
        self.0.release.notify_one();
        true
    }

    fn keep_heard(
        &self,
        message_id: String,
        heard: String,
    ) -> BoxFuture<'static, CommandResult<()>> {
        self.0.cuts.lock().unwrap().push((message_id, heard));
        Box::pin(async { Ok(()) })
    }

    fn type_text(&self, text: String) -> BoxFuture<'static, Result<(), String>> {
        let record = self.0.clone();
        Box::pin(async move {
            let takes = *record.type_takes.lock().unwrap();
            if let Some(takes) = takes {
                tokio::time::sleep(takes).await;
            }
            record.typed.lock().unwrap().push(text);
            let fails = record.type_fails.lock().unwrap().clone();
            match fails {
                Some(message) => Err(message),
                None => Ok(()),
            }
        })
    }

    fn open_reading(&self, what: ReadAloud) -> BoxFuture<'static, CommandResult<PieceStream>> {
        self.0.opened.lock().unwrap().push(what);
        let reading = self.0.reading.lock().unwrap().pop_front().unwrap_or(Ok(Vec::new()));
        let pulled = self.0.pulled.clone();
        let fails = *self.0.fail_reading.lock().unwrap();
        Box::pin(async move {
            let pieces = reading?;
            if fails {
                let failure = CommandError::new(codes::QUICK, "the model went away");
                return Ok(futures::stream::iter([Err(failure)]).boxed());
            }
            let stream = futures::stream::iter(pieces).map(move |piece| {
                pulled.fetch_add(1, Ordering::SeqCst);
                Ok(piece)
            });
            Ok(stream.boxed())
        })
    }

    fn choose_errand(
        &self,
        request: String,
        recent: String,
        wait: Duration,
    ) -> BoxFuture<'static, Option<Errand>> {
        let record = self.0.clone();
        Box::pin(async move {
            record.errand_requests.lock().unwrap().push((request, recent, wait));
            *record.errand_choice.lock().unwrap()
        })
    }
}

// ---- the rig -----------------------------------------------------------

fn heard(words: &[&str]) -> Vec<HeardWords> {
    words.iter().map(|text| HeardWords { text: text.to_string(), confidence: None }).collect()
}

const FIRST: &str = "The weather today is sunny and quite warm in town.";

const SECOND: &str = "Tomorrow it will rain heavily for most of the afternoon.";

fn started(id: &str) -> AgentEvent {
    AgentEvent::Started { message_id: id.to_string() }
}

fn delta(text: &str) -> AgentEvent {
    AgentEvent::Delta { text: text.to_string() }
}

/// A reply that has said two whole sentences and begun a third, and is
/// still going until somebody stops it.
fn long_reply() -> Script {
    Script {
        events: vec![started("m1"), delta(&format!("{FIRST} {SECOND} And on the"))],
        hang: true,
        finish: Some("m1"),
        error: None,
    }
}

fn short_reply(id: &'static str, text: &str) -> Script {
    Script { events: vec![started(id), delta(text)], hang: false, finish: Some(id), error: None }
}

/// A reply that ends the conversation, as a model calling
/// [`crate::voice::END_TOOL`] and then saying goodbye does.
fn goodbye(id: &'static str, text: &str) -> Script {
    Script {
        events: vec![
            started(id),
            AgentEvent::ToolPreparing {
                call_id: "end".into(),
                name: crate::voice::END_TOOL.into(),
            },
            AgentEvent::ToolStarted {
                call_id: "end".into(),
                name: crate::voice::END_TOOL.into(),
                arguments: serde_json::json!({}),
            },
            delta(text),
        ],
        hang: false,
        finish: Some(id),
        error: None,
    }
}

fn confirmation(kind: &str, subject: &str) -> Script {
    confirmation_for("web_search", kind, subject)
}

fn confirmation_for(tool: &str, kind: &str, subject: &str) -> Script {
    Script {
        events: vec![
            started("m1"),
            AgentEvent::ConfirmationRequired {
                call_id: "c1".to_string(),
                name: tool.to_string(),
                subject: subject.to_string(),
                arguments: serde_json::json!({}),
                kind: kind.to_string(),
                site: None,
                can_park: false,
            },
        ],
        hang: true,
        finish: Some("m1"),
        error: None,
    }
}

struct Rig {
    link: VoiceLink,
    record: Arc<Record>,
    asked: Arc<Mutex<Vec<String>>>,
    modes: Arc<Mutex<Vec<DetectorMode>>>,
    voice_fails: Arc<AtomicBool>,
    seen: Vec<VoiceOutput>,
}

/// What most tests run with: nothing said before there is something to
/// say, and the working sound from the start, as before there were
/// fillers; never said to be slow or retrying. A tool phrase still comes,
/// once in a turn this quick: the work is taken to be slow ([`SLOW_WORK`]).
const QUIET: Pacing = Pacing {
    filler: Filler::Never,
    again_after: AGAIN_AFTER,
    first_wait: Duration::ZERO,
    expect: SLOW_WORK,
    slow_after: None,
    retry_grace: None,
};

/// Work slow enough that every tool has its words at once, as before
/// tools were timed.
const SLOW_WORK: Expect = Expect::Fixed {
    first_words: Duration::from_secs(2),
    step: Duration::from_secs(2),
    tool: Duration::from_secs(2),
};

/// Work quick enough that nothing is said for it unless it runs over.
const QUICK_WORK: Expect = Expect::Fixed {
    first_words: Duration::from_millis(100),
    step: Duration::from_millis(100),
    tool: Duration::from_millis(100),
};

impl Rig {
    /// A session whose assistant plays `scripts` in turn and whose
    /// microphone hears `heard` in turn.
    async fn start(scripts: Vec<Script>, heard: &[&str]) -> Rig {
        Self::start_paced(scripts, heard, QUIET).await
    }

    /// [`Rig::start`], saying things of its own on `pacing`.
    async fn start_paced(scripts: Vec<Script>, heard: &[&str], pacing: Pacing) -> Rig {
        Self::start_hearing(scripts, self::heard(heard), pacing).await
    }

    /// [`Rig::start_paced`], with a microphone that hears `heard` in turn,
    /// as sure of each as it says.
    async fn start_hearing(scripts: Vec<Script>, heard: Vec<HeardWords>, pacing: Pacing) -> Rig {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let voice_fails = Arc::new(AtomicBool::new(false));
        let voice = FakeSynthesiser { asked: asked.clone(), fails: voice_fails.clone() };
        let rig = Self::start_saying(scripts, heard, pacing, Arc::new(voice), asked).await;
        Rig { voice_fails, ..rig }
    }

    /// [`Rig::start_hearing`], speaking with `voice`, which writes down in
    /// `asked` what it is asked to say.
    async fn start_saying(
        scripts: Vec<Script>,
        heard: Vec<HeardWords>,
        pacing: Pacing,
        voice: Arc<dyn Synthesiser>,
        asked: Arc<Mutex<Vec<String>>>,
    ) -> Rig {
        let record = Arc::new(Record::default());
        record.scripts.lock().unwrap().extend(scripts);
        let modes = Arc::new(Mutex::new(Vec::new()));
        let live = LiveTranscription::start(
            Box::new(FakeDetector { modes: modes.clone() }),
            Arc::new(FakeHearing(Mutex::new(heard.into()))),
        );
        let link = spawn_with(
            VoiceParts {
                live,
                synthesiser: voice,
                assistant: Arc::new(FakeAssistant(record.clone())),
                needs_a_click: confirm::NEEDS_A_CLICK,
            },
            pacing,
        );
        let voice_fails = Arc::default();
        let mut rig = Rig { link, record, asked, modes, voice_fails, seen: Vec::new() };
        rig.until("the first state", |o| is_state(o, VoiceState::Listening)).await;
        rig
    }

    fn send(&self, input: VoiceInput) {
        self.link.input.send(input).expect("the session is listening");
    }

    /// Somebody starts talking.
    fn begin(&self) {
        self.send(VoiceInput::Audio(vec![1]));
    }

    /// ... and stops.
    fn end(&self) {
        self.send(VoiceInput::Audio(vec![2]));
    }

    /// ... or stops for a moment, and may go on.
    fn pause(&self) {
        self.send(VoiceInput::Audio(vec![3]));
    }

    /// ... or stops for a moment, as if that were all.
    fn pause_as_if_done(&self) {
        self.send(VoiceInput::Audio(vec![4]));
    }

    fn talk(&self) {
        self.begin();
        self.end();
    }

    async fn next(&mut self) -> Option<VoiceOutput> {
        tokio::time::timeout(Duration::from_secs(5), self.link.output.recv())
            .await
            .expect("timed out waiting for the session")
    }

    /// Read outputs, keeping them, until `hit`. Its index in `seen`.
    async fn until(&mut self, what: &str, hit: impl Fn(&VoiceOutput) -> bool) -> usize {
        loop {
            let output =
                self.next().await.unwrap_or_else(|| panic!("the session ended waiting for {what}"));
            let found = hit(&output);
            self.seen.push(output);
            if found {
                return self.seen.len() - 1;
            }
        }
    }

    /// The id of the next sentence played.
    async fn next_play(&mut self) -> u64 {
        let at = self.until("a sentence to play", |o| matches!(o, VoiceOutput::Play { .. })).await;
        match &self.seen[at] {
            VoiceOutput::Play { utterance, .. } => *utterance,
            _ => unreachable!(),
        }
    }

    /// Report everything played until the session is listening again.
    async fn play_out(&mut self) {
        loop {
            let output = self.next().await.expect("the session ended");
            let (play, done) = match &output {
                VoiceOutput::Play { utterance, more: false, .. } => (Some(*utterance), false),
                other => (None, is_state(other, VoiceState::Listening)),
            };
            self.seen.push(output);
            if let Some(utterance) = play {
                self.send(VoiceInput::Played { utterance });
            }
            if done {
                return;
            }
        }
    }

    /// Keep whatever the session has put out already, without waiting for
    /// more.
    fn drain(&mut self) {
        while let Ok(output) = self.link.output.try_recv() {
            self.seen.push(output);
        }
    }

    fn states(&self) -> Vec<VoiceState> {
        self.seen
            .iter()
            .filter_map(|o| match o {
                VoiceOutput::Event(VoiceEvent::State { state }) => Some(*state),
                _ => None,
            })
            .collect()
    }

    fn events(&self) -> Vec<&VoiceEvent> {
        self.seen
            .iter()
            .filter_map(|o| match o {
                VoiceOutput::Event(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    fn heard_texts(&self) -> Vec<String> {
        self.events()
            .into_iter()
            .filter_map(|e| match e {
                VoiceEvent::Heard { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn count(&self, what: impl Fn(&VoiceOutput) -> bool) -> usize {
        self.seen.iter().filter(|o| what(o)).count()
    }

    fn said(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn answers(&self) -> Vec<(String, ConfirmAnswer)> {
        self.record.answers.lock().unwrap().clone()
    }
}

fn is_state(output: &VoiceOutput, want: VoiceState) -> bool {
    matches!(output, VoiceOutput::Event(VoiceEvent::State { state }) if *state == want)
}

fn in_order(states: &[VoiceState], want: &[VoiceState]) -> bool {
    let mut wanted = want.iter();
    let mut next = wanted.next();
    for state in states {
        if Some(state) == next {
            next = wanted.next();
        }
    }
    next.is_none()
}

async fn eventually(what: &str, check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never became true: {what}");
}

const BUILD: &str = "Your build finished and all of its checks passed.";

/// How many sentences the session has handed the transport to play.
fn plays(rig: &Rig) -> usize {
    rig.count(|o| matches!(o, VoiceOutput::Play { .. }))
}

fn preparing(call_id: &str, tool: &str) -> AgentEvent {
    AgentEvent::ToolPreparing { call_id: call_id.into(), name: tool.into() }
}

/// What was played, by the text it was made from: every sentence the voice
/// made, less what was only rehearsed and never handed over.
fn played_count(rig: &Rig) -> usize {
    rig.count(|o| matches!(o, VoiceOutput::Play { .. }))
}

/// Read everything until the session has ended, once told to stop.
async fn stop_and_drain(rig: &mut Rig) {
    rig.send(VoiceInput::Stop);
    while let Some(output) = rig.next().await {
        rig.seen.push(output);
    }
}

fn piece(text: &str, part: u32) -> Piece {
    Piece { text: text.to_string(), part }
}

/// Whether the session has said one of the words it keeps for `errand`.
fn said_for(rig: &Rig, errand: Errand) -> bool {
    rig.said().iter().any(|said| errand.phrases().contains(&said.as_str()))
}
