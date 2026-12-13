//! A new file's access where it is a mode, with a umask.

use std::fs::{self, File};
use std::path::Path;

/// Give the staging file `path` the mode a file made by an ordinary
/// `File::create` gets (the process's umask applied to `0666`), once it is
/// to become one of the person's own files. Best effort.
pub(super) fn ordinary(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::OnceLock;
    static MODE: OnceLock<Option<u32>> = OnceLock::new();
    // Asked of the operating system by making a file, because the umask
    // can be read in no other way without changing it. It does not
    // change while the process runs.
    let mode = *MODE.get_or_init(|| {
        let probe = path.with_file_name(format!("{}.mode", uuid::Uuid::now_v7()));
        let file = File::create(&probe).ok()?;
        let mode = file.metadata().ok()?.permissions().mode() & 0o777;
        drop(file);
        let _ = fs::remove_file(&probe);
        Some(mode)
    });
    if let Some(mode) = mode {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
}
