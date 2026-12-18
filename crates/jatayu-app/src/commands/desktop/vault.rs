//! This computer's own vault: opening it, creating it, and what a window on it
//! needs before the person has done either.

use jatayu_core::{Journal, VaultConfig, VaultStatus};
use jatayu_server::client::RemoteClient;
use jatayu_service::error::{CommandError, CommandResult};
use jatayu_service::service::blocking;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

use super::close_app_windows;
use crate::commands::{Bootstrap, Connected, attach, remote_bootstrap};
use crate::remotes;
use crate::state::AppState;

/// Turn "open this vault without a password" on or off, for this machine.
///
/// The password is asked for on the way *on* rather than taken from the open
/// vault, because this is the one switch whose whole effect is that the
/// password stops being needed -- so pressing it should cost the password
/// once, from somebody who knows it, rather than being available to anybody
/// who wandered past an unlocked screen.
#[tauri::command]
pub async fn set_opens_itself(
    state: State<'_, AppState>,
    on: bool,
    password: Option<String>,
) -> CommandResult<bool> {
    // The key of a vault on another computer is that computer's business: this
    // switch is about the one held here, which this window is not looking at.
    if state.is_remote() {
        return Err(CommandError::new(
            jatayu_service::error::codes::UNSUPPORTED,
            "this window is looking at a vault on another computer; its key is kept there",
        ));
    }
    let Some(path) = state.service().last_path() else {
        return Err(CommandError::new("no_vault", "no vault is open"));
    };
    // Off the async runtime, all of it. The keychain is a blocking call on
    // every platform and on Linux it is a D-Bus round trip that can sit there
    // for the length of an unlock prompt -- and a Tauri worker held for that
    // long is a window that has stopped answering.
    if !on {
        let at = path.clone();
        // `get`, not `require`: a vault that is not currently open has
        // nothing to flip the cached flag on, and forgetting the keychain
        // entry must still succeed regardless.
        let vault = state.service().get();
        return blocking(move || {
            jatayu_vault::autounlock::forget(&at)?;
            // Brings the stored `autoLockSeconds`/`forgetKeySeconds` straight
            // back into effect -- see `Vault::seconds_until_forget_key`. The
            // settings themselves were never touched, only this cached bit.
            if let Some(vault) = &vault {
                vault.set_key_in_keychain(false);
            }
            Ok(false)
        })
        .await;
    }
    let vault = state.service().require()?;
    blocking(move || {
        let key = vault.export_data_key(password.as_deref())?;
        jatayu_vault::autounlock::remember(&path, &key)?;
        // From this moment, signing in to this computer is what unlocks this
        // vault, so its own idle timer stops forgetting the key -- see
        // `Vault::seconds_until_forget_key`.
        vault.set_key_in_keychain(true);
        Ok(true)
    })
    .await
}

/// For a window on a vault on another computer: say whether signing in to
/// this computer is the lock, so the window stops locking itself when left
/// alone. Answers with what the setting now is.
///
/// The counterpart of [`set_opens_itself`] for a vault that is not here. That
/// switch keeps this computer's vault's key in its keychain; this one keeps
/// nothing, because nothing more is needed -- the token that reads the vault
/// is in the keychain already (`remotes`), and the window's own lock only
/// ever covered the screen. The vault on the other computer, and when it
/// forgets its key, are that computer's: a vault locked there still asks for
/// its password here.
///
/// The password is asked for on the way on, for the reason
/// `set_opens_itself` gives, and checked by the other computer
/// (`verify_password`, through the same lockout every guess goes through).
/// Off asks nothing: it only makes this window stricter.
#[tauri::command]
pub async fn set_trusts_login(
    state: State<'_, AppState>,
    on: bool,
    password: Option<String>,
) -> CommandResult<bool> {
    let remote = crate::commands::this_remote(&state)?;
    let id = remote.client.connection().id.clone();
    if on {
        let password = password.filter(|p| !p.is_empty()).ok_or_else(|| {
            CommandError::new(jatayu_service::error::codes::INVALID, "enter your vault password")
        })?;
        remote
            .client
            .call(
                &jatayu_service::Ctx::local(),
                "verify_password",
                serde_json::json!({ "password": password }),
            )
            .await?;
    }
    // Off the async runtime with the other file writes: small, but a disk
    // that is slow to answer must not hold a Tauri worker.
    blocking(move || remotes::set_trusts_login(&id, on)).await?;
    Ok(on)
}

