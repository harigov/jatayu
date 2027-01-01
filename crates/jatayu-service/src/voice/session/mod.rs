//! One conversation being talked.
//!
//! A single Tokio task owns all the state, and every loop of it is "wake,
//! handle, tell the interface what changed". Anything that can take time runs
//! elsewhere: listening and transcription are a
//! [`LiveTranscription`](crate::speech::live), whose events the loop reads,
//! synthesis is a [`Narrator`], and the assistant's turn is a task of its own,
//! reporting back on an internal channel. This module is a user of
//! [`crate::speech`], not part of it: what is particular to a conversation --
//! when to pause, what counts as an echo, what a spoken yes means -- lives here.
//! Nothing the loop awaits can keep it from hearing [`VoiceInput::Stop`] --
//! except two short things on purpose, rewriting a stored reply
//! ([`Session::cut_reply`]) and, while stopping, waiting for the cancelled turn
//! to put its last words down. Both are bounded by a timeout.
//!
//! The specification is `docs/plans/voice.md`, "The session"; the comments
//! here say why, not what, and number the items they implement.
//!
//! # What the person heard
//!
//! Interrupting the assistant has to leave its stored reply saying what was
//! actually heard, or the model goes on believing it said things the person
//! never got to. So every sentence is tracked from the moment it is cut out of
//! the stream to the moment the transport reports it played (the [`Narrator`]
//! hands back what played, tagged with its [`Kind`]), and only the playing of
//! one counts. Anything the session says itself -- a tool phrase, a
//! confirmation question, an apology -- is spoken but is not the reply and is
//! left out of what is kept, though it does go into the rolling record of
//! everything said that the echo check reads.
//!
//! # Updates from background work
//!
//! A watch or a project has news, and the person is in a voice session that
//! may have been open for hours. [`VoiceInput::Update`] hands it over, and the
//! session queues it ([`Session::updates`]) rather than saying it: it is said
//! only at a gap ([`Session::at_a_gap`]) -- nobody talking or being
//! understood, no turn running, nothing waiting on them, nothing being read
//! or played -- and then a beat after the last thing played, so that the
//! person who answers a reply a moment after it ends is not talked over.
//! Everything waiting is said together, as the session's own speech, led by
//! "An update:" (past a few, the rest are counted: "And 2 more."). Muting does
//! not hold it: the session's own speech goes on while muted. If they talk
//! over it, it is cut like any speech and not said again: it is in the thread.
//!
//! # What is not a turn
//!
//! Not everything heard begins one. The words are looked at first
//! ([`Session::on_words`]): nothing but fillers is nothing; a word or two of
//! what was said a moment ago, or a murmur over a reply that is playing, is
//! the room and the listener, and the reply goes on; a plain goodbye ("that's
//! all", "I don't have anything else") ends the conversation without asking a
//! model ([`Session::close_by_voice`]); and once a conversation is ending,
//! thanks and goodbyes said back to it do not take the ending back. Only real
//! words do.
//!
//! # Dictation
//!
//! A turn whose outcome says so ([`TurnOutcome::dictate`]) hands the
//! microphone over: for as long as it lasts, no turn begins, and each thing
//! said is typed where the person was typing, one stretch after another and
//! in order ([`Dictation`]), until they say they are done. The session says
//! what it is doing to the interface ([`VoiceEvent::Dictation`],
//! [`VoiceEvent::Typed`]) and nothing to the person, until it ends.

mod asking;
mod dictation;
mod filler;
mod hearing;
mod pacing;
mod playback;
mod reading;
mod stages;
mod turn;
mod updates;

pub(crate) use turn::spoken_confidence;

use self::asking::Confirm;
use self::dictation::Dictation;
use self::pacing::{Filler, Pacing};
use self::reading::Reading;
use self::stages::Heard;
use self::turn::TurnState;
use super::phrases::{self as text, Errand, Phrasebook};
use super::rehearse::Rehearsed;
use super::{
    TurnOutcome, VoiceAssistant, VoiceEvent, VoiceInput, VoiceLink, VoiceOutput, VoiceParts,
    VoiceState,
};
use crate::agent::AgentEvent;
use crate::error::CommandResult;
use crate::listen::ReadAloud;
use crate::speech::detect::{DetectorMode, JUDGED_PAUSE_SECONDS};
use crate::speech::listen::{Piece, PieceStream};
use crate::speech::live::{LiveControl, LiveEvent, LiveTranscription};
use crate::speech::narrate::{Narrator, Synthesised};
use crate::speech::pcm;
use crate::speech::script::Shown;
use crate::speech::synth::Synthesiser;
use crate::speech::text::sentences;
use jatayu_assistant::onscreen::OnScreen;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;

