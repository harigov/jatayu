//! The account signed in to this computer.
//!
//! Setup fills in the person's name from it, so that nobody types what the
//! computer already knows. It is only ever a suggestion: an account is often
//! named for the machine or left at what the installer wrote, and those are
//! answered with `None`.

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
mod clean;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use unix as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod none;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
use none as platform;

/// The full name of the person whose account this is, as the account has it.
/// `None` when it has none worth showing, and on a system that is not asked: a
/// phone does not tell an app its owner's name. May wait on a directory server
/// or a domain controller, so it is not for a thread that must not block.
pub fn full_name() -> Option<String> {
    platform::full_name()
}
