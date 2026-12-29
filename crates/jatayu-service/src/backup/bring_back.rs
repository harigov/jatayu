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
//! Opening what came back is the shell's, as opening any vault is. What a
//! restore -- this one or the command line's -- could not do on a vault that
//! was still shut is noted in its folder and done the first time it is
//! unlocked: the mail that was waiting to go is set aside
//! ([`settle_outbox`]), and the vault is pointed at the folder its files were
//! put in, records following any that took another name ([`settle_files`]).
//! And a restore that left files out holds the vault's backups until the
//! person has seen which ([`backups_held`]).

use jatayu_core::backup::{BackupKeys, SnapshotInfo, vault_identity};
use jatayu_core::id::{DraftId, OpId};
use jatayu_core::mail::{DraftState, Op, OpKind, OpState, OpTarget};
use jatayu_core::vault::{HEADER_BACKUP_FILENAME, HEADER_FILENAME, SLOT_RECOVERY, Vault};
use jiff::Timestamp;
use serde::Serialize;
use std::path::{Path, PathBuf};

use super::restore::{RenamedFile, RestoredProblem};
use super::target::Target;
use super::{BackupError, Progress, RestoreOptions, RestoreReport, repo, restore};
use crate::ctx::Scope;
use crate::events::Notification;
use crate::service::Service;

/// In a vault's folder while what a restore left out has not been seen.
const HELD: &str = "restore-held.json";
/// In a restored vault's folder until it is first unlocked: its outbox is as
/// old as the copy.
const OUTBOX: &str = "restored-outbox";
/// The same, for files put back under another name, whose records follow.
const RENAMED: &str = "restored-renames.json";

/// Whether a restore left files out of the vault at `vault_root` that the
/// person has not yet seen. Backups wait until they have: the next one would
/// be made without those files, and thinning the older copies would drop them
/// for good.
pub(crate) fn backups_held(vault_root: &Path) -> bool {
    vault_root.join(HELD).exists()
}

/// The person has seen what was left out: back up again.
pub fn release_backups(vault_root: &Path) {
    if let Err(e) = std::fs::remove_file(vault_root.join(HELD))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %e, "restore: could not let backups carry on");
    }
}

/// What was left out, while it holds the backups of the vault at
/// `vault_root`; `None` when nothing does.
pub fn held_by_restore(vault_root: &Path) -> Option<Vec<RestoredProblem>> {
    backups_held(vault_root).then(|| {
        std::fs::read(vault_root.join(HELD))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    })
}

/// Note in `into` what is to be done once the vault there is unlocked. Before
/// the header is written, so that there is never a vault without its notes.
pub(super) fn leave_for_first_unlock(
    into: &Path,
    report: &RestoreReport,
) -> Result<(), BackupError> {
    let leave = |name: &str, bytes: serde_json::Result<Vec<u8>>| -> Result<(), BackupError> {
        let bytes = bytes.map_err(jatayu_core::Error::from)?;
        let tag = jatayu_core::fsutil::unique_tag();
        jatayu_core::fsutil::write_atomic_private(&into.join(name), &bytes, &tag)?;
        Ok(())
    };
    leave(OUTBOX, serde_json::to_vec(&true))?;
    if !report.renamed.is_empty() {
        leave(RENAMED, serde_json::to_vec(&report.renamed))?;
    }
    if !report.skipped.is_empty() {
        leave(HELD, serde_json::to_vec(&report.skipped))?;
    }
    Ok(())
}

/// Set aside what a restored vault still had waiting for the mail server,
/// which is as old as the copy it came from, and say so. Asked before any
/// account's task is started and again by every drain of the outbox: until it
/// answers true, nothing may be sent or deleted.
pub(crate) fn settle_outbox(svc: &Service, vault: &Vault) -> bool {
    let marker = vault.path().join(OUTBOX);
    if !marker.exists() {
        return true;
    }
    let held = hold_back(vault).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "restore: could not read what was waiting to be sent");
        HeldBack { drafts: 0, all: false }
    });
    if held.drafts > 0 {
        svc.events().notify(set_aside_notice(held.drafts));
    }
    if !held.all {
        return false;
    }
    match std::fs::remove_file(&marker) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            tracing::warn!(error = %e, "restore: could not clear the note about waiting mail");
            false
        }
    }
}

