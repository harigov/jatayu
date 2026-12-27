//! An entry in `$XDG_CONFIG_HOME/autostart`, which every desktop reads.

use std::io;
use std::path::{Path, PathBuf};

use super::{LoginItem, text};

pub(super) fn enabled(item: &LoginItem) -> bool {
    config_dir().is_some_and(|dir| enabled_in(&dir, item))
}

pub(super) fn set(item: &LoginItem, on: bool) -> io::Result<()> {
    let dir = config_dir()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there is no home folder"))?;
    set_in(&dir, item, on)
}

pub(super) fn recorded_program(item: &LoginItem) -> Option<PathBuf> {
    recorded_in(&config_dir()?, item)
}

fn config_dir() -> Option<PathBuf> {
    let set = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    set.filter(|dir| dir.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))
}

fn entry(config: &Path, item: &LoginItem) -> PathBuf {
    config.join("autostart").join(format!("{}.desktop", item.id))
}

fn enabled_in(config: &Path, item: &LoginItem) -> bool {
    std::fs::read_to_string(entry(config, item)).is_ok_and(|read| text::entry_is_on(&read))
}

fn set_in(config: &Path, item: &LoginItem, on: bool) -> io::Result<()> {
    let path = entry(config, item);
    if on {
        std::fs::create_dir_all(config.join("autostart"))?;
        return std::fs::write(path, text::desktop_entry(item));
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn recorded_in(config: &Path, item: &LoginItem) -> Option<PathBuf> {
    let read = std::fs::read_to_string(entry(config, item)).ok()?;
    text::entry_program(&read).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_written_read_back_and_taken_away() {
        let dir = tempfile::tempdir().unwrap();
        let item = LoginItem {
            id: "app.jatayu.Jatayu",
            name: "Jatayu",
            program: Path::new("/usr/bin/jatayu-app"),
            args: &["--hidden"],
        };
        assert!(!enabled_in(dir.path(), &item));
        set_in(dir.path(), &item, true).unwrap();
        assert!(enabled_in(dir.path(), &item));
        assert_eq!(recorded_in(dir.path(), &item), Some("/usr/bin/jatayu-app".into()));
        set_in(dir.path(), &item, false).unwrap();
        set_in(dir.path(), &item, false).unwrap();
        assert!(!enabled_in(dir.path(), &item));
    }
}
