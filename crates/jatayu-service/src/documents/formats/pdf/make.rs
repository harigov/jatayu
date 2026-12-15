//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::{Loaded, Pictures, Source};

use crate::documents::formats::{ParseError, WriteError};

/// `source` -- a text document or a deck -- printed as a PDF, with the
/// source kept inside it so that it can be changed later.
pub async fn write(source: &Source, pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    let _ = (source, pictures);
    Err(WriteError("PDFs cannot be written yet.".into()))
}

/// A PDF this app made, read back into the source kept inside it.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("PDFs cannot be changed yet.".into()))
}

/// Whether a PDF holds the source this app keeps in the PDFs it makes.
pub fn made_here(bytes: &[u8]) -> bool {
    let _ = bytes;
    false
}
