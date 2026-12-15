//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::{Pictures, TextDoc};

use crate::documents::formats::WriteError;
use crate::documents::formats::markdown::Block;

/// `doc`, whose Markdown is `blocks`, as a Word file.
pub fn write(doc: &TextDoc, blocks: &[Block], pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    let _ = (doc, blocks, pictures);
    Err(WriteError("Word files cannot be written yet.".into()))
}