/// How many clips -- a sentence, or several said together -- may be
/// synthesised or queued with the transport at once. One is playing and one
/// is ready behind it, so there is never a gap, and a long reply is not all
/// synthesised before the person has had the chance to say stop.
const MAX_AHEAD: usize = 2;

/// How long stopping waits for a cancelled turn to finish writing down what it
/// had said, so the reply is not rewritten underneath it.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// How long after the last thing played what is heard may still be it. Played
/// means handed to the device, so the end of a sentence can still be in the
/// room, and on its way back through the microphone, after that.
const ECHO_TAIL: Duration = Duration::from_millis(1500);

/// How long after a goodbye has played before the session ends on it.
/// "Played" means handed to the device, or on a call sent, so the last word
/// can still be in the speaker's buffer or the phone's, and ending at once --
/// closing the device, hanging up -- cut it off.
const GOODBYE_TAIL: Duration = Duration::from_millis(1500);

/// Said when what somebody said could not be made out -- the recogniser
/// failed, or took too long -- so they know to say it again rather than wait
/// for an answer that is not coming.
const MISHEARD: &str = "Sorry, I didn't catch that.";

/// How long after [`MISHEARD`] it may be said again: a recogniser that has
/// gone wrong fails every utterance, and saying so once is enough.
const MISHEARD_EVERY: Duration = Duration::from_secs(30);

/// Start a session on the current Tokio runtime.
///
/// Everything it needs is already built: loading models is
/// [`Service::voice_open`](crate::service::Service)'s job, so a session starts
/// listening at once.
pub fn spawn(parts: VoiceParts) -> VoiceLink {
    spawn_with(parts, Pacing::default())
}

fn spawn_with(parts: VoiceParts, pacing: Pacing) -> VoiceLink {
    let (input, input_rx) = unbounded_channel();
    let (out, output) = unbounded_channel();
    let (tx, internal) = unbounded_channel();
    let LiveTranscription { control, events } = parts.live;
    // Each finished synthesis comes back through the loop, so the narrator is
    // only ever touched from it.
    let finished = tx.clone();
    let voice = Rehearsed::new(parts.synthesiser);
    // The reply's sentences are said together, and so are those of something
    // read aloud; a phrase of the session's own or a question never is: a
    // phrase was rehearsed alone, and a question is waited on by its id.
    let narrator = Narrator::new(
        voice.clone(),
        MAX_AHEAD,
        Arc::new(move |done| {
            let _ = finished.send(Internal::Synthesised(done));
        }),
    )
    .joining(|a, b| a == b && matches!(a, Kind::Reply | Kind::Reading))
    .waiting(pacing.first_wait)
    .in_pieces();
    let mut phrasebook = Phrasebook::default();
    // Every phrase there is, ready before it is wanted, from a voice on this
    // computer: it costs a minute of what it would otherwise do nothing with.
    // From any other, the next for each kind of work: what is asked of it is
    // paid for.
    let to_rehearse = match pacing.filler {
        Filler::Never => Vec::new(),
        #[cfg(test)]
        Filler::After(_) => vec![phrasebook.peek(Errand::Thinking)],
        Filler::Expected => {
            let (mut phrases, first_round) = phrasebook.in_rounds();
            if !voice.made_here() {
                phrases.truncate(first_round);
            }
            phrases.splice(first_round..first_round, [turn::SORRY, MISHEARD]);
            phrases
        }
    };
    let session = Session {
        assistant: parts.assistant,
        needs_a_click: parts.needs_a_click,
        narrator,
        out,
        tx,
        internal,
        control,
        state: VoiceState::Starting,
        muted: false,
        interrupted: false,
        stopping: false,
        screen: None,
        mode: DetectorMode::Open,
        speaking: false,
        talking: None,
        utterances: HashMap::new(),
        fed: 0,
        understanding: 0,
        paused: false,
        said: VecDeque::new(),
        last_played: None,
        next_turn: 1,
        turn: None,
        shown: HashMap::new(),
        pending_prompt: None,
        confirm: None,
        ending: false,
        goodbye_at: None,
        updates: VecDeque::new(),
        update_at: None,
        working: false,
        reading: None,
        to_read: VecDeque::new(),
        next_reading: 1,
        dictation: None,
        next_dictation: 1,
        voice,
        phrasebook,
        to_rehearse,
        pacing,
        working_since: None,
        recent_prompts: VecDeque::new(),
        misheard_at: None,
        trouble_at: None,
        tones: 0,
    };
    tokio::spawn(run(session, input_rx, events));
    VoiceLink { input, output }
}

