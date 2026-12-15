//! Documents, where there are no Unix sockets for a worker: they are read in
//! this process, as they always were.

use crate::documents::formats::ParseError;
use jatayu_core::authoring::Loaded;
use jatayu_core::documents::{DocFormat, DocText};

pub fn enable_parse() -> bool {
    false
}

pub(crate) fn read(_format: DocFormat, _bytes: &[u8]) -> Option<Result<DocText, ParseError>> {
    None
}

pub(crate) fn load(_format: DocFormat, _bytes: &[u8]) -> Option<Result<Loaded, ParseError>> {
    None
}

pub(crate) fn made_here(_format: DocFormat, _bytes: &[u8]) -> Option<bool> {
    None
}
