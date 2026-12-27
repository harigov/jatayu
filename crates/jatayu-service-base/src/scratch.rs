//! The working copies the service decrypts to disk -- files to be read,
//! recordings to be listened to -- and when they are deleted: when the vault
//! locks, when it is opened and when the service closes.
//!
//! Their folders are in the cache directory (a person's own scratch directory
//! on a server holding several), which every Jatayu running for the same
//! person shares. So each process keeps its copies in a folder named by its
//! process id, and deletes only what nothing running can be using.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the folder of files decrypted to be read is called.
pub const EXTRACT: &str = "jatayu-extract";

/// What the folder of recordings decrypted to be listened to is called.
pub const TRANSCRIPTS: &str = "jatayu-transcripts";

/// How old another process's copies must be before they are deleted while a
/// process of that id is running.
const ABANDONED: Duration = Duration::from_secs(24 * 60 * 60);

/// This process's own place in the scratch folder `folder`.
pub fn own(folder: &Path) -> PathBuf {
    folder.join(std::process::id().to_string())
}

/// Delete the decrypted copies in `root` that nothing running can be using.
///
/// A copy is removed when the work on it ends, but a crash, or a lock that
/// comes while it is being read, leaves it behind in the clear with no key to
/// justify it. A folder left empty goes too. A link is removed as a link.
pub fn clear_decrypted(root: &Path) {
    for name in [TRANSCRIPTS, EXTRACT] {
        clear(&root.join(name));
    }
}

fn clear(folder: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(folder) else { return };
    if !meta.is_dir() {
        remove(folder, false);
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok());
        let name = entry.file_name();
        if left_over(&name.to_string_lossy(), jatayu_os::process::is_running, age) {
            remove(&entry.path(), entry.file_type().is_ok_and(|t| t.is_dir()));
        }
    }
    // Refused while another process still has its place in it.
    let _ = std::fs::remove_dir(folder);
}

/// Whether nothing running can be using what is called `name` in a scratch
/// folder, last changed `age` ago. This process's own counts: it is asked for
/// only when what it was reading has to go.
fn left_over(name: &str, running: impl FnOnce(u32) -> Option<bool>, age: Option<Duration>) -> bool {
    // A copy lying loose in the folder is in no process's place.
    let Ok(pid) = name.parse::<u32>() else { return true };
    pid == std::process::id()
        || running(pid) == Some(false)
        || age.is_some_and(|age| age >= ABANDONED)
}

fn remove(path: &Path, is_dir: bool) {
    let gone = if is_dir { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    if let Err(e) = gone
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(path = %path.display(), error = %e, "could not delete decrypted copies");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lock deletes the decrypted copies and leaves the rest of the base.
    #[test]
    fn locking_deletes_decrypted_copies_and_nothing_else() {
        let base = tempfile::tempdir().unwrap();
        let recordings = base.path().join(TRANSCRIPTS);
        std::fs::create_dir(&recordings).unwrap();
        std::fs::write(recordings.join("call.opus"), b"plain").unwrap();
        let read = own(&base.path().join(EXTRACT));
        std::fs::create_dir_all(&read).unwrap();
        std::fs::write(read.join("letter.pdf"), b"plain").unwrap();
        let other = base.path().join("jatayu-docs-0123456789abcdef");
        std::fs::create_dir(&other).unwrap();
        clear_decrypted(base.path());
        assert!(!recordings.exists());
        assert!(!base.path().join(EXTRACT).exists());
        assert!(other.exists());
        clear_decrypted(base.path());
        clear_decrypted(&base.path().join("missing"));
    }

    #[test]
    fn another_running_process_keeps_its_copies_for_a_day() {
        let other = std::process::id().wrapping_add(1).to_string();
        let new = Some(Duration::from_secs(60));
        assert!(!left_over(&other, |_| Some(true), new));
        // Where it can’t be asked, only age tells.
        assert!(!left_over(&other, |_| None, new));
        assert!(left_over(&other, |_| Some(false), new));
        assert!(left_over(&other, |_| Some(true), Some(ABANDONED)));
        assert!(left_over(&std::process::id().to_string(), |_| Some(true), new));
    }
}
