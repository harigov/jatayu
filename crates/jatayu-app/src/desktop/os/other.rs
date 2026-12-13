//! Windows, and anything else with a desktop: nothing runs before logging,
//! and the event loop's own events need nothing more.

pub(super) fn before_logging() {}

pub(super) fn on_run_event(_app: &tauri::AppHandle, _event: &tauri::RunEvent) {}
