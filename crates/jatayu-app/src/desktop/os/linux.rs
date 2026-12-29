//! Linux: the panel is drawn by this program run again, and the desktop's
//! proof of a press is put where a second start can pass it on.

use std::os::unix::process::CommandExt;
use std::process::Command;

use crate::launch::TOKEN_ARG;

/// This program run again to draw the panel under X11: before anything
/// else, logging included, since its stdout is how it talks to the app.
/// See `panel::child`.
pub(super) fn before_logging() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == crate::panel::child::CHILD_FLAG) {
        crate::panel::child::run_child();
    }
    pass_on_token();
}

/// The launcher gives its token in the environment, and the single-instance
/// plugin passes a second start's arguments only. So this program is run again,
/// in place, with the token among them; if that fails, it goes on without.
fn pass_on_token() {
    if std::env::args_os().any(|arg| arg == TOKEN_ARG) {
        return;
    }
    let Some(token) = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
        .iter()
        .find_map(|name| std::env::var_os(name).filter(|token| !token.is_empty()))
    else {
        return;
    };
    let Ok(program) = std::env::current_exe() else { return };
    let mut args = std::env::args_os();
    let mut again = Command::new(program);
    if let Some(name) = args.next() {
        again.arg0(name);
    }
    // Returns only on failure, and there is no log to tell yet.
    let _ = again.args(args).arg(TOKEN_ARG).arg(token).exec();
}

/// Linux has nothing to add to the event loop's events.
pub(super) fn on_run_event(_app: &tauri::AppHandle, _event: &tauri::RunEvent) {}

pub(super) fn shows(window: &tauri::WebviewWindow) -> bool {
    window.is_visible().unwrap_or(true)
}
