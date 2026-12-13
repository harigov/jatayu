//! macOS: the Dock.

use tauri::Manager;

/// Nothing runs before logging on a Mac.
pub(super) fn before_logging() {}

/// A click on the Dock icon, or opening the app again, while the
/// window is hidden -- which closing it does now, see the close
/// handler in `desktop_window_event`. macOS hands the running instance a reopen
/// rather than starting a second one, so the single-instance
/// callback never hears of it, and without this the window would
/// only come back from the menu bar. Asked of the main window
/// rather than read from `has_visible_windows`: an app open in a
/// window of its own is a visible window, and the main one is
/// still the one a click on the Dock is asking for.
pub(super) fn on_run_event(app: &tauri::AppHandle, event: &tauri::RunEvent) {
    if let tauri::RunEvent::Reopen { .. } = event
        && app
            .get_webview_window(crate::windows::MAIN)
            .is_some_and(|w| !w.is_visible().unwrap_or(true))
    {
        crate::tray::raise_window(app);
    }
}
