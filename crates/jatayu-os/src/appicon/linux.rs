//! A desktop entry and an SVG in `$XDG_DATA_HOME`, which every desktop reads.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::{AppIcon, text};

/// Where entries are kept: the person's own data folder, and the system's.
struct Places {
    data: PathBuf,
    system: Vec<PathBuf>,
}

fn places() -> Option<Places> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let data = var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| var("HOME").map(|home| Path::new(&home).join(".local/share")))?;
    let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    // An AppImage puts its own folders on the list, and they are gone once it
    // closes: what is in them is not installed.
    let appimage = var("APPDIR").map(PathBuf::from);
    let system = std::env::split_paths(&system)
        .filter(|dir| dir.is_absolute() && *dir != data)
        .filter(|dir| appimage.as_ref().is_none_or(|own| !dir.starts_with(own)))
        .collect();
    Some(Places { data, system })
}

fn no_home() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "there is no home folder")
}

pub(super) fn added(item: &AppIcon) -> bool {
    places().is_some_and(|places| added_in(&places, item))
}

pub(super) fn add(item: &AppIcon) -> io::Result<()> {
    add_in(&places().ok_or_else(no_home)?, item)
}

pub(super) fn remove(item: &AppIcon) -> io::Result<()> {
    remove_in(&places().ok_or_else(no_home)?, item)
}

pub(super) fn recorded_program(item: &AppIcon) -> Option<PathBuf> {
    recorded_in(&places()?, item)
}

pub(super) fn current(item: &AppIcon) -> bool {
    places().is_some_and(|places| current_in(&places, item))
}

fn entry(data: &Path, id: &str) -> PathBuf {
    data.join("applications").join(format!("{id}.desktop"))
}

fn picture(data: &Path, id: &str) -> PathBuf {
    data.join("icons/hicolor/scalable/apps").join(format!("{id}.svg"))
}

fn added_in(places: &Places, item: &AppIcon) -> bool {
    std::fs::read_to_string(entry(&places.data, item.id))
        .is_ok_and(|read| text::is_app_entry(&read))
}

fn add_in(places: &Places, item: &AppIcon) -> io::Result<()> {
    let picture = picture(&places.data, item.id);
    // The picture first, so that the desktop never reads an entry without one.
    write(&picture, item.icon)?;
    write(&entry(&places.data, item.id), text::app_entry(item, &picture).as_bytes())?;
    settle_stand_in(places, item)
}

fn remove_in(places: &Places, item: &AppIcon) -> io::Result<()> {
    remove_if_there(&entry(&places.data, item.id))?;
    remove_if_there(&picture(&places.data, item.id))?;
    let own = entry(&places.data, item.owner);
    if !any_left(&places.data, item.owner) && is_stand_in(&own) {
        remove_if_there(&own)?;
    }
    Ok(())
}

fn recorded_in(places: &Places, item: &AppIcon) -> Option<PathBuf> {
    let read = std::fs::read_to_string(entry(&places.data, item.id)).ok()?;
    text::entry_program(&read).map(PathBuf::from)
}

fn current_in(places: &Places, item: &AppIcon) -> bool {
    let picture = picture(&places.data, item.id);
    let own = entry(&places.data, item.owner);
    let stand_in = if installed_elsewhere(places, item.owner) {
        !is_stand_in(&own)
    } else {
        std::fs::read_to_string(&own).is_ok_and(|read| read == text::stand_in(item.program))
    };
    stand_in
        && std::fs::read(&picture).is_ok_and(|read| read == item.icon)
        && std::fs::read_to_string(entry(&places.data, item.id))
            .is_ok_and(|read| read == text::app_entry(item, &picture))
}

fn is_stand_in(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|read| text::is_stand_in(&read))
}

/// Whether somebody else installed an entry under the program's own id.
fn installed_elsewhere(places: &Places, owner: &str) -> bool {
    let own = entry(&places.data, owner);
    (own.exists() && !is_stand_in(&own))
        || places.system.iter().any(|dir| entry(dir, owner).exists())
}

/// Write the hidden entry where there is none, and take ours away where there
/// is: in the person's folder it would hide the installed one.
fn settle_stand_in(places: &Places, item: &AppIcon) -> io::Result<()> {
    let own = entry(&places.data, item.owner);
    if !installed_elsewhere(places, item.owner) {
        return write(&own, text::stand_in(item.program).as_bytes());
    }
    if is_stand_in(&own) {
        return remove_if_there(&own);
    }
    Ok(())
}

