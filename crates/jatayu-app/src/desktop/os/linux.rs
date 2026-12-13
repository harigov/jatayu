//! Linux: the panel is drawn by this program run again.

/// This program run again to draw the panel under X11: before anything
/// else, logging included, since its stdout is how it talks to the app.
/// See `panel::child`.
pub(super) fn before_logging() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == crate::panel::child::CHILD_FLAG) {
        crate::panel::child::run_child();
    }
}

/// Linux has nothing to add to the event loop's events.
pub(super) fn on_run_event(_app: &tauri::AppHandle, _event: &tauri::RunEvent) {}
