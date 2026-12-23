//! Where a system keeps fonts that fontdb does not look: it looks in no
//! folder at all on Android, and in Linux's on an iPhone, and there text in a
//! drawing came out as nothing.

// Each system's file supplies `load_more`.
#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as platform;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod other;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use other as platform;

pub(super) use platform::load_more;
