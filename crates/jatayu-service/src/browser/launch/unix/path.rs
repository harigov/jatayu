//! Where the others keep them: on the search path, under a few names.

use std::path::PathBuf;

use super::super::Kind;

/// Linux's Chrome can be an ordinary browser with nowhere to draw, so
/// nothing is done in any other.
pub const DRIVEN: Kind = Kind::Undrawn;
pub const READ: Kind = Kind::Undrawn;

pub fn installed() -> Option<PathBuf> {
    // A snap's Chromium last: it can only see a profile under its own
    // directory, which `profile_root` arranges, but it is the one most
    // likely to surprise.
    let names = [
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "brave-browser",
    ];
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    let on_path = |name: &str| dirs.iter().map(|d| d.join(name)).find(|p| p.is_file());
    names
        .iter()
        .filter_map(|n| on_path(n))
        .find(|p| !super::is_snap(p))
        .or_else(|| names.iter().filter_map(|n| on_path(n)).next())
}
