//! Whether this computer's screen is locked, for talking to the assistant:
//! behind a locked screen nothing listens for its name, no conversation
//! begins, and one that is going on ends.
//!
//! This is the computer's lock, not the vault's ([`crate::events`] tells of
//! that one). They are nothing to do with each other: the vault is usually
//! still open behind a locked screen, so that mail and briefs go on, and a
//! microphone that would answer whoever is in the room must not be.
//!
//! A thread asks the desktop ([`jatayu_focus::ScreenLock`]) once a
//! [`LOOK_EVERY`], and only while there is something to stop: the wake word
//! switched on, or a conversation going on. What it last heard is [`seen`],
//! which [`crate::wake`] goes by when it decides whether to listen. Whatever
//! is about to begin a conversation asks again, with [`locked`], so that none
//! begins on an answer a second old.
//!
//! Where a desktop gives no way to tell, the screen counts as unlocked, as it
//! did before this was asked. Once it has answered, an answer that fails to
//! come is taken to be the last one: a lock screen that has hung is still a
//! lock screen.
//!
//! Recording a meeting, voice typing and something being read aloud are not
//! conversations, and are left alone: a call goes on being noted down when
//! the screen locks. Phones have none of this. There a conversation goes on
//! with the phone locked, on purpose: see `docs/mobile.md`.

use std::sync::{Mutex, MutexGuard, Once};
use std::time::Duration;

use jatayu_focus::ScreenLock;
use tauri::{AppHandle, Manager};

use crate::audio::floor::Use;
use crate::state::AppState;

/// How often the desktop is asked: how long a conversation can outlast the
/// screen it was begun at.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// What the desktop last said. `None` until it has been asked, and again once
/// nobody is asking: an old answer is nothing to go by.
static SEEN: Mutex<Option<bool>> = Mutex::new(None);

/// What asks the desktop, made the first time it is.
static DESKTOP: Mutex<Option<ScreenLock>> = Mutex::new(None);

fn seen_mut() -> MutexGuard<'static, Option<bool>> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Held while the desktop is asked and [`SEEN`] changed, so that answers are
/// remembered in the order they were given.
fn desktop() -> MutexGuard<'static, Option<ScreenLock>> {
    DESKTOP.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the screen was locked when the desktop was last asked, within the
/// last [`LOOK_EVERY`] or so. `None` when it has not been.
pub(crate) fn seen() -> Option<bool> {
    *seen_mut()
}

/// Whether the screen is locked, asked of the desktop now.
pub(crate) async fn locked() -> bool {
    // The desktop may take a few seconds to answer, or to fail to.
    match tauri::async_runtime::spawn_blocking(ask).await {
        Ok(locked) => locked,
        Err(e) => {
            tracing::warn!(error = %e, "asking whether the screen is locked failed");
            seen().unwrap_or(false)
        }
    }
}

/// Ask the desktop, and remember what it says. Waits for the answer.
fn ask() -> bool {
    let mut desktop = desktop();
    let answer = desktop.get_or_insert_with(ScreenLock::new).locked();
    if let Err(e) = &answer {
        static SAID: Once = Once::new();
        SAID.call_once(|| {
            tracing::warn!(error = %e, "this desktop would not say whether the screen is locked");
        });
    }
    let mut seen = seen_mut();
    let locked = taken_for(answer.ok(), *seen);
    if seen.is_some_and(|before| before != locked) {
        tracing::info!(locked, "the screen's lock changed");
    }
    *seen = Some(locked);
    locked
}

/// Whether to take the screen for locked, given what the desktop answered now
/// (`None` when it did not) and what it was last taken for.
fn taken_for(answer: Option<bool>, before: Option<bool>) -> bool {
    answer.or(before).unwrap_or(false)
}

/// Keep an eye on the lock for the life of the process.
pub fn install(app: &AppHandle) {
    let app = app.clone();
    // Its own thread: each look waits on the desktop.
    let spawned = std::thread::Builder::new().name("screen-lock".into()).spawn(move || {
        loop {
            if wanted(&app) && ask() {
                end_conversations(&app);
            }
            std::thread::sleep(LOOK_EVERY);
        }
    });
    if let Err(e) = spawned {
        // Never seen unlocked, so the name is never listened for.
        tracing::warn!(error = %e, "the screen's lock cannot be watched; the wake word stays off");
    }
}

/// Whether there is anything a lock would stop. When there is not, what was
/// last heard is forgotten.
fn wanted(app: &AppHandle) -> bool {
    // Decided with the desktop held: whoever has just switched the wake word on
    // asks next, and their answer is not the one to forget.
    let _held = desktop();
    let wanted = crate::wake::enabled()
        || crate::talk::is_talking()
        || app.state::<AppState>().floor().holders().any(|held| held == Use::Conversation);
    if !wanted {
        *seen_mut() = None;
    }
    wanted
}

/// End whatever conversation is going on. Said at every look while the screen
/// is locked, not once as it locks: one that was still opening then is ended
/// at the next.
fn end_conversations(app: &AppHandle) {
    crate::talk::on_screen_locked(app);
    crate::voice::stop_any(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_desktop_says_is_what_is_believed() {
        for before in [None, Some(true), Some(false)] {
            assert!(taken_for(Some(true), before));
            assert!(!taken_for(Some(false), before));
        }
    }

    #[test]
    fn no_answer_is_the_last_answer_and_a_desktop_that_never_gave_one_is_unlocked() {
        assert!(taken_for(None, Some(true)), "a lock screen that has hung is still one");
        assert!(!taken_for(None, Some(false)));
        assert!(!taken_for(None, None));
    }
}
