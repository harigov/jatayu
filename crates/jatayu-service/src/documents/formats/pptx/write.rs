//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::{Deck, Pictures};

use crate::documents::formats::WriteError;

/// `deck` as a PowerPoint file.
pub fn write(deck: &Deck, pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    let _ = (deck, pictures);
    Err(WriteError("PowerPoint files cannot be written yet.".into()))
}
