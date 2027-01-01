//! Where this application keeps its files on this computer: the vaults and
//! the models it downloaded ([`data_dir`]), and its own settings
//! ([`config_dir`]).
//!
//! Here rather than with the backends in `jatayu-vault`, which re-exports it,
//! so that what has no business with a vault -- the models -- can ask too.

use crate::fsutil::under_test;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The platform's data directory for this application: the default vault,
/// and beside it whatever is per machine rather than per vault (downloaded
/// models).
pub fn data_dir() -> PathBuf {
    if let Some(sandbox) = test_sandbox() {
        return sandbox.join("data");
    }
    if let Some(dirs) = APP_DIRS.get() {
        return dirs.data.clone();
    }
    project_dirs().map(|d| d.data_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".jatayu"))
}

/// Where this machine keeps what is its own rather than a vault's: the
/// models it downloaded.
///
/// [`data_dir`], except in a test binary, which reads the real folder here
/// too: a model is gigabytes, the same for everybody, and the speech tests
/// are written against the copy already installed. Nothing in it is anybody's
/// data.
pub fn machine_data_dir() -> PathBuf {
    if under_test() {
        return project_dirs()
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".jatayu"));
    }
    data_dir()
}

/// The folders a platform hands this application itself, where there is no
/// home directory to derive them from. See [`set_app_dirs`].
struct AppDirs {
    config: PathBuf,
    data: PathBuf,
}

static APP_DIRS: OnceLock<AppDirs> = OnceLock::new();

/// Use these as [`config_dir`] and [`data_dir`] for the rest of the process.
///
/// For a phone: an Android app has no `$HOME`, so the platform directories
/// below come back empty and every setting would land relative to `/`, which
/// it cannot write. Its folders are the app's private storage, which only the
/// platform knows -- Tauri asks it -- so the phone shell sets them once at
/// startup, before anything reads a setting. The first call wins. The
/// files folder offered by default goes in `data` too.
pub fn set_app_dirs(config: PathBuf, data: PathBuf) {
    crate::files::disk::set_default_parent(data.clone());
    let _ = APP_DIRS.set(AppDirs { config, data });
}

/// The `data` folder a platform handed this application ([`set_app_dirs`]),
/// and `None` on a computer, where there is a home directory.
pub fn app_data_dir() -> Option<&'static Path> {
    APP_DIRS.get().map(|dirs| dirs.data.as_path())
}

/// The platform directories for this application: `~/.config/jatayu` and
/// `~/.local/share/jatayu` on Linux (from the application name alone),
/// `~/Library/Application Support/app.Jatayu-Vault.Jatayu` on macOS and
/// `%APPDATA%\\Jatayu Vault\\Jatayu` on Windows.
///
/// The organisation is "Jatayu Vault", not "Jatayu", for macOS: there the
/// folder is `<qualifier>.<organisation>.<application>`, and `app.Jatayu.Jatayu`
/// would be the very folder Tauri keeps the webview in under the bundle id
/// `app.jatayu.Jatayu` -- the same directory on a case-insensitive disk,
/// which most Macs have.
fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("app", "Jatayu Vault", "Jatayu")
}

/// Where this application keeps its own settings, as opposed to a vault.
///
/// The pointer to the last vault, the server's configuration and certificate,
/// the list of paired devices, the servers this copy has paired *with*. None of
/// it is vault content and none of it belongs in a vault directory -- which
/// matters most for the two credentials among it, because `jatayu backup`
/// copies a vault and a private key kept there would end up in every backup
/// somebody ever made.
pub fn config_dir() -> PathBuf {
    if let Some(sandbox) = test_sandbox() {
        return sandbox.join("config");
    }
    if let Some(dirs) = APP_DIRS.get() {
        return dirs.config.clone();
    }
    project_dirs()
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".jatayu-config"))
}

/// Where a test binary's "platform" directories are, in place of the real
/// ones. `None` outside a test.
///
/// One fixed directory under the temporary directory rather than one per
/// process, so that running the suite does not leave a directory behind
/// every time; what lands in it is a pointer file and the odd settings file,
/// and no test relies on being alone there.
fn test_sandbox() -> Option<PathBuf> {
    under_test().then(|| std::env::temp_dir().join("jatayu-test-home"))
}
