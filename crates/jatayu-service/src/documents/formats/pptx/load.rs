//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::Loaded;

use crate::documents::formats::ParseError;

/// A PowerPoint file read back into its slides and the pictures on them.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("PowerPoint files cannot be changed yet.".into()))
}
