//! Sealing the files an origin left as ordinary files in the folder, for
//! somebody who turns encryption on after they arrived.
//!
//! One file at a time ([`Vault::set_file_encrypted`]), as a supervised task:
//! it stops when the vault locks and goes on after the next unlock. What is
//! not sealed yet is still a plain file of its origin, so asking again after
//! Jatayu was quit takes up the rest.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use jatayu_core::Vault;
use jatayu_core::files::{FileOrigin, FileStatus, StatusFilter};
use jatayu_core::id::FileId;
use serde::Serialize;
use tokio::sync::watch;

use super::{announce, still_open};
use crate::ctx::Scope;
use crate::events::{Level, Notification};
use crate::service::Service;
use crate::supervisor::{Outcome, TaskResult};
use crate::worker;

/// The supervisor's key for this task.
pub const TASK_KEY: &str = "files-seal";

/// Whose files can be sealed all together.
pub const OFFERED: [FileOrigin; 2] = [FileOrigin::Journal, FileOrigin::Notes];

/// How many files are sealed before the windows are told.
const ANNOUNCE_EVERY: usize = 16;

/// How sealing one vault's files stands, or how it ended. Mirrors the TS
/// `Sealing`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sealing {
    pub running: bool,
    /// Files taken on: those done, missing, failed and still to do.
    pub total: u64,
    pub done: u64,
    /// Not in the folder, so there was nothing to seal.
    pub missing: u64,
    pub failed: u64,
}

#[derive(Default)]
struct Job {
    waiting: BTreeSet<FileOrigin>,
    sealing: Sealing,
}

/// Kept per vault by its path, as the reconciler keeps its passes, and only
/// for as long as the process runs.
fn jobs() -> MutexGuard<'static, HashMap<PathBuf, Job>> {
    static JOBS: OnceLock<Mutex<HashMap<PathBuf, Job>>> = OnceLock::new();
    JOBS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// How sealing this vault's files stands; `None` when none was asked for.
pub fn progress(vault: &Vault) -> Option<Sealing> {
    jobs().get(vault.path()).map(|job| job.sealing.clone())
}

/// Take on the plain files of `origins`, beside whatever is already waiting.
/// [`start`] does the work.
pub fn queue(vault: &Vault, origins: &[FileOrigin]) -> jatayu_core::Result<()> {
    let (mut present, mut missing) = (0, 0);
    for origin in origins {
        present += vault.count_plain_files_of(*origin, StatusFilter::Present)?;
        missing += vault.count_plain_files_of(*origin, StatusFilter::Missing)?;
    }
    if present + missing == 0 {
        return Ok(());
    }
    let mut all = jobs();
    let job = all.entry(vault.path().to_path_buf()).or_default();
    // A new run counts from nothing; one that is going counts each origin as
    // it reaches it.
    if !job.sealing.running && job.waiting.is_empty() {
        job.sealing = Sealing { total: present + missing, ..Sealing::default() };
    }
    job.sealing.running = true;
    job.waiting.extend(origins.iter().copied());
    Ok(())
}

/// Start the task if something is waiting and it is not already running. It
/// stops at a lock and is started again by the next unlock.
pub fn start(svc: &Arc<Service>, vault: &Arc<Vault>) {
    if jobs().get(vault.path()).is_some_and(|job| !job.waiting.is_empty()) {
        worker::ensure(svc, vault, TASK_KEY, serves, run);
    }
}

fn serves(vault: &Vault) -> bool {
    vault.is_writable() && vault.supports_files()
}

async fn run(svc: Arc<Service>, vault: Arc<Vault>, stop: watch::Receiver<bool>) -> TaskResult {
    let _ = tokio::task::spawn_blocking(move || seal_waiting(&svc, &vault, &stop)).await;
    Ok(Outcome::Done)
}

/// Says the job is not running, however a run that was cut short ends.
struct Interrupted {
    path: PathBuf,
    armed: bool,
}

impl Drop for Interrupted {
    fn drop(&mut self) {
        if self.armed
            && let Some(job) = jobs().get_mut(&self.path)
        {
            job.sealing.running = false;
        }
    }
}

/// What came of one file.
enum One {
    Sealed,
    Missing,
    /// Deleted since it was listed: it is Recently deleted's now.
    Left,
}

fn seal_one(vault: &Vault, id: FileId) -> jatayu_core::Result<One> {
    // Not while the folder is being looked through: a pass must not see a
    // file half moved into the vault.
    super::task::between_passes(vault, || {
        let entry = vault.file(id)?;
        if entry.is_sealed() {
            return Ok(One::Sealed);
        }
        match entry.status {
            FileStatus::Trashed { .. } => return Ok(One::Left),
            FileStatus::Missing { .. } => return Ok(One::Missing),
            FileStatus::Present => {}
        }
        if !vault.plain_path(id)?.is_file() {
            return Ok(One::Missing);
        }
        vault.set_file_encrypted(id, true)?;
        Ok(One::Sealed)
    })
}

