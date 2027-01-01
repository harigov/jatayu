//! Dictating from this device: the microphone, and nothing else.
//!
//! The transport for [`jatayu_service::speech::dictate`]: the
//! microphone on one side, a session on the other, and this module
//! between them. It is `voice` without the speakers -- `dictation_start` opens
//! a session and a pump task that carries what is heard to the window, and
//! `dictation_stop` and `dictation_cancel` are the window's controls. See
//! `docs/plans/listen.md`, "The commands".
//!
//! The microphone opens first and the session beside it. People talk as soon
//! as they have pressed the button, and a session can take a moment to open --
//! a model to load, a server to reach -- so what is heard meanwhile is kept
//! ([`Ear`]) and is the first thing the session is given.
//!
//! There is one microphone, so dictation, voice mode and meeting recording
//! refuse each other, and only one dictation runs at a time. Anything being
//! listened to is stopped first: there is no echo cancellation here, and the
//! microphone would hear the speakers. A window looking at a vault on another
//! computer dictates too: the microphone is this one's, and the words are
//! written down by the server holding the vault. A phone is always that.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use jatayu_service::error::CommandResult;
use jatayu_service::speech::dictate::{
    DictationEnd, DictationEvent, DictationInput, DictationLink,
};
use tauri::{AppHandle, Manager, State};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::audio::engine::{AudioEngine, EngineEvent, EngineOptions, EngineSink};
use crate::audio::floor::{Floor, Use};
use crate::state::AppState;

// What differs between the desktop shell and the phone's, picked once.
//
// Each shell's file supplies, with these names and signatures:
//
// * `voice_check`, whether what the microphone hears is checked for the
//   owner's voice, and how strictly: this computer's setting, told to the
//   session that has it;
// * `start_engine`, the microphone started with whatever cleans it: a phone
//   runs the ordinary filter alone.
#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
use desktop as shell;
#[cfg(desktop)]
pub(crate) use desktop::{claim_for, give_back};
#[cfg(mobile)]
mod mobile;
#[cfg(mobile)]
use mobile as shell;

/// What `AppState` holds while someone is dictating, or a dictation is being
/// started.
///
/// Reserved with [`DictationHandle::Starting`] before the first await of
/// `dictation_start`, so two starts racing each other cannot both see an empty
/// slot -- the same reason `voice` and `meeting.rs` reserve theirs.
pub enum DictationHandle {
    /// A start is in flight: the microphone and the session are being opened.
    /// Anything the window says meanwhile is held, and applied the moment
    /// there is a session.
    Starting(Held),
    Running(Running),
}

/// What the window said while a session was still being opened.
#[derive(Default)]
pub struct Held {
    /// The window that asked, whose closing ends the session.
    window: String,
    stop: bool,
    cancel: bool,
    /// The microphone, once it is open: closed at once by a stop or a cancel,
    /// session or no session.
    engine: Option<Arc<AudioEngine>>,
}

/// A session under way.
pub struct Running {
    /// The window that started it. See [`window_closing`].
    window: String,
    /// Which session this is, so the pump that ends it clears only its own
    /// slot and never that of a dictation started since.
    id: u64,
    input: UnboundedSender<DictationInput>,
    engine: Arc<AudioEngine>,
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

impl Held {
    fn hold(&mut self, message: DictationInput) {
        match message {
            DictationInput::Stop => self.stop = true,
            DictationInput::Cancel => self.cancel = true,
            DictationInput::Audio(_)
            | DictationInput::Backlog(_)
            | DictationInput::Failed(_)
            | DictationInput::EndAfterPause(_) => {}
        }
    }

