//! Windows: a shortcut in the Start menu, with an ICO.

use super::Place;

pub(super) const PLACE: Option<Place> = Some(Place::StartMenu);

/// The picture of the app called `section`, in the kind this system reads.
pub(super) fn icon(section: &str) -> Option<&'static [u8]> {
    let bytes: &'static [u8] = match section {
        "notes" => include_bytes!("../../icons/apps/notes.ico"),
        "todo" => include_bytes!("../../icons/apps/todo.ico"),
        "calendar" => include_bytes!("../../icons/apps/calendar.ico"),
        "library" => include_bytes!("../../icons/apps/library.ico"),
        "mail" => include_bytes!("../../icons/apps/mail.ico"),
        "feed" => include_bytes!("../../icons/apps/feed.ico"),
        "money" => include_bytes!("../../icons/apps/money.ico"),
        "screentime" => include_bytes!("../../icons/apps/screentime.ico"),
        "files" => include_bytes!("../../icons/apps/files.ico"),
        "health" => include_bytes!("../../icons/apps/health.ico"),
        "practice" => include_bytes!("../../icons/apps/practice.ico"),
        "journal" => include_bytes!("../../icons/apps/journal.ico"),
        _ => return None,
    };
    Some(bytes)
}
