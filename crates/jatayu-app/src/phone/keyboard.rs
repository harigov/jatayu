//! The phone's own keyboard, kept connected to the computer.
//!
//! The keyboard is a program of its own beside the app (an extension on an
//! iPhone, a service in its own process on Android) with a token of its own,
//! which only the app can get for it. Turning the keyboard on happens in the
//! phone's settings, where nothing says that; so the app looks each time it
//! connects or comes to the front ([`settle`]), and a keyboard that is on and
//! not connected to this computer is connected then, without being asked.

use std::sync::Arc;

use jatayu_phone::{KeyboardConfig, KeyboardState, PhoneExt};
use jatayu_server::client::RemoteClient;
use jatayu_service::error::{CommandError, CommandResult, codes};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::background::foreground_now;
use super::native::{NATIVE_LIMIT, ask, native_error};
use super::sync::Shell;
use crate::remote::Remote;
use crate::state::{AppState, SessionHandle};

/// One setup at a time. The computer keeps one keyboard token for each phone
/// and drops the last when it makes the next, so two at once could leave the
/// dropped one stored.
static SETTING_UP: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What the settings card shows: `KeyboardStatus` in `ui/src/lib/api.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardStatus {
    /// Turned on in the phone's settings.
    pub enabled: bool,
    /// Has its token for the computer this app is looking at.
    pub connected: bool,
    /// Whether the app may use the microphone, which the keyboard borrows:
    /// `granted`, `denied`, or `ask` when nobody has been asked.
    pub microphone: String,
    /// There is a computer to do the listening and writing: false on a phone
    /// that keeps its own vault.
    pub computer: bool,
}

async fn state(app: &AppHandle) -> CommandResult<KeyboardState> {
    ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().keyboard_state().await })
        .await
        .map_err(native_error)
}

fn remote(app: &AppHandle) -> Option<Arc<Remote>> {
    match app.state::<AppState>().session() {
        SessionHandle::Remote(remote) => Some(remote),
        SessionHandle::Local(_) => None,
    }
}

pub(crate) async fn status(app: &AppHandle) -> CommandResult<KeyboardStatus> {
    let state = state(app).await?;
    let remote = remote(app);
    Ok(KeyboardStatus {
        enabled: state.enabled,
        connected: remote
            .as_ref()
            .is_some_and(|r| state.connection().is_some_and(|id| id == r.client.connection().id)),
        microphone: state.microphone,
        computer: remote.is_some(),
    })
}

/// Connect the keyboard because the person asked, and ask for the microphone
/// while they are here: the keyboard uses the app's permission and cannot ask
/// for it itself.
pub(crate) async fn set_up(app: &AppHandle) -> CommandResult<KeyboardStatus> {
    let Some(remote) = remote(app) else {
        return Err(CommandError::new(
            codes::UNSUPPORTED,
            "Dictating, rewriting and Ask need a computer to do them, and this phone keeps its \
             vault by itself. The keys work without one.",
        ));
    };
    {
        let _one = SETTING_UP.lock().await;
        connect(app, &remote.client).await?;
    }
    if let Some(shell) = app.try_state::<Shell>() {
        shell.change(|c| c.keyboard_off = false)?;
    }
    // No limit: it waits on the person.
    ask(app, None, |app| async move { app.phone().keyboard_microphone().await })
        .await
        .map_err(native_error)?;
    status(app).await
}

/// Connect a keyboard that is on and has no token for this computer. Never
/// raised: the person did not ask, and the card says how things stand.
pub(crate) async fn settle(app: &AppHandle, client: &RemoteClient) {
    let forgotten = app.try_state::<Shell>().is_some_and(|s| s.snapshot().keyboard_off);
    // Behind the app a locked iPhone keeps its keychain shut, and a token
    // that is there would look missing.
    if forgotten || !foreground_now(app).await {
        return;
    }
    let _one = SETTING_UP.lock().await;
    let Ok(state) = state(app).await else { return };
    if !state.enabled || state.connection() == Some(client.connection().id.as_str()) {
        return;
    }
    match connect(app, client).await {
        Ok(()) => tracing::info!("phone: the keyboard was connected to this computer"),
        Err(e) => tracing::warn!(error = %e, "phone: the keyboard could not be connected"),
    }
}

/// Ask the paired computer for a keyboard-only child token and hand the
/// connection and token to the native side, where the keyboard process reads
/// them. The token is tied to this phone's device row and revoked with it.
async fn connect(app: &AppHandle, client: &RemoteClient) -> CommandResult<()> {
    let connection = client.connection().clone();
    let child = client.keyboard_token(Some("Jatayu keyboard")).await?;
    let config = KeyboardConfig {
        host: connection.host,
        fingerprint: connection.fingerprint,
        name: connection.name,
        user: connection.user,
        token: child.token,
        device_id: child.device_id,
        connection_id: connection.id,
    };
    ask(
        app,
        Some(NATIVE_LIMIT),
        move |app| async move { app.phone().keyboard_store(&config).await },
    )
    .await
    .map_err(native_error)
}