/// What the tasks the session starts report back.
enum Internal {
    /// One sentence, synthesised, to be handed back to the narrator.
    Synthesised(Synthesised),
    /// Something from a turn, through its [`Sink`].
    Agent { turn: u64, event: AgentEvent },
    /// A turn is over. Always the last thing it sends.
    TurnDone { turn: u64, result: CommandResult<TurnOutcome> },
    /// The text of what a turn asked to have read aloud, ready to be read --
    /// or why it cannot be.
    ReadingOpened { reading: u64, result: CommandResult<PieceStream> },
    /// The next piece of that text, as asked for; `None` when there is no
    /// more.
    ReadingPiece { reading: u64, piece: Option<CommandResult<Piece>> },
    /// A stretch of a dictation has been typed, or could not be.
    Typed { dictation: u64, text: String, result: Result<(), String> },
    /// The decision model picked the kind of work a turn most likely needs,
    /// for the few words said while it waits.
    PhraseChosen { turn: u64, errand: Option<Errand> },
}

/// What was true when somebody began talking, which is when it has to be
/// decided: by the time the words are known, everything has moved on.
#[derive(Debug, Clone, Copy, Default)]
struct Utterance {
    /// Which spoken question had finished playing before they started, so that
    /// what they say may be its answer, and only its. One that began earlier
    /// might be the question coming back through the speakers, or somebody
    /// talking over it, and a later question was never put to them.
    answers: Option<u64>,
    /// Something was audible when they started, so it may be an echo.
    over_audio: bool,
    /// Something of the session's own was actually being played when they
    /// started -- not merely the end of it still in the air -- so a murmur
    /// from them is a listener's, and not the start of something to say.
    over_playing: bool,
    /// How long they had been quiet when it was over, and then how long its
    /// words took: for the log.
    heard: Heard,
    /// When it was over.
    ended: Option<Instant>,
}

/// What somebody said that begins a turn.
#[derive(Debug, Clone)]
struct Said {
    text: String,
    /// Nothing of the session's own was audible when they began: these are
    /// their words, not an echo the check missed, and may approve what they
    /// ask for (see [`VoiceAssistant::turn`]).
    clear: bool,
    /// How sure the recogniser was of `text`, when it says
    /// ([`LiveEvent::Transcribed`]): handed to the turn as
    /// [`spoken_confidence`]. Approves and refuses nothing here. `None` for
    /// words heard before the session opened, which come with no figure.
    confidence: Option<f32>,
    /// How long it took to know them, for the log.
    heard: Heard,
}

/// What a sentence is, which decides whether it is part of the reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The model's own words.
    Reply,
    /// The session's: a tool phrase, an apology, a request for a click.
    Own,
    /// A confirmation question, asked aloud.
    Question,
    /// Something being read aloud in full (`read_aloud`): said after the
    /// reply, and not part of it.
    Reading,
}

/// Which part of a conversation something went wrong in, for the log.
#[derive(Debug, Clone, Copy)]
enum Part {
    /// Making what was heard into words.
    Hearing,
    /// The assistant's turn.
    Turn,
    /// Making speech.
    Speaking,
    /// Reading something aloud.
    Reading,
    /// Putting the stored reply right after it was talked over.
    Keeping,
    /// Typing what was dictated.
    Typing,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Part::Hearing => "the recognizer",
            Part::Turn => "the turn",
            Part::Speaking => "the voice",
            Part::Reading => "reading aloud",
            Part::Keeping => "keeping what was heard",
            Part::Typing => "typing",
        }
    }
}

/// What a turn's timing measures ([`super::timing`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Timed {
    /// From its start to the first thing it gives the voice, or a tool.
    FirstWords,
    /// From its tools finishing to its next words or call.
    Step,
}

