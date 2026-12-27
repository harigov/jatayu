//! Windows: nothing can be done while the app runs, and the installer, which
//! starts the app again, is run once it has closed.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::installer::windows_command;
use super::{Finish, Kind, lost};

pub(super) fn place(_kind: Kind, _env: &tauri::Env) -> Result<PathBuf, String> {
    std::env::current_exe().map_err(lost)
}

pub(super) fn program_to_start() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

pub(super) fn now(kind: Kind, file: &Path, _place: &Path) -> Result<Finish, String> {
    match kind {
        // Windows' installers find the old copy themselves.
        Kind::Msi | Kind::Nsis => {
            let (program, arguments) = windows_command(kind, file);
            Ok(Finish::run(program, arguments))
        }
        _ => Err("This kind of installer isn’t for this system.".into()),
    }
}

pub(super) fn finish(finish: &Finish) {
    if let Err(e) = Command::new(&finish.program).args(&finish.arguments).spawn() {
        tracing::error!(error = %e, ?finish, "the update could not be finished");
        // The installer did not start: the app that was here still is.
        if let Ok(program) = std::env::current_exe() {
            let _ = Command::new(program).spawn();
        }
    }
}
