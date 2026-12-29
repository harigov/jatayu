//! What only the phone shell does in the shared commands: a vault the phone
//! keeps itself is opened by `phone::local`, which keeps its key with the
//! phone so it opens in the background too. See
//! `docs/plans/phone-own-vault.md`.

use std::sync::Arc;

use jatayu_core::VaultStatus;
use jatayu_phone::PhoneExt;
use jatayu_service::agent::AgentEvent;
use jatayu_service::error::CommandResult;
use serde_json::Value;
use tauri::{Manager, State};

use crate::commands::Bootstrap;
use crate::remote::Remote;
use crate::remotes;
use crate::state::AppState;

/// The phone shell. See `Bootstrap::mobile`.
pub(super) const MOBILE: bool = true;

/// A phone has one window, and it is the main one.
/// It says what the phone is, for Activity: the host name the service would
/// use otherwise is "localhost" on most phones.
pub(super) fn ctx_for(_label: &str) -> jatayu_service::Ctx {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let name = NAME.get_or_init(crate::device_name::device_name).clone();
    jatayu_service::Ctx { device_name: Some(name), ..jatayu_service::Ctx::local() }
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

/// None: a phone's callers of `attach` may hold that lock already, and it
/// cannot be taken twice.
pub(super) async fn connecting() -> Option<tokio::sync::MutexGuard<'static, ()>> {
    None
}

/// A phone has no lock over windows: its app lock guards the screen.
pub(super) fn windows_locked(
    _app: &tauri::AppHandle,
    _state: &AppState,
    _status: Option<&VaultStatus>,
) -> bool {
    false
}

/// Nothing: see [`windows_locked`].
pub(super) async fn proved(_app: &tauri::AppHandle, _state: &AppState, _name: &str) {}

/// Nothing: a phone has no icons of apps to start from.
pub(super) fn back_here() {}

/// Before this phone stops looking at computer `id`: drop the keyboard's
/// connection to it, and take the phone off that computer's list, so it does
/// not go on pushing to one that no longer shows it. The answer is held until
/// the connection is gone: a registration under way would otherwise put the
/// phone back. See `phone::notify_shell::leave`.
pub(super) async fn disconnecting<'a>(
    app: &'a tauri::AppHandle,
    id: &str,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    let _ = crate::phone::keyboard::leave(app, |of| of == id).await;
    Some(crate::phone::notify_shell::leave(app, id).await)
}

/// Remember that the person asked for this, and that there is nothing to
/// come back for.
pub(super) async fn disconnected(app: &tauri::AppHandle) {
    // Leaving the computer is how a phone goes back to its own vault.
    crate::phone::local::set_aside(app, false);
    crate::phone::sync::set_disconnected(app, true);
    crate::phone::background::reschedule(app).await;
    crate::phone::sync::resume_own(app);
}

/// [`disconnecting`], for a pairing being forgotten, connected or not: the
/// computer is told first.
pub(super) async fn forgetting<'a>(
    app: &'a tauri::AppHandle,
    id: &str,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    let left = crate::phone::notify_shell::leave(app, id).await;
    let _ = crate::phone::keyboard::leave(app, |of| of == id).await;
    Some(left)
}

/// Drop what the phone noted about computer `id`, before its pairing goes.
pub(super) fn forgotten(app: &tauri::AppHandle, id: &str) {
    let used = crate::phone::sync::note_forgotten(app, id);
    let another = remotes::list().iter().any(|c| c.id != id);
    // With the computer this phone used gone, or the last of them, its own
    // vault is what there is. Another computer's going changes nothing: the one
    // in use may only be switched off.
    if !app.state::<AppState>().is_remote() && (used || !another) {
        crate::phone::local::set_aside(app, false);
        crate::phone::sync::resume_own(app);
    }
}

/// What the system was asked to wake the app for may have gone with it.
pub(super) async fn after_forget(app: &tauri::AppHandle) {
    crate::phone::background::reschedule(app).await;
}

/// A phone has no hand of the assistant's to press with.
pub(super) fn refuse_own_click(_name: &str, _args: &Value) -> CommandResult<()> {
    Ok(())
}

