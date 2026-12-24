//! Telling the phone, and hearing its buttons.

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
