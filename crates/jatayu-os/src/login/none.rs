//! A system with no such list to add to: a phone starts what it likes.

use std::io;
use std::path::PathBuf;

use super::LoginItem;

pub(super) fn enabled(_: &LoginItem) -> bool {
    false
}

pub(super) fn set(_: &LoginItem, _: bool) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "this system starts no apps at sign-in"))
}

pub(super) fn recorded_program(_: &LoginItem) -> Option<PathBuf> {
    None
}
