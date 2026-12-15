//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::Loaded;

use crate::documents::formats::ParseError;

/// Comma- or tab-separated values read back as a workbook of one sheet.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("CSV files cannot be changed yet.".into()))
}
