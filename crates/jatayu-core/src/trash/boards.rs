//! The payload for a custom card. Capture and restore live in
//! `crate::vault::trash::boards`. A field added here later needs
//! `#[serde(default)]`, so an entry saved before it still reads back.

use serde::{Deserialize, Serialize};

/// A card of somebody's own. The pages it was on are not kept: they are
/// arranged by hand, and by the time it is put back they may have been
/// arranged again. It comes back to Your own, to be placed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedCustomCard {
    pub card: crate::board::custom::CustomCard,
}