/// What [`hold_back`] did.
#[derive(Debug, PartialEq, Eq)]
struct HeldBack {
    /// How many mails went back to Drafts.
    drafts: usize,
    /// Whether nothing is left that would be sent or deleted.
    all: bool,
}

/// A mail waiting to be sent may have gone since the copy was made: it goes
/// back to Drafts for the person to decide. A delete or a move to Trash is
/// dropped and the conversation is where it was. Everything else still goes.
/// One that cannot be stopped does not keep the others from being.
fn hold_back(vault: &Vault) -> jatayu_core::Result<HeldBack> {
    let mut held = HeldBack { drafts: 0, all: true };
    for account in vault.accounts()? {
        let mut ops = vault.in_flight_ops(account.id)?;
        ops.extend(vault.due_ops(account.id, Timestamp::MAX, u32::MAX)?);
        for op in ops {
            if !matches!(op.kind, OpKind::Send | OpKind::Trash | OpKind::DeleteForever { .. }) {
                continue;
            }
            match set_aside(vault, op) {
                Ok(true) => held.drafts += 1,
                Ok(false) => {}
                Err(e) => {
                    tracing::warn!(error = %e, "restore: could not set aside what was waiting");
                    held.all = false;
                }
            }
        }
    }
    Ok(held)
}

/// Stop `op`, and put back what it was about to change: whether that was a
/// mail that is now in Drafts. Only a failure to stop it is an error; what
/// could not be put back is not worth sending it for.
fn set_aside(vault: &Vault, mut op: Op) -> jatayu_core::Result<bool> {
    let drafted = match op.target {
        OpTarget::Draft(draft) if matches!(op.kind, OpKind::Send) => {
            back_to_drafts(vault, draft, op.id).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "restore: could not put a mail back in Drafts");
                false
            })
        }
        _ => false,
    };
    if matches!(op.state, OpState::InFlight) {
        op.transition_to(OpState::Pending)?;
    }
    op.transition_to(OpState::Cancelled)?;
    vault.update_op(&op)?;
    if let OpTarget::Thread(thread) = op.target
        && let Err(e) = vault.revert_thread_op(thread, &op.kind)
    {
        tracing::warn!(error = %e, "restore: could not put a conversation back");
    }
    Ok(drafted)
}

/// Make the draft `op` was to send one being written again, as for a send
/// that failed for good. `false` when it was not waiting on `op`.
fn back_to_drafts(vault: &Vault, id: DraftId, op: OpId) -> jatayu_core::Result<bool> {
    let mut moved = false;
    let draft = match vault.with_draft(id, |draft| {
        moved = matches!(draft.state, DraftState::Queued { op: queued } if queued == op);
        if moved {
            draft.state = DraftState::Editing;
        }
        moved
    }) {
        Ok(draft) => draft,
        Err(jatayu_core::Error::NotFound { .. }) => return Ok(false),
        Err(e) => return Err(e),
    };
    if !moved {
        return Ok(false);
    }
    // It is in Drafts by now, whatever becomes of these.
    let undone = |what: jatayu_core::Result<()>| match what {
        Ok(()) | Err(jatayu_core::Error::NotFound { .. }) => {}
        Err(e) => tracing::warn!(error = %e, "restore: could not undo what a mail had marked"),
    };
    if let Some(asked) = draft.unsubscribes {
        undone(vault.forget_unsubscribe_asked(asked));
    }
    // Only an answer to an invitation carries a calendar part.
    if draft.calendar_part.is_some()
        && let Some(invitation) = draft.in_reply_to
    {
        undone(vault.revert_invite_response(invitation));
    }
    Ok(true)
}

