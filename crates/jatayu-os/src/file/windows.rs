//! Files where they have an access list rather than a mode.

use std::fs::{DirBuilder, Metadata, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub const CASE_INSENSITIVE: bool = true;

pub const WINDOWS_NAMES: bool = true;

pub fn owner_only(options: &mut OpenOptions) -> &mut OpenOptions {
    options
}

pub fn owner_only_dirs(builder: &mut DirBuilder) -> &mut DirBuilder {
    builder
}

pub fn restrict(_path: &Path) -> io::Result<()> {
    Ok(())
}

pub fn mode(_meta: &Metadata) -> Option<u32> {
    None
}

pub fn is_executable(path: &Path) -> bool {
    path.is_file()
}

pub fn make_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

pub fn identity(_meta: &Metadata) -> u64 {
    0
}

pub fn refuses_character(c: char) -> bool {
    super::WINDOWS_REFUSES.contains(&c)
}

pub fn refuses_name(name: &str) -> Option<&'static str> {
    super::windows_refuses(name)
}

pub fn user_cache(dir: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    dir("LOCALAPPDATA")
}
