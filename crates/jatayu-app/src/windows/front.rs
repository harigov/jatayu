//! Bringing one of the windows to the front: the main one and every app's.
//!
//! One function, because "the window is not in front of me" has several causes
//! -- minimised, hidden, behind another program -- and only doing one of the
//! things that answer them fixes one of them. A file a system for how.

use tauri::AppHandle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(not(target_os = "linux"))]
mod other;
#[cfg(not(target_os = "linux"))]
use other as platform;

/// Show the window `label`, undo a minimise and give it the keyboard. `token`
/// is the desktop's proof of a press, without which some desktops leave a
/// window behind the program in front.
pub fn bring(app: &AppHandle, label: &str, token: Option<String>) {
    platform::bring(app, label, token);
}
