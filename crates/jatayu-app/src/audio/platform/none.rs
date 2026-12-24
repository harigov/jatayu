//! Nothing to hold: only an iPhone has an audio session to choose (`ios`),
//! and only an Android phone a service to keep the app going (`android`).

use tauri::AppHandle;

/// Called once as the app starts, by the phone's shell. Here, nothing.
#[cfg_attr(not(mobile), allow(dead_code))]
pub fn install(_app: &AppHandle) {}

/// Whether the phone's own player is using the sound. Here, there is none.
#[cfg_attr(not(mobile), allow(dead_code))]
pub fn player_holds_session(_on: bool) {}

/// Whether an engine is using a session the player would take down with it.
#[cfg_attr(not(mobile), allow(dead_code))]
pub fn session_in_use() -> bool {
    false
}

/// Whether an engine left paused gives its [`Hold`] back until it goes on.
pub const RESTS: bool = false;

/// Whether nothing but exact zeros means the microphone was taken. Not here:
/// see `android`.
pub const ZEROS_MEAN_TAKEN: bool = false;

/// What an engine holds while it runs. Here, nothing.
pub struct Hold(());

impl Hold {
    pub fn take(_microphone: bool, _speaker: bool) -> Hold {
        Hold(())
    }
}

// Given back as the engine's is, so the engine's code can say so.
impl Drop for Hold {
    fn drop(&mut self) {}
}
