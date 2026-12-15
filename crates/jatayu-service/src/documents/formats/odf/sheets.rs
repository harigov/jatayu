//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::{Loaded, Workbook};

use crate::documents::formats::{ParseError, WriteError};

/// `book` as an OpenDocument spreadsheet (`.ods`).
pub fn write(book: &Workbook) -> Result<Vec<u8>, WriteError> {
    let _ = book;
    Err(WriteError("OpenDocument spreadsheets cannot be written yet.".into()))
}

/// An OpenDocument spreadsheet read back into its sheets of cells.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("OpenDocument spreadsheets cannot be changed yet.".into()))
}
