//! Bringing cards and cases in from a book or a file.

use jatayu_core::practice::PracticeOrigin;
use jatayu_core::{PracticeTopicId, Vault};
use jiff::Timestamp;
use serde::Serialize;

/// What an import brought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeImported {
    pub cards: u32,
    pub cases: u32,
}

pub fn text(
    _vault: &Vault,
    _topic: Option<PracticeTopicId>,
    _text: &str,
    _now: Timestamp,
) -> jatayu_core::Result<PracticeImported> {
    let _ = PracticeOrigin::Written;
    unimplemented!()
}