/// The person pressed Lock on a vault this phone keeps (the page says so with
/// `byHand`; a `lock` sent after a locked error does not): the kept key is
/// forgotten, so that neither the next start, a background pass nor a press on
/// the lock screen opens it until the password is typed. What is answered is
/// held until the vault is locked, so that no opening under way unlocks it
/// with a key read before this.
pub(super) async fn locking(
    app: &tauri::AppHandle,
    state: &AppState,
    name: &str,
    args: &Value,
) -> Option<tokio::sync::MutexGuard<'static, ()>> {
    let by_hand = name == "lock" && args.get("byHand").and_then(Value::as_bool) == Some(true);
    if !by_hand || state.is_remote() {
        return None;
    }
    let held = crate::phone::local::hold_opening().await;
    crate::phone::local::forget_key(app).await;
    Some(held)
}

/// The password a vault this phone keeps is being unlocked with.
pub(super) fn password_to_keep(name: &str, args: &Value) -> Option<String> {
    (name == "unlock")
        .then(|| args.get("password").and_then(Value::as_str).map(str::to_owned))
        .flatten()
}

/// A vault this phone keeps, unlocked with its password: the phone keeps the
/// key again, so it opens by itself next time. See `phone::local`.
pub(super) async fn unlocked_with(
    app: &tauri::AppHandle,
    state: &AppState,
    password: Option<String>,
) {
    if !state.is_remote() {
        crate::phone::local::unlocked_with(app, password).await;
    }
}

/// Switching to a different computer drops the keyboard's old connection and
/// revokes its child token there.
pub(super) async fn attaching(app: &tauri::AppHandle, connection_id: &str) {
    let _ = crate::phone::keyboard::leave(app, |id| id != connection_id).await;
}

/// On a phone a background launch can build the window too; do not send the
/// key or clear a deliberate Disconnect unless the app is actually in front.
pub(super) async fn may_unlock(app: &tauri::AppHandle) -> bool {
    let foreground = app.phone().app_foreground().await.unwrap_or(false);
    crate::phone::plan::attach_unlocks(true, foreground)
}

/// The window is looking at a computer again.
pub(super) fn unlocked_on_attach(app: &tauri::AppHandle) {
    crate::phone::sync::set_disconnected(app, false);
}

/// Behind the connection being made: the keyboard is no part of it. Answers
/// whether this connection is what set this phone's own vault aside.
pub(super) fn attached(app: &tauri::AppHandle, remote: &Arc<Remote>) -> bool {
    // A phone with a vault of its own has now chosen a computer's instead.
    // Said here, once there is a connection to go to, so that a pairing that
    // fails leaves the phone as it was.
    let leaving_own = crate::phone::local::has_vault(app);
    if leaving_own {
        crate::phone::local::set_aside(app, true);
    }
    let (app, remote) = (app.clone(), remote.clone());
    tauri::async_runtime::spawn(async move {
        crate::phone::keyboard::settle(&app, &remote.client).await;
    });
    leaving_own
}

/// The window is on the computer now: what this phone had scheduled from its
/// own vault, set aside, gives way to what that computer has coming. On
/// `leaving_own` it goes first, whether or not the computer can answer yet.
pub(super) fn connected(app: &tauri::AppHandle, leaving_own: bool) {
    if !crate::phone::local::aside(app) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if leaving_own {
            crate::phone::notify_shell::clear_coming(&app).await;
        }
        crate::phone::notify_shell::refresh_coming(&app).await;
        crate::phone::background::reschedule(&app).await;
    });
}

/// See `Bootstrap::own_vault_aside`.
pub(super) fn own_vault_aside(app: &tauri::AppHandle) -> bool {
    crate::phone::local::aside(app)
}

pub(super) async fn bootstrap_local(
    window: tauri::Window,
    state: State<'_, AppState>,
) -> CommandResult<Bootstrap> {
    let app = window.app_handle().clone();
    // Opened in `setup` already (`phone::local::open_at_start`), unless that
    // is still under way or there was nothing yet; asking again is safe.
    crate::phone::local::open(&app).await;
    let service = state.local_service();
    let path = service
        .as_ref()
        .and_then(|s| s.last_path())
        .filter(|p| jatayu_vault::exists(p))
        .unwrap_or_else(jatayu_vault::default_vault_dir);
    // Set aside: there is a vault here, and the phone is not using it.
    let aside = crate::phone::local::aside(&app);
    Ok(Bootstrap {
        vault_exists: !aside && jatayu_vault::exists(&path),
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
        windows_locked: false,
        mobile: true,
        local: !aside,
        own_vault_aside: aside,
        capabilities: jatayu_service::host::capabilities(),
        person_name: None,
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