/// Why the loop woke.
enum Wake {
    Input(Option<VoiceInput>),
    Internal(Option<Internal>),
    Live(Option<LiveEvent>),
    OutputGone,
    /// [`Session::goodbye_at`] came.
    Goodbye,
    /// [`Session::update_at`] came.
    Update,
    /// [`Session::phrase_at`] came.
    Phrase,
    /// [`Session::working_at`] came: the working sound may begin.
    Working,
    /// The narrator's first clip has waited long enough for a second
    /// sentence, or what the transport was given is overdue.
    Narrate,
}

struct Session {
    assistant: Arc<dyn VoiceAssistant>,
    /// What is said when only a click can answer: see [`VoiceParts`].
    needs_a_click: &'static str,
    /// Turns sentences into audio in order, a limited way ahead of playback,
    /// and remembers which of them the transport has yet to play. A sentence's
    /// [`Kind`] is the tag it carries.
    narrator: Narrator<Kind>,
    out: UnboundedSender<VoiceOutput>,
    /// What the tasks it starts report on.
    tx: UnboundedSender<Internal>,
    internal: UnboundedReceiver<Internal>,
    /// Feeds the detector and sets how much it takes. The detector's thread
    /// ends when this and its clones are dropped.
    control: LiveControl,

    state: VoiceState,
    muted: bool,
    /// The microphone is taken ([`VoiceInput::Interrupted`]): nothing is
    /// listened to, and playback is held.
    interrupted: bool,
    /// The end has begun, and nothing new may start.
    stopping: bool,
    screen: Option<OnScreen>,
    mode: DetectorMode,

    /// Somebody is talking: between `Started` and `Ended`.
    speaking: bool,
    /// Who, while they are.
    talking: Option<u64>,
    /// What was true when each utterance began, until its words arrive. An
    /// utterance that is not here when its words do was dropped on purpose
    /// (it was said while muted) and is not listened to.
    utterances: HashMap<u64, Utterance>,
    /// How much audio has been listened to, in samples: the clock what was
    /// heard is timed by ([`LiveEvent::Ended`]).
    fed: u64,
    /// Utterances being transcribed.
    understanding: usize,
    /// Playback is held because they may be talking over it.
    paused: bool,

    /// Everything said lately, for the echo check.
    said: VecDeque<(Instant, String)>,
    /// When something last finished playing.
    last_played: Option<Instant>,

    next_turn: u64,
    turn: Option<TurnState>,
    /// The reply on screen, as it streams: what the model writes, without
    /// the marks that say how a word is said (see [`script`](crate::speech::script)). One per turn
    /// by id, since the screen is sent every turn's events, a late one from
    /// a turn that is no longer the session's included; let go when the turn
    /// finishes or fails.
    shown: HashMap<u64, Shown>,
    /// What was said over the reply while its turn was ending: the one
    /// prompt held for when it has. Later words replace it.
    pending_prompt: Option<Said>,
    confirm: Option<Confirm>,
    /// The last turn ended the conversation ([`super::END_TOOL`]): the session
    /// ends once its goodbye has been heard, unless the person says something
    /// first, which begins a turn and takes it back.
    ending: bool,
    /// When the goodbye will have been heard and the session ends: set once
    /// it has played, and taken back if anything happens in the meantime.
    goodbye_at: Option<Instant>,
    /// Updates from background work, waiting for a gap in which to be said,
    /// oldest first. See the module docs.
    updates: VecDeque<String>,
    /// When the gap they are waiting for will have had its beat of silence:
    /// the first moment they may be said, set while that is all that holds
    /// them back, and taken back if anything happens in the meantime.
    update_at: Option<Instant>,
    /// The transport has been asked to play the sound of working.
    working: bool,
    /// What a turn asked to have read aloud, while it is being read.
    reading: Option<Reading>,
    /// What else the turn asked to have read, after it, in order.
    to_read: VecDeque<ReadAloud>,
    next_reading: u64,
    /// What is said is being typed. See [`Dictation`].
    dictation: Option<Dictation>,
    next_dictation: u64,
    /// The voice the narrator speaks with, which keeps the phrases rehearsed
    /// for it -- see [`super::rehearse`].
    voice: Arc<Rehearsed>,
    /// Deals the few words said while the assistant works.
    phrasebook: Phrasebook,
    /// Phrases to rehearse once the session is only listening, when making
    /// them takes nothing from a reply.
    to_rehearse: Vec<&'static str>,
    pacing: Pacing,
    /// When the current stretch of working silence began, while nothing of
    /// the session's is playing: the wait the working sound is timed from.
    working_since: Option<Instant>,
    /// What the person said in the last few turns, oldest first, for the
    /// decision model that picks a phrase kind.
    recent_prompts: VecDeque<String>,
    /// When [`MISHEARD`] was last said.
    misheard_at: Option<Instant>,
    /// When the trouble tone last sounded.
    trouble_at: Option<Instant>,
    /// How many trouble tones have been played: each is played as an
    /// utterance of its own, numbered down from the top so that it is never
    /// taken for one of the narrator's ([`TONE_IDS`](playback::TONE_IDS)).
    tones: u64,
}

