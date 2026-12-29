//! What the webview can call.
//!
//! A small, fixed set, where there were ninety. Everything a vault can be
//! asked to do is in [`jatayu_service`] now and is reached through
//! [`call`], which takes a name and a bag of JSON and hands back JSON. What
//! is left here is the handful of things that are about *this process*
//! rather than about a vault.
//!
//! # Which things, and why they cannot be commands
//!
//! * **Opening and creating a vault**, and `bootstrap`, which decides what this
//!   session is about. A vault is handed to a service; a service does not go
//!   looking for one, and a remote client must not be able to make the server
//!   open a different vault.
//! * **`ready_to_close`**, which destroys the window.
//! * **The tray**, which is a platform menu this process owns, and the badge
//!   on the application's icon, which is the same kind of thing.
//! * **`put_blob`**, which is bytes rather than JSON -- see its own comment.
//! * **`send_message`**, which answers with a stream rather than a value.
//!
//! # `async fn`, always
//!
//! A `#[tauri::command]` on a *synchronous* function is dispatched inline on
//! the thread that runs the platform's UI loop, so it does not merely miss the
//! blocking pool -- it holds the window while it runs. Everything here is
//! `async` and the service does its own hop to the blocking pool inside.

use jatayu_core::VaultStatus;
use jatayu_service::Ctx;
use jatayu_service::agent::AgentEvent;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::service::blocking;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Manager, State};

use crate::device_name::device_name;
use crate::remote::{self, Remote};
use crate::remotes;
use crate::state::AppState;
use jatayu_server::client::{Connection, RemoteClient};
use jatayu_server::wire::RecoverRequest;

// What differs between the desktop shell and the phone's, picked once.
//
// Each shell's file supplies, with these names and signatures:
//
// * `MOBILE`, whether this is the phone's shell (`Bootstrap::mobile`);
// * `bootstrap_local`, [`bootstrap`] for a window that is not on another
//   computer's vault: the desktop opens this computer's own, a phone has none;
// * `ctx_for`, where a request came from, for the service: an app window of
//   its own or the main one (see `windows::ctx_for`);
// * `Questions`, the assistant's questions put on the panel while the window
//   that asked is out of sight, which sees each event of a turn;
// * `close_app_windows`, closing the windows of apps before this shell looks
//   at a different vault;
// * `refuse_own_click`, a confirmation the assistant's own hand pressed;
// * `windows_locked`, `Bootstrap::windows_locked`, and `proved`, which lifts
//   that lock after a command that was given the password or recovery code.
//   A phone has no such lock. See `windowlock`;
// * `opening`, held while a vault is put in place in this process, and
//   `connecting`, the same lock for `attach` to hold while it makes a
//   connection, which a phone does not take;
// * `password_to_keep` and `unlocked_with`, the password that unlocked a
//   vault in this process, which a phone keeps the key for;
// * `locking`, the person's own Lock, on which a phone forgets that key,
//   answering what must be held until the vault is locked;
// * `disconnecting` and `disconnected`, what is done before and after the
//   window stops looking at a computer, `disconnecting` answering what must
//   be held until the connection is gone;
// * `forgetting`, `forgotten` and `after_forget`, the same for a pairing that
//   is dropped, with `forgotten` just before it goes;
// * `attaching`, `may_unlock`, `unlocked_on_attach`, `attached` and
//   `connected`, what goes with a connection being made, in that order;
// * `own_vault_aside`, `Bootstrap::own_vault_aside` for a window on another
//   computer;
// * `back_here`, the window looking at this process again after another
//   computer's vault;
// * `vault_created` and `vault_opened`, what the shell does once a vault in
//   this process is made or opened: a phone keeps its key (`phone::local`).
//
// The commands only the desktop registers are in its own file; creating and
// opening a vault in this process, which both shells do, in `vault`.
#[cfg(desktop)]
pub(crate) mod desktop;
#[cfg(desktop)]
use desktop as shell;
#[cfg(mobile)]
pub(crate) mod mobile;
#[cfg(mobile)]
use mobile as shell;
pub(crate) mod restore;
pub(crate) mod vault;

