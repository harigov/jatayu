//! Restoring a backup from inside the app: what a place says it holds, that a
//! copy comes back beside what is there and opens by the password or the
//! recovery code, and that a restore which fails leaves nothing behind.

use std::path::Path;
use std::sync::Arc;

use jatayu_core::backup::Destination;
use jatayu_core::files::{FileOrigin, FileStorage, ImportOptions};
use jatayu_core::note::Note;
use jatayu_core::{Vault, VaultConfig};
use jatayu_service::backup::bring_back::{
    BringBack, OpenVault, bring_back, held_by_restore, look, release_backups, settle_files,
};
use jatayu_service::backup::target::Target;
use jatayu_service::backup::{self, BackupError, Plan, Progress};

const PASSWORD: &str = "correct horse battery";

fn vault(dir: &Path, password: Option<&str>) -> Arc<Vault> {
    let cfg = VaultConfig {
        name: "Mine".into(),
        password: password.map(Into::into),
        kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
        ..Default::default()
    };
    Arc::new(jatayu_vault::create(dir, cfg).unwrap())
}

fn add_note(vault: &Vault, title: &str) -> Note {
    let note = Note::new(title);
    vault.save_note(&note, None).unwrap();
    note
}

async fn back_up(vault: &Arc<Vault>, to: &Path, files: bool, first: bool) -> String {
    let plan = Plan {
        destination: Destination::Folder { path: to.display().to_string() },
        keep: 7,
        config_dir: None,
        files,
        expect_existing: !first,
        s3_keys: None,
        cache_dir: None,
        host: "test-host".into(),
        writer: None,
    };
    backup::run(vault.clone(), plan, Progress::new(true)).await.unwrap().snapshot
}

