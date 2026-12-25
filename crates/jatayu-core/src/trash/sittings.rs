//! The payload for a saved session. Capture and restore live in
//! `crate::vault::trash::sittings`. A field added here later needs
//! `#[serde(default)]`, so an entry saved before it still reads back.

use serde::{Deserialize, Serialize};

/// A saved session. A task that starts it keeps its id, and starts it again
/// once it is put back.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedSavedSession {
    pub saved: crate::sitting::SavedSession,
}