/// What the interface needs before any vault is open.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub vault_exists: bool,
    /// The vault location in play: the one last opened if it is still there,
    /// otherwise where a new vault would be created.
    pub default_path: PathBuf,
    /// Every backend this build can open, with the fields each one needs
    /// configuring. The setup screen renders these rather than knowing that
    /// Postgres exists.
    pub backends: Vec<jatayu_core::BackendInfo>,
    pub status: Option<VaultStatus>,
    /// The command surface this build speaks. The interface does not use it;
    /// it is here so that a mismatch is visible in a bug report.
    pub protocol: u32,
    /// Vaults on other computers this copy has paired with, most recent last.
    /// The picker offers them beside "open a vault".
    pub remotes: Vec<Connection>,
    /// The connection this window is on, if it is on one.
    pub remote: Option<Connection>,
    /// Whether this machine holds the key to the local vault, so that it
    /// opens without a password when the process starts. Off unless somebody
    /// turned it on; see `autounlock`.
    pub opens_itself: bool,
    /// A window on a vault on another computer: whether the person said that
    /// signing in to this computer is the lock, so the window does not lock
    /// itself when left alone. Always false for a vault on this computer,
    /// whose own switch is `opens_itself`. See `remotes::trusts_login`.
    pub trusts_login: bool,
    /// Whether Jatayu's windows here are locked, so that a page starting now
    /// shows the lock screen first. Always false on a phone, which has the app
    /// lock. See `windowlock`.
    pub windows_locked: bool,
    /// The phone shell: always a remote client, so the setup screen offers
    /// the vaults it has paired with and a pairing link, and never a vault of
    /// its own. Also what tells the interface to lay itself out for a phone
    /// and to leave alone what the shell does not have -- the tray, the
    /// OS-wide keys, the microphone. See `mobile`.
    pub mobile: bool,
    /// This shell holds the vault itself, in this process: a computer's own
    /// vault, or one the phone keeps (`docs/plans/phone-own-vault.md`).
    /// False while looking at a vault on another computer.
    pub local: bool,
    /// A phone that keeps a vault of its own and is using a computer's
    /// instead, so the interface can offer the way back. See
    /// `phone::local::has_vault`.
    pub own_vault_aside: bool,
    /// What the host running the vault's service can do at all, so the
    /// interface hides what it cannot. See `jatayu_service::host`.
    pub capabilities: jatayu_service::host::Capabilities,
    /// The name on this computer's account, which setup starts its name field
    /// from. Absent when the account has none worth showing, on a phone, which
    /// does not tell apps who owns it, and for a vault on another computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person_name: Option<String>,
}

#[tauri::command]
pub async fn bootstrap(
    window: tauri::Window,
    state: State<'_, AppState>,
) -> CommandResult<Bootstrap> {
    let app = window.app_handle().clone();
    // A window already looking at another machine's vault is not one that
    // should quietly open a local one underneath it.
    if state.is_remote() {
        let mut boot = remote_bootstrap(&app, &state).await;
        boot.own_vault_aside = shell::own_vault_aside(&app);
        return Ok(boot);
    }
    shell::bootstrap_local(window, state).await
}

/// [`bootstrap`] for a window already looking at a vault on another computer.
async fn remote_bootstrap(app: &tauri::AppHandle, state: &AppState) -> Bootstrap {
    let session = state.session().as_session();
    let status = session.status().await;
    Bootstrap {
        windows_locked: shell::windows_locked(app, state, status.as_ref()),
        vault_exists: true,
        default_path: jatayu_vault::default_vault_dir(),
        backends: jatayu_vault::available_backends(),
        status,
        protocol: jatayu_service::PROTOCOL,
        remotes: remotes::list(),
        remote: session.connection(),
        // The vault's own key is the other computer's business and this
        // switch, for a vault there, is about what this device keeps: its
        // half of the key, which the server unwraps after a restart. See
        // `enable_remote_unlock`.
        opens_itself: match session.connection() {
            Some(connection) => {
                blocking(move || Ok(remotes::has_unlock_key(&connection))).await.unwrap_or(false)
            }
            None => false,
        },
        // A phone has the app lock for this instead, and never offers it.
        trusts_login: !shell::MOBILE
            && session.connection().is_some_and(|c| remotes::trusts_login(&c.id)),
        mobile: shell::MOBILE,
        local: false,
        own_vault_aside: false,
        // A computer serving the vault: everything a computer can.
        capabilities: jatayu_service::host::Capabilities::FULL,
        person_name: None,
    }
}

