//! Restoring a backup from inside the app: on a new computer or phone before
//! it has a vault, and from Settings → Backup on one that has.
//!
//! The copying is [`super::restore`]'s, the same as the command line's. What
//! is here is what the command line leaves to the person typing: finding out
//! what a place holds before asking for a password ([`look`]), choosing where
//! the vault goes ([`bring_back`] makes a folder of its own for it, so the
//! vault already here is never touched), the recovery code as a way in for
//! somebody who has forgotten the password, and clearing up after a restore
//! that did not finish.
//!
//! Opening what came back is the shell's, as opening any vault is. The first
//! time it is unlocked, [`settle_files`] points it at the folder its files
//! were put in.

use jatayu_core::backup::{BackupKeys, SnapshotInfo, vault_identity};
use jatayu_core::vault::{HEADER_BACKUP_FILENAME, HEADER_FILENAME, SLOT_RECOVERY, Vault};
use serde::Serialize;
use std::path::{Path, PathBuf};

use super::target::Target;
use super::{BackupError, Progress, RestoreOptions, RestoreReport, repo, restore};

/// What a place holds, as far as can be told without the password. Mirrors
/// the TS `BackupLook`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupLook {
    /// The vault's name, when the copies were made.
    pub name: String,
    /// False for a vault with no password, whose copies need none -- and
    /// which the person is asked about, since anybody who can write to the
    /// place could have written that. See [`RestoreOptions::allow_unencrypted`].
    pub encrypted: bool,
    /// Whether the recovery code opens these copies too.
    pub recovery_code: bool,
    /// The copies here, newest first.
    pub copies: Vec<SnapshotInfo>,
}

/// Look at the backups at `target`, before anything is asked for.
pub async fn look(target: &Target) -> Result<BackupLook, BackupError> {
    if target.get(repo::HEADER).await?.is_none() {
        return Err(BackupError::Refused(
            "there are no Jatayu backups here. Choose the place your backups were saved to".into(),
        ));
    }
    let header = restore::read_header(target).await?;
    restore::refuse_other_format(header.format)?;
    let copies = super::copies_at(target).await?;
    if copies.is_empty() {
        return Err(BackupError::Refused(
            "a backup was started here, but none has finished yet".into(),
        ));
    }
    Ok(BackupLook {
        name: header.name.clone(),
        encrypted: header.is_encrypted(),
        recovery_code: header.slots.iter().any(|s| s.kind == SLOT_RECOVERY),
        copies,
    })
}

/// Which copy to bring back, and what opens it.
#[derive(Debug, Clone, Default)]
pub struct BringBack {
    /// Which copy; `None` for the newest that opens.
    pub snapshot: Option<String>,
    pub password: Option<String>,
    /// In place of the password, for somebody who has forgotten it.
    pub recovery_code: Option<String>,
    /// The person said to go ahead with a copy that has no password.
    pub allow_unencrypted: bool,
    /// Where files go on this computer when nothing says otherwise.
    pub usual_files: Option<PathBuf>,
    /// The vault open here now, when a computer has room for a files folder
    /// apiece: see [`files_place`].
    pub open: Option<OpenVault>,
    /// Point the vault at the folder its files were put in when it is first
    /// unlocked. Not on a phone, whose one folder is never recorded.
    pub settle_files: bool,
}

/// The vault open here while another is brought back.
#[derive(Debug, Clone)]
pub struct OpenVault {
    /// What tells it from every other: [`vault_identity`].
    pub identity: String,
    /// Where its files are, once it has a folder.
    pub files: Option<PathBuf>,
}

/// A vault brought back, not opened yet. Mirrors the TS `BroughtBack`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BroughtBack {
    /// The folder it is in.
    pub path: PathBuf,
    pub report: RestoreReport,
}