/// Whether `JATAYU_FORCE_REMOTE` asks for the network path. Only `1`: a
/// variable that is set to anything else, or empty, is not a request.
fn forced(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

fn force_remote_wanted() -> bool {
    forced(std::env::var_os("JATAYU_FORCE_REMOTE").as_deref())
}

/// Held while the test mode below makes its connection, so two windows
/// bootstrapping together make one.
static FORCE_REMOTE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Test mode, `JATAYU_FORCE_REMOTE=1`: after this computer's vault is open,
/// serve it from a second service of this same process on a loopback port, pair
/// this same app to that as a desktop, and look at it through the connection --
/// so every feature runs over the network path on one machine, the way it
/// would against a server elsewhere. Meant for testing the desktop as a client
/// without a second computer; entirely inert when the variable is not `1`.
///
/// What it does, in order:
///
/// 1. Lets go of the vault in the window's own service (`connect` would anyway)
///    and opens it again in a new one with the scheduler, jobs, supervisor and
///    chat links of a real server, whose only events are its server's stream.
///    Where this machine holds the vault's key it is unlocked as it was;
///    otherwise the lock screen is the remote one and the password unlocks it
///    over the wire.
/// 2. Starts the loopback server (`Sharing::start_loopback`): 127.0.0.1, a
///    port the system chooses, nothing saved of the person's sharing settings.
/// 3. Pairs with it as a desktop, so the desk, the panel and the typist are
///    lent to it as they would be to a server on another computer, and
///    attaches. The pairing is not remembered: the next start makes its own.
///
/// A failure after step 1 is returned, not papered over: the window has
/// nothing to look at, and a test that thinks it ran over the network when it
/// did not is worse than one that stops.
async fn force_remote(
    app: &tauri::AppHandle,
    state: &State<'_, AppState>,
) -> CommandResult<Connected> {
    let local = state.service();
    let path = local
        .last_path()
        .ok_or_else(|| CommandError::new("no_vault", "no vault is open to look at remotely"))?;
    let key = {
        let at = path.clone();
        blocking(move || Ok(jatayu_vault::autounlock::recall(&at))).await?
    };

    // The vault's write lock is one process's one holder: the window's service
    // lets go before the server's takes it.
    local.close().await;
    let opened = {
        let at = path.clone();
        blocking(move || jatayu_vault::open(&at).map_err(CommandError::from)).await?
    };
    let server = Arc::new(jatayu_service::Service::new());
    server.remember(&path);
    let vault = server.set(opened);
    let was_locked = !vault.is_unlocked();
    let invite = {
        let registry = state.registry()?;
        state.sharing().start_loopback(server.clone(), registry).await?
    };

    let (stop, listen) = tokio::sync::watch::channel(false);
    // For the life of the process, as the window's own scheduler is.
    std::mem::forget(stop);
    tauri::async_runtime::spawn(jatayu_service::scheduler::run(server.clone(), listen.clone()));
    tauri::async_runtime::spawn(jatayu_service::jobs::run(server.clone(), listen));
    server.set_supervisor(Arc::new(jatayu_service::supervisor::Supervisor::new(server.events())));
    server.set_chat_runner(Arc::new(jatayu_chat::Runner));
    let started = server.clone();
    blocking(move || {
        // The same gate as the unlock command takes, so a lock (or the idle
        // auto-lock) cannot land between the unlock and the tasks starting.
        let _gate = started.lock_gate_blocking();
        if let Some(key) = key
            && !vault.is_unlocked()
            && vault.unlock_with_key(key.as_str()).is_ok()
        {
            vault.set_key_in_keychain(true);
        }
        // What the window's own bootstrap does once the key is in.
        if was_locked && vault.is_unlocked() {
            started.unlocked();
        } else {
            started.start_refreshers();
        }
        Ok(())
    })
    .await?;

    // The code `start_loopback` minted needs no password: nobody was shown
    // it, and this process holds the vault already.
    let (client, _token) =
        RemoteClient::pair(&invite, "This computer (forced remote)", None).await?;
    tracing::info!(host = %invite.host, "JATAYU_FORCE_REMOTE: looking at this vault over loopback");
    attach(app, state, client).await
}

/// [`bootstrap`] for a window on this computer's own vault: open the one last
/// opened, unlock it if this machine holds its key, and resume serving it
/// wherever that was on.
pub(in crate::commands) async fn bootstrap_local(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<Bootstrap> {
    let service = state.service();
    // Prefer the vault this user last had open. Only fall back to the default
    // location when nothing was recorded or what was recorded is gone -- an
    // external disk that is not plugged in should show the setup screen, not an
    // error about a path the user cannot see.
    let path = service
        .last_path()
        .filter(|p| jatayu_vault::exists(p))
        .unwrap_or_else(jatayu_vault::default_vault_dir);
    let backends = jatayu_vault::available_backends();

    // Whether the keychain held a key for the vault, when this call asked it
    // -- the same lookup `autounlock::enabled` would make again below.
    let mut recalled = None;
    // Open eagerly so an unencrypted vault is usable immediately and an
    // encrypted one can name itself on the lock screen.
    if service.get().is_none() && jatayu_vault::exists(&path) {
        let opened = {
            let path = path.clone();
            blocking(move || jatayu_vault::open(&path).map_err(CommandError::from)).await
        };
        match opened {
            Ok(vault) => {
                service.remember(&path);
                let vault = service.set(vault);
                // If this machine has been told to, open it without asking.
                // Best effort in every direction: a keychain that cannot be
                // reached, or a key that no longer fits because the password
                // was changed elsewhere, is a lock screen -- which is what
                // would have happened anyway.
                //
                // Off the runtime, because this is the startup path and the
                // keychain can block: a window that has drawn nothing yet
                // must not be waiting on D-Bus.
                let at = path.clone();
                let was_locked = !vault.is_unlocked();
                let unlocked = blocking(move || {
                    let Some(key) = jatayu_vault::autounlock::recall(&at) else {
                        return Ok(false);
                    };
                    if !vault.is_unlocked() {
                        vault.unlock_with_key(key.as_str())?;
                    }
                    // The recalled key is what just opened this vault, or was
                    // already right for it -- either way the keychain holds a
                    // working key for it right now, so the idle timer that
                    // forgets the key for lack of activity has nothing left
                    // to protect against: a reboot gets it back on its own.
                    // Signing in to this computer *is* unlocking this vault
                    // from here on, until somebody turns the switch off or
                    // locks it themselves. See
                    // `Vault::seconds_until_forget_key`.
                    vault.set_key_in_keychain(true);
                    Ok(true)
                })
                .await;
                match unlocked {
                    Ok(found) => {
                        recalled = Some(found);
                        // `Service::set`, moments ago, saw this vault still
                        // locked and had nothing of mail's to open; the key
                        // the keychain just supplied is what makes it usable
                        // now, so mail's storage and its account tasks start
                        // here rather than waiting for a lock/unlock cycle
                        // nothing in this path will ever ask for.
                        //
                        // Off the runtime, like the steps before it: opening
                        // mail's index and starting every task is
                        // synchronous work, and this window is still waiting
                        // to draw. Not `blocking`, whose caller is a command
                        // whose own writes it reports.
                        let after = service.clone();
                        let started = tauri::async_runtime::spawn_blocking(move || {
                            // Held across the start, like the unlock command.
                            let _gate = after.lock_gate_blocking();
                            if was_locked {
                                after.unlocked();
                            } else {
                                after.start_refreshers();
                            }
                        })
                        .await;
                        if let Err(e) = started {
                            tracing::warn!(error = %e, "could not start the vault's tasks");
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "the key in the keychain did not open the vault");
                    }
                }
            }
            // A vault we cannot open is not fatal: the interface should still
            // start and be able to say why.
            Err(e) => tracing::warn!(error = %e, "could not open the vault at startup"),
        }
    }

    // A machine that was sharing when it was shut down is sharing when it
    // comes back, and the same is true of MCP. Done here rather than in
    // `setup` because there is nothing to serve until a vault is open, and
    // this is the call that opens it. Not fatal in either case, and not a
    // dialog: a port already taken, or a network that is not up yet, should
    // not stop somebody reading their journal, and each pane says what
    // happened when somebody goes looking.
    let sharing_config = crate::sharing::Sharing::config();
    resume_listener(
        sharing_config.enabled
            && service.get().is_some()
            && !state.sharing().is_running()
            && state.sink().is_some(),
        "sharing this vault",
        async || {
            let registry = state.registry()?;
            state.sharing().start(service.clone(), sharing_config, registry).await?;
            state.recompose_events();
            Ok(())
        },
    )
    .await;

    let mcp_config = crate::mcp::Mcp::config();
    resume_listener(
        mcp_config.enabled
            && service.get().is_some()
            && !state.mcp().is_running()
            && state.sink().is_some(),
        "serving MCP",
        async || {
            let registry = state.registry()?;
            state.mcp().start(service.clone(), mcp_config, registry).await?;
            state.recompose_events();
            Ok(())
        },
    )
    .await;

    let web_config = crate::web::WebAccess::config();
    resume_listener(
        web_config.enabled
            && service.get().is_some()
            && !state.web().is_running()
            && state.sink().is_some(),
        "web access",
        async || {
            let registry = state.registry()?;
            state
                .web()
                .start(service.clone(), registry, crate::web::assets(&app), web_config, false)
                .await?;
            state.recompose_events();
            Ok(())
        },
    )
    .await;

    // Test mode: look at this very vault through the network path. See
    // `force_remote`. After everything above, so the vault is open and, where
    // this machine holds its key, unlocked, exactly as a person would find it.
    if force_remote_wanted() && service.get().is_some() {
        let _one_at_a_time = FORCE_REMOTE.lock().await;
        if !state.is_remote() {
            force_remote(&app, &state).await?;
        }
        return Ok(remote_bootstrap(&state).await);
    }

    Ok(Bootstrap {
        vault_exists: jatayu_vault::exists(&path),
        opens_itself: match recalled {
            Some(found) => found,
            None => {
                let at = path.clone();
                blocking(move || Ok(jatayu_vault::autounlock::enabled(&at))).await?
            }
        },
        default_path: path,
        backends,
        status: service.get().map(|v| v.status()),
        protocol: jatayu_service::PROTOCOL,
        remotes: remotes::list(),
        remote: None,
        trusts_login: false,
        mobile: false,
    })
}

/// Start a listener again on the way up, if it was on when the process last
/// stopped.
///
/// `bootstrap` used to have two copies of this shape, one for sharing and one
/// for MCP, differing only in which config, which switch and which words go
/// in the warning. `should_resume` is the caller's whole gate -- config
/// enabled, a vault open, not already running, a window sink to compose
/// around -- computed there because it names two different switches and two
/// different configs and there is nothing generic left to say about it here.
async fn resume_listener(
    should_resume: bool,
    what: &str,
    start: impl AsyncFnOnce() -> CommandResult<()>,
) {
    if !should_resume {
        return;
    }
    if let Err(e) = start().await {
        tracing::warn!(error = %e, "could not resume {what}");
    }
}

#[tauri::command]
pub async fn create_vault(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    name: String,
    backend: String,
    // `settings` is whatever the chosen backend asked for in its spec -- a
    // connection URL, a schema name -- and is absent for a local vault. It is
    // sealed under the vault key once the vault exists; see `VaultHeader`.
    settings: Option<jatayu_core::BackendSettings>,
    password: Option<String>,
) -> CommandResult<VaultStatus> {
    if let Some(p) = password.as_deref() {
        jatayu_vault::validate_password(p)?;
    }
    let settings = settings.unwrap_or_default();
    // Checked here as well as inside `create`, so a missing connection URL is a
    // message on the setup screen and not a half-made vault directory.
    jatayu_vault::validate_settings(&backend, &settings)?;
    let config = VaultConfig {
        name,
        backend,
        settings,
        password,
        kdf: Default::default(),
        auto_lock_seconds: 15 * 60,
        // Never, by default. The machine holding a vault serves it -- to its
        // own window, to a phone, to the assistant -- and a key that went
        // away because one keyboard was idle would take all of that with it.
        forget_key_seconds: 0,
    };
    let service = state.service();
    close_app_windows(&app).await;
    state.disconnect();
    service.close().await;
    let created = {
        let path = path.clone();
        blocking(move || {
            let vault = jatayu_vault::create(&path, config)?;
            // A vault with no journal is a dead end; give it one.
            vault.save_journal(&Journal::new("Journal"))?;
            Ok(vault)
        })
        .await?
    };
    service.remember(&path);
    let vault = service.set(created);
    service.start_refreshers();
    Ok(vault.status())
}

#[tauri::command]
pub async fn open_vault(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<VaultStatus> {
    let service = state.service();
    // Windows of apps first: they hold what was typed in them for the vault
    // being left.
    close_app_windows(&app).await;
    // Back to a vault in this process, if this window was looking elsewhere.
    state.disconnect();
    // Release the vault we already hold first. Its write lock is this process's,
    // and opening a second vault -- including the same one again -- while still
    // holding it would come up read-only. See `Service::close`.
    service.close().await;
    let opened = {
        let path = path.clone();
        blocking(move || jatayu_vault::open(&path).map_err(CommandError::from)).await?
    };
    service.remember(&path);
    let vault = service.set(opened);
    service.start_refreshers();
    Ok(vault.status())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    /// The test mode is for the person who asked: only `1`, and never by
    /// accident of a variable that merely exists.
    #[test]
    fn only_one_asks_for_the_network_path() {
        assert!(forced(Some(OsStr::new("1"))));
        for no in [None, Some(OsStr::new("")), Some(OsStr::new("0")), Some(OsStr::new("true"))] {
            assert!(!forced(no), "{no:?}");
        }
    }
}
