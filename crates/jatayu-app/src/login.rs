//! Starting Jatayu when the person signs in to the computer: the switch in
//! Settings, and what a start made that way does differently.
//!
//! The system's own list is the only record (`jatayu_os::login`). What it
//! writes there ends in [`HIDDEN_ARG`], so that such a start shows no window:
//! the app is in the tray, where routines run once the vault is open.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use jatayu_os::login::{self, LoginItem};
use jatayu_service::error::CommandResult;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::tray::Tray;
use crate::updates::program_to_start;

/// Start with the main window not shown. Only the login item passes it.
pub const HIDDEN_ARG: &str = "--hidden";

/// How long a hidden start has to put an icon in the tray.
const SETTLE: Duration = Duration::from_secs(20);

/// What Settings draws for the switch.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginStart {
    on: bool,
    /// Why the last change was not made.
    problem: Option<String>,
}

pub fn started_hidden() -> bool {
    std::env::args_os().any(|arg| arg == HIDDEN_ARG)
}

/// Do `f` with the login item for `program`.
fn with_item<T>(program: PathBuf, f: impl FnOnce(&LoginItem) -> T) -> T {
    f(&LoginItem {
        id: "app.jatayu.Jatayu",
        name: "Jatayu",
        program: &program,
        args: &[HIDDEN_ARG],
    })
}

fn status(problem: Option<String>) -> LoginStart {
    let on = program_to_start().is_ok_and(|program| with_item(program, login::enabled));
    LoginStart { on, problem }
}

#[tauri::command]
pub async fn start_at_login() -> CommandResult<LoginStart> {
    Ok(status(None))
}

#[tauri::command]
pub async fn set_start_at_login(on: bool) -> CommandResult<LoginStart> {
    let done =
        program_to_start().and_then(|program| with_item(program, |item| login::set(item, on)));
    Ok(status(done.err().map(|e| match e.kind() {
        // Already a sentence saying what to do.
        io::ErrorKind::InvalidInput => e.to_string(),
        _ => format!("This computer didn’t change it: {e}. Try again."),
    })))
}

/// At startup: an item that names a program that is gone, after a move or a
/// reinstall, is written again for this one. One that names another copy still
/// there is left alone, so that a second build does not take over.
pub fn refresh() {
    let Ok(program) = program_to_start() else { return };
    with_item(program, |item| {
        let gone = login::recorded_program(item).is_some_and(|recorded| !recorded.exists());
        if gone
            && login::enabled(item)
            && let Err(e) = login::set(item, true)
        {
            tracing::warn!(error = %e, "start at sign-in could not be brought up to date");
        }
    });
}

/// After a hidden start: if there is still no window and no tray icon -- the
/// icon switched off, nowhere to put one, a page that failed -- show the
/// window minimised, so that Jatayu is never running out of reach.
pub fn settle(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) else { return };
        if !window.is_visible().unwrap_or(true) && !app.state::<Tray>().is_showing() {
            let _ = window.minimize();
            let _ = window.show();
        }
    });
}
