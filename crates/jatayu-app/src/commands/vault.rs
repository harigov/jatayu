//! Creating and opening a vault in this process: the desktop's own, and on a
//! phone a vault the phone keeps itself (`docs/plans/phone-own-vault.md`).
//! What differs between the shells -- closing a computer's app windows first,
//! a phone keeping the key so the vault opens in the background -- is the
//! shell's (`shell::close_app_windows`, `shell::vault_created`).

use jatayu_core::{Journal, VaultConfig, VaultStatus};
use jatayu_service::error::{CommandError, CommandResult};
use jatayu_service::service::blocking;
use std::path::PathBuf;
use tauri::State;

use super::shell::{self, close_app_windows};
use crate::state::AppState;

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
    // Kept past `create`, which takes the config, for the phone's key.
    let password_kept = password.clone();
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
    // Until the new vault is the service's: see `shell::opening`.
    let opening = shell::opening().await;
    state.disconnect();
    service.close().await;
    let created = {
        let path = path.clone();
        blocking(move || {
            let vault = jatayu_vault::create(&path, config)?;
            // A vault with no journal is a dead end; give it one.
            vault.save_journal(&Journal::new("Journal"))?;
            vault.save_first_settings()?;
            Ok(vault)
        })
        .await?
    };
    service.remember(&path);
    let vault = service.set(created);
    drop(opening);
    service.start_refreshers();
    // A phone keeps the key so the vault opens by itself, in the background
    // too; a computer has its own switch for that (`set_opens_itself`).
    shell::vault_created(&app, &vault, password_kept.as_deref()).await;
    Ok(vault.status())
}

#[tauri::command]
pub async fn open_vault(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<VaultStatus> {
    open_at(&app, &state, path).await
}

/// Close the vault held here, open the one at `path` in its place, locked if
/// it has a password, and open that one from now on.
pub(super) async fn open_at(
    app: &tauri::AppHandle,
    state: &AppState,
    path: PathBuf,
) -> CommandResult<VaultStatus> {
    let service = state.service();
    // Windows of apps first: they hold what was typed in them for the vault
    // being left.
    close_app_windows(app).await;
    // Until the vault is the service's: see `shell::opening`. Let go before
    // `vault_opened`, which on a phone unlocks under the same lock.
    let opening = shell::opening().await;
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
    drop(opening);
    service.start_refreshers();
    shell::vault_opened(app, &vault).await;
    Ok(vault.status())
}
