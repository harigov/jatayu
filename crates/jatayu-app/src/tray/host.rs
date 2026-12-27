//! Whether this desktop has anywhere to show a tray icon.
//!
//! Building the icon succeeds on a Linux desktop that will never draw it, so
//! the desktop is asked. Windows and macOS always have the place.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::{present, watch};
#[cfg(not(target_os = "linux"))]
mod other;
#[cfg(not(target_os = "linux"))]
pub(crate) use other::{present, watch};
