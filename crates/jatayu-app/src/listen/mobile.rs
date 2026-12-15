//! Listening on a phone: the speaker is the phone's own, and a conversation or
//! a dictation is all there is to share it with. Nothing is recorded there.

use jatayu_service::error::CommandResult;

use super::{claim, end};
use crate::state::AppState;

/// Take the one listening slot for a new session, ending whatever was in it,
/// or say why it cannot be had: a conversation or a dictation. Returns the new
/// session's id.
pub(super) fn reserve(state: &AppState, window: &str) -> CommandResult<u64> {
    let (id, old) = claim(state.listen(), state.voice(), state.dictation(), window)?;
    if let Some(old) = old {
        end(old);
    }
    Ok(id)
}
