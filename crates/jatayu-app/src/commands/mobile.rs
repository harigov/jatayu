//! What only the phone shell does in the shared commands. A phone registers no
//! command of its own here: its vault is always on another computer.

use jatayu_service::agent::AgentEvent;
use jatayu_service::error::CommandResult;
use std::path::PathBuf;
use tauri::State;

use crate::commands::Bootstrap;
use crate::remotes;
use crate::state::AppState;

/// The phone shell. See `Bootstrap::mobile`.
pub(super) const MOBILE: bool = true;

/// A phone has one window, and it is the main one.
pub(super) fn ctx_for(_label: &str) -> jatayu_service::Ctx {
    jatayu_service::Ctx::local()
}

/// A phone has no panel for the assistant's questions to go on.
pub(super) struct Questions;

impl Questions {
    pub(super) fn new(_app: tauri::AppHandle, _window: &str) -> Self {
        Self
    }

    pub(super) fn see(&self, _event: &AgentEvent) {}
}

/// A phone has no windows of apps of their own to close.
pub(super) async fn close_app_windows(_app: &tauri::AppHandle) {}

/// Before this phone stops looking at computer `id`, or forgets it: take the
/// phone off that computer's list, so it does not go on pushing to one that no
/// longer shows it. The answer is held until the connection is gone: a
/// registration under way would otherwise put the phone back. See
/// `phone::notify_shell::leave`.
pub(super) async fn leaving<'a>(
    app: &'a tauri::AppHandle,
    id: &str,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    Some(crate::phone::notify_shell::leave(app, id).await)
}

pub(super) async fn bootstrap_local(
    _app: tauri::AppHandle,
    _state: State<'_, AppState>,
) -> CommandResult<Bootstrap> {
    // A phone holds no vault of its own -- see `mobile` -- so there is
    // nothing to look for on disk, open or resume serving.
    Ok(Bootstrap {
        vault_exists: false,
        default_path: PathBuf::new(),
        backends: Vec::new(),
        status: None,
        protocol: jatayu_service::PROTOCOL,
        remotes: remotes::list(),
        remote: None,
        opens_itself: false,
        trusts_login: false,
        mobile: true,
    })
}
