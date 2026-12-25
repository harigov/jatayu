//! Where a Mac keeps its browsers.

use std::path::PathBuf;

use super::super::Kind;

/// A window on a Mac is on the screen, so what is clicked and typed in is
/// Chrome's headless mode.
pub const DRIVEN: Kind = Kind::Headless;
/// A page that is only read needs no window.
pub const READ: Kind = Kind::Windowless;

pub fn installed() -> Option<PathBuf> {
    [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
}