/// Seal what is waiting, on this thread (blocking), until there is none or
/// the vault is locked.
fn seal_waiting(svc: &Arc<Service>, vault: &Arc<Vault>, stop: &watch::Receiver<bool>) {
    let path = vault.path().to_path_buf();
    {
        let mut all = jobs();
        let Some(job) = all.get_mut(&path) else { return };
        if job.waiting.is_empty() {
            return;
        }
        // What an earlier run sealed stays counted; the rest is counted
        // again below.
        job.sealing = Sealing {
            running: true,
            total: job.sealing.done,
            done: job.sealing.done,
            ..Sealing::default()
        };
    }
    let mut interrupted = Interrupted { path: path.clone(), armed: true };
    let going = || !*stop.borrow() && still_open(svc, vault);
    let mut sealed: Vec<FileId> = Vec::new();
    loop {
        let origin = {
            let mut all = jobs();
            let Some(job) = all.get_mut(&path) else { return };
            let next = job.waiting.first().copied();
            if next.is_none() {
                // Under the same lock as the look, so that what is queued
                // from here on starts a run of its own.
                job.sealing.running = false;
                interrupted.armed = false;
            }
            next
        };
        let Some(origin) = origin else { break };
        if !going() {
            break;
        }
        let listed = vault
            .plain_files_of(origin, StatusFilter::Present)
            .and_then(|ids| Ok((ids, vault.count_plain_files_of(origin, StatusFilter::Missing)?)));
        let (ids, missing) = match listed {
            Ok(listed) => listed,
            Err(e) => {
                tracing::warn!(error = %e, "files: could not list the files to encrypt");
                update(&path, |job| {
                    job.waiting.remove(&origin);
                    job.sealing.total += 1;
                    job.sealing.failed += 1;
                });
                continue;
            }
        };
        update(&path, |job| {
            job.sealing.total += ids.len() as u64 + missing;
            job.sealing.missing += missing;
        });
        for id in ids {
            if !going() {
                announce(svc, sealed);
                return;
            }
            match seal_one(vault, id) {
                Ok(One::Sealed) => {
                    update(&path, |job| job.sealing.done += 1);
                    sealed.push(id);
                }
                Ok(One::Missing) => update(&path, |job| job.sealing.missing += 1),
                Ok(One::Left) => {
                    update(&path, |job| job.sealing.total = job.sealing.total.saturating_sub(1));
                }
                // The vault locked under it: the file is as it was, and waits.
                Err(_) if !going() => {
                    announce(svc, sealed);
                    return;
                }
                Err(e) => {
                    tracing::warn!(%id, error = %e, "files: could not encrypt a file");
                    update(&path, |job| job.sealing.failed += 1);
                }
            }
            if sealed.len() >= ANNOUNCE_EVERY {
                announce(svc, std::mem::take(&mut sealed));
            }
        }
        update(&path, |job| {
            job.waiting.remove(&origin);
        });
    }
    announce(svc, sealed);
    if interrupted.armed {
        return;
    }
    // What the documents' index holds of a sealed file is to be dropped.
    crate::documents::task::wake(svc);
    if let Some(sealing) = progress(vault) {
        svc.events().notify(said(&sealing));
    }
}

fn update(path: &std::path::Path, change: impl FnOnce(&mut Job)) {
    if let Some(job) = jobs().get_mut(path) {
        change(job);
    }
}

/// What to tell the person when a run is over.
fn said(sealing: &Sealing) -> Notification {
    let files = |n: u64| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
    let mut body = format!("{} encrypted.", files(sealing.done));
    if sealing.missing > 0 {
        body.push_str(&format!(" {} not found in your Files folder.", files(sealing.missing)));
    }
    if sealing.failed > 0 {
        body.push_str(&format!(
            " {} couldn’t be encrypted. Try again in Settings, under Files.",
            files(sealing.failed)
        ));
    }
    let (level, title) = if sealing.failed > 0 {
        (Level::Warning, "Some files aren’t encrypted")
    } else {
        (Level::Success, "Files encrypted")
    };
    Notification::new(level, title).body(body).domain(Scope::Files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::VaultConfig;
    use jatayu_core::files::ImportOptions;

    #[test]
    fn what_an_origin_left_plain_is_sealed_and_what_is_gone_is_counted() {
        let (home, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let config = VaultConfig { password: None, ..Default::default() };
        let svc = Arc::new(Service::new());
        let vault = svc.set(jatayu_vault::create(home.path(), config).unwrap());
        vault.set_up_files_folder(Some(folder.path())).unwrap();
        let plain = |origin| ImportOptions { encrypted: Some(false), ..ImportOptions::new(origin) };
        let journal = plain(FileOrigin::Journal);
        let kept = vault.import_bytes(b"kept", "kept.txt", &journal).unwrap();
        let gone = vault.import_bytes(b"gone", "gone.txt", &journal).unwrap();
        let own = vault.import_bytes(b"own", "own.txt", &plain(FileOrigin::Files)).unwrap();
        std::fs::remove_file(vault.plain_path(gone.id).unwrap()).unwrap();

        vault.seal_new_files_of(&[FileOrigin::Journal]).unwrap();
        queue(&vault, &[FileOrigin::Journal]).unwrap();

        // Asked to stop before the first file: nothing moves, and it waits.
        let (_stop, stopped) = watch::channel(true);
        seal_waiting(&svc, &vault, &stopped);
        assert!(!vault.file(kept.id).unwrap().is_sealed());
        assert!(!progress(&vault).unwrap().running);

        let (_stop, going) = watch::channel(false);
        seal_waiting(&svc, &vault, &going);
        assert!(vault.file(kept.id).unwrap().is_sealed());
        assert!(!vault.file(own.id).unwrap().is_sealed(), "only the origin asked for");
        assert_eq!(
            progress(&vault).unwrap(),
            Sealing { running: false, total: 2, done: 1, missing: 1, failed: 0 }
        );
        assert!(vault.files_settings().unwrap().encrypted.contains(&FileOrigin::Journal));
    }
}
