//! A conversation shown live outside the app, on a phone: the Dynamic Island
//! and the Lock Screen of an iPhone, the status bar and the ongoing
//! notification of an Android phone (`jatayu_phone::live`, and
//! `docs/plans/phone.md`, "A conversation shown live").
//!
//! It shows what the conversation is doing, whether the microphone is muted,
//! and how long it has gone on -- never a word of it. The session's own
//! states are folded into the island's fewer phases ([`phase_of`]).
//!
//! The pump (`super::pump`) and the window's mute say what changes
//! ([`begin`], [`state`], [`muted`], [`end`]); [`Live`] keeps the whole of it
//! and hands it, through a watch, to one task that tells the phone -- the
//! latest state once the last call has answered, so a quick flicker between
//! listening and hearing never queues up calls. The island's two buttons come
//! back through [`install`]'s watcher: End stops the conversation as the
//! window's stop does; Mute turns the microphone off or on and tells the page
//! ([`MUTED_EVENT`]), whose own mute button then follows.
//!
//! On a desktop the state is kept all the same, and told to nobody.

use std::sync::Mutex;

use jatayu_service::voice::VoiceState;

/// What a conversation is doing, as the island draws it: the phone plugin's
/// `LivePhase`, kept here so these rules build and are tested where the
/// plugin is not a dependency (a desktop).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivePhase {
    Starting,
    Listening,
    Hearing,
    Thinking,
    Speaking,
    Waiting,
    Paused,
}

/// The whole of what the island shows: the plugin's `LiveVoice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveVoice {
    pub phase: LivePhase,
    pub muted: bool,
    /// When the conversation began, Unix milliseconds.
    pub since_ms: i64,
}

/// Told to the page, with `true` or `false`, when the island muted or
/// unmuted the conversation: `voice.svelte.ts` keeps its button in step.
#[cfg(mobile)]
pub const MUTED_EVENT: &str = "jatayu://voice/muted";

/// The island's phase for a state of the session. Understanding what was
/// said and answering it look the same from outside; a yes-or-no question
/// waits for the person to talk, as listening does.
pub fn phase_of(state: VoiceState) -> LivePhase {
    match state {
        VoiceState::Starting => LivePhase::Starting,
        VoiceState::Listening | VoiceState::Asking => LivePhase::Listening,
        VoiceState::Hearing => LivePhase::Hearing,
        VoiceState::Understanding | VoiceState::Thinking => LivePhase::Thinking,
        VoiceState::Speaking => LivePhase::Speaking,
        VoiceState::WaitingForClick => LivePhase::Waiting,
        VoiceState::Interrupted => LivePhase::Paused,
    }
}

/// What the island shows now: nothing, or a conversation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Live(Option<LiveVoice>);

impl Live {
    /// A conversation has begun, at `now_ms`, muted if the window asked for
    /// that before it was open.
    pub fn begin(&mut self, now_ms: i64, muted: bool) {
        self.0 = Some(LiveVoice { phase: LivePhase::Starting, muted, since_ms: now_ms });
    }

    /// The session is in `state` now. Nothing when no conversation is shown.
    pub fn state(&mut self, state: VoiceState) {
        if let Some(live) = self.0.as_mut() {
            live.phase = phase_of(state);
        }
    }

    /// The microphone was muted or unmuted.
    pub fn muted(&mut self, muted: bool) {
        if let Some(live) = self.0.as_mut() {
            live.muted = muted;
        }
    }

    /// The conversation is over.
    pub fn end(&mut self) {
        self.0 = None;
    }

    /// What a press of Mute on the island asks for: the other of what it
    /// shows. None when no conversation is shown.
    #[cfg(any(mobile, test))]
    pub fn toggled(&self) -> Option<bool> {
        self.0.map(|live| !live.muted)
    }

    /// What the phone should show: nothing on a desktop, which has no island.
    #[cfg(any(mobile, test))]
    pub fn shown(&self) -> Option<LiveVoice> {
        self.0
    }
}

/// The one conversation there can be.
static NOW: Mutex<Live> = Mutex::new(Live(None));

/// Change what is shown and tell the task that tells the phone. Never waits
/// on anything but the state's own lock.
fn change(update: impl FnOnce(&mut Live)) {
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    let before = *now;
    update(&mut now);
    if *now != before {
        // Under the lock, so what is told is in the order it changed.
        #[cfg(mobile)]
        phone::tell(now.shown());
    }
}

pub fn begin(muted: bool) {
    let now_ms = jiff::Timestamp::now().as_millisecond();
    change(|live| live.begin(now_ms, muted));
}

pub fn state(state: VoiceState) {
    change(|live| live.state(state));
}

pub fn muted(muted: bool) {
    change(|live| live.muted(muted));
}

pub fn end() {
    change(Live::end);
}

#[cfg(mobile)]
pub use phone::install;

/// Telling the phone, and hearing its buttons.
#[cfg(mobile)]
mod phone {
    use std::sync::OnceLock;

    use jatayu_phone::{LivePress, PhoneExt};
    use tauri::{AppHandle, Emitter, Manager};
    use tokio::sync::watch;

    use super::{LivePhase, LiveVoice, MUTED_EVENT, NOW};
    use crate::phone::native::{NATIVE_LIMIT, ask};
    use crate::state::AppState;
    use jatayu_service::voice::VoiceInput;

