//! The phone's own keyboard, kept connected to the computer.
//!
//! The keyboard is a program of its own beside the app (an extension on an
//! iPhone, a service in its own process on Android) with a token of its own,
//! which only the app can get for it. Turning the keyboard on happens in the
//! phone's settings, where nothing says that; so the app looks each time it
//! connects or comes to the front ([`settle`]), and a keyboard that is on and
//! not connected to this computer is connected then, without being asked.

use std::sync::Arc;
use std::time::Duration;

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

/// How many times the keyboard has been told to forget its computer. A token
/// asked for before one of those is not stored after it. Held while a token
/// is stored or cleared, never while a computer is waited on.
static FORGOTTEN: tokio::sync::Mutex<u64> = tokio::sync::Mutex::const_new(0);

/// How long a computer has to make or revoke a token.
const COMPUTER_LIMIT: Duration = Duration::from_secs(20);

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
        if let Some(shell) = app.try_state::<Shell>() {
            shell.change(|c| c.keyboard_off = false)?;
        }
        connect(app, &remote.client).await?;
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
    let _one = SETTING_UP.lock().await;
    let forgotten = app.try_state::<Shell>().is_some_and(|s| s.snapshot().keyboard_off);
    // Behind the app a locked iPhone keeps its keychain shut, and a token
    // that is there would look missing.
    if forgotten || !foreground_now(app).await {
        return;
    }
    let Ok(state) = state(app).await else { return };
    if !state.enabled || state.connection() == Some(client.connection().id.as_str()) {
        return;
    }
    match connect(app, client).await {
        Ok(true) => tracing::info!("phone: the keyboard was connected to this computer"),
        Ok(false) => {}
        Err(e) => tracing::warn!(error = %e, "phone: the keyboard could not be connected"),
    }
}

/// Ask the paired computer for a keyboard-only child token and hand the
/// connection and token to the native side, where the keyboard process reads
/// them. The token is tied to this phone's device row and revoked with it.
/// `false` when the keyboard was told to forget its computer meanwhile.
async fn connect(app: &AppHandle, client: &RemoteClient) -> CommandResult<bool> {
    let before = *FORGOTTEN.lock().await;
    let connection = client.connection().clone();
    let child =
        tokio::time::timeout(COMPUTER_LIMIT, client.keyboard_token(Some("Jatayu keyboard")))
            .await
            .map_err(|_| {
                CommandError::new("unavailable", "Your computer took too long to answer.")
            })??;
    let forgotten = FORGOTTEN.lock().await;
    if *forgotten != before {
        drop(forgotten);
        let _ = tokio::time::timeout(COMPUTER_LIMIT, client.revoke_keyboard_token()).await;
        return Ok(false);
    }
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
    .map_err(native_error)?;
    Ok(true)
}

/// Forget the keyboard's computer because the person asked, until they set it
/// up again.
pub(crate) async fn forget(app: &AppHandle) -> CommandResult<()> {
    if let Some(shell) = app.try_state::<Shell>() {
        shell.change(|c| c.keyboard_off = true)?;
    }
    leave(app, |_| true).await
}

/// Take the keyboard's token away if it belongs to a pairing `left` says this
/// phone is leaving. What is stored goes at once; the computer is told behind,
/// since it may be switched off, and nothing here should wait for it.
pub(crate) async fn leave(app: &AppHandle, left: impl Fn(&str) -> bool) -> CommandResult<()> {
    let id = {
        let mut forgotten = FORGOTTEN.lock().await;
        *forgotten += 1;
        let state = state(app).await?;
        let Some(id) = state.connection().filter(|id| left(id)).map(str::to_string) else {
            return Ok(());
        };
        ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().keyboard_clear().await })
            .await
            .map_err(native_error)?;
        id
    };
    // Read now: a pairing being forgotten is gone in a moment.
    let Some(connection) = crate::remotes::list().into_iter().find(|c| c.id == id) else {
        return Ok(());
    };
    let Ok(token) = crate::remotes::token(&id) else { return Ok(()) };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _one = SETTING_UP.lock().await;
        // Set up again since: the computer dropped the old token itself when
        // it made the new one, and this would revoke that.
        if state(&app).await.is_ok_and(|s| s.connection() == Some(id.as_str())) {
            return;
        }
        let told = tokio::time::timeout(COMPUTER_LIMIT, async {
            RemoteClient::resume(connection, token).await?.revoke_keyboard_token().await
        });
        if !matches!(told.await, Ok(Ok(_))) {
            tracing::info!("phone: the computer could not be told the keyboard has left it");
        }
    });
    Ok(())
}
