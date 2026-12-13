//! What a phone's windows may do.

/// A phone has none of those windows: its one window is the interface.
pub(super) const NARROW_WINDOWS: &[(&str, &[&str])] = &[];

/// The phone's one window.
pub(super) fn is_own_window(label: &str) -> bool {
    label == crate::mobile::MAIN
}