    /// Where what is shown is told to the task that tells the phone, once
    /// [`install`] has made one.
    static TELL: OnceLock<watch::Sender<Option<LiveVoice>>> = OnceLock::new();

    pub(super) fn tell(shown: Option<LiveVoice>) {
        if let Some(tell) = TELL.get() {
            tell.send_replace(shown);
        }
    }

    /// Start the task that tells the phone, and hear the island's buttons.
    /// Once, as the app starts.
    pub fn install(app: &AppHandle) {
        let (tell, mut changes) = watch::channel(None);
        if TELL.set(tell).is_err() {
            return;
        }

        let teller = app.clone();
        tauri::async_runtime::spawn(async move {
            let mut told: Option<LiveVoice> = None;
            // Said once: a phone that cannot show it (an iPhone before 16.1,
            // Live Activities turned off) says so on every call.
            let mut warned = false;
            while changes.changed().await.is_ok() {
                let shown = *changes.borrow_and_update();
                if shown == told {
                    continue;
                }
                told = shown;
                let native = shown.map(to_native);
                let asked = ask(&teller, Some(NATIVE_LIMIT), move |app| async move {
                    app.phone().live_voice(native).await
                })
                .await;
                if let Err(e) = asked
                    && !warned
                {
                    warned = true;
                    tracing::info!(error = %e, "voice: the phone will not show the conversation live");
                }
            }
        });

        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let presser = app.clone();
            let watching = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().watch_live(move |press| pressed(&presser, press)).await
            })
            .await;
            if let Err(e) = watching {
                tracing::info!(error = %e, "voice: the island's buttons will not be heard");
            }
        });
    }

    /// The plugin's shape for what is shown.
    fn to_native(live: LiveVoice) -> jatayu_phone::LiveVoice {
        let phase = match live.phase {
            LivePhase::Starting => jatayu_phone::LivePhase::Starting,
            LivePhase::Listening => jatayu_phone::LivePhase::Listening,
            LivePhase::Hearing => jatayu_phone::LivePhase::Hearing,
            LivePhase::Thinking => jatayu_phone::LivePhase::Thinking,
            LivePhase::Speaking => jatayu_phone::LivePhase::Speaking,
            LivePhase::Waiting => jatayu_phone::LivePhase::Waiting,
            LivePhase::Paused => jatayu_phone::LivePhase::Paused,
        };
        jatayu_phone::LiveVoice { phase, muted: live.muted, since_ms: live.since_ms }
    }

    /// A button on the island or the notification.
    fn pressed(app: &AppHandle, press: LivePress) {
        let voice = app.state::<AppState>();
        let voice = voice.voice();
        match press {
            LivePress::End => super::super::stop_now(voice),
            LivePress::Mute => {
                let Some(muted) = NOW.lock().unwrap_or_else(|e| e.into_inner()).toggled() else {
                    return;
                };
                super::super::send_or_hold(voice, VoiceInput::Muted(muted));
                super::muted(muted);
                if let Err(e) = app.emit(MUTED_EVENT, muted) {
                    tracing::debug!(error = %e, "voice: the page could not be told of the mute");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sessions_states_fold_into_the_islands_phases() {
        assert_eq!(phase_of(VoiceState::Starting), LivePhase::Starting);
        assert_eq!(phase_of(VoiceState::Listening), LivePhase::Listening);
        assert_eq!(phase_of(VoiceState::Asking), LivePhase::Listening);
        assert_eq!(phase_of(VoiceState::Hearing), LivePhase::Hearing);
        assert_eq!(phase_of(VoiceState::Understanding), LivePhase::Thinking);
        assert_eq!(phase_of(VoiceState::Thinking), LivePhase::Thinking);
        assert_eq!(phase_of(VoiceState::Speaking), LivePhase::Speaking);
        assert_eq!(phase_of(VoiceState::WaitingForClick), LivePhase::Waiting);
        assert_eq!(phase_of(VoiceState::Interrupted), LivePhase::Paused);
    }

    #[test]
    fn a_conversation_is_shown_from_its_start_to_its_end() {
        let mut live = Live::default();
        live.state(VoiceState::Listening);
        live.muted(true);
        assert_eq!(live.shown(), None, "nothing before a conversation begins");

        live.begin(1_000, false);
        assert_eq!(
            live.shown(),
            Some(LiveVoice { phase: LivePhase::Starting, muted: false, since_ms: 1_000 })
        );
        live.state(VoiceState::Speaking);
        live.muted(true);
        assert_eq!(
            live.shown(),
            Some(LiveVoice { phase: LivePhase::Speaking, muted: true, since_ms: 1_000 }),
            "the start time stays as the state changes"
        );
        live.end();
        assert_eq!(live.shown(), None);
    }

    #[test]
    fn a_mute_asked_for_while_starting_is_shown_from_the_start() {
        let mut live = Live::default();
        live.begin(5, true);
        assert!(live.shown().unwrap().muted);
    }

    #[test]
    fn mute_on_the_island_asks_for_the_other_of_what_it_shows() {
        let mut live = Live::default();
        assert_eq!(live.toggled(), None, "no conversation, nothing to mute");
        live.begin(0, false);
        assert_eq!(live.toggled(), Some(true));
        live.muted(true);
        assert_eq!(live.toggled(), Some(false));
    }
}
