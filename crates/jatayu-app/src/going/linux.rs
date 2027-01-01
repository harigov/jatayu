//! Linux: the word Jatayu's own Shell extension answers to, on GNOME.

pub(super) fn word() -> Option<String> {
    crate::screentime::gnome_token()
}
