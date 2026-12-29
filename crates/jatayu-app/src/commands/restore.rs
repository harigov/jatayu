//! Restoring a backup in the app: during setup, on a computer or phone that
//! has no vault yet, and from Settings → Backup on one that does.
//!
//! The shell's rather than the service's, for the reason `open_vault` is: a
//! service is handed a vault and never goes looking for one, and a browser or
//! another computer must not be able to put a different vault in its place.
//!
//! In three steps, so that the vault already open stays open and usable until
//! the new one is whole: [`look_at_backup`] says what a place holds,
//! [`restore_backup`] copies a vault out of it into a folder of its own, and
//! [`switch_vault`] opens that and remembers the one it replaced.
//! [`other_vaults`] offers those again, and one that was restored and not
//! opened. The restoring itself is `jatayu_service::backup::bring_back`.

use jatayu_core::activity::{HeldEvent, SecurityEvent};
use jatayu_core::backup::{Destination, S3Credentials, S3Keys};
use jatayu_core::vault::{HEADER_FILENAME, VaultHeader};
use jatayu_core::{Vault, VaultStatus};
use jatayu_service::backup::bring_back::{self, BackupLook, BringBack, BroughtBack, OpenVault};
use jatayu_service::backup::target::Target;
use jatayu_service::backup::{self, BackupProgress, Progress};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::service::blocking;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::State;

use crate::state::AppState;

/// The restore going on, if one is: one at a time in the process.
static RUNNING: Mutex<Option<Arc<Progress>>> = Mutex::new(None);

/// Holds [`RUNNING`] for as long as a restore takes, however it ends.
struct Claim(Arc<Progress>);