async fn run(
    mut s: Session,
    mut input: UnboundedReceiver<VoiceInput>,
    mut live: UnboundedReceiver<LiveEvent>,
) {
    // Kept apart from `s` so that the branch waiting on it borrows nothing
    // the handlers need.
    let gone = s.out.clone();
    s.sync();
    let error = loop {
        let goodbye_at = s.goodbye_at;
        let update_at = s.update_at;
        let phrase_at = s.phrase_at();
        let working_at = s.working_at();
        let narrate_at = s.narrator.wake_at();
        let wake = tokio::select! {
            // Stop is read before anything else, and what was heard last: it
            // is of no use until what is already known is settled.
            biased;
            message = input.recv() => Wake::Input(message),
            message = s.internal.recv() => Wake::Internal(message),
            event = live.recv() => Wake::Live(event),
            () = gone.closed() => Wake::OutputGone,
            () = wait_until(goodbye_at) => Wake::Goodbye,
            () = wait_until(update_at) => Wake::Update,
            () = wait_until(phrase_at) => Wake::Phrase,
            () = wait_until(working_at) => Wake::Working,
            () = wait_until(narrate_at) => Wake::Narrate,
        };
        match wake {
            // 9. A closed input is a Stop, and so is a transport that has
            // stopped listening to us.
            Wake::Input(None | Some(VoiceInput::Stop))
            | Wake::OutputGone
            | Wake::Internal(None) => {
                break None;
            }
            Wake::Input(Some(message)) => s.on_input(message).await,
            Wake::Internal(Some(message)) => s.on_internal(message).await,
            Wake::Live(Some(event)) => s.on_live(event).await,
            Wake::Live(None) => {
                break Some("Listening for speech stopped working.".to_string());
            }
            // 10. The assistant said goodbye, and it has been heard.
            Wake::Goodbye => break None,
            // The beat after the last thing played is over: settled below,
            // like everything else.
            Wake::Update => {}
            // 6. A moment for a few words while the turn works -- or for
            // the working sound, which held off for them, to begin.
            Wake::Phrase => s.phrase_due(),
            // 12. A short wait has run over: the working sound may begin.
            Wake::Working => {}
            // A clip waited long enough for more to be said with it -- or
            // the transport never said it played what it was given, and it
            // is taken as played rather than waited on for ever.
            Wake::Narrate => {
                let played = s.narrator.wake();
                s.heard_played(played);
            }
        }
        // 13. News from background work, said now if this is a gap in which to
        // say it. Before `sync`, which tells the interface what it started.
        s.settle_updates();
        s.sync();
        // 10. Once the goodbye has played, the end -- after a moment for its
        // last word to leave the speaker, and not if anything happens first.
        if s.said_goodbye() {
            s.goodbye_at.get_or_insert_with(|| Instant::now() + GOODBYE_TAIL);
        } else {
            s.goodbye_at = None;
        }
    };
    s.stop(error).await;
}

/// Wait until `at`, or for ever when there is nothing to wait for.
async fn wait_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

impl Session {
    // ---- telling the transport ------------------------------------------

    fn send(&self, output: VoiceOutput) {
        // A transport that has gone is noticed by the loop, which is waiting
        // on `closed`.
        let _ = self.out.send(output);
    }

    fn emit(&self, event: VoiceEvent) {
        self.send(VoiceOutput::Event(event));
    }

    /// Told to the interface, and written to the log too: on screen it is one
    /// line that goes as soon as the person speaks again. The log says which
    /// `part` of the conversation it came from -- the same words from a voice
    /// and a recogniser that both talk to a provider cannot be told apart.
    fn trouble(&self, part: Part, message: impl Into<String>) {
        let message = message.into();
        tracing::warn!("voice ({}): {message}", part.name());
        self.emit(VoiceEvent::Trouble { message });
    }

