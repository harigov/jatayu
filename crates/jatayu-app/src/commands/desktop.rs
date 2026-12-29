//! What only the desktop shell registers: this computer's own vault, other
//! computers' servers, serving this vault, and the process's own furniture.
//! The shared commands are in the parent module.

pub(crate) mod furniture;
pub(crate) mod server;
pub(crate) mod serving;
pub(crate) mod vault;

pub(super) use vault::bootstrap_local;

use std::sync::Arc;

use jatayu_core::VaultStatus;
use jatayu_service::error::{CommandError, CommandResult};
use serde_json::Value;
use tauri::Manager;

use crate::remote::Remote;
use crate::state::AppState;
use crate::windowlock::{self, WindowLock};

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

/// See [`opening`].
static OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Held while a vault is put in place here: by `bootstrap_local`,
/// `create_vault`, `open_at` and `attach`, each once, since it cannot be taken
/// twice. Every window of Jatayu here has a page that may start at once with
/// another's, and two opens of one folder in one process would leave the
/// second read-only, and perhaps be the one kept. Whoever waited looks again
/// at what is open.
pub(super) async fn opening() -> Option<tokio::sync::MutexGuard<'static, ()>> {
    Some(OPENING.lock().await)
}

/// [`opening`], for `attach`.
pub(super) async fn connecting() -> Option<tokio::sync::MutexGuard<'static, ()>> {
    opening().await
}

/// See `Bootstrap::windows_locked`.
pub(super) fn windows_locked(
    app: &tauri::AppHandle,
    state: &AppState,
    status: Option<&VaultStatus>,
) -> bool {
    windowlock::is_locked_for(state, &app.state::<WindowLock>(), status)
}

/// A command that was given the password or the recovery code has succeeded:
/// the person is here, and the windows' lock is lifted. A password for a vault
/// on this computer is also that vault being looked at.
pub(super) async fn proved(app: &tauri::AppHandle, state: &AppState, name: &str) {
    if !windowlock::proves(name) {
        return;
    }
    if !state.is_remote() {
        windowlock::looked_at(false);
    }
    windowlock::lift(app).await;
}

/// Note it for a start from an app's icon. See `windowlock::looked_at`.
pub(super) fn back_here() {
    windowlock::looked_at(false);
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

/// Note that it is another computer's vault being looked at now. See
/// `windowlock::looked_at`.
pub(super) fn connected(_app: &tauri::AppHandle, _leaving_own: bool) {
    windowlock::looked_at(true);
}

/// A computer's vault is never set aside for another's.
pub(super) fn own_vault_aside(_app: &tauri::AppHandle) -> bool {
    false
}

/// A vault here is the one looked at. Its key is kept only when the person
/// turns on "opens itself" (`vault::set_opens_itself`).
pub(super) async fn vault_created(
    _app: &tauri::AppHandle,
    _vault: &std::sync::Arc<jatayu_core::Vault>,
    _password: Option<&str>,
) {
    windowlock::looked_at(false);
}

/// A vault here is the one looked at.
pub(super) async fn vault_opened(
    _app: &tauri::AppHandle,
    _vault: &std::sync::Arc<jatayu_core::Vault>,
) {
    windowlock::looked_at(false);
}
