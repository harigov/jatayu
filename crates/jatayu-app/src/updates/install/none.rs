//! Any other system has no installer to put a release in place with, and
//! the manifest names no file for it.

use std::path::{Path, PathBuf};

use super::{Finish, Kind, lost};

pub(super) fn place(_kind: Kind, _env: &tauri::Env) -> Result<PathBuf, String> {
    std::env::current_exe().map_err(lost)
}

pub(super) fn now(_kind: Kind, _file: &Path, _place: &Path) -> Result<Finish, String> {
    Err("This kind of installer is not for this system.".into())
}

pub(super) fn finish(_finish: &Finish) {}