/// Run any command in the service by name.
///
/// The one entry point for everything the interface does to a vault. `args` is
/// the same bag of named arguments each command took as separate parameters
/// before, so nothing about the wire changed when they moved.
///
/// `request_id` is minted by the interface for a write. It does nothing on a
/// local vault, where a command cannot half-happen, and everything on a remote
/// one -- see `jatayu_service::idempotency`. Carrying it on both paths is
/// what keeps the two identical.
///
/// Stamped with the window it came from -- see `windows::ctx_for` -- so a
/// write made in a window of one app reaches the main window's lists, and
/// the other way round.
///
/// Two checks come before the service sees anything, both in `guard` and both
/// for the case that script in a window is not the interface. A window that
/// is not the main window or an app window runs only the service commands its
/// own page uses. And a connection that would run a program on this computer
/// -- added, or changed to run a different one -- is put to the person in a
/// dialog of the platform's own, which no script can click, before the
/// service is asked to make it.
#[tauri::command]
pub async fn call(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    name: String,
    args: Option<Value>,
    request_id: Option<String>,
) -> CommandResult<Value> {
    crate::guard::check_window_call(webview.label(), &name)?;
    let args = args.unwrap_or(Value::Null);
    // The assistant's own click is not the person's yes.
    shell::refuse_own_click(&name, &args)?;
    // For a vault anywhere: what the question is about is read through the
    // session, so a script in a window gets the dialog it cannot click with a
    // vault on another computer too; see `guard::confirm_call`.
    let session = state.session().as_session();
    crate::guard::confirm_call(webview.app_handle(), &session, &name, &args).await?;
    let ctx = shell::ctx_for(webview.label()).with_request_id(request_id);
    let password = shell::password_to_keep(&name, &args);
    let _locking = shell::locking(webview.app_handle(), &state, &name, &args).await;
    let answer = session.call(ctx, &name, args).await;
    if answer.is_ok() && password.is_some() {
        shell::unlocked_with(webview.app_handle(), &state, password).await;
    }
    // Only ever on the service's own yes, never on a page's word.
    if answer.is_ok() {
        shell::proved(webview.app_handle(), &state, &name).await;
    }
    answer
}

// ---- looking at another computer's vault --------------------------------

/// Every server this copy has paired with.
#[tauri::command]
pub async fn list_remotes() -> CommandResult<Vec<Connection>> {
    Ok(remotes::list())
}

/// What connecting answers with.
///
/// Both halves, because the caller needs both and cannot derive either from
/// the other. The interface used to match the new connection out of the list
/// by comparing the vault's *name*, which is wrong the moment somebody has two
/// machines each holding a vault called "Journal" -- and that is not an exotic
/// case, it is the default name.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connected {
    pub status: VaultStatus,
    pub connection: Connection,
}

/// Pair with a server from the link somebody copied, and connect to it.
///
/// `password` is the vault's, which the server asks for before it spends the
/// code: a link on its own does not add a vault.
///
/// One command rather than pair-then-connect, for the reason `subscribe_calendar`
/// is one command: the two are not independent. A pairing that succeeded and a
/// connection that then failed would leave a row in the picker whose token the
/// user has no way to know is good.
///
/// `desktop` is the person's yes to Jatayu on that computer using this one;
/// left out, it is a no. See [`set_lends_desk`].
#[tauri::command]
pub async fn connect_remote(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    link: String,
    password: Option<String>,
    desktop: Option<bool>,
) -> CommandResult<Connected> {
    let invite = jatayu_server::pairing::parse(&link)
        .map_err(|message| CommandError::new("invalid", message))?;
    // Off the async workers: on a Mac it starts `scutil` and waits for it.
    let device_name = tauri::async_runtime::spawn_blocking(device_name)
        .await
        .unwrap_or_else(|_| "A computer".to_string());
    let password = password.filter(|p| !p.is_empty());
    let (client, token) = RemoteClient::pair(&invite, &device_name, password.as_deref()).await?;
    remember(&client, &token, desktop)?;
    attach(&app, &state, client).await
}