    /// Say it to the session, now that there is one. Throwing the words away
    /// wins over keeping them.
    fn deliver(self, input: &UnboundedSender<DictationInput>) {
        if self.cancel {
            let _ = input.send(DictationInput::Cancel);
        } else if self.stop {
            let _ = input.send(DictationInput::Stop);
        }
    }
}

/// Where the microphone's audio goes: kept until there is a session, then to
/// it, in the order it was heard.
#[derive(Default)]
struct Ear(Mutex<Hearing>);

enum Hearing {
    /// What was heard, and why the microphone failed if it did.
    Kept(Vec<i16>, Option<String>),
    Session(UnboundedSender<DictationInput>),
}

impl Default for Hearing {
    fn default() -> Self {
        Self::Kept(Vec::new(), None)
    }
}

impl Ear {
    fn heard(&self, audio: Vec<i16>) {
        match &mut *self.0.lock().unwrap() {
            Hearing::Kept(kept, _) => kept.extend(audio),
            Hearing::Session(input) => {
                let _ = input.send(DictationInput::Audio(audio));
            }
        }
    }

    fn failed(&self, message: String) {
        match &mut *self.0.lock().unwrap() {
            Hearing::Kept(_, why) => *why = Some(message),
            Hearing::Session(input) => {
                let _ = input.send(DictationInput::Failed(message));
            }
        }
    }