impl Claim {
    fn take() -> CommandResult<Self> {
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        if running.is_some() {
            return Err(CommandError::new(codes::BUSY, "a backup is being restored already"));
        }
        let progress = Progress::new(true);
        *running = Some(progress.clone());
        Ok(Self(progress))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// The vault open in this process and unlocked, if there is one.
fn open_here(state: &AppState) -> Option<Arc<Vault>> {
    state.local_service().and_then(|s| s.get()).filter(|v| v.is_unlocked())
}

/// Reach `destination`: with the access key typed, or, where the vault open
/// here backs up with a key it keeps, with that one.
async fn reach(
    state: &AppState,
    destination: Destination,
    access_key: Option<S3Keys>,
) -> CommandResult<Target> {
    let destination = destination.normalized();
    destination.validate()?;
    let stored = matches!(&destination, Destination::S3 { credentials: S3Credentials::Stored, .. });
    let keys = match (access_key, open_here(state)) {
        (Some(typed), _) => Some(typed),
        (None, Some(vault)) if stored => blocking(move || Ok(vault.backup_s3_keys()?)).await?,
        _ => None,
    };
    Target::open(&destination, keys).map_err(|e| backup::failure(e.into()))
}

/// What the backups at a place are of, and which copies there are.
#[tauri::command]
pub async fn look_at_backup(
    state: State<'_, AppState>,
    destination: Destination,
    access_key: Option<S3Keys>,
) -> CommandResult<BackupLook> {
    let target = reach(&state, destination, access_key).await?;
    bring_back::look(&target).await.map_err(backup::failure)
}

/// Copy a vault out of a backup into a folder of its own, beside whatever is
/// here already. The vault open now stays open; [`switch_vault`] opens this
/// one.
#[tauri::command]
pub async fn restore_backup(
    state: State<'_, AppState>,
    destination: Destination,
    access_key: Option<S3Keys>,
    snapshot: Option<String>,
    password: Option<String>,
    recovery_code: Option<String>,
    // The person said yes to a copy that has no password.
    allow_unencrypted: bool,
) -> CommandResult<BroughtBack> {
    let claim = Claim::take()?;
    let target = reach(&state, destination, access_key).await?;
    // A phone has the one place for files, whichever vault is open.
    let open = match open_here(&state) {
        Some(vault) if !super::shell::MOBILE => {
            blocking(move || {
                let header: VaultHeader = serde_json::from_slice(&vault.backup_header()?)
                    .map_err(jatayu_core::Error::from)?;
                Ok(Some(OpenVault {
                    identity: jatayu_core::backup::vault_identity(&header),
                    files: vault.files_folder()?.map(|folder| folder.root().to_path_buf()),
                }))
            })
            .await?
        }
        _ => None,
    };
    let ask = BringBack {
        snapshot,
        password,
        recovery_code,
        allow_unencrypted,
        usual_files: jatayu_core::files::disk::default_folder(),
        open,
        settle_files: !super::shell::MOBILE,
    };
    let back = bring_back::bring_back(&target, ask, &jatayu_vault::restored_dir(), &claim.0)
        .await
        .map_err(backup::failure)?;
    note_restored(back.path.clone()).await;
    // Before the window hears of it: closed now, it can still be opened later.
    if let Err(e) = jatayu_vault::remember_other_vault(&back.path, false) {
        tracing::warn!(error = %e, "could not record the restored vault");
    }
    Ok(back)
}

/// Say in the restored vault's own Activity that it was brought back here. It
/// is not open yet, so the event waits beside it for the first unlock.
async fn note_restored(path: PathBuf) {
    let noted = blocking(move || {
        let vault = jatayu_vault::open_dormant(&path).map_err(CommandError::from)?;
        vault.hold_event(HeldEvent::new(
            SecurityEvent::Restored,
            &crate::device_name::device_name(),
            true,
            jiff::Timestamp::now(),
        ));
        Ok(())
    })
    .await;
    if let Err(e) = noted {
        tracing::warn!(error = %e.message, "could not note that the vault was restored");
    }
}

/// How far the restore is, or nothing when none is going on.
#[tauri::command]
pub async fn restore_progress() -> CommandResult<Option<BackupProgress>> {
    let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(running.as_ref().map(|p| p.snapshot()))
}

/// Stop the restore, which clears up after itself and fails as stopped.
#[tauri::command]
pub async fn cancel_restore() -> CommandResult<()> {
    if let Some(p) = RUNNING.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        p.cancel();
    }
    Ok(())
}

/// Open the vault at `path` in place of the one open here, and remember the
/// one it replaced among [`other_vaults`].
#[tauri::command]
pub async fn switch_vault(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<VaultStatus> {
    let leaving = state
        .local_service()
        .and_then(|s| s.last_path())
        .filter(|p| *p != path && jatayu_vault::exists(p));
    let status = super::vault::open_at(&app, &state, path).await?;
    if let Some(leaving) = leaving
        && let Err(e) = jatayu_vault::remember_other_vault(&leaving, true)
    {
        tracing::warn!(error = %e, "could not record the vault that was open before");
    }
    Ok(status)
}

/// A vault here other than the open one. Mirrors the TS `OtherVault`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherVault {
    path: PathBuf,
    name: String,
    /// When it was last left for another; nothing for one restored and not
    /// opened yet.
    until: Option<jiff::Timestamp>,
}

/// The vaults here that are not the one open: those a restore took the place
/// of, and any restored and not opened yet. The last one left is first.
#[tauri::command]
pub async fn other_vaults(state: State<'_, AppState>) -> CommandResult<Vec<OtherVault>> {
    let open = state.local_service().and_then(|s| s.last_path());
    blocking(move || {
        let here = jatayu_vault::other_vaults().into_iter();
        Ok(here
            .filter(|v| Some(&v.path) != open.as_ref() && jatayu_vault::exists(&v.path))
            .map(|v| {
                // Its name is in its header, which is read without opening it.
                let name = std::fs::read(v.path.join(HEADER_FILENAME))
                    .ok()
                    .and_then(|header| serde_json::from_slice::<VaultHeader>(&header).ok())
                    .map(|header| header.name)
                    .unwrap_or_default();
                OtherVault { path: v.path, name, until: v.until }
            })
            .collect())
    })
    .await
}
