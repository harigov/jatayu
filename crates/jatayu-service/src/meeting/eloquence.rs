//! Scoring how well the owner put it in a meeting: the background half of
//! `jatayu_core::meeting::eloquence`.

use std::sync::Arc;

use jatayu_core::NoteId;

use crate::service::Service;

/// Score the meeting whose words are in note `note_id`, when scoring is
/// switched on and the meeting has none that still stands. In the background,
/// and best effort: a meeting's notes never wait for it, nor fail for it.
///
/// Called once the finished transcript is saved, and again when who said what
/// in it has changed.
pub(crate) fn score_later(svc: &Arc<Service>, note_id: NoteId) {
    let _ = (svc, note_id);
}
