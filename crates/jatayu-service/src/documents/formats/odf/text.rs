//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::{Loaded, Pictures, TextDoc};

use crate::documents::formats::markdown::Block;
use crate::documents::formats::{ParseError, WriteError};

/// `doc`, whose Markdown is `blocks`, as an OpenDocument text (`.odt`).
pub fn write(doc: &TextDoc, blocks: &[Block], pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    let _ = (doc, blocks, pictures);
    Err(WriteError("OpenDocument texts cannot be written yet.".into()))
}

/// An OpenDocument text read back into Markdown and the pictures in it.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("OpenDocument texts cannot be changed yet.".into()))
}
