//! A system where an app cannot have an icon of its own: see
//! `jatayu_os::appicon`.

use super::Place;

pub(super) const PLACE: Option<Place> = None;

pub(super) fn icon(_section: &str) -> Option<&'static [u8]> {
    None
}
