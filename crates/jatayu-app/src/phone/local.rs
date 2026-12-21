//! **A vault the phone keeps itself** (`docs/plans/phone-own-vault.md`): opening
//! it as the app starts, and the key the phone keeps so it opens by itself.
//!
//! The vault is opened in the shell's `setup` ([`open_at_start`]), not only
//! when the page asks for `bootstrap`: a background launch may never run the
//! page's script, and background work needs the vault open and unlocked. The
//! key is kept by the phone's own secure store through the plugin -- the
//! Keychain on an iPhone, an AndroidKeyStore-wrapped file on Android -- the
//! same arrangement as a computer's "opens itself" switch, in a store that
//! background work can read. The screen is guarded by the app lock instead.

use std::path::Path;
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_phone::PhoneExt;
use jatayu_service::error::CommandError;
use jatayu_service::service::{Service, blocking};
use tauri::{AppHandle, Manager};

use super::native::{NATIVE_LIMIT, ask};
use crate::state::AppState;

/// What the phone keeps a vault's key under: the vault's folder, which is
/// what tells one vault from another on this phone.
fn key_name(path: &Path) -> String {
    format!("vault:{}", path.display())
}

/// Whether this phone keeps a vault of its own (the same choice `open` and
/// the UI's bootstrap make).
pub(crate) fn has_vault(app: &AppHandle) -> bool {
    let Some(service) = app.try_state::<AppState>().and_then(|s| s.local_service()) else {
        return false;
    };
    let path = service
        .last_path()
        .filter(|p| jatayu_vault::exists(p))
        .unwrap_or_else(jatayu_vault::default_vault_dir);
    jatayu_vault::exists(&path)
}

/// Open the vault this phone keeps, if it has one, in a task of its own, and
/// unlock it with the key the phone kept.
pub(crate) fn open_at_start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { open(&app).await });
}

/// Held while the vault is opened and unlocked. Setup, the page's
/// `bootstrap` and a background pass may all arrive at once as the app
/// starts, and `bootstrap` may arrive while `create_vault` or `open_vault` is
/// putting a vault in place (they hold this too, through [`hold_opening`]);
/// two opens of one folder in one process would leave the second read-only
/// (the first holds the write claim) and might be the one kept, and two
/// unlocks would start the vault's tasks twice. One at a time, the later ones
/// find the work done.
static OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// [`OPENING`], for `create_vault` and `open_vault` to hold while they put a
/// vault in place. Let go before unlocking with the kept key, which takes it
/// too.
pub(crate) async fn hold_opening() -> tokio::sync::MutexGuard<'static, ()> {
    OPENING.lock().await
}

/// Open the vault this phone keeps and unlock it with the kept key. Does
/// nothing while the app looks at a computer's vault, when there is no vault
/// here, or when it is open already; safe to call again, and at once.
pub(crate) async fn open(app: &AppHandle) {
    let _opening = OPENING.lock().await;
    let state = app.state::<AppState>();
    let Some(service) = state.local_service() else { return };
    if service.get().is_none() {
        let path = service
            .last_path()
            .filter(|p| jatayu_vault::exists(p))
            .unwrap_or_else(jatayu_vault::default_vault_dir);
        if !jatayu_vault::exists(&path) {
            return;
        }
        let opened = {
            let path = path.clone();
            blocking(move || jatayu_vault::open(&path).map_err(CommandError::from)).await
        };
        match opened {
            Ok(vault) => {
                service.remember(&path);
                service.set(vault);
            }
            Err(e) => {
                tracing::warn!(error = %e, "phone: could not open this phone's vault");
                return;
            }
        }
    }
    unlock_held(app, &service).await;
}

/// Unlock the open vault with the key this phone kept for it, if it kept one
/// and the vault is locked; then start what an unlocked vault runs. Waits
/// for an open going on meanwhile (see [`OPENING`]).
pub(crate) async fn unlock_with_kept_key(app: &AppHandle, service: &Arc<Service>) {
    let _opening = OPENING.lock().await;
    unlock_held(app, service).await;
}

/// [`unlock_with_kept_key`], by a caller that holds [`OPENING`].
async fn unlock_held(app: &AppHandle, service: &Arc<Service>) {
    let (Some(vault), Some(path)) = (service.get(), service.last_path()) else { return };
    let was_locked = !vault.is_unlocked();
    if was_locked {
        let name = key_name(&path);
        let kept = ask(app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone().vault_key_recall(&name).await
        })
        .await;
        let key = match kept {
            Ok(Some(key)) => key,
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(error = %e, "phone: could not read the vault's kept key");
                return;
            }
        };
        let opening = vault.clone();
        let unlocked = blocking(move || {
            opening.unlock_with_key(&key)?;
            // The phone holds a working key: the idle timer that forgets the
            // key has nothing left to protect against, as on a computer that
            // opens its vault by itself. The app lock guards the screen.
            opening.set_key_in_keychain(true);
            Ok(())
        })
        .await;
        if let Err(e) = unlocked {
            // The password was changed since, or the store lost it: the lock
            // screen asks, and the key is kept again then.
            tracing::warn!(error = %e, "phone: the kept key did not open the vault");
            return;
        }
    }
    let started = service.clone();
    let ran = tauri::async_runtime::spawn_blocking(move || {
        // Held across the start, like the unlock command.
        let _gate = started.lock_gate_blocking();
        if was_locked {
            started.unlocked();
        } else {
            started.start_refreshers();
        }
    })
    .await;
    if let Err(e) = ran {
        tracing::warn!(error = %e, "phone: could not start the vault's tasks");
    }
}

/// Keep the key of `vault`, just made or unlocked with `password`, so it
/// opens by itself from now on. A vault with no password has no key and
/// opens by itself already. Failing is logged, not fatal: the lock screen
/// asks for the password next time, and the key is kept then.
pub(crate) async fn keep_key(app: &AppHandle, vault: &Arc<Vault>, password: Option<&str>) {
    let Some(path) = app.state::<AppState>().local_service().and_then(|s| s.last_path()) else {
        return;
    };
    let exporting = vault.clone();
    let password = password.map(str::to_owned);
    let key = blocking(move || Ok(exporting.export_data_key(password.as_deref())?)).await;
    let key = match key {
        Ok(key) => key.as_str().to_owned(),
        Err(e) => {
            tracing::debug!(error = %e, "phone: no key to keep for this vault");
            return;
        }
    };
    let name = key_name(&path);
    let kept = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().vault_key_store(&name, &key).await
    })
    .await;
    match kept {
        Ok(()) => vault.set_key_in_keychain(true),
        Err(e) => tracing::warn!(error = %e, "phone: could not keep the vault's key"),
    }
}

/// The vault was just unlocked with `password` through the page: keep its key
/// (again: the password may have changed on another device's backup).
pub(crate) async fn unlocked_with(app: &AppHandle, password: Option<String>) {
    let Some(service) = app.state::<AppState>().local_service() else { return };
    let Some(vault) = service.get() else { return };
    if password.is_some() {
        keep_key(app, &vault, password.as_deref()).await;
    }
}