    /// There is a session: it is given what was heard without it, and
    /// everything from now on. The lock is what keeps the two in order.
    fn open(&self, input: &UnboundedSender<DictationInput>) {
        let mut hearing = self.0.lock().unwrap();
        if let Hearing::Kept(kept, failed) =
            std::mem::replace(&mut *hearing, Hearing::Session(input.clone()))
        {
            if !kept.is_empty() {
                let _ = input.send(DictationInput::Backlog(kept));
            }
            if let Some(message) = failed {
                let _ = input.send(DictationInput::Failed(message));
            }
        }
    }
}

/// Take the one dictation slot for `window`, or say why it cannot be had: see
/// `audio::floor`.
fn reserve(floor: &Floor<'_>, window: &str) -> CommandResult<()> {
    floor.take(Use::Dictation, |held| {
        *held.dictation() =
            Some(DictationHandle::Starting(Held { window: window.to_string(), ..Held::default() }));
    })
}

/// Hand `message` to whatever is on the other end of the slot: the session, if
/// there is one; the start in flight, to be delivered when it lands; nothing,
/// if nothing is being dictated.
fn send_or_hold(dictation: &Mutex<Option<DictationHandle>>, message: DictationInput) {
    match dictation.lock().unwrap().as_mut() {
        Some(DictationHandle::Running(running)) => {
            let _ = running.input.send(message);
        }
        Some(DictationHandle::Starting(held)) => held.hold(message),
        None => {}
    }
}

/// The microphone that is open for the slot, if one is yet.
fn engine_of(dictation: &Mutex<Option<DictationHandle>>) -> Option<Arc<AudioEngine>> {
    match dictation.lock().unwrap().as_ref()? {
        DictationHandle::Running(running) => Some(running.engine.clone()),
        DictationHandle::Starting(held) => held.engine.clone(),
    }
}

/// The start in flight has its microphone: whatever the window says from now
/// on can close it. One it has already stopped or cancelled closes at once.
fn microphone_open(dictation: &Mutex<Option<DictationHandle>>, engine: &Arc<AudioEngine>) {
    if let Some(DictationHandle::Starting(held)) = dictation.lock().unwrap().as_mut() {
        if held.stop || held.cancel {
            engine.stop();
        }
        held.engine = Some(engine.clone());
    }
}

/// Empty the slot if it still holds session `id`.
fn release(dictation: &Mutex<Option<DictationHandle>>, id: u64) {
    let old = {
        let mut slot = dictation.lock().unwrap();
        let ours = matches!(&*slot, Some(DictationHandle::Running(running)) if running.id == id);
        if ours { slot.take() } else { None }
    };
    // Dropped outside the lock: the last reference to the engine goes with it.
    drop(old);
}

/// Empty the slot of a start that failed.
fn abandon(dictation: &Mutex<Option<DictationHandle>>) {
    let old = {
        let mut slot = dictation.lock().unwrap();
        let starting = matches!(&*slot, Some(DictationHandle::Starting(_)));
        if starting { slot.take() } else { None }
    };
    drop(old);
}

/// Start dictating: the microphone goes on, and `channel` hears the words so
/// far, and how it ended, until the session is over.
///
/// The microphone is this computer's, and the words are written down by the
/// computer holding the vault -- this one, or the server the window is looking
/// at. Refuses when a meeting is being recorded or a conversation is under
/// way (one microphone), and when there is a dictation already. Anything being listened to stops.
#[tauri::command]
pub async fn dictation_start(
    app: AppHandle,
    webview: tauri::Webview,
    state: State<'_, AppState>,
    channel: tauri::ipc::Channel<DictationEvent>,
) -> CommandResult<()> {
    reserve(&state.floor(), webview.label())?;
    // The microphone would hear the speakers.
    crate::listen::stop_listening(&state);

    match try_start(&app, &state, channel).await {
        Ok(()) => Ok(()),
        Err(e) => {
            abandon(state.dictation());
            Err(e)
        }
    }
}

/// Everything `dictation_start` does after reserving the slot, so that every
/// early return in it is an ordinary `?` and the slot's release is in one
/// place.
async fn try_start(
    app: &AppHandle,
    state: &State<'_, AppState>,
    channel: tauri::ipc::Channel<DictationEvent>,
) -> CommandResult<()> {
    let session = state.session().as_session();
    let opts = jatayu_service::speech::SpeechOpts { voice_check: shell::voice_check() };

    // What the microphone hears goes to the session, and the microphone
    // failing is told to it, which ends it with the reason -- both once there
    // is a session.
    let ear = Arc::new(Ear::default());
    let sink: EngineSink = {
        let ear = ear.clone();
        Arc::new(move |event| match event {
            EngineEvent::Microphone(audio) => ear.heard(audio),
            EngineEvent::Failed(message) => ear.failed(message),
            EngineEvent::Hearing | EngineEvent::Played(_) | EngineEvent::Interrupted(_) => {}
        })
    };
    let options = EngineOptions {
        microphone: true,
        speaker: false,
        echo_cancellation: false,
        recovers: false,
    };
    // The two side by side, so that neither waits for the other. If one
    // fails the other is let go of here: an engine dropped closes the
    // microphone, and a session whose link is dropped is cancelled.
    let microphone = async {
        let engine = Arc::new(shell::start_engine(options, &session, sink).await?);
        microphone_open(state.dictation(), &engine);
        CommandResult::Ok(engine)
    };
    let (engine, DictationLink { input, events }) =
        tokio::try_join!(microphone, session.dictation_open(opts))?;
    ear.open(&input);

    let id = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
    // In the slot before the pump exists, so a session that ends at once finds
    // its own slot to clear.
    let held = {
        let mut slot = state.dictation().lock().unwrap();
        let held = match slot.take() {
            Some(DictationHandle::Starting(held)) => held,
            _ => Held::default(),
        };
        *slot = Some(DictationHandle::Running(Running {
            id,
            window: held.window.clone(),
            input: input.clone(),
            engine: engine.clone(),
        }));
        held
    };
    let stopped_early = held.stop || held.cancel;
    held.deliver(&input);
    if stopped_early {
        engine.stop();
    }

    tauri::async_runtime::spawn(pump(app.clone(), id, events, input, engine, channel));
    Ok(())
}

/// Carry a session's events to the window, until it ends.
///
/// Never blocks. The microphone is closed, and the slot cleared, when the
/// session says it has ended -- or has closed its events without saying so,
/// which is reported to the window as a failure of its own. A window that has
/// gone cancels the session: there is nobody to hand the words to.
async fn pump(
    app: AppHandle,
    id: u64,
    mut events: UnboundedReceiver<DictationEvent>,
    input: UnboundedSender<DictationInput>,
    engine: Arc<AudioEngine>,
    channel: tauri::ipc::Channel<DictationEvent>,
) {
    let mut window_gone = false;
    let mut ended = false;
    while let Some(event) = events.recv().await {
        let last = matches!(event, DictationEvent::Ended { .. });
        if channel.send(event).is_err() && !window_gone {
            window_gone = true;
            let _ = input.send(DictationInput::Cancel);
            engine.stop();
        }
        if last {
            ended = true;
            break;
        }
    }
    if !ended {
        let _ = channel.send(DictationEvent::Ended {
            reason: DictationEnd::Failed,
            text: String::new(),
            error: Some("Dictation stopped unexpectedly.".to_string()),
        });
    }
    engine.stop();
    release(app.state::<AppState>().dictation(), id);
}

/// Tell the session, and let go of the microphone now: no more audio is
/// needed, and the session waits for the words it has already heard.
fn finish_now(dictation: &Mutex<Option<DictationHandle>>, message: DictationInput) {
    let engine = engine_of(dictation);
    send_or_hold(dictation, message);
    if let Some(engine) = engine {
        engine.stop();
    }
}

/// Stop listening and keep the words: the session finishes with what it has
/// heard, which follows on the channel as `Ended`. Nothing happens if nothing
/// is being dictated.
#[tauri::command]
pub async fn dictation_stop(state: State<'_, AppState>) -> CommandResult<()> {
    // What the microphone's models still hold reaches the session first, so
    // the last words are in what it finishes with.
    if let Some(engine) = engine_of(state.dictation()) {
        engine.finish(crate::audio::engine::FINISH_WITHIN).await;
    }
    finish_now(state.dictation(), DictationInput::Stop);
    Ok(())
}

/// Stop listening and throw the words away.
#[tauri::command]
pub async fn dictation_cancel(state: State<'_, AppState>) -> CommandResult<()> {
    finish_now(state.dictation(), DictationInput::Cancel);
    Ok(())
}

/// A window is closing. Closing the main one only hides it, and a microphone
/// must not stay open behind a window nobody can see, so the dictation it
/// started is cancelled here: its words have nowhere to go.
pub fn window_closing(app: &AppHandle, label: &str) {
    let state = app.state::<AppState>();
    let ours = match state.dictation().lock().unwrap().as_ref() {
        Some(DictationHandle::Running(running)) => running.window == label,
        Some(DictationHandle::Starting(held)) => held.window == label,
        None => false,
    };
    if ours {
        finish_now(state.dictation(), DictationInput::Cancel);
    }
}

#[cfg(test)]
mod tests {
    use jatayu_service::error::codes;

