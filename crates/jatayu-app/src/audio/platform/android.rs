//! An Android phone keeps an app that is not on the screen from losing the
//! microphone, and from being frozen, only while it has a foreground service
//! (`AudioService` in `crates/jatayu-phone`). So while any engine runs, the
//! phone's native side is told what is being done with sound -- the
//! microphone, the speaker -- and runs the service to match, with a quiet
//! ongoing notification and a wake lock; when the last engine stops it is
//! told neither, and the service ends.
//!
//! Engines start and stop on the audio thread and in a drop, where the
//! native side must not be waited on, so [`Hold`] only counts. What the
//! counts say is handed through a watch to one task that asks the native
//! side, one state at a time, the latest one last: a quick take and drop never
//! ask twice, and two asks never cross. A native side that refuses (Android
//! would not start the service now) is logged and the engine goes on without
//! it, which is until the screen locks.

use std::sync::{Mutex, OnceLock};

use jatayu_phone::PhoneExt;
use tauri::AppHandle;
use tokio::sync::watch;

use crate::phone::native::{NATIVE_LIMIT, ask};

/// Whether an engine left paused gives its [`Hold`] back until it goes on.
/// Not here: the Hold is the foreground service, and Android refuses to start
/// one again from the background, so a reading paused with the screen locked
/// could never get it back and would die when the app was frozen. A paused
/// reading keeps its notification, as a music player's does.
pub const RESTS: bool = false;

/// Android does not stop the capture a phone call has priority over; it
/// hands it silence, exact zeros, which no real microphone sends. Elsewhere a
/// headset's noise gate can send zeros in a quiet room, so they mean nothing.
pub const ZEROS_MEAN_TAKEN: bool = true;

/// What the engines running hold between them: the microphone, the speaker.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Wanted {
    microphone: bool,
    speaker: bool,
}

/// How many engines hold each.
#[derive(Default)]
struct Counts {
    microphone: usize,
    speaker: usize,
}

impl Counts {
    fn wanted(&self) -> Wanted {
        Wanted { microphone: self.microphone > 0, speaker: self.speaker > 0 }
    }
}

static HELD: Mutex<Counts> = Mutex::new(Counts { microphone: 0, speaker: 0 });

/// Where what is wanted is told to the task that asks, once [`install`] has
/// made one. Before that, or on a phone that never installs it, a hold counts
/// and tells nobody.
static TELL: OnceLock<watch::Sender<Wanted>> = OnceLock::new();

/// Start the task that asks the native side, once, as the app starts. It
/// asks for the first state only when something changes, so there is nothing
/// to undo if the app was killed with a service up: Android does not restart
/// it ([`START_NOT_STICKY`]).
pub fn install(app: &AppHandle) {
    let (tell, mut changes) = watch::channel(Wanted::default());
    if TELL.set(tell).is_err() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut told = Wanted::default();
        while changes.changed().await.is_ok() {
            let wanted = *changes.borrow_and_update();
            if wanted == told {
                continue;
            }
            told = wanted;
            let asked = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().audio_hold(wanted.microphone, wanted.speaker).await
            })
            .await;
            if let Err(e) = asked {
                tracing::warn!(error = %e, ?wanted, "audio: the phone could not keep the app going");
            }
        }
    });
}

/// Whether the phone's own player has the sound. Nothing to do: its service
/// is its own, apart from the engines'.
pub fn player_holds_session(_on: bool) {}

/// Whether an engine is using a session the player would take down with it:
/// there is no session to share here.
pub fn session_in_use() -> bool {
    false
}

/// What an engine holds while it runs: its part of the counts.
pub struct Hold {
    microphone: bool,
    speaker: bool,
}

impl Hold {
    pub fn take(microphone: bool, speaker: bool) -> Hold {
        change(|counts| {
            counts.microphone += usize::from(microphone);
            counts.speaker += usize::from(speaker);
        });
        Hold { microphone, speaker }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        change(|counts| {
            counts.microphone = counts.microphone.saturating_sub(usize::from(self.microphone));
            counts.speaker = counts.speaker.saturating_sub(usize::from(self.speaker));
        });
    }
}

/// Change the counts and tell the task what they now say. Never waits on
/// anything but the counts' own lock.
fn change(update: impl FnOnce(&mut Counts)) {
    let mut counts = HELD.lock().unwrap_or_else(|e| e.into_inner());
    update(&mut counts);
    // Under the lock, so what is told is in the order the counts changed.
    if let Some(tell) = TELL.get() {
        tell.send_replace(counts.wanted());
    }
}
