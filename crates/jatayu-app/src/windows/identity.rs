//! An app window as an application of its own to the desktop: its own place in
//! the dock and the switcher, under its own icon.
//!
//! The process stays one. Only the window is told apart, and only for an app
//! that has an icon on disk (`appicons`), since an id the desktop has no entry
//! for gets a blank one. A file a system for how.

use tauri::WebviewWindow;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;
#[cfg(not(any(target_os = "linux", windows)))]
mod none;
#[cfg(not(any(target_os = "linux", windows)))]
use none as platform;

/// Whether this system is told what a window is, which is done before it shows.
pub const TOLD: bool = platform::TOLD;

/// Every app's own id starts with this. The section follows, since labels
/// change.
pub const PREFIX: &str = "app.jatayu.Jatayu.";

/// The id of the app called `section`.
pub fn id(section: &str) -> String {
    format!("{PREFIX}{section}")
}

/// Make `window` an application of its own to the desktop. Called when it is
/// built and still hidden, and when its icon is added while it is open.
pub fn give(window: &WebviewWindow, section: &str) {
    platform::give(window, &id(section));
}

/// Undo [`give`]: the icon was removed, or the window is about to go.
pub fn take(window: &WebviewWindow) {
    platform::take(window);
}

/// Once, as the process starts.
pub fn process() {
    platform::process();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_id_is_its_section_after_ours() {
        assert_eq!(id("todo"), "app.jatayu.Jatayu.todo");
    }
}