/// Keep a pairing just made, with what the person said about being used by it.
fn remember(client: &RemoteClient, token: &str, lends: Option<bool>) -> CommandResult<()> {
    let mut connection = client.connection().clone();
    connection.lends_desk = Some(lends.unwrap_or(false));
    remotes::remember(&connection, token)
}

/// Say whether Jatayu on the computer the connection `id` is to may use this
/// one. Kept here and enforced here (`jatayu_server::client::DeskOffer`): the
/// other computer is only ever told what follows from it.
#[tauri::command]
pub async fn set_lends_desk(id: String, on: bool) -> CommandResult<()> {
    blocking(move || remotes::set_lends_desk(&id, on)).await
}

/// A link to a server, read for signing in or joining: a pairing link or an
/// invitation link, with or without a code in it.
///
/// [`jatayu_server::pairing::parse`] insists on a code, which a sign-in has
/// none of; the invitation link a person is handed carries its code and the
/// name they were invited as, and both are read so neither is typed twice.
fn read_server_link(link: &str) -> CommandResult<jatayu_server::pairing::Invite> {
    jatayu_server::pairing::parse_server_link(link)
        .map_err(|message| CommandError::new("invalid", message))
}

/// This computer's name for the server's device list, without blocking the
/// async workers (on a Mac it starts `scutil` and waits for it).
async fn this_device_name() -> String {
    tauri::async_runtime::spawn_blocking(device_name)
        .await
        .unwrap_or_else(|_| "A computer".to_string())
}

/// Sign in to a server holding several people's vaults, as `user`, and
/// connect to that person's vault.
///
/// `desktop` and the answer are [`connect_remote`]'s. A computer is paired as
/// a desk either way, so that its panel is asked and its timers ring; what
/// uses the computer waits for the person's yes.
#[tauri::command]
pub async fn connect_remote_login(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    link: String,
    user: String,
    password: String,
    desktop: Option<bool>,
) -> CommandResult<Connected> {
    let invite = read_server_link(&link)?;
    // An invitation link names who it is for; a sign-in typed over it wins.
    let user = Some(user.trim()).filter(|u| !u.is_empty()).unwrap_or(&invite.user);
    if user.is_empty() || password.is_empty() {
        return Err(CommandError::new("invalid", "enter your name and your password"));
    }
    let device_name = this_device_name().await;
    // This device's earlier row for the same person on the same server, which
    // the server revokes once this sign-in succeeds.
    let replaces = remotes::previous_device(&invite.host, &invite.fingerprint, user);
    let (client, token) =
        RemoteClient::login(&invite, user, &password, &device_name, !shell::MOBILE, replaces)
            .await?;
    remember(&client, &token, desktop)?;
    attach(&app, &state, client).await
}

/// What joining a server answers with: [`Connected`], and the recovery code
/// to show once. It is the person's only way back in if the password is
/// forgotten -- nobody on the server can reset it -- and it is not kept
/// anywhere this can show it again.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrolledRemote {
    #[serde(flatten)]
    pub connected: Connected,
    pub recovery_code: String,
}

/// Join a server holding several people's vaults with an invitation, choosing
/// a password, and connect to the vault that makes.
///
/// The person's time zone is this computer's: the server has no other way to
/// know when their day starts, and it is theirs to change afterwards.
#[tauri::command]
pub async fn enroll_remote(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    link: String,
    code: String,
    password: String,
    desktop: Option<bool>,
) -> CommandResult<EnrolledRemote> {
    let invite = read_server_link(&link)?;
    // The code in an invitation link is used when none is typed.
    let code = Some(code.trim()).filter(|c| !c.is_empty()).unwrap_or(&invite.code);
    if code.is_empty() || password.is_empty() {
        return Err(CommandError::new(
            "invalid",
            "enter the invitation code and choose a password",
        ));
    }
    let device_name = this_device_name().await;
    let zone = jiff::tz::TimeZone::system().iana_name().map(str::to_string);
    let (client, token, recovery_code) = RemoteClient::enroll(
        &invite,
        code,
        &password,
        &device_name,
        !shell::MOBILE,
        zone.as_deref(),
    )
    .await?;
    remember(&client, &token, desktop)?;
    let connected = attach(&app, &state, client).await?;
    Ok(EnrolledRemote { connected, recovery_code })
}

