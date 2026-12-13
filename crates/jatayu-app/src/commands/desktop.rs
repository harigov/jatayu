//! What only the desktop shell registers: this computer's own vault, other
//! computers' servers, serving this vault, and the process's own furniture.
//! The shared commands are in the parent module.

pub(crate) mod furniture;
pub(crate) mod server;
pub(crate) mod serving;
pub(crate) mod vault;

pub(super) use vault::bootstrap_local;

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
    crate::windows::close_all(app);
    crate::windows::settle(app, crate::CLOSE_GRACE / 2).await;
}

/// Nothing: a desktop has no notification registration to take down before it
/// stops looking at a computer.
pub(super) async fn leaving<'a>(
    _app: &'a tauri::AppHandle,
    _id: &str,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    None
}
