//! Linux asks GLib what a file is, by its name and first bytes.

use std::path::Path;

use super::content_type::content_type_runs;

pub(super) fn guessed_to_run(name: &str, head: &[u8]) -> bool {
    let (kind, _) = gtk::gio::content_type_guess(Some(Path::new(name)), head);
    content_type_runs(&kind)
}