    /// Tell the detector how much it takes, and the interface what the
    /// session is doing -- each only when it has changed.
    fn sync(&mut self) {
        let state = self.derive_state();
        // 12. The sound of working: while the assistant is working out what
        // to say and has nothing to play yet -- its words still being made
        // into a voice count -- and never while the person talks, while
        // anything is playing or held, or while it waits on them. Nor while a
        // turn that has said nothing waits for the moment its first few words
        // are due (6): those come first, and the sound is for a wait that goes
        // on after them -- and a reply whose words arrive in the meantime
        // needed neither. Nor for a short wait: a gap of a second is left in
        // silence, and the pulse begins only for a wait expected to be long or
        // one that has run on ([`pulse_delay`](pacing::pulse_delay)). Told before the
        // state, so a transport never hears it over the person. Nor while dictating
        // (17): what they say is being typed, which takes no time worth filling, and
        // there is no turn to wait for.
        let silent = self.working_eligible(state);
        if silent {
            self.working_since.get_or_insert_with(Instant::now);
        } else {
            self.working_since = None;
        }
        let working = silent
            && !self.holding_the_working_sound()
            && self.pulse_after().is_some_and(|at| at <= Instant::now());
        self.set_working(working);
        // Phrases are rehearsed while only listening: making one alongside a
        // reply could hold up a sentence of it on a voice on this computer,
        // and so could one begun just before they spoke.
        if state == VoiceState::Listening && !self.stopping {
            for phrase in self.to_rehearse.drain(..) {
                self.voice.want(phrase);
            }
            self.voice.go();
        } else if self.voice.made_here() {
            self.voice.rest();
        }
        let held = self.paused || self.interrupted;
        if let Some(t) = self.turn.as_mut() {
            t.stages.holding(held);
        }
        // Not guarded for the sound of working: most of it is silence, a
        // speaker may not be playing it at all, and a short "stop" said while
        // a slow tool runs must be heard. A soft tone is not speech to the
        // detector, and echo cancellation hears it as it hears the voice.
        let mode =
            if self.audio_outstanding() { DetectorMode::Guarded } else { DetectorMode::Open };
        if mode != self.mode {
            self.mode = mode;
            self.control.set_mode(mode);
        }
        if state != self.state {
            self.state = state;
            self.emit(VoiceEvent::State { state });
        }
    }

    fn set_working(&mut self, working: bool) {
        if working != self.working {
            self.working = working;
            self.send(VoiceOutput::Working(working));
        }
    }

    fn derive_state(&self) -> VoiceState {
        // Something being read aloud that has nothing ready to play is being
        // worked on, as a turn is.
        let waiting_on_turn = self.turn.as_ref().is_some_and(|t| !t.done)
            || self.reading.is_some()
            || !self.to_read.is_empty();
        if self.interrupted {
            VoiceState::Interrupted
        } else if self.speaking {
            VoiceState::Hearing
        } else if self.understanding > 0 {
            VoiceState::Understanding
        } else if self.confirm.as_ref().is_some_and(|c| !c.voice) {
            VoiceState::WaitingForClick
        } else if self.asking() {
            VoiceState::Asking
        } else if self.audio_outstanding() {
            VoiceState::Speaking
        } else if waiting_on_turn {
            VoiceState::Thinking
        } else {
            VoiceState::Listening
        }
    }

    // ---- what the transport tells us -------------------------------------

