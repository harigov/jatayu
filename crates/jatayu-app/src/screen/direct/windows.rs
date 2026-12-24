//! Windows' words. It asks nobody before the screen is pictured.

use enigo::Key;

pub(super) const NO_HAND: &str = "Windows did not let Jatayu use the mouse and keyboard.";
pub(super) const NO_EYES: &str = "Windows did not let Jatayu see the screen.";

pub(super) fn may_see() -> bool {
    true
}

pub(super) fn extra_key(name: &str) -> Option<Key> {
    (name == "insert").then_some(Key::Insert)
}
