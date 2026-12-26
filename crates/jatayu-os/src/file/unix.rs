//! Files where they have a mode: Linux, macOS, iOS, Android.

use std::fs::{DirBuilder, Metadata, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

// Of these systems only a Mac records where a file came from.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::mark_from_internet;

#[cfg(not(target_os = "macos"))]
pub fn mark_from_internet(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// A Mac's disk does; a Linux one does not.
pub const CASE_INSENSITIVE: bool = cfg!(target_os = "macos");

pub const WINDOWS_NAMES: bool = false;

pub fn owner_only(options: &mut OpenOptions) -> &mut OpenOptions {
    options.mode(0o600)
}

pub fn owner_only_dirs(builder: &mut DirBuilder) -> &mut DirBuilder {
    builder.mode(0o700)
}

pub fn restrict(path: &Path) -> io::Result<()> {
    let mode = if std::fs::metadata(path)?.is_dir() { 0o700 } else { 0o600 };
    std::fs::set_permissions(path, Permissions::from_mode(mode))
}

pub fn mode(meta: &Metadata) -> Option<u32> {
    Some(meta.permissions().mode() & 0o777)
}

pub fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

pub fn make_executable(path: &Path) -> io::Result<()> {
    std::fs::set_permissions(path, Permissions::from_mode(0o755))
}

pub fn identity(meta: &Metadata) -> u64 {
    meta.ino()
}

pub fn refuses_character(_c: char) -> bool {
    false
}

pub fn refuses_name(_name: &str) -> Option<&'static str> {
    None
}

/// `~/Library/Caches` on a Mac; `$XDG_CACHE_HOME` or `~/.cache` elsewhere.
pub fn user_cache(dir: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        return dir("HOME").map(|home| home.join("Library").join("Caches"));
    }
    dir("XDG_CACHE_HOME").or_else(|| dir("HOME").map(|home| home.join(".cache")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::open_to_others;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn what_is_made_for_the_owner_alone_is_born_so() {
        let dir = tempfile::tempdir().unwrap();
        let (file, folder) = (dir.path().join("key"), dir.path().join("a").join("b"));
        owner_only(OpenOptions::new().write(true).create_new(true)).open(&file).unwrap();
        assert_eq!(mode(&file), 0o600);
        owner_only_dirs(DirBuilder::new().recursive(true)).create(&folder).unwrap();
        assert_eq!((mode(&folder), mode(folder.parent().unwrap())), (0o700, 0o700));
        assert!(!open_to_others(&std::fs::metadata(&file).unwrap()));
    }

    #[test]
    fn what_others_can_read_is_seen_and_closed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes");
        std::fs::write(&file, "x").unwrap();
        for (path, shared, closed) in [(file.as_path(), 0o640, 0o600), (dir.path(), 0o755, 0o700)] {
            std::fs::set_permissions(path, Permissions::from_mode(shared)).unwrap();
            assert!(open_to_others(&std::fs::metadata(path).unwrap()));
            restrict(path).unwrap();
            assert_eq!(mode(path), closed);
        }
        assert!(restrict(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn a_program_is_a_file_that_may_be_run() {
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("tool");
        std::fs::write(&tool, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tool, Permissions::from_mode(0o644)).unwrap();
        assert!(!is_executable(&tool));
        make_executable(&tool).unwrap();
        assert!(is_executable(&tool));
        assert!(!is_executable(dir.path()), "a folder is entered, not run");
        assert!(!is_executable(&dir.path().join("missing")));
    }

    #[test]
    fn a_file_put_in_anothers_place_is_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&old, "x").unwrap();
        std::fs::write(&new, "x").unwrap();
        let before = identity(&std::fs::metadata(&old).unwrap());
        assert_ne!(before, 0);
        std::fs::rename(&new, &old).unwrap();
        assert_ne!(before, identity(&std::fs::metadata(&old).unwrap()));
    }
}
