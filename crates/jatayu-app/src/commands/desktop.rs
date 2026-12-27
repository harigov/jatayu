//! What only the desktop shell registers: this computer's own vault, other
//! computers' servers, serving this vault, and the process's own furniture.
//! The shared commands are in the parent module.

pub(crate) mod furniture;
pub(crate) mod server;
pub(crate) mod serving;
pub(crate) mod vault;

pub(super) use vault::bootstrap_local;

use std::sync::Arc;

use jatayu_service::error::{CommandError, CommandResult};
use serde_json::Value;

use crate::remote::Remote;
use crate::state::AppState;

/// Not the phone's shell. See `Bootstrap::mobile`.
pub(super) const MOBILE: bool = false;

/// Where the request came from, for the service: an app window of its own or
/// the main one. See `windows::ctx_for`.
pub(super) use crate::windows::ctx_for;

/// The assistant's questions the turn puts on the panel while the window that
/// asked is out of sight. See `askcard`.
pub(super) use crate::askcard::WindowQuestions as Questions;

/// Apps open in windows of their own close first, writing what was typed in
/// them to the vault they were looking at, whenever this shell is about to
/// look at a different one -- a vault created or opened here, a connection
/// made, left or forgotten. A window left open would keep drawing the old
/// vault's stores over the new one's. They are not reopened: which apps the
/// person has open is theirs to say again. See `windows`.
pub(super) async fn close_app_windows(app: &tauri::AppHandle) {
    crate::windows::keep::leaving(app);
    for label in tauri::Manager::webview_windows(app).keys() {
        if crate::windows::is_app_window(label) {
            crate::windows::keep::closed(app, label);
        }
    }
    crate::windows::close_all(app);
    crate::windows::settle(app, crate::CLOSE_GRACE / 2).await;
}

/// Nothing: on a computer only the page opens or makes a vault, one command
/// at a time.
pub(super) async fn opening() -> Option<tokio::sync::MutexGuard<'static, ()>> {
    None
}

/// Nothing: a desktop has no notification registration to take down before it
/// stops looking at a computer.
pub(super) async fn disconnecting<'a>(
    _app: &'a tauri::AppHandle,
    _id: &str,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    None
}

/// Nothing: see [`disconnecting`].
pub(super) async fn disconnected(_app: &tauri::AppHandle) {}

/// Nothing: see [`disconnecting`].
pub(super) async fn forgetting<'a>(
    _app: &'a tauri::AppHandle,
    _id: &str,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    None
}

/// Nothing: a desktop keeps no notes about the computers it looked at.
pub(super) fn forgotten(_app: &tauri::AppHandle, _id: &str) {}

/// Nothing: see [`forgotten`].
pub(super) async fn after_forget(_app: &tauri::AppHandle) {}

/// The assistant's own click is not the person's yes. One that is theirs is
/// noted: see `screen::answered_here`.
pub(super) fn refuse_own_click(name: &str, args: &Value) -> CommandResult<()> {
    if name == "confirm_tool_call" && args.get("approved").and_then(Value::as_bool) == Some(true) {
        if crate::screen::acting() {
            return Err(CommandError::new(
                "invalid",
                "Jatayu was using the mouse just then. Press it again.",
            ));
        }
        crate::screen::answered_here();
    }
    Ok(())
}

/// Nothing: a computer's kept key goes only with its own switch
/// (`vault::set_opens_itself`).
pub(super) async fn locking(
    _app: &tauri::AppHandle,
    _state: &AppState,
    _name: &str,
    _args: &Value,
) -> Option<tokio::sync::MutexGuard<'static, ()>> {
    None
}

/// Nothing: a computer keeps no key for a password typed into it.
pub(super) fn password_to_keep(_name: &str, _args: &Value) -> Option<String> {
    None
}

/// Nothing: see [`password_to_keep`].
pub(super) async fn unlocked_with(
    _app: &tauri::AppHandle,
    _state: &AppState,
    _password: Option<String>,
) {
}

/// Nothing: a computer has no keyboard of its own holding a connection.
pub(super) async fn attaching(_app: &tauri::AppHandle, _connection_id: &str) {}

/// Always: a computer's window is only built for somebody to look at.
pub(super) async fn may_unlock(_app: &tauri::AppHandle) -> bool {
    true
}

/// Nothing: a desktop remembers no deliberate Disconnect.
pub(super) fn unlocked_on_attach(_app: &tauri::AppHandle) {}

/// Nothing: see [`attaching`].
pub(super) fn attached(_app: &tauri::AppHandle, _remote: &Arc<Remote>) -> bool {
    false
}

/// Nothing: see [`attached`].
pub(super) fn connected(_app: &tauri::AppHandle, _leaving_own: bool) {}

/// A computer's vault is never set aside for another's.
pub(super) fn own_vault_aside(_app: &tauri::AppHandle) -> bool {
    false
}

/// Nothing: a computer's key is kept only when the person turns on "opens
/// itself" (`vault::set_opens_itself`).
pub(super) async fn vault_created(
    _app: &tauri::AppHandle,
    _vault: &std::sync::Arc<jatayu_core::Vault>,
    _password: Option<&str>,
) {
}

/// Nothing: see [`vault_created`].
pub(super) async fn vault_opened(
    _app: &tauri::AppHandle,
    _vault: &std::sync::Arc<jatayu_core::Vault>,
) {
}