/// Whether the computer `link` names takes a new password set with the
/// recovery code, for the sign-in form to offer it.
#[tauri::command]
pub async fn remote_can_recover(link: String) -> CommandResult<bool> {
    RemoteClient::can_recover(&read_server_link(&link)?).await
}

/// Set a new password with the recovery code, from a device that is not
/// paired, and connect. On a server holding one vault the link carries the
/// pairing code too.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn recover_remote(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    link: String,
    user: String,
    code: String,
    password: String,
    desktop: Option<bool>,
    sign_out_others: Option<bool>,
) -> CommandResult<EnrolledRemote> {
    let invite = read_server_link(&link)?;
    let user = Some(user.trim()).filter(|u| !u.is_empty()).unwrap_or(&invite.user);
    if code.trim().is_empty() || password.is_empty() {
        return Err(CommandError::new("invalid", "enter your recovery code and a new password"));
    }
    let request = RecoverRequest {
        user: Some(user.to_string()).filter(|u| !u.is_empty()),
        code: code.trim().to_string(),
        password,
        device_name: this_device_name().await,
        desktop: !shell::MOBILE,
        pairing: None,
        replaces: remotes::previous_device(&invite.host, &invite.fingerprint, user),
        sign_out_others: sign_out_others.unwrap_or(false),
    };
    let (client, token, recovery_code) = RemoteClient::recover(&invite, request).await?;
    remember(&client, &token, desktop)?;
    let connected = attach(&app, &state, client).await?;
    Ok(EnrolledRemote { connected, recovery_code })
}

/// The connection this window is on, and its client, or why this is not a
/// vault on another computer.
pub(crate) fn this_remote(state: &AppState) -> CommandResult<Arc<Remote>> {
    match state.session() {
        crate::state::SessionHandle::Remote(remote) => Ok(remote),
        crate::state::SessionHandle::Local(_) => Err(CommandError::new(
            jatayu_service::error::codes::UNSUPPORTED,
            "this window is looking at a vault on this computer; its key is kept here",
        )),
    }
}

/// Let this device open the vault on the server after the server restarts,
/// without the password.
///
/// The password is asked for here, as for `set_opens_itself`: the switch's
/// whole effect is that the password stops being needed from this device.
/// This device makes a key of its own and keeps it in its keychain; the
/// server keeps the vault's key wrapped under it, beside this device's entry
/// in its device list, and sends it back to nobody. Anyone using this device
/// while it is on can open the vault; revoking the device on the server ends
/// that.
///
/// The key is kept *first*, so a server that took the wrapped key can never
/// be left holding one nothing here can open. If the server then refuses
/// (a wrong password, a vault with no password), the key kept is dropped
/// again -- or, if this device had a working one already, put back.
#[tauri::command]
pub async fn enable_remote_unlock(
    state: State<'_, AppState>,
    password: String,
) -> CommandResult<bool> {
    let remote = this_remote(&state)?;
    let connection = remote.client.connection().clone();
    let key = jatayu_core::crypto::KeyText::new(jatayu_core::hex::encode(
        jatayu_core::crypto::SecretKey::random().expose(),
    ));
    let (kept, held) = (connection.clone(), key);
    // Off the async runtime: the keychain is a blocking call everywhere.
    let (previous, key) = blocking(move || {
        let previous = remotes::unlock_key(&kept);
        remotes::put_unlock_key(&kept, &held)?;
        Ok((previous, held))
    })
    .await?;
    let sent = remote.client.enable_device_unlock(&Ctx::local(), &password, key.as_str()).await;
    if let Err(e) = sent {
        let _ = blocking(move || {
            match previous {
                Some(old) => {
                    let _ = remotes::put_unlock_key(&connection, &old);
                }
                None => remotes::forget_unlock_key(&connection),
            }
            Ok(())
        })
        .await;
        return Err(e);
    }
    Ok(true)
}

/// Stop this device opening the vault on the server after a restart: the
/// server drops its half, then this device drops its own.
///
/// In that order, so a server that could not be reached leaves the key where
/// it is and the switch can be tried again, rather than a device that
/// forgot a key the server still honours.
#[tauri::command]
pub async fn disable_remote_unlock(state: State<'_, AppState>) -> CommandResult<bool> {
    let remote = this_remote(&state)?;
    remote.client.disable_device_unlock(&Ctx::local()).await?;
    let connection = remote.client.connection().clone();
    blocking(move || {
        remotes::forget_unlock_key(&connection);
        Ok(())
    })
    .await?;
    Ok(false)
}

