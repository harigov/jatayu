//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::Loaded;

use crate::documents::formats::ParseError;

/// An Excel workbook read back into its sheets of cells.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("Excel files cannot be changed yet.".into()))
}