    use super::*;
    use crate::voice::VoiceHandle;

    fn slot() -> Mutex<Option<DictationHandle>> {
        Mutex::new(None)
    }

    fn no_voice() -> Mutex<Option<VoiceHandle>> {
        Mutex::new(None)
    }

    /// [`reserve`] with no recording to refuse it.
    fn claim(
        dictation: &Mutex<Option<DictationHandle>>,
        voice: &Mutex<Option<VoiceHandle>>,
        window: &str,
    ) -> CommandResult<()> {
        let floor = Floor { voice: Some(voice), dictation: Some(dictation), ..Floor::default() };
        reserve(&floor, window)
    }

    #[test]
    fn two_starts_cannot_both_have_the_slot() {
        let dictation = slot();
        claim(&dictation, &no_voice(), "main").expect("the first start gets it");
        let second = claim(&dictation, &no_voice(), "main").expect_err("the second is turned away");
        assert_eq!(second.code, codes::BUSY);
        assert!(second.message.contains("already dictating"));
    }

    #[test]
    fn a_conversation_keeps_dictation_out() {
        let dictation = slot();
        let voice = Mutex::new(Some(VoiceHandle::Starting(crate::voice::Held::default())));
        let refused = claim(&dictation, &voice, "main").expect_err("voice has the microphone");
        assert_eq!(refused.code, codes::BUSY);
        assert!(refused.message.contains("talking to Jatayu"));
        assert!(dictation.lock().unwrap().is_none(), "nothing was reserved");
    }

    #[test]
    fn a_failed_start_frees_the_slot_for_the_next() {
        let dictation = slot();
        claim(&dictation, &no_voice(), "main").unwrap();
        abandon(&dictation);
        claim(&dictation, &no_voice(), "main").expect("free again");
    }

