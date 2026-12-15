//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

use jatayu_core::authoring::{Deck, Loaded, Pictures};

use crate::documents::formats::{ParseError, WriteError};

/// `deck` as an OpenDocument presentation (`.odp`).
pub fn write(deck: &Deck, pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    let _ = (deck, pictures);
    Err(WriteError("OpenDocument presentations cannot be written yet.".into()))
}

/// An OpenDocument presentation read back into its slides and pictures.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let _ = bytes;
    Err(ParseError("OpenDocument presentations cannot be changed yet.".into()))
}
