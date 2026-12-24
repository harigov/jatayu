//! A Mac's words, its two permissions, and no keys of its own.

use enigo::Key;

pub(super) const NO_HAND: &str = "Jatayu may not use the mouse and keyboard yet. They can allow it in System \
                       Settings, under Privacy & Security, Accessibility.";

pub(super) const NO_EYES: &str = "Jatayu could not see the screen. They can allow it in System Settings, \
                       under Privacy & Security, Screen Recording.";

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// Whether the screen may be pictured, asking the first time.
pub(super) fn may_see() -> bool {
    // SAFETY: two functions of CoreGraphics (10.15) that take nothing and
    // answer a `bool`, callable from any thread.
    unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() }
}

/// A Mac has no Insert key, and nothing that answers to one.
pub(super) fn extra_key(_name: &str) -> Option<Key> {
    None
}
