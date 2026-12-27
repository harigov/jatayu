//! The iPhone's words.

use jatayu_phone::Permission;

pub const NAME: &str = "ios";
pub const RENDERER: &str = "webkit";
pub const CONNECTOR: &str = "appleHealth";
/// HealthKit is readable while the phone is unlocked.
pub const HEALTH_BEHIND: bool = true;
pub const CALENDARS_NOT_ALLOWED: &str = "Jatayu isn’t allowed to read this iPhone’s \
     calendars. Allow it in the iPhone’s Settings, under Apps, Jatayu";
pub const USAGE_PERMISSION: Permission = Permission::FamilyControls;
pub const USAGE_UNAVAILABLE: &str = "Sharing app usage needs iOS 26.4 or later, and a \
     build of the app that may read Screen Time’s data";
pub const USAGE_NOT_ALLOWED: &str = "Screen Time hasn’t let Jatayu read app usage. \
     Allow it, with access to the data, when Jatayu asks";
pub const GUARD_UNAVAILABLE: &str =
    "The focus guard needs iOS 16 or later, and a build of the app with Screen Time";
pub const HEALTH_UNAVAILABLE: &str = "Health data isn’t available on this device";
pub const HEALTH_NOT_ALLOWED: &str = "Jatayu hasn’t asked Apple Health yet. Choose what it may read in Health, \
     under Sources";

pub const CONTACTS_NOT_ALLOWED: &str =
    "Jatayu isn’t allowed to read your contacts. Allow it in Settings, under Apps, Jatayu";
