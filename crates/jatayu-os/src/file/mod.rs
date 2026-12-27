//! Files and folders: who may read them, whether they can be run, what they
//! may be called, where they came from.
//!
//! "Owner-only" is `0600` for a file and `0700` for a folder. On Windows a
//! file in the user's own profile is already closed to other users by the
//! access list it inherits, so there is nothing to ask for and these leave it
//! as it is.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

use std::fs::{DirBuilder, Metadata, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Whether this system's disks treat `A.txt` and `a.txt` as one name, as
/// they are set up to unless somebody chose otherwise.
pub const CASE_INSENSITIVE: bool = platform::CASE_INSENSITIVE;

/// Whether this system names files as Windows does: see [`refuses_name`].
pub const WINDOWS_NAMES: bool = platform::WINDOWS_NAMES;

/// Have the files `options` creates be their owner's alone, from the moment
/// they exist: made wide and narrowed after, one could be opened by somebody
/// else in between. Says nothing about a file that is already there, so it
/// goes with `create_new` where that matters.
pub fn owner_only(options: &mut OpenOptions) -> &mut OpenOptions {
    platform::owner_only(options)
}

/// [`owner_only`] for the folders `builder` makes -- with `recursive`, the
/// parents it has to make as well.
pub fn owner_only_dirs(builder: &mut DirBuilder) -> &mut DirBuilder {
    platform::owner_only_dirs(builder)
}

/// Make what is at `path` already -- a file, a folder, a socket -- its
/// owner's alone.
pub fn restrict(path: &Path) -> io::Result<()> {
    platform::restrict(path)
}

/// Who may read, write and run what `meta` is of, as `chmod` writes it in
/// octal. `None` where a system has no modes.
pub fn mode(meta: &Metadata) -> Option<u32> {
    platform::mode(meta)
}

/// Whether anybody but the owner can read, write or enter what `meta` is of.
/// `false` where a system has no modes to go by.
pub fn open_to_others(meta: &Metadata) -> bool {
    mode(meta).is_some_and(|mode| mode & 0o077 != 0)
}

/// Whether `path` is a file this user could run: one with a permission to,
/// or any file at all where running is not a permission.
pub fn is_executable(path: &Path) -> bool {
    platform::is_executable(path)
}

/// Let `path` be run by anybody who can read it. Nothing to do where running
/// is not a permission.
pub fn make_executable(path: &Path) -> io::Result<()> {
    platform::make_executable(path)
}

/// What tells the file `meta` is of from one put in its place under the same
/// name and at the same moment: its inode. `0` where that cannot be asked.
pub fn identity(meta: &Metadata) -> u64 {
    platform::identity(meta)
}

/// Whether this system takes no `c` in the name of a file, beyond what no
/// system takes (`/`, NUL).
pub fn refuses_character(c: char) -> bool {
    platform::refuses_character(c)
}

/// What `name` has that this system would not take in the name of a file or a
/// folder, or would quietly leave out of it, beyond what no system takes (`/`,
/// NUL): the end of a sentence that starts "it has".
pub fn refuses_name(name: &str) -> Option<&'static str> {
    platform::refuses_name(name)
}

/// Record on the file at `path` that it came from the internet, as a browser
/// does for a download, so that the system takes its usual care when it is
/// opened. Windows and macOS keep such a record; elsewhere nothing is done.
/// The file's size, contents and modified time stay as they were, so nothing
/// that compares them takes this for an edit. An error where the disk cannot
/// keep the record.
pub fn mark_from_internet(path: &Path) -> io::Result<()> {
    platform::mark_from_internet(path)
}

/// The cache folder the program was told to use. See [`set_user_cache`].
static USER_CACHE: OnceLock<PathBuf> = OnceLock::new();

/// Say where the user's cache folder is, where the environment cannot: a
/// phone's `HOME` means nothing, and only the app knows its folder. Said once,
/// before anything asks; a relative path is not believed.
pub fn set_user_cache(dir: PathBuf) {
    if dir.is_absolute() {
        let _ = USER_CACHE.set(dir);
    }
}

/// The user's own cache folder: what [`set_user_cache`] was told, else what
/// the environment says, when it says.
pub fn user_cache() -> Option<PathBuf> {
    if let Some(dir) = USER_CACHE.get() {
        return Some(dir.clone());
    }
    let absolute = |dir: PathBuf| dir.is_absolute().then_some(dir);
    platform::user_cache(&|name| std::env::var_os(name).map(PathBuf::from).and_then(absolute))
}

/// Characters Windows refuses in a name.
#[cfg(any(windows, test))]
const WINDOWS_REFUSES: [char; 7] = ['<', '>', ':', '"', '|', '?', '*'];

/// Those, and the trailing dots and spaces Windows quietly strips, so that the
/// name on disk would not be the one asked for.
#[cfg(any(windows, test))]
fn windows_refuses(name: &str) -> Option<&'static str> {
    (name.contains(WINDOWS_REFUSES) || name.ends_with(['.', ' ']))
        .then_some("a character or an ending Windows does not allow")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_refuses_the_names_it_cannot_keep() {
        for name in ["a:b", "a<b", "a>b", "a\"b", "a|b", "a?b", "a*b", "name.", "name "] {
            assert!(windows_refuses(name).is_some(), "{name:?}");
        }
        for name in ["a.jpg", "a b", ".hidden", "Holiday-2026_b (1).jpg"] {
            assert_eq!(windows_refuses(name), None, "{name:?}");
        }
    }

    #[test]
    fn marking_a_file_leaves_its_contents_and_time_as_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("invoice.pdf");
        std::fs::write(&path, "x").unwrap();
        let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        OpenOptions::new().write(true).open(&path).unwrap().set_modified(then).unwrap();

        mark_from_internet(&path).unwrap();

        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!((meta.len(), meta.modified().unwrap()), (1, then));
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
    }

    #[test]
    fn a_cache_folder_that_was_said_is_the_one_used() {
        set_user_cache(PathBuf::from("relative"));
        assert_ne!(user_cache(), Some(PathBuf::from("relative")));
        let said = std::env::temp_dir().join("said-cache");
        set_user_cache(said.clone());
        assert_eq!(user_cache(), Some(said));
    }

    #[test]
    fn a_relative_cache_folder_is_not_believed() {
        let relative = |name: &str| (name == "HOME").then(|| PathBuf::from("/home/sam"));
        assert!(platform::user_cache(&relative).is_none_or(|dir| dir.starts_with("/home/sam")));
        assert_eq!(platform::user_cache(&|_| None), None);
    }
}
