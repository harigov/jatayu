//! What a system makes an audio engine do besides open devices.
//!
//! An iPhone records only in a category its app has chosen, and holds it for
//! as long as an engine runs (`ios`); with it active, a background mode
//! keeps the app going with the screen off. An Android phone does that with
//! a foreground service it asks its native side for, while any engine runs
//! (`android`). Every other system has nothing to hold (`none`). The same
//! [`Hold`] with the same `take`, and the same `install` to run once as the
//! app starts, either way, so the engine reads the same on all.
//!
//! An iPhone's session is shared with the phone's own audio player
//! (`phone::player`), which says through `player_holds_session` whether it is
//! using it.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as platform;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod none;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use none as platform;

pub use platform::{Hold, RESTS, ZEROS_MEAN_TAKEN};
// The phone's shell calls these, one as it starts and one as its player does;
// a desktop has neither.
#[cfg(mobile)]
pub use platform::{install, player_holds_session, session_in_use};
