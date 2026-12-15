//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::Loaded;

use crate::documents::formats::ParseError;

/// A Word file read back into Markdown and the pictures in it.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("Word files cannot be changed yet.".into()))
}
