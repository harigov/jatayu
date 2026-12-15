//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::{Loaded, Pictures, TextDoc};

use crate::documents::formats::markdown::Block;
use crate::documents::formats::{ParseError, WriteError};

/// `doc`, whose Markdown is `blocks`, as a whole web page: styled, with its
/// pictures in it, and nothing in it that runs or fetches.
pub fn write(doc: &TextDoc, blocks: &[Block], pictures: &Pictures) -> Result<String, WriteError> {
    let _ = (doc, blocks, pictures);
    Err(WriteError("web pages cannot be written yet.".into()))
}

/// A page of HTML the model designed, made safe to keep and to print: see
/// the plan. `title` fills an empty `<title>`.
pub fn sanitize(html: &str, title: &str, pictures: &Pictures) -> Result<String, WriteError> {
    let _ = (html, title, pictures);
    Err(WriteError("web pages cannot be written yet.".into()))
}

/// A web page read back as the HTML it is changed as.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("web pages cannot be changed yet.".into()))
}

/// Whether writing this page again through [`sanitize`] loses nothing.
pub fn made_here(bytes: &[u8]) -> bool {
    let _ = bytes;
    false
}
