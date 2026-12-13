//! What this device calls itself in another computer's list of paired devices.
//!
//! One file per system that answers differently: the phone's own maker and
//! model on Android, the kind of device on an iPhone, the name in Sharing
//! settings on a Mac, and the host name on every other desktop.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(desktop)]
mod host;
#[cfg(all(desktop, not(target_os = "macos")))]
use host as platform;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;

/// What to call this machine in the other one's device list.
///
/// Blocking: on a Mac it starts `scutil` and waits for it, and Android asks
/// `getprop`. Called off the async workers.
pub(crate) fn device_name() -> String {
    platform::device_name()
}
