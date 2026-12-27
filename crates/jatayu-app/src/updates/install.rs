//! Putting a downloaded release where this copy of the app is.
//!
//! The file has already been checked against the signed manifest. What
//! happens next depends on how the app got here:
//!
//! | | while the app runs | once it has closed |
//! |---|---|---|
//! | `.deb`, `.rpm` | the package manager, after asking for the administrator's password | started again |
//! | AppImage | the file is replaced in one rename | started again |
//! | macOS | the new app is unpacked beside the old one and the two change places | opened again |
//! | Windows | nothing: a running program cannot be replaced | the installer, which starts the app again |
//!
//! So everywhere but Windows a refusal -- a password not given, a folder that
//! cannot be written -- leaves the app open and as it was.
//!
//! Each system's file answers three things: where this copy is, what can be
//! done while it runs, and how the app is started again.

#[cfg(any(target_os = "macos", test))]
mod bundle;
#[cfg(any(windows, test))]
mod installer;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::manifest::Kind;

/// What is left to do when the app has closed: run this program, which
/// starts the app again, or is an installer that does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finish {
    program: PathBuf,
    arguments: Vec<OsString>,
}

impl Finish {
    fn run(program: impl Into<PathBuf>, arguments: Vec<OsString>) -> Finish {
        Finish { program: program.into(), arguments }
    }
}

fn lost(e: std::io::Error) -> String {
    format!("Jatayu couldn’t tell where it is installed: {e}")
}

/// Where this copy of the app is, in the sense its kind replaces it.
pub fn place(kind: Kind, env: &tauri::Env) -> Result<PathBuf, String> {
    platform::place(kind, env)
}

/// The file that starts this copy of the app again: what a login item names.
pub(crate) fn program_to_start() -> std::io::Result<PathBuf> {
    platform::program_to_start()
}

/// Do what can be done while the app runs, and say what is left. Blocking,
/// and for a package as long as the person takes over the password.
pub fn now(kind: Kind, file: &Path, place: &Path) -> Result<Finish, String> {
    platform::now(kind, file, place)
}

/// Do what was left until the app had closed. Called as the process ends, so
/// there is nobody to tell of a failure but the log.
pub fn finish(finish: &Finish) {
    platform::finish(finish);
}
