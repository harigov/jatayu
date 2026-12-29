//! A system where a program cannot give one of its windows an icon of its own.

use std::io;
use std::path::PathBuf;

use super::AppIcon;

pub(super) fn added(_: &AppIcon) -> bool {
    false
}

pub(super) fn add(_: &AppIcon) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "this system has no icons for single apps"))
}

pub(super) fn remove(_: &AppIcon) -> io::Result<()> {
    Ok(())
}

pub(super) fn recorded_program(_: &AppIcon) -> Option<PathBuf> {
    None
}

pub(super) fn current(_: &AppIcon) -> bool {
    false
}