/// Restore a copy into a new folder in `parent`, and say where
/// (`jatayu_vault::restored_dir`, in the app). Nothing that was there before
/// is changed until the whole copy is here, and a restore that fails or is
/// stopped leaves nothing behind. One at a time in `parent`: what a restore
/// left when the app was killed under it is cleared away first.
pub async fn bring_back(
    target: &Target,
    ask: BringBack,
    parent: &Path,
    progress: &Progress,
) -> Result<BroughtBack, BackupError> {
    // The way in first: a mistyped password must not leave a folder behind.
    let (header, keys) = restore::open_repository_with(target, ask.allow_unencrypted, |header| {
        match ask.recovery_code.as_deref() {
            Some(code) => BackupKeys::from_header_with_recovery(header, code),
            None => BackupKeys::from_header(header, ask.password.as_deref(), ask.allow_unencrypted),
        }
    })
    .await?;
    let header_json = serde_json::to_vec_pretty(&header).map_err(jatayu_core::Error::from)?;

    sweep(parent);
    let day = jiff::Zoned::now().date();
    let into = new_folder(parent, &day.to_string());
    let files_into = files_place(&vault_identity(&header), ask.open, ask.usual_files, day);
    let options = RestoreOptions {
        snapshot: ask.snapshot,
        into: into.clone(),
        // Paired devices and the server's certificate are this computer's,
        // and these copies may be another's: the command line's to ask for.
        config_into: None,
        files_into,
        password: None,
        allow_unencrypted: ask.allow_unencrypted,
    };
    match restore::restore_opened(target, &keys, header_json, options, Some(progress)).await {
        Ok(report) => {
            if let Some(folder) = report.files_folder.as_deref().filter(|_| ask.settle_files)
                && let Err(e) = std::fs::write(into.join(FILES_POINTER), folder)
            {
                // It opens all the same, and Files asks where the folder is.
                tracing::warn!(error = %e, "restore: could not record where the files went");
            }
            Ok(BroughtBack { path: into, report })
        }
        Err(e) => {
            // The folder was not there when this began, so all of it is this
            // restore's.
            if let Err(e) = std::fs::remove_dir_all(&into)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(path = %into.display(), error = %e, "restore: could not clear up");
            }
            Err(e)
        }
    }
}

/// In a restored vault's folder until it is first unlocked: the path of the
/// folder its files were put in. Which folder a vault uses is sealed inside
/// it, so it cannot be written there before.
const FILES_POINTER: &str = "restored-files";

/// Point a restored vault at the folder its files were put in, the first time
/// it is unlocked. Before the files task looks at any folder: the one the
/// vault remembers may be another vault's by now.
pub fn settle_files(vault: &Vault) {
    let pointer = vault.path().join(FILES_POINTER);
    let Ok(folder) = std::fs::read_to_string(&pointer) else { return };
    if let Err(e) = vault.set_up_files_folder(Some(Path::new(&folder))) {
        tracing::warn!(error = %e, "restore: could not use the folder the files were put in");
    }
    // Tried once: after this, the folder is the person's to choose.
    let _ = std::fs::remove_file(&pointer);
}

/// Clear away what restores that never finished left in `parent`: folders
/// named as [`new_folder`] names them that hold no vault.
fn sweep(parent: &Path) {
    for left in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        let (path, name) = (left.path(), left.file_name());
        let ours = name
            .to_str()
            .and_then(|n| n.get(..10))
            .is_some_and(|day| day.parse::<jiff::civil::Date>().is_ok());
        let vault = [HEADER_FILENAME, HEADER_BACKUP_FILENAME].iter().any(|h| path.join(h).exists());
        if ours && !vault && path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

/// Where the files folder's files go: never a path read out of the copy, which
/// is somebody's say-so about where to write (see [`super::restore`]).
///
/// An older copy of the vault that is open shares its folder, where most of
/// the files still are. A different vault gets a folder of its own beside the
/// usual one, or the two would each catalogue the other's files.
fn files_place(
    identity: &str,
    open: Option<OpenVault>,
    usual: Option<PathBuf>,
    day: jiff::civil::Date,
) -> Option<PathBuf> {
    let usual = usual?;
    match open {
        Some(OpenVault { identity: here, files: Some(files) }) if here == identity => Some(files),
        Some(OpenVault { files: Some(_), .. }) => {
            let name = usual.file_name()?.to_string_lossy();
            Some(new_folder(usual.parent()?, &format!("{name} {day}")))
        }
        _ => Some(usual),
    }
}

/// A folder in `parent` that is not there yet: `name`, then `name-2`.
fn new_folder(parent: &Path, name: &str) -> PathBuf {
    let mut into = parent.join(name);
    let mut n = 2;
    while into.symlink_metadata().is_ok() {
        into = parent.join(format!("{name}-{n}"));
        n += 1;
    }
    into
}