// ---- when the server restarts ------------------------------------------------
//
// On a server holding several people's vaults a restart leaves every vault
// locked until somebody unlocks it, and a phone with its app closed is told
// nothing. The server can send one fixed sentence -- "<server> restarted. Unlock
// your journal." -- to a topic of the person's own on an ntfy server the
// administrator runs, or to an address they give. The contact is kept by the
// *server*, in its directory, because it has to be there while the person's vault
// is locked; so these are calls the server answers itself, ahead of the vault
// (`jatayu_server::wake::intercept`), and the shell only carries them.
//
// None of them reads or writes anything in the vault. On a personal server they
// are refused here, before a request is made.

/// The remote this window is on, if it is a person's on a server holding
/// several: the only kind the restart notice is for.
fn this_person_remote(state: &AppState) -> CommandResult<Arc<Remote>> {
    let remote = match state.session() {
        crate::state::SessionHandle::Remote(remote) => remote,
        crate::state::SessionHandle::Local(_) => {
            return Err(CommandError::new(
                jatayu_service::error::codes::UNSUPPORTED,
                "this window is looking at a vault on this computer, which isn’t restarted \
                 from somewhere else",
            ));
        }
    };
    if remote.client.connection().user.is_empty() {
        return Err(CommandError::new(
            jatayu_service::error::codes::UNSUPPORTED,
            "only a server holding several people’s vaults sends a notice when it restarts",
        ));
    }
    Ok(remote)
}

/// How the server reaches this person while their vault is locked: the ntfy
/// topic and the address it would use, what the administrator has switched on,
/// and the server's name. Nothing in it is from the vault.
#[tauri::command]
pub async fn get_wake_contact(state: State<'_, AppState>) -> CommandResult<Value> {
    let remote = this_person_remote(&state)?;
    remote.client.call(&Ctx::local(), "get_wake_contact", serde_json::json!({})).await
}

/// Change how the server reaches this person after a restart: switch ntfy on
/// (`ntfy: true` makes a topic of their own) or off, set or clear (`""`) an
/// address, or set how many hours pass between reminders (`0` for none). A field
/// left out is left as it is. Answers the contact as it is now.
///
/// No password is asked: the notice carries no content, and the person sees the
/// new contact the next time they look.
#[tauri::command]
pub async fn set_wake_contact(
    state: State<'_, AppState>,
    ntfy: Option<bool>,
    email: Option<String>,
    remind_hours: Option<u32>,
) -> CommandResult<Value> {
    let remote = this_person_remote(&state)?;
    let mut args = serde_json::Map::new();
    if let Some(ntfy) = ntfy {
        args.insert("ntfy".into(), Value::Bool(ntfy));
    }
    if let Some(email) = email {
        // The server checks an address properly; this only keeps a request from
        // carrying something that is not a line of text.
        if email.len() > 254 || email.chars().any(char::is_control) {
            return Err(CommandError::new(
                jatayu_service::error::codes::INVALID,
                "that isn’t an email address",
            ));
        }
        args.insert("email".into(), Value::String(email));
    }
    if let Some(hours) = remind_hours {
        args.insert("remindHours".into(), Value::from(hours));
    }
    remote.client.call(&Ctx::local(), "set_wake_contact", Value::Object(args)).await
}

/// Make a new ntfy topic: the old one stops working. For a topic somebody else
/// has learned.
#[tauri::command]
pub async fn rotate_wake_topic(state: State<'_, AppState>) -> CommandResult<Value> {
    let remote = this_person_remote(&state)?;
    remote.client.call(&Ctx::local(), "rotate_wake_topic", serde_json::json!({})).await
}

/// Send this person the notice now, to see that it arrives. Answers what each
/// way of reaching them came to. The server allows one a minute.
#[tauri::command]
pub async fn test_wake_contact(state: State<'_, AppState>) -> CommandResult<Value> {
    let remote = this_person_remote(&state)?;
    remote.client.call(&Ctx::local(), "test_wake_contact", serde_json::json!({})).await
}

