//! Linux, where each desktop keeps its windows to itself in its own way.

mod gnome;
mod kde;
mod other;

use super::{Senses, Word};

pub(super) fn here() -> bool {
    is("gnome") || is("kde")
}

pub(super) fn senses(key: Word) -> Box<dyn Senses> {
    if is("gnome") {
        Box::new(gnome::Gnome::new(key))
    } else if is("kde") {
        Box::new(kde::Kde::new())
    } else {
        Box::new(other::Front::new())
    }
}

/// Whether this session is of the desktop `name`.
fn is(name: &str) -> bool {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    desktops.split(':').any(|desktop| desktop.trim() == name)
}
