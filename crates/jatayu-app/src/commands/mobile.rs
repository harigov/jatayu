//! What only the phone shell does in the shared commands: a vault the phone
//! keeps itself is opened by `phone::local`, which keeps its key with the
//! phone so it opens in the background too. See
//! `docs/plans/phone-own-vault.md`.

use jatayu_service::agent::AgentEvent;
use jatayu_service::error::CommandResult;
use tauri::{Manager, State};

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

/// Held while `create_vault` or `open_vault` puts a vault in place, so that
/// the phone's own opening of its vault -- from `bootstrap`, or a background
/// pass -- waits and then finds the work done, rather than open the same
/// folder a second time, read-only, and perhaps be the one kept. See
/// `phone::local::OPENING`.
pub(super) async fn opening() -> Option<tokio::sync::MutexGuard<'static, ()>> {
    Some(crate::phone::local::hold_opening().await)
}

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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<Bootstrap> {
    // Opened in `setup` already (`phone::local::open_at_start`), unless that
    // is still under way or there was nothing yet; asking again is safe.
    crate::phone::local::open(&app).await;
    let service = state.local_service();
    let path = service
        .as_ref()
        .and_then(|s| s.last_path())
        .filter(|p| jatayu_vault::exists(p))
        .unwrap_or_else(jatayu_vault::default_vault_dir);
    Ok(Bootstrap {
        vault_exists: jatayu_vault::exists(&path),
        default_path: path,
        backends: jatayu_vault::available_backends(),
        status: service.as_ref().and_then(|s| s.get()).map(|v| v.status()),
        protocol: jatayu_service::PROTOCOL,
        remotes: remotes::list(),
        remote: None,
        // The phone keeps the key whenever it can (`phone::local`); there is
        // no switch for it, and the app lock guards the screen instead.
        opens_itself: false,
        trusts_login: false,
        mobile: true,
        local: true,
        capabilities: jatayu_service::host::capabilities(),
    })
}

/// A vault just made on this phone: keep its key, so it opens by itself, in
/// the background too.
pub(super) async fn vault_created(
    app: &tauri::AppHandle,
    vault: &std::sync::Arc<jatayu_core::Vault>,
    password: Option<&str>,
) {
    crate::phone::local::keep_key(app, vault, password).await;
}

/// A vault just opened on this phone: unlock it with the key kept for it, if
/// one is.
pub(super) async fn vault_opened(
    app: &tauri::AppHandle,
    _vault: &std::sync::Arc<jatayu_core::Vault>,
) {
    let Some(service) = app.state::<AppState>().local_service() else { return };
    crate::phone::local::unlock_with_kept_key(app, &service).await;
}
