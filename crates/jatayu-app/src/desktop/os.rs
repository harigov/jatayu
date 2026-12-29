//! What a desktop does differently on each system, around the shell's own
//! start and its event loop.
//!
//! Each system's file supplies `before_logging`, what to run before anything
//! else, logging included, `on_run_event`, what to do with the event loop's own
//! events, which the shell does not handle itself, and `shows`, whether a window
//! is on screen or minimised, and not hidden.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod other;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use other as platform;

pub(super) fn before_logging() {
    platform::before_logging();
}

pub(super) fn on_run_event(app: &tauri::AppHandle, event: &tauri::RunEvent) {
    platform::on_run_event(app, event);
}

pub(crate) fn shows(window: &tauri::WebviewWindow) -> bool {
    platform::shows(window)
}
