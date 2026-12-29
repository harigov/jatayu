//! An icon of its own for one app of a program: an entry among the person's
//! applications that starts the program on that app.
//!
//! What is on disk is the only record, as with [`crate::login`]: nothing is
//! kept beside it, so an icon the person deleted stays deleted. Linux has a
//! desktop entry and an SVG in the person's data folder, Windows a shortcut in
//! their Start menu and an `.ico`. Nowhere else has such a thing, and says so.

use std::io;
use std::path::{Path, PathBuf};

/// One app's icon.
pub struct AppIcon<'a> {
    /// What the desktop knows the app by, and the name its file is kept under.
    pub id: &'a str,
    /// The id of the program these are apps of, in reverse-domain form.
    pub owner: &'a str,
    /// The program's own word for the app.
    pub section: &'a str,
    /// What the icon is called.
    pub name: &'a str,
    pub generic_name: &'a str,
    pub comment: &'a str,
    pub keywords: &'a [&'a str],
    pub program: &'a Path,
    pub args: &'a [&'a str],
    /// The picture, in the kind this system reads: SVG or ICO.
    pub icon: &'a [u8],
}

/// Whether `item` is among the person's applications.
pub fn added(item: &AppIcon) -> bool {
    platform::added(item)
}

/// Put `item` among the person's applications, or write it again.
pub fn add(item: &AppIcon) -> io::Result<()> {
    platform::add(item)
}

/// Take `item` out. One that is not there is already out.
pub fn remove(item: &AppIcon) -> io::Result<()> {
    platform::remove(item)
}

/// The program the icon on disk starts, whichever copy wrote it.
pub fn recorded_program(item: &AppIcon) -> Option<PathBuf> {
    platform::recorded_program(item)
}

/// Whether what is on disk is what [`add`] would write now.
pub fn current(item: &AppIcon) -> bool {
    platform::current(item)
}

mod text;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use self::windows as platform;
#[cfg(not(any(target_os = "linux", windows)))]
mod none;
#[cfg(not(any(target_os = "linux", windows)))]
use none as platform;