    async fn on_input(&mut self, input: VoiceInput) {
        match input {
            VoiceInput::Audio(samples) => {
                if !self.muted && !self.interrupted {
                    self.fed += samples.len() as u64;
                    self.control.feed(samples);
                }
            }
            VoiceInput::Played { utterance } => self.on_played(utterance),
            VoiceInput::Muted(muted) => {
                self.muted = muted;
                if muted {
                    // Whatever was half heard is forgotten, and what is being
                    // said goes on: held playback is let go.
                    self.control.reset();
                    self.fed = 0;
                    self.speaking = false;
                    if let Some(id) = self.talking.take() {
                        self.utterances.remove(&id);
                    }
                    self.resume_if_paused();
                }
            }
            // 18. Taken, whatever was half heard is forgotten, as when muted,
            // and what is being said is held where it is rather than played
            // to nobody: a hold of its own, which no answer to what was heard
            // lets go of. Back, it plays on from there.
            VoiceInput::Interrupted(taken) => {
                if taken == self.interrupted || self.stopping {
                    return;
                }
                self.interrupted = taken;
                if taken {
                    self.control.reset();
                    self.fed = 0;
                    self.speaking = false;
                    if let Some(id) = self.talking.take() {
                        self.utterances.remove(&id);
                    }
                    self.paused = false;
                    self.narrator.pause();
                    self.send(VoiceOutput::Pause);
                } else {
                    self.narrator.resume();
                    self.send(VoiceOutput::Resume);
                }
            }
            VoiceInput::Screen(screen) => self.screen = screen.map(|s| *s),
            VoiceInput::Say(text) => {
                if !self.stopping {
                    for sentence in sentences(&text) {
                        self.say(sentence);
                    }
                }
            }
            // 13. Never said at once: queued for the next gap, which the loop
            // looks for after every wake. None is dropped while it waits.
            VoiceInput::Update(text) => {
                if !self.stopping && !text.trim().is_empty() {
                    self.updates.push_back(text);
                }
            }
            // 2. Heard before there was a session, by the wake word's
            // listener, with nothing of ours playing: their own words.
            VoiceInput::Spoken(text) => {
                let text = text.trim().to_string();
                let busy = self.turn.as_ref().is_some_and(|t| !t.done) || self.audio_outstanding();
                if self.stopping || text.is_empty() {
                    return;
                }
                // 17. Dictated, if that is what is going on: it is no turn.
                if self.dictating() {
                    self.on_dictation(text).await;
                } else if !busy {
                    // 16. What came after the name is looked at as anything
                    // said is: a filler ("Jimmy, um") is nothing, and a plain
                    // goodbye ("Jimmy, bye") is not put to the model.
                    if text::is_filler(&text) {
                        return;
                    }
                    if text::is_closing(&text) {
                        self.close_by_voice().await;
                        return;
                    }
                    let heard = Heard::default();
                    self.start_turn(Said { text, clear: true, confidence: None, heard });
                }
            }
            // 14. The listening sound: asked for once, and over nothing else.
            // Nothing is made of the moment after it. It has no words, so
            // there is nothing for an echo check to match, and what is said
            // straight after it is what the person says once they hear that
            // the session is listening: their own, and clear to approve what
            // they ask for ("type I'm running late").
            VoiceInput::Chime => {
                if !self.stopping && !self.ending {
                    self.send(VoiceOutput::Chime);
                }
            }
            // Handled by the loop, which must not leave it to us.
            VoiceInput::Stop => {}
        }
    }

    /// (1) Listening, and what was heard.
    async fn on_live(&mut self, event: LiveEvent) {
        match event {
            LiveEvent::Started { utterance } => {
                // Nobody we can hear: muted, or the microphone is taken (18)
                // and what began before it was is still in the detector.
                if self.muted || self.interrupted {
                    return;
                }
                self.speaking = true;
                self.talking = Some(utterance);
                self.utterances.insert(
                    utterance,
                    Utterance {
                        answers: self.answerable_question(),
                        over_audio: self.audio_outstanding() || self.tail_in_the_air(),
                        over_playing: self.audio_outstanding(),
                        ..Utterance::default()
                    },
                );
                // 4. They may be talking over it: hold it where it is until
                // the words say whether they are.
                if self.audio_outstanding() && !self.paused {
                    self.paused = true;
                    self.narrator.pause();
                    self.send(VoiceOutput::Pause);
                }
            }
            // Whole turns are answered, never half of one: what a pause has
            // the words of may still go on.
            LiveEvent::Hearing { utterance, text, finished } => {
                self.on_words_so_far(utterance, &text, finished);
            }
            LiveEvent::Ended { utterance, end_ms, .. } => {
                if self.muted || self.interrupted {
                    self.utterances.remove(&utterance);
                    return;
                }
                self.speaking = false;
                self.talking = None;
                self.understanding += 1;
                // Started while muted, and unmuted since: nothing is known
                // of it.
                let facts = self.utterances.entry(utterance).or_default();
                facts.ended = Some(Instant::now());
                // Its end is the pause that was heard after their last word;
                // the rest of the quiet is what has been listened to since.
                let since = pcm::duration_ms(self.fed as usize).saturating_sub(end_ms);
                facts.heard.quiet = Some(
                    Duration::from_millis(since) + Duration::from_secs_f32(JUDGED_PAUSE_SECONDS),
                );
            }
            LiveEvent::Transcribed { utterance, result, confidence, .. } => {
                // Dropped when it ended, so it is neither counted nor heard.
                let Some(mut facts) = self.utterances.remove(&utterance) else { return };
                facts.heard.words = facts.ended.map(|at| at.elapsed());
                self.understanding = self.understanding.saturating_sub(1);
                if self.stopping {
                    return;
                }
                match result {
                    // 8. Carry on -- and say so, or they wait for an answer to
                    // words that were never made out. Not for what began over
                    // something of ours or just after it, likelier the room
                    // than them; not while they dictate, when the voice says
                    // nothing, or once it has said goodbye; not over a turn
                    // at work, whose answer is coming, unless it is asking
                    // them something; and not every time a recogniser that
                    // has broken fails.
                    Err(e) => {
                        self.trouble(Part::Hearing, e.message);
                        self.resume_if_paused();
                        if !facts.over_audio
                            && !self.dictating()
                            && !self.ending
                            && (self.working_turn().is_none() || self.confirm.is_some())
                            && self.misheard_at.is_none_or(|at| at.elapsed() >= MISHEARD_EVERY)
                        {
                            self.misheard_at = Some(Instant::now());
                            self.say(MISHEARD.to_string());
                        }
                    }
                    Ok(text) => self.on_words(text.trim().to_string(), facts, confidence).await,
                }
            }
        }
    }