fn set_aside_notice(waiting: usize) -> Notification {
    let body = if waiting == 1 {
        "1 mail was waiting to be sent when this backup was made. It is in Drafts.".to_string()
    } else {
        format!(
            "{waiting} mails were waiting to be sent when this backup was made. They are in Drafts."
        )
    };
    Notification::warning("Waiting mail is in Drafts")
        .nothing_failed()
        .body(body)
        .domain(Scope::Mail)
        .for_user()
        .key("mail-restored")
        .opens(jatayu_core::notice::app_address("mail"))
}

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
    // The records first: a look through the folder would take a file under
    // its new name for a new one.
    follow_renames(vault);
    let pointer = vault.path().join(FILES_POINTER);
    let Ok(folder) = std::fs::read_to_string(&pointer) else { return };
    if let Err(e) = vault.set_up_files_folder(Some(Path::new(&folder))) {
        tracing::warn!(error = %e, "restore: could not use the folder the files were put in");
    }
    // Tried once: after this, the folder is the person's to choose.
    let _ = std::fs::remove_file(&pointer);
}

/// Give the records of files put back under another name their new one. Kept
/// for the next unlock if it cannot be done now.
fn follow_renames(vault: &Vault) {
    let notes = vault.path().join(RENAMED);
    let Ok(bytes) = std::fs::read(&notes) else { return };
    match serde_json::from_slice::<Vec<RenamedFile>>(&bytes) {
        Ok(renamed) => {
            let pairs: Vec<(String, String)> =
                renamed.into_iter().map(|r| (r.from, r.to)).collect();
            if let Err(e) = vault.follow_restored_names(&pairs) {
                tracing::warn!(error = %e, "restore: could not record the files’ new names");
                return;
            }
        }
        Err(e) => tracing::warn!(error = %e, "restore: the note of new names does not read"),
    }
    let _ = std::fs::remove_file(&notes);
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

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::account::Provider;
    use jatayu_core::mail::{Draft, Origin};

    #[test]
    fn backups_wait_only_while_something_left_out_is_unseen() {
        let dir = tempfile::tempdir().unwrap();
        let mut report = RestoreReport::default();
        leave_for_first_unlock(dir.path(), &report).unwrap();
        assert!(!backups_held(dir.path()));

        report.skipped.push(RestoredProblem { path: "a.txt".into(), why: "gone".into() });
        leave_for_first_unlock(dir.path(), &report).unwrap();
        assert_eq!(held_by_restore(dir.path()), Some(report.skipped.clone()));
        release_backups(dir.path());
        assert!(!backups_held(dir.path()));
        assert_eq!(held_by_restore(dir.path()), None);
    }

    #[test]
    fn what_was_waiting_to_be_sent_or_deleted_is_set_aside_and_flags_still_go() {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig {
            password: Some("correct horse battery".into()),
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            ..Default::default()
        };
        let vault = jatayu_vault::create(dir.path(), config).unwrap();
        let account = jatayu_core::Account::new(Provider::Custom, "me@example.com");
        vault.save_account(&account).unwrap();
        let draft = Draft::new(account.id, "me@example.com", Origin::Person);
        vault.save_draft(&draft).unwrap();
        // Due long from now, as a send put off until later is.
        let later = Timestamp::now() + jiff::SignedDuration::from_hours(24 * 30);
        let (_, send) = vault.queue_draft_send(draft.id, later, Origin::Person).unwrap();
        let thread = OpTarget::Thread(jatayu_core::id::ThreadId::new());
        let trash = Op::new(account.id, OpKind::Trash, thread, Origin::Person);
        let read = Op::new(account.id, OpKind::MarkRead, thread, Origin::Person);
        vault.enqueue_op(&trash).unwrap();
        vault.enqueue_op(&read).unwrap();

        assert_eq!(hold_back(&vault).unwrap(), HeldBack { drafts: 1, all: true });
        assert_eq!(vault.draft(draft.id).unwrap().state, DraftState::Editing);
        assert_eq!(vault.op(send.id).unwrap().state, OpState::Cancelled);
        assert_eq!(vault.op(trash.id).unwrap().state, OpState::Cancelled);
        assert_eq!(vault.op(read.id).unwrap().state, OpState::Pending);
        assert_eq!(hold_back(&vault).unwrap(), HeldBack { drafts: 0, all: true });
    }
}
