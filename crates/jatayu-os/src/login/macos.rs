//! A launch agent in the person's own `Library`, which `launchd` reads at
//! the next sign-in: writing the file is all it takes. Not `SMAppService`,
//! which needs a newer macOS than Jatayu does and passes no arguments.

use std::io;
use std::path::PathBuf;

use super::{LoginItem, text};

fn agent(item: &LoginItem) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join("Library/LaunchAgents").join(format!("{}.plist", item.id)))
}

pub(super) fn enabled(item: &LoginItem) -> bool {
    agent(item).is_some_and(|path| path.is_file())
}

pub(super) fn set(item: &LoginItem, on: bool) -> io::Result<()> {
    let path =
        agent(item).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there is no home"))?;
    if !on {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    // Run straight from a download, the app is shown to itself at a path
    // that is gone once it closes.
    if item.program.to_string_lossy().contains("/AppTranslocation/") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Move Jatayu to Applications, then turn this on.",
        ));
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, text::plist(item))
}

pub(super) fn recorded_program(item: &LoginItem) -> Option<PathBuf> {
    let read = std::fs::read_to_string(agent(item)?).ok()?;
    text::plist_program(&read).map(PathBuf::from)
}