fn with_password(password: &str) -> BringBack {
    BringBack { password: Some(password.into()), ..Default::default() }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_comes_back_beside_what_is_there_and_opens() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let folders = tempfile::tempdir().unwrap();
    let v = vault(home.path(), Some(PASSWORD));
    let kept = add_note(&v, "In the first copy");
    let theirs = folders.path().join("theirs");
    v.set_up_files_folder(Some(&theirs)).unwrap();
    std::fs::write(theirs.join("lease.txt"), b"the lease").unwrap();
    let first = back_up(&v, dest.path(), true, true).await;
    let later = add_note(&v, "Only in the second");
    // Snapshots are named to the second.
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let second = back_up(&v, dest.path(), true, false).await;

    let target = Target::folder(dest.path());
    let seen = look(&target).await.unwrap();
    assert_eq!(seen.name, "Mine");
    assert!(seen.encrypted && !seen.recovery_code);
    assert_eq!(seen.copies.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), [&second, &first]);

    let mine = folders.path().join("mine");
    let mut ask = with_password(PASSWORD);
    ask.usual_files = Some(mine.clone());
    let newest = bring_back(&target, ask.clone(), data.path(), &Progress::new(true)).await.unwrap();
    assert_eq!(newest.path.parent(), Some(data.path()));
    assert_eq!(std::fs::read(mine.join("lease.txt")).unwrap(), b"the lease");
    assert_eq!(newest.report.files_folder.as_deref(), mine.to_str());

    ask.snapshot = Some(first);
    let older = bring_back(&target, ask, data.path(), &Progress::new(true)).await.unwrap();
    assert_ne!(older.path, newest.path, "each has a folder of its own");

    let back = jatayu_vault::open(&newest.path).unwrap();
    back.unlock(Some(PASSWORD)).unwrap();
    assert_eq!(back.note(later.id).unwrap().title, "Only in the second");
    let back = jatayu_vault::open(&older.path).unwrap();
    back.unlock(Some(PASSWORD)).unwrap();
    assert_eq!(back.note(kept.id).unwrap().title, "In the first copy");
    assert!(back.note(later.id).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_go_to_the_open_vaults_folder_only_when_it_is_the_same_vault() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let folders = tempfile::tempdir().unwrap();
    let (theirs, usual) = (folders.path().join("theirs"), folders.path().join("Jatayu"));
    let v = vault(home.path(), Some(PASSWORD));
    v.set_up_files_folder(Some(&theirs)).unwrap();
    std::fs::write(theirs.join("lease.txt"), b"as backed up").unwrap();
    back_up(&v, dest.path(), true, true).await;
    std::fs::write(theirs.join("lease.txt"), b"changed since").unwrap();

    let target = Target::folder(dest.path());
    let header = serde_json::from_slice(&v.backup_header().unwrap()).unwrap();
    let mut ask = with_password(PASSWORD);
    ask.usual_files = Some(usual.clone());
    ask.open = Some(OpenVault {
        identity: jatayu_core::backup::vault_identity(&header),
        files: Some(theirs.clone()),
    });
    let progress = Progress::new(true);
    let same = bring_back(&target, ask.clone(), data.path(), &progress).await.unwrap();
    let done = progress.snapshot();
    assert_eq!((done.files_done, done.bytes_done), (done.files_total, done.bytes_total));
    assert_eq!(same.report.files_folder.as_deref(), theirs.to_str());
    assert_eq!(same.report.files_folder_kept, 1);
    assert_eq!(std::fs::read(theirs.join("lease.txt")).unwrap(), b"changed since");

    std::fs::create_dir_all(&usual).unwrap();
    ask.open = Some(OpenVault { identity: "another vault".into(), files: Some(usual.clone()) });
    ask.settle_files = true;
    let other = bring_back(&target, ask, data.path(), &Progress::new(true)).await.unwrap();
    let folder = std::path::PathBuf::from(other.report.files_folder.unwrap());
    assert_eq!(folder.parent(), usual.parent());
    assert_eq!(std::fs::read(folder.join("lease.txt")).unwrap(), b"as backed up");
    assert!(!usual.join("lease.txt").exists());

    // The copy remembers the first folder; opened, it uses the new one.
    let back = jatayu_vault::open(&other.path).unwrap();
    back.unlock(Some(PASSWORD)).unwrap();
    assert_eq!(back.files_folder().unwrap().unwrap().root(), theirs);
    settle_files(&back);
    assert_eq!(back.files_folder().unwrap().unwrap().root(), folder);
    // Once: a folder the person chooses later is theirs to choose.
    back.set_up_files_folder(Some(&usual)).unwrap();
    settle_files(&back);
    assert_eq!(back.files_folder().unwrap().unwrap().root(), usual);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_cannot_be_fetched_costs_that_file_and_holds_the_backups() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let folders = tempfile::tempdir().unwrap();
    let theirs = folders.path().join("theirs");
    let v = vault(home.path(), Some(PASSWORD));
    v.set_up_files_folder(Some(&theirs)).unwrap();
    std::fs::write(theirs.join("a.txt"), b"small").unwrap();
    let film: Vec<u8> =
        (0..3_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    std::fs::write(theirs.join("b.bin"), &film).unwrap();
    back_up(&v, dest.path(), true, true).await;
    std::fs::remove_file(theirs.join("a.txt")).unwrap();
    std::fs::remove_file(theirs.join("b.bin")).unwrap();
    // The largest piece is the film's: nothing else here is near its size.
    let mut pieces = Vec::new();
    let mut folders_left = vec![dest.path().join("chunks")];
    while let Some(dir) = folders_left.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            match entry.metadata().unwrap() {
                m if m.is_dir() => folders_left.push(entry.path()),
                m => pieces.push((m.len(), entry.path())),
            }
        }
    }
    std::fs::remove_file(&pieces.iter().max().unwrap().1).unwrap();

    let target = Target::folder(dest.path());
    let mut ask = with_password(PASSWORD);
    ask.usual_files = Some(theirs.clone());
    let back = bring_back(&target, ask, data.path(), &Progress::new(true)).await.unwrap();
    let skipped: Vec<&str> = back.report.skipped.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(skipped, ["b.bin"]);
    assert_eq!(back.report.files_folder_restored, 1);
    assert_eq!(std::fs::read(theirs.join("a.txt")).unwrap(), b"small");
    assert!(!theirs.join("b.bin").exists());
    assert_eq!(std::fs::read_dir(theirs.join(".jatayu/tmp")).unwrap().count(), 0);

    assert_eq!(held_by_restore(&back.path), Some(back.report.skipped.clone()));
    release_backups(&back.path);
    assert_eq!(held_by_restore(&back.path), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn records_follow_a_file_the_restore_gave_another_name() {
    let (home, folders) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let v = vault(home.path(), Some(PASSWORD));
    v.set_up_files_folder(Some(&folders.path().join("Files"))).unwrap();
    let options = ImportOptions { encrypted: Some(false), ..ImportOptions::new(FileOrigin::Files) };
    let file = v.import_bytes(b"x", "a.txt", &options).unwrap();
    let FileStorage::Plain { path: was } = file.storage else { panic!("kept in the folder") };
    let now = was.replace("a.txt", "a (2).txt");
    let note = serde_json::json!([{ "from": was, "to": now }]);
    let notes = v.path().join("restored-renames.json");
    std::fs::write(&notes, serde_json::to_vec(&note).unwrap()).unwrap();

    settle_files(&v);
    assert_eq!(v.file(file.id).unwrap().name, "a (2).txt");
    assert!(!notes.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_killed_restore_left_is_cleared_by_the_next() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let v = vault(home.path(), Some(PASSWORD));
    back_up(&v, dest.path(), false, true).await;
    let target = Target::folder(dest.path());
    let first = bring_back(&target, with_password(PASSWORD), data.path(), &Progress::new(true))
        .await
        .unwrap();
    let left = data.path().join("2026-01-02-3");
    std::fs::create_dir_all(left.join("store")).unwrap();
    let theirs = data.path().join("my own things");
    std::fs::create_dir_all(&theirs).unwrap();

    bring_back(&target, with_password(PASSWORD), data.path(), &Progress::new(true)).await.unwrap();
    assert!(!left.exists());
    assert!(theirs.exists() && jatayu_vault::exists(&first.path));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_recovery_code_opens_a_copy_and_then_sets_a_new_password() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let v = vault(home.path(), Some(PASSWORD));
    let kept = add_note(&v, "Kept");
    let code = v.set_recovery(PASSWORD).unwrap().display();
    back_up(&v, dest.path(), false, true).await;

    let target = Target::folder(dest.path());
    assert!(look(&target).await.unwrap().recovery_code);
    let ask = BringBack { recovery_code: Some(code.to_lowercase()), ..Default::default() };
    let back = bring_back(&target, ask, data.path(), &Progress::new(true)).await.unwrap();
    let back = jatayu_vault::open(&back.path).unwrap();
    back.reset_password_with_recovery(&code, "a new password").unwrap();
    back.unlock(Some("a new password")).unwrap();
    assert_eq!(back.note(kept.id).unwrap().title, "Kept");
}

/// One header stands for every copy, rewritten by each backup: what the help
/// says about a password changed since.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_next_backup_every_copy_opens_with_the_new_password() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let v = vault(home.path(), Some(PASSWORD));
    let first = back_up(&v, dest.path(), false, true).await;
    v.change_password(Some(PASSWORD), Some("another password")).unwrap();
    let target = Target::folder(dest.path());
    let run = |password: &str| {
        let mut ask = with_password(password);
        ask.snapshot = Some(first.clone());
        let (target, data) = (&target, data.path());
        async move { bring_back(target, ask, data, &Progress::new(true)).await }
    };
    assert!(run("another password").await.is_err(), "until then, the old one");
    assert!(run(PASSWORD).await.is_ok());
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    back_up(&v, dest.path(), false, false).await;
    let old = run("another password").await.unwrap();
    jatayu_vault::open(&old.path).unwrap().unlock(Some("another password")).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_that_fails_or_is_stopped_leaves_nothing_behind() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let v = vault(home.path(), Some(PASSWORD));
    add_note(&v, "Kept");
    let empty = tempfile::tempdir().unwrap();
    assert!(matches!(look(&Target::folder(empty.path())).await, Err(BackupError::Refused(_))));

    back_up(&v, dest.path(), false, true).await;
    let target = Target::folder(dest.path());
    let left = || std::fs::read_dir(data.path()).map(|d| d.count()).unwrap_or_default();

    let wrong =
        bring_back(&target, with_password("not it"), data.path(), &Progress::new(true)).await;
    assert!(matches!(wrong, Err(BackupError::Vault(jatayu_core::Error::BadPassword))));
    assert_eq!(left(), 0);

    let stopped = Progress::new(true);
    stopped.cancel();
    let run = bring_back(&target, with_password(PASSWORD), data.path(), &stopped);
    assert!(matches!(run.await, Err(BackupError::Cancelled)));
    assert_eq!(left(), 0);

    // A copy with a piece missing.
    std::fs::remove_dir_all(dest.path().join("chunks")).unwrap();
    let run = bring_back(&target, with_password(PASSWORD), data.path(), &Progress::new(true)).await;
    assert!(run.is_err());
    assert_eq!(left(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_with_no_password_is_asked_about_first() {
    let (home, dest, data) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let v = vault(home.path(), None);
    back_up(&v, dest.path(), false, true).await;
    let target = Target::folder(dest.path());
    assert!(!look(&target).await.unwrap().encrypted);
    let progress = Progress::new(true);
    let refused = bring_back(&target, BringBack::default(), data.path(), &progress);
    assert!(matches!(refused.await, Err(BackupError::Refused(_))));
    let ask = BringBack { allow_unencrypted: true, ..Default::default() };
    assert!(bring_back(&target, ask, data.path(), &Progress::new(true)).await.is_ok());
}
