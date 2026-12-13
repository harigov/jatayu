//! The phone's own side of this plugin, and which phone it is: the Kotlin
//! library on Android, the Swift package on iOS, nothing on a computer.
//!
//! Each system's file has the same three: `Native`, which a command is sent
//! to; `register`, which makes one as the plugin starts; and [`THIS`].

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as platform;
#[cfg(not(mobile))]
mod none;
#[cfg(not(mobile))]
use none as platform;
// How either phone is asked, which Tauri makes the same for both.
#[cfg(mobile)]
mod plugin;

pub use platform::{Native, register};

use crate::Platform;

/// Which phone this is, or `None` on a computer: for a command one phone has
/// and the other answers for itself.
pub const THIS: Option<Platform> = platform::THIS;