/// Whether any app of `owner` still has an entry.
fn any_left(data: &Path, owner: &str) -> bool {
    let prefix = format!("{owner}.");
    let Ok(entries) = std::fs::read_dir(data.join("applications")) else { return false };
    entries.flatten().any(|found| {
        let name = found.file_name();
        let name = name.to_string_lossy();
        name.starts_with(&prefix)
            && name.ends_with(".desktop")
            && std::fs::read_to_string(found.path()).is_ok_and(|read| text::is_app_entry(&read))
    })
}

/// Write `bytes` to `path` in one step: a desktop watching the folder must not
/// read half a file.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file’s path"));
    };
    std::fs::create_dir_all(folder)?;
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let beside =
        folder.join(format!(".{}.{}-{count}.tmp", name.to_string_lossy(), std::process::id()));
    std::fs::write(&beside, bytes).and_then(|()| std::fs::rename(&beside, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&beside);
    })
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "app.jatayu.Jatayu";

    fn item<'a>(id: &'a str, section: &'a str, program: &'a str) -> AppIcon<'a> {
        AppIcon {
            id,
            owner: OWNER,
            section,
            name: "Jatayu Tasks",
            generic_name: "Tasks",
            comment: "What to do next.",
            keywords: &["Tasks"],
            program: Path::new(program),
            args: &["--app", "todo"],
            icon: b"<svg/>",
        }
    }

    fn places_in(dir: &Path) -> Places {
        Places { data: dir.join("home"), system: vec![dir.join("usr")] }
    }

    #[test]
    fn an_icon_is_written_read_back_and_taken_away() {
        let dir = tempfile::tempdir().unwrap();
        let places = places_in(dir.path());
        let tasks = item("app.jatayu.Jatayu.todo", "todo", "/usr/bin/jatayu-app");
        let notes = item("app.jatayu.Jatayu.notes", "notes", "/usr/bin/jatayu-app");
        let own = entry(&places.data, OWNER);

        assert!(!added_in(&places, &tasks));
        add_in(&places, &tasks).unwrap();
        add_in(&places, &notes).unwrap();
        assert!(added_in(&places, &tasks));
        assert!(current_in(&places, &tasks));
        assert_eq!(recorded_in(&places, &tasks), Some("/usr/bin/jatayu-app".into()));
        assert_eq!(std::fs::read(picture(&places.data, tasks.id)).unwrap(), b"<svg/>");
        assert!(is_stand_in(&own));

        remove_in(&places, &tasks).unwrap();
        remove_in(&places, &tasks).unwrap();
        assert!(!added_in(&places, &tasks));
        assert!(!picture(&places.data, tasks.id).exists());
        assert!(own.exists(), "the other app still needs it");
        remove_in(&places, &notes).unwrap();
        assert!(!own.exists());
        let left = std::fs::read_dir(places.data.join("applications")).unwrap().count();
        assert_eq!(left, 0, "nothing left behind");
    }

    #[test]
    fn a_moved_program_is_not_current_until_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let places = places_in(dir.path());
        add_in(&places, &item("app.jatayu.Jatayu.todo", "todo", "/old/jatayu")).unwrap();
        let moved = item("app.jatayu.Jatayu.todo", "todo", "/new/jatayu");
        assert!(!current_in(&places, &moved));
        assert_eq!(recorded_in(&places, &moved), Some("/old/jatayu".into()));
        add_in(&places, &moved).unwrap();
        assert!(current_in(&places, &moved));
        assert_eq!(recorded_in(&places, &moved), Some("/new/jatayu".into()));
    }

    #[test]
    fn an_installed_entry_is_never_hidden_by_ours() {
        let dir = tempfile::tempdir().unwrap();
        let places = places_in(dir.path());
        let tasks = item("app.jatayu.Jatayu.todo", "todo", "/usr/bin/jatayu-app");
        let own = entry(&places.data, OWNER);
        add_in(&places, &tasks).unwrap();
        assert!(own.exists());

        write(&entry(&places.system[0], OWNER), b"[Desktop Entry]\n").unwrap();
        assert!(!current_in(&places, &tasks));
        add_in(&places, &tasks).unwrap();
        assert!(!own.exists());
        assert!(current_in(&places, &tasks));

        // One the person has of their own stays as it is.
        write(&own, b"[Desktop Entry]\nName=Mine\n").unwrap();
        add_in(&places, &tasks).unwrap();
        remove_in(&places, &tasks).unwrap();
        assert_eq!(std::fs::read(&own).unwrap(), b"[Desktop Entry]\nName=Mine\n");
    }
}
