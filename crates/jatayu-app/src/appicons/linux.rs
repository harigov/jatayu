//! Linux: an entry among the applications, with an SVG.

use super::Place;

pub(super) const PLACE: Option<Place> = Some(Place::Applications);

/// The picture of the app called `section`, in the kind this system reads.
pub(super) fn icon(section: &str) -> Option<&'static [u8]> {
    let bytes: &'static [u8] = match section {
        "notes" => include_bytes!("../../icons/apps/notes.svg"),
        "todo" => include_bytes!("../../icons/apps/todo.svg"),
        "calendar" => include_bytes!("../../icons/apps/calendar.svg"),
        "library" => include_bytes!("../../icons/apps/library.svg"),
        "mail" => include_bytes!("../../icons/apps/mail.svg"),
        "feed" => include_bytes!("../../icons/apps/feed.svg"),
        "money" => include_bytes!("../../icons/apps/money.svg"),
        "screentime" => include_bytes!("../../icons/apps/screentime.svg"),
        "files" => include_bytes!("../../icons/apps/files.svg"),
        "health" => include_bytes!("../../icons/apps/health.svg"),
        "practice" => include_bytes!("../../icons/apps/practice.svg"),
        "journal" => include_bytes!("../../icons/apps/journal.svg"),
        _ => return None,
    };
    Some(bytes)
}