    #[test]
    fn what_the_window_says_during_a_start_is_kept_and_delivered() {
        let dictation = slot();
        claim(&dictation, &no_voice(), "main").unwrap();
        send_or_hold(&dictation, DictationInput::Stop);

        let Some(DictationHandle::Starting(held)) = dictation.lock().unwrap().take() else {
            panic!("still starting");
        };
        assert_eq!(held.window, "main");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        held.deliver(&tx);
        assert!(matches!(rx.try_recv(), Ok(DictationInput::Stop)));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn what_is_said_before_there_is_a_session_is_the_first_it_hears() {
        let ear = Ear::default();
        ear.heard(vec![1, 2]);
        ear.heard(vec![3]);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        ear.open(&tx);
        ear.heard(vec![4]);
        assert!(matches!(rx.try_recv(), Ok(DictationInput::Backlog(kept)) if kept == [1, 2, 3]));
        assert!(matches!(rx.try_recv(), Ok(DictationInput::Audio(next)) if next == [4]));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_microphone_that_fails_before_there_is_a_session_is_told_after_its_words() {
        let ear = Ear::default();
        ear.heard(vec![1]);
        ear.failed("unplugged".into());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        ear.open(&tx);
        assert!(matches!(rx.try_recv(), Ok(DictationInput::Backlog(_))));
        assert!(matches!(rx.try_recv(), Ok(DictationInput::Failed(why)) if why == "unplugged"));
    }

    #[test]
    fn a_microphone_open_before_its_session_can_be_closed_by_the_window() {
        let dictation = slot();
        claim(&dictation, &no_voice(), "main").unwrap();
        assert!(engine_of(&dictation).is_none(), "nothing is open yet");
        let engine = Arc::new(AudioEngine::detached());
        microphone_open(&dictation, &engine);
        assert!(engine_of(&dictation).is_some_and(|open| Arc::ptr_eq(&open, &engine)));
        // And a stop meanwhile still waits for the session.
        finish_now(&dictation, DictationInput::Stop);
        let Some(DictationHandle::Starting(held)) = dictation.lock().unwrap().take() else {
            panic!("still starting");
        };
        assert!(held.stop);
    }

    #[test]
    fn a_cancel_during_a_start_wins_over_a_stop() {
        let dictation = slot();
        claim(&dictation, &no_voice(), "main").unwrap();
        send_or_hold(&dictation, DictationInput::Cancel);
        send_or_hold(&dictation, DictationInput::Stop);
        // Audio and failures mean nothing before there is a session.
        send_or_hold(&dictation, DictationInput::Audio(vec![0; 4]));

        let Some(DictationHandle::Starting(held)) = dictation.lock().unwrap().take() else {
            panic!("still starting");
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        held.deliver(&tx);
        assert!(matches!(rx.try_recv(), Ok(DictationInput::Cancel)));
        assert!(rx.try_recv().is_err(), "the words are thrown away, so nothing else is said");
    }

    #[test]
    fn saying_anything_with_nothing_running_is_harmless() {
        let dictation = slot();
        finish_now(&dictation, DictationInput::Stop);
        finish_now(&dictation, DictationInput::Cancel);
        assert!(dictation.lock().unwrap().is_none());
    }

    #[test]
    fn stopping_a_running_session_tells_it_and_leaves_the_slot_to_the_pump() {
        let dictation = slot();
        let (input, mut heard) = tokio::sync::mpsc::unbounded_channel();
        *dictation.lock().unwrap() = Some(DictationHandle::Running(Running {
            id: 1,
            window: "main".into(),
            input,
            engine: Arc::new(AudioEngine::detached()),
        }));
        finish_now(&dictation, DictationInput::Stop);
        assert!(matches!(heard.try_recv(), Ok(DictationInput::Stop)));
        assert!(dictation.lock().unwrap().is_some(), "free once the session has ended");
    }

    #[test]
    fn a_session_clears_only_its_own_slot() {
        let dictation = slot();
        let (input, _output) = tokio::sync::mpsc::unbounded_channel();
        // A dictation that has been started since the one that is ending.
        *dictation.lock().unwrap() = Some(DictationHandle::Running(Running {
            id: 2,
            window: String::new(),
            input,
            engine: Arc::new(AudioEngine::detached()),
        }));
        release(&dictation, 1);
        assert!(
            dictation.lock().unwrap().is_some(),
            "session 1 had no business with session 2's slot"
        );
        release(&dictation, 2);
        assert!(dictation.lock().unwrap().is_none());
    }
}
