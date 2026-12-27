//! A Mac's words, its two permissions, and no keys of its own.

use enigo::Key;

pub(super) const NO_HAND: &str = "Jatayu may not use the mouse and keyboard yet. They can allow it in System \
                       Settings, under Privacy & Security, Accessibility.";

pub(super) const NO_EYES: &str = "Jatayu couldn’t see the screen. They can allow it in System Settings, \
                       under Privacy & Security, Screen Recording.";

/// Whether the screen may be pictured, asking the first time.
pub(super) fn may_see() -> bool {
    jatayu_os::screen_recording::allowed() || jatayu_os::screen_recording::request()
}

/// A Mac has no Insert key, and nothing that answers to one.
pub(super) fn extra_key(_name: &str) -> Option<Key> {
    None
}
