//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::Workbook;

use crate::documents::formats::WriteError;

/// `book` as an Excel workbook.
pub fn write(book: &Workbook) -> Result<Vec<u8>, WriteError> {
    let _ = book;
    Err(WriteError("Excel files cannot be written yet.".into()))
}
