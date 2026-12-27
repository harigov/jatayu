//! Android's words.

use jatayu_phone::Permission;

pub const NAME: &str = "android";
pub const RENDERER: &str = "android-webview";
pub const CONNECTOR: &str = "healthConnect";
/// Health Connect wants a permission of its own to be read from behind, which
/// Jatayu does not ask for.
pub const HEALTH_BEHIND: bool = false;
pub const CALENDARS_NOT_ALLOWED: &str = "Jatayu isn’t allowed to read this phone’s calendars. \
     Allow it in the phone’s Settings, under Apps, Jatayu, Permissions";
pub const USAGE_PERMISSION: Permission = Permission::UsageAccess;
pub const USAGE_UNAVAILABLE: &str = "This phone can’t share its app usage";
pub const USAGE_NOT_ALLOWED: &str =
    "Usage access is off for Jatayu. Turn it on in the phone’s settings";
pub const GUARD_UNAVAILABLE: &str = "This phone can’t run the focus guard";
pub const HEALTH_UNAVAILABLE: &str = "Health Connect isn’t available on this phone";
pub const HEALTH_NOT_ALLOWED: &str =
    "Jatayu isn’t allowed to read Health Connect’s data. Allow it in Health Connect";

pub const CONTACTS_NOT_ALLOWED: &str = "Jatayu isn’t allowed to read this phone’s contacts. \
     Allow it in the phone’s Settings, under Apps, Jatayu, Permissions";
