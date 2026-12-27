//! Starting a program when the person signs in to this computer.
//!
//! The system's own list is the only record: nothing is kept beside it, so
//! what [`enabled`] says is what will happen. Linux has an autostart desktop
//! entry, a Mac a launch agent, Windows a value under the `Run` key. A phone
//! has no such thing, and says so.

use std::io;
use std::path::{Path, PathBuf};

/// A program to start at sign-in.
pub struct LoginItem<'a> {
    /// The name its file is kept under, in reverse-domain form.
    pub id: &'a str,
    /// What the system's own settings call it.
    pub name: &'a str,
    pub program: &'a Path,
    pub args: &'a [&'a str],
}

/// Whether the system will start `item` at the next sign-in.
pub fn enabled(item: &LoginItem) -> bool {
    platform::enabled(item)
}

/// Add `item` to what is started at sign-in, or take it off.
///
/// An error of kind [`io::ErrorKind::InvalidInput`] is a sentence for the
/// person, saying what to do first.
pub fn set(item: &LoginItem, on: bool) -> io::Result<()> {
    platform::set(item, on)
}

/// The program the system has on record for `item`, whichever copy wrote it.
pub fn recorded_program(item: &LoginItem) -> Option<PathBuf> {
    platform::recorded_program(item)
}

mod text;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod none;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
use none as platform;
