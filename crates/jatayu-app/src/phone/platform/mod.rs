//! What this phone is, in the words the computer and the interface use, and
//! what to say when it cannot do something.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as words;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as words;

use jatayu_phone::Permission;

/// `"android"` or `"ios"`: the platform in the status, and the collector
/// this phone's usage is filed under in Screen time.
pub const NAME: &str = words::NAME;
/// The web view that draws this phone's pages.
pub const RENDERER: &str = words::RENDERER;
/// The Health connector a source bound to this phone is.
pub const CONNECTOR: &str = words::CONNECTOR;
/// What reading app usage needs on this phone.
pub const USAGE_PERMISSION: Permission = words::USAGE_PERMISSION;
pub const USAGE_UNAVAILABLE: &str = words::USAGE_UNAVAILABLE;
pub const USAGE_NOT_ALLOWED: &str = words::USAGE_NOT_ALLOWED;
pub const GUARD_UNAVAILABLE: &str = words::GUARD_UNAVAILABLE;
pub const HEALTH_UNAVAILABLE: &str = words::HEALTH_UNAVAILABLE;
pub const HEALTH_NOT_ALLOWED: &str = words::HEALTH_NOT_ALLOWED;
/// Whether Health can be read by a pass behind the app.
pub const HEALTH_BEHIND: bool = words::HEALTH_BEHIND;
/// Why no calendar can be read, for the sync's last error and a refusal.
pub const CALENDARS_NOT_ALLOWED: &str = words::CALENDARS_NOT_ALLOWED;
pub const CONTACTS_NOT_ALLOWED: &str = words::CONTACTS_NOT_ALLOWED;
/// The computer's Jatayu is older than limits, so it hands over none, and
/// the guard keeps the ones it was last given.
pub const NO_LIMITS: &str = "The computer’s Jatayu is too old to hand over Screen time’s \
     limits; the guard keeps the ones it has. Update Jatayu there";
/// The source this phone sent to was deleted on the computer (or bound to
/// another device there), so sending stopped.
pub const HEALTH_SOURCE_GONE: &str = "This phone’s Health source was deleted on the \
     computer, so it stopped sending. Turn Health on again to send to a new one";
/// The source this phone sends to is paused on the computer, so nothing
/// is read or sent until it is resumed there.
pub const HEALTH_PAUSED: &str =
    "Paused on the computer: resume it in Health → Sources to send again";
/// The same two, on a phone that keeps its own vault.
pub const HEALTH_SOURCE_GONE_HERE: &str = "This phone’s Health source was deleted, so \
     Jatayu stopped reading. Connect it again to start over";
pub const HEALTH_PAUSED_HERE: &str = "Paused: resume it in Health → Sources to read again";
