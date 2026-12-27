//! Whether this process may see what is on the screen. Only macOS asks the
//! person first; without their yes a picture shows none of other programs'
//! windows, and their titles cannot be read.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(not(target_os = "macos"))]
use none as platform;

/// Whether it may, asking nobody.
pub fn allowed() -> bool {
    platform::allowed()
}

/// Ask for it. The system shows its question only the first time; the answer
/// is `true` when it is already given. A yes may not take effect until the
/// app is opened again.
pub fn request() -> bool {
    platform::request()
}
