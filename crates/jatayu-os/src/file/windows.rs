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

/// The `Zone.Identifier` stream beside the file's contents, where zone 3 is
/// the internet.
pub fn mark_from_internet(path: &Path) -> io::Result<()> {
    // Writing a stream moves the file's modified time, which is one of the
    // things a folder of files is compared by, so it is put back.
    let modified = std::fs::metadata(path)?.modified()?;
    let mut stream = path.as_os_str().to_os_string();
    stream.push(":Zone.Identifier");
    std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n")?;
    OpenOptions::new().write(true).open(path)?.set_modified(modified)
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