    // ---- what the tasks report -------------------------------------------

    async fn on_internal(&mut self, message: Internal) {
        match message {
            Internal::Synthesised(done) => self.on_synthesised(done),
            Internal::Agent { turn, event } => self.on_agent(turn, event),
            Internal::TurnDone { turn, result } => self.on_turn_done(turn, result).await,
            Internal::ReadingOpened { reading, result } => self.on_reading_opened(reading, result),
            Internal::ReadingPiece { reading, piece } => self.on_reading_piece(reading, piece),
            Internal::Typed { dictation, text, result } => {
                self.on_typed(dictation, text, result).await;
            }
            Internal::PhraseChosen { turn, errand } => self.on_phrase_chosen(turn, errand),
        }
    }

    /// (10) The assistant ended the conversation and everything it had to say
    /// has been heard: its turn is over, nothing is playing or waiting to, and
    /// nobody is talking over the goodbye or waiting to be understood -- their
    /// words decide, and any that are not an echo or a stop begin a turn.
    /// Nor is anything still being typed, or waiting to be (17): what a
    /// dictation was said before the goodbye is theirs, and the session
    /// stopping would drop it.
    fn said_goodbye(&self) -> bool {
        self.ending
            && self.dictation.is_none()
            && self.turn.as_ref().is_none_or(|t| t.done)
            && self.reading.is_none()
            && self.to_read.is_empty()
            && !self.audio_outstanding()
            && !self.speaking
            && self.understanding == 0
            && self.pending_prompt.is_none()
    }

    /// (9) Cancel any turn, clear what is queued, cut the reply, and say so.
    async fn stop(&mut self, error: Option<String>) {
        self.stopping = true;
        // Nobody is left to hear a phrase said at once.
        self.voice.rest();
        // 17. What was being typed is the last of it; the interface is told
        // it is over before the session is.
        let dictating = self.dictation.take().is_some();
        self.pending_prompt = None;
        self.updates.clear();
        self.update_at = None;
        self.confirm = None;
        self.reading = None;
        self.to_read.clear();
        self.set_working(false);
        if let Some(t) = self.turn.as_mut()
            && !t.done
        {
            t.cancelling = true;
            t.cancel_landed = self.assistant.cancel();
        }
        self.clear_audio();
        // The turn writes its reply down as it ends, so the reply is not
        // rewritten until it has. The wait is bounded: a turn that will not
        // end is not worth holding the end of the session for.
        let deadline = Instant::now() + STOP_TIMEOUT;
        while self.turn.as_ref().is_some_and(|t| !t.done) {
            match tokio::time::timeout_at(deadline, self.internal.recv()).await {
                Ok(Some(message @ (Internal::Agent { .. } | Internal::TurnDone { .. }))) => {
                    self.on_internal(message).await;
                }
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => break,
            }
        }
        self.cut_reply().await;
        if dictating {
            self.emit(VoiceEvent::Dictation { active: false });
        }
        self.emit(VoiceEvent::Ended { error });
    }
}

#[cfg(test)]
mod tests;
