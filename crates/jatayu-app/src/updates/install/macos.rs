//! macOS: the new app is unpacked beside the old one and the two change
//! places.

use std::ffi::{CString, OsString, c_char, c_int, c_uint};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::bundle::bundle_of;
use super::{Finish, Kind, lost, unix};

pub(super) fn place(kind: Kind, _env: &tauri::Env) -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(lost)?;
    if kind == Kind::App {
        return bundle_of(&program);
    }
    Ok(program)
}

pub(super) fn program_to_start() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

pub(super) fn now(kind: Kind, file: &Path, place: &Path) -> Result<Finish, String> {
    match kind {
        Kind::App => replace(file, place)?,
        _ => return Err("This kind of installer isn’t for this system.".into()),
    }
    Ok(Finish::run("/usr/bin/open", vec![OsString::from(place)]))
}

pub(super) fn finish(finish: &Finish) {
    if let Err(e) = unix::after_this_exits(finish).spawn() {
        tracing::error!(error = %e, ?finish, "the update could not be finished");
    }
}

// In libSystem. `RENAME_SWAP` has two paths change places at once.
unsafe extern "C" {
    fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
}
const RENAME_SWAP: c_uint = 0x2;

fn swap(a: &Path, b: &Path) -> std::io::Result<()> {
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both are valid C strings for the length of the call.
    if unsafe { renamex_np(a.as_ptr(), b.as_ptr(), RENAME_SWAP) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn run(program: &str, arguments: &[&std::ffi::OsStr]) -> Result<(), String> {
    let output = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
}

/// Unpack the new app into a folder beside `place`, check it is whole, and
/// have the two change places. The old one goes with the folder.
fn replace(archive: &Path, place: &Path) -> Result<(), String> {
    let folder = place.parent().ok_or("Jatayu isn’t in a folder.")?;
    let beside = folder.join(format!(".jatayu-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&beside);
    std::fs::create_dir(&beside).map_err(|e| {
        format!(
            "Jatayu can’t change what is in {}: {e}. Download the new version and put it \
             there yourself.",
            folder.display()
        )
    })?;
    let replaced = unpack(archive, &beside).and_then(|new| exchange(&new, place, &beside));
    // Unless the old app is still in there, which `exchange` says by
    // failing to put it back.
    if place.exists() {
        let _ = std::fs::remove_dir_all(&beside);
    }
    replaced
}

fn unpack(archive: &Path, beside: &Path) -> Result<PathBuf, String> {
    run("/usr/bin/tar", &["-xzf".as_ref(), archive.as_os_str(), "-C".as_ref(), beside.as_os_str()])
        .map_err(|why| format!("The new version couldn’t be unpacked: {why}"))?;
    let new = std::fs::read_dir(beside)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|path| path.extension().is_some_and(|e| e == "app"))
        .ok_or("The download had no app in it.")?;
    run(
        "/usr/bin/codesign",
        &["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref(), new.as_os_str()],
    )
    .map_err(|why| format!("The new version is damaged: {why}"))?;
    Ok(new)
}

fn exchange(new: &Path, place: &Path, beside: &Path) -> Result<(), String> {
    if swap(new, place).is_ok() {
        return Ok(());
    }
    // A disk that cannot swap: the old one aside, the new one in, and the
    // old one back if that fails.
    let old = beside.join("previous.app");
    let failed = |e: std::io::Error| format!("{} couldn’t be replaced: {e}", place.display());
    std::fs::rename(place, &old).map_err(failed)?;
    std::fs::rename(new, place).map_err(|e| {
        let _ = std::fs::rename(&old, place);
        failed(e)
    })
}