/// Reconnect to a server this copy already paired with.
#[tauri::command]
pub async fn reconnect_remote(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<Connected> {
    let client = remote::resume(&id).await?;
    attach(&app, &state, client).await
}

/// Stop looking at another computer's vault. The pairing survives.
#[tauri::command]
pub async fn disconnect_remote(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    // While that computer can still be told this device has left it.
    let _left = match state.session().as_session().connection() {
        Some(connection) => shell::disconnecting(&app, &connection.id).await,
        None => None,
    };
    shell::close_app_windows(&app).await;
    state.disconnect();
    shell::back_here();
    shell::disconnected(&app).await;
    Ok(())
}

/// Forget a pairing: the connection and its token.
#[tauri::command]
pub async fn forget_remote(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<()> {
    // While that computer can still be told, connected or not.
    let _left = shell::forgetting(&app, &id).await;
    if state.session().as_session().connection().is_some_and(|c| c.id == id) {
        shell::close_app_windows(&app).await;
        state.disconnect();
        shell::back_here();
    }
    shell::forgotten(&app, &id);
    let forgot = remotes::forget(&id);
    shell::after_forget(&app).await;
    forgot
}

pub(crate) async fn attach(
    app: &tauri::AppHandle,
    state: &State<'_, AppState>,
    client: RemoteClient,
) -> CommandResult<Connected> {
    let sink =
        state.sink().ok_or_else(|| CommandError::new("internal", "the window isn’t ready yet"))?;
    let connection = remotes::as_kept(client.connection().clone());
    shell::attaching(app, &connection.id).await;
    // Apps open in windows of their own close first, writing what was typed
    // in them to the vault they were looking at -- which `connect` is about
    // to close. See `shell::close_app_windows`.
    shell::close_app_windows(app).await;
    // A server that restarted while this device was away is locked, and a
    // device that was told to open it does so now, before anything looks.
    // Only here, on a connection being made: never on a lock heard over one
    // that is live, which would undo somebody's own Lock.
    if shell::may_unlock(app).await {
        let _ = remote::open_with_device_key(&client).await;
        shell::unlocked_on_attach(app);
    }
    // Not beside an opening of the vault here, which `connect` closes. Not
    // held over the calls to the other computer, before or after.
    let connecting = shell::connecting().await;
    let remote = Remote::start(client, sink, app);
    let leaving_own = shell::attached(app, &remote);
    state.connect(remote).await;
    shell::connected(app, leaving_own);
    drop(connecting);
    let status =
        state.session().as_session().status().await.ok_or_else(|| {
            CommandError::new("network", "that computer didn’t say what it holds")
        })?;
    Ok(Connected { status, connection })
}

/// Store an attachment and return its content address.
///
/// The bytes arrive as the request's *raw body* rather than as a named
/// argument, and that is the whole point of the odd signature. Tauri serialises
/// command arguments as JSON, and a `Uint8Array` inside a JSON object becomes an
/// array of numbers -- so a 100 MB video was turned into a hundred million
/// JavaScript numbers, stringified into roughly 350 MB of text, and parsed back
/// a byte at a time on this side. It froze the window for as long as it took
/// and peaked at something over a gigabyte of memory for a file the disk had
/// already handed us as a buffer.
///
/// A payload that *is* an `ArrayBuffer` at the top level is sent as
/// `application/octet-stream` instead and lands here as bytes.
#[tauri::command]
pub async fn put_blob(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CommandResult<String> {
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        // The slow path, kept working rather than refused. Tauri falls back to
        // `postMessage` when a webview blocks its custom protocol, and there a
        // buffer really does arrive as an array of numbers. Losing attachments
        // entirely in that configuration would be a worse outcome than the
        // allocation this exists to avoid.
        tauri::ipc::InvokeBody::Json(value) => serde_json::from_value::<Vec<u8>>(value.clone())
            .map_err(|_| CommandError::new("invalid", "attachment payload wasn’t a buffer"))?,
    };
    let ctx = shell::ctx_for(webview.label());
    state.session().as_session().put_blob(&ctx, bytes).await
}

/// One chunk of an upload, from the interface: raw bytes, with the upload and
/// where in it this goes in the headers `api.uploadChunk` sets. A paste, a
/// browser's drop, or any file that came as bytes and not as a path.
///
/// Raw for the reason `put_blob` is: a `Uint8Array` inside a JSON argument
/// becomes an array of numbers, and a chunk of four million of them is the
/// window stopped for as long as that takes. Answers the bytes the vault has
/// received so far.
#[tauri::command]
pub async fn upload_chunk(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CommandResult<u64> {
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        // The slow path, as `put_blob` keeps it: Tauri falls back to
        // `postMessage` when a webview blocks its custom protocol, and there a
        // buffer arrives as an array of numbers.
        tauri::ipc::InvokeBody::Json(value) => serde_json::from_value::<Vec<u8>>(value.clone())
            .map_err(|_| CommandError::new(codes::INVALID, "upload payload wasn’t a buffer"))?,
    };
    let upload = header(&request, "x-jatayu-upload")?;
    let offset = offset_from(&header(&request, "x-jatayu-offset")?)?;
    let ctx = shell::ctx_for(webview.label());
    state.session().as_session().upload_chunk(ctx, &upload, offset, bytes).await
}

fn header(request: &tauri::ipc::Request<'_>, name: &str) -> CommandResult<String> {
    request.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string).ok_or_else(|| {
        CommandError::new(codes::INVALID, format!("an upload chunk needs a {name} header"))
    })
}

fn offset_from(text: &str) -> CommandResult<u64> {
    text.trim()
        .parse()
        .map_err(|_| CommandError::new(codes::INVALID, "an upload chunk’s offset wasn’t a number"))
}

/// Say something to the assistant, and stream what it says back.
///
/// The reply arrives on `channel` rather than as this command's return value: a
/// turn takes seconds and calls tools while it runs, and a panel that could draw
/// none of that until the end would read as a hang. What this returns is only
/// whether the turn finished.
///
/// One argument per field the interface sends, because a Tauri command's
/// arguments *are* its wire format; bundling them into a struct would change
/// what every window already sends.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn send_message(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    conversation_id: jatayu_core::ConversationId,
    prompt: String,
    // Passed through untouched as JSON: the service reads it leniently --
    // see `jatayu_assistant::onscreen::OnScreen::lenient` -- and a
    // typed argument here would refuse, before the service ever saw it, the
    // very message that leniency exists to let through.
    on_screen: Option<serde_json::Value>,
    // Pictures sent with the prompt, each made ready by `prepare_picture`.
    // Passed through as JSON for the service to check against the vault --
    // see `jatayu_service::pictures::checked`. Optional, so a window built
    // before pictures could be sent still sends what it always has.
    attachments: Option<Vec<serde_json::Value>>,
    // Files from the files catalog handed over with the prompt, by id.
    // Passed through as JSON for the same reason as `attachments`: the
    // service checks each against the catalog, and an id it cannot read
    // refuses the message there rather than here. Optional, so a window built
    // before files could be sent still sends what it always has.
    files: Option<Vec<serde_json::Value>>,
    channel: tauri::ipc::Channel<AgentEvent>,
) -> CommandResult<()> {
    // Their own message, sent from here: see `screen::answered_here`.
    #[cfg(desktop)]
    crate::screen::answered_here();
    let session = state.session().as_session();
    // A question the turn puts while the window that asked is out of sight
    // goes on the panel too, answered there as the window would answer it,
    // and taken down once the call goes on or the turn ends. See `askcard`.
    let questions = shell::Questions::new(webview.app_handle().clone(), webview.label());
    let sink: jatayu_service::agent::Sink = Arc::new(move |event| {
        questions.see(&event);
        let _ = channel.send(event);
    });
    session
        .send_message(
            // The turn is announced to every window but the one that asked,
            // which is drawing it from `channel` already.
            shell::ctx_for(webview.label()),
            serde_json::json!({
                "conversationId": conversation_id,
                "prompt": prompt,
                "onScreen": on_screen,
                "attachments": attachments.unwrap_or_default(),
                "files": files.unwrap_or_default(),
            }),
            sink,
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_chunks_offset_is_a_number() {
        assert_eq!(offset_from("0").unwrap(), 0);
        assert_eq!(offset_from(" 4194304 ").unwrap(), 4_194_304);
        for bad in ["", "-1", "soon", "1.5"] {
            assert_eq!(offset_from(bad).unwrap_err().code, codes::INVALID, "{bad:?}");
        }
    }
}
