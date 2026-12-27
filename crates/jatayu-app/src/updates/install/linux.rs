//! Linux: a package through the administrator's password, or an AppImage
//! replaced where it is.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use super::{Finish, Kind, lost, unix};

/// The AppImage `program` is running from: the one the environment names, if
/// `program` is in the folder it is mounted at. Another AppImage that started
/// this one unpacked leaves its own name there, and must not be replaced.
fn appimage_of(
    program: &Path,
    appimage: Option<&OsStr>,
    appdir: Option<&OsStr>,
) -> Option<PathBuf> {
    let mounted = Path::new(appdir?);
    let mounted = mounted.canonicalize().unwrap_or_else(|_| mounted.to_path_buf());
    program.starts_with(mounted).then(|| appimage.map(PathBuf::from)).flatten()
}

pub(super) fn place(kind: Kind, env: &tauri::Env) -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(lost)?;
    if kind == Kind::AppImage {
        return appimage_of(&program, env.appimage.as_deref(), env.appdir.as_deref())
            .ok_or_else(|| "This AppImage was unpacked, so it can’t replace itself.".to_string());
    }
    // Not `tauri::process::current_binary`, which believes `APPIMAGE` even
    // when it was another program's, inherited from a terminal or an editor.
    Ok(program)
}

/// The AppImage file where this copy runs from one, since the folder it is
/// mounted at is gone after it closes; else the program itself.
pub(super) fn program_to_start() -> std::io::Result<PathBuf> {
    // Asked at startup (`login::refresh`) and remembered: once a package has
    // replaced the file under a running copy, the system calls it by a name
    // that does not exist.
    static STARTED: OnceLock<PathBuf> = OnceLock::new();
    let program = match STARTED.get() {
        Some(program) => program.clone(),
        None => {
            let program = std::env::current_exe()?;
            STARTED.get_or_init(|| program).clone()
        }
    };
    let appimage = std::env::var_os("APPIMAGE");
    let appdir = std::env::var_os("APPDIR");
    Ok(appimage_of(&program, appimage.as_deref(), appdir.as_deref()).unwrap_or(program))
}

pub(super) fn now(kind: Kind, file: &Path, place: &Path) -> Result<Finish, String> {
    match kind {
        Kind::Deb | Kind::Rpm => package(kind, file)?,
        Kind::AppImage => replace_file(file, place)?,
        _ => return Err("This kind of installer isn’t for this system.".into()),
    }
    Ok(Finish::run(place, Vec::new()))
}

pub(super) fn finish(finish: &Finish) {
    let mut command = unix::after_this_exits(finish);
    // An AppImage's own folders are gone once it has closed, and the
    // new one sets its own. What was set for this app is kept: some
    // graphics drivers show nothing without a `WEBKIT_*` switch.
    if std::env::var_os("APPIMAGE").is_some() {
        crate::desk::linux::clean(&mut command);
        for (name, value) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if text.starts_with("JATAYU_") || text.starts_with("WEBKIT_") {
                command.env(name, value);
            }
        }
    }
    if let Err(e) = command.spawn() {
        tracing::error!(error = %e, ?finish, "the update could not be finished");
    }
}

/// The program and arguments that install a package as the administrator.
///
/// `apt-get` rather than `dpkg`, which leaves the package broken when a new
/// version needs a library the old one did not. Both are told that going to a
/// "lower" version is meant: to them `1.0.0` comes before `1.0.0-alpha.9`.
/// `rpm` checks what is missing before it touches anything. It is told not to
/// ask for a signature in the package, since the packages carry none: the
/// file was checked against the signed manifest.
fn package_command(kind: Kind, file: &Path) -> Vec<OsString> {
    let mut line: Vec<OsString> = match kind {
        Kind::Rpm => ["/usr/bin/rpm", "--upgrade", "--oldpackage", "--nosignature"]
            .iter()
            .map(Into::into)
            .collect(),
        _ => [
            "/usr/bin/apt-get",
            "install",
            "--yes",
            "--allow-downgrades",
            "-o",
            "DPkg::Lock::Timeout=60",
        ]
        .iter()
        .map(Into::into)
        .collect(),
    };
    line.push(file.into());
    line
}

fn package(kind: Kind, file: &Path) -> Result<(), String> {
    // A file rather than a pipe. Should the app be closed meanwhile, a package
    // manager writing to a pipe nobody reads stops half-way through.
    let said = file.with_extension("log");
    let log = std::fs::File::create(&said)
        .map_err(|e| format!("The new version couldn’t be installed: {e}"))?;
    let status = Command::new("pkexec")
        .args(package_command(kind, file))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .status()
        .map_err(|e| {
            tracing::warn!(error = %e, "pkexec did not start");
            "This desktop has no way to ask for the administrator’s password. \
             Download the new version and install it yourself."
                .to_string()
        })?;
    if status.success() {
        return Ok(());
    }
    let said = std::fs::read(&said).unwrap_or_default();
    let said = String::from_utf8_lossy(&said);
    tracing::warn!(%status, stderr = %said, "the package was not installed");
    Err(package_refusal(status.code(), &said))
}

/// Why a package was not installed, in words. 126 and 127 are `pkexec`'s own.
fn package_refusal(code: Option<i32>, said: &str) -> String {
    match code {
        Some(126) => "The password wasn’t given, so nothing was changed.".into(),
        Some(127) => "The administrator’s password couldn’t be asked for. Download the new \
                      version and install it yourself."
            .into(),
        _ => match said.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
            Some(line) => format!("The system didn’t install the new version: {line}"),
            None => "The system didn’t install the new version.".into(),
        },
    }
}

/// Put `file` where `place` is, in one step: a copy beside it first, so there
/// is never half a program there.
fn replace_file(file: &Path, place: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    // The file itself, not a link somebody made to it.
    let place = place.canonicalize().map_err(|e| format!("{}: {e}", place.display()))?;
    let folder = place.parent().ok_or("Jatayu isn’t in a folder.")?;
    let beside = folder.join(format!(".jatayu-update-{}", std::process::id()));
    let put = || -> std::io::Result<()> {
        let mode = std::fs::metadata(&place)?.permissions().mode() | 0o755;
        std::fs::copy(file, &beside)?;
        let copy = std::fs::File::open(&beside)?;
        copy.set_permissions(std::fs::Permissions::from_mode(mode & 0o777))?;
        copy.sync_all()?;
        std::fs::rename(&beside, &place)
    };
    put().map_err(|e| {
        let _ = std::fs::remove_file(&beside);
        format!("{} couldn’t be replaced: {e}", place.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_whole_and_can_be_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (file, place) = (dir.path().join("new"), dir.path().join("Jatayu.AppImage"));
        let link = dir.path().join("link");
        std::fs::write(&file, "new").unwrap();
        std::fs::write(&place, "old").unwrap();
        std::fs::set_permissions(&place, std::fs::Permissions::from_mode(0o744)).unwrap();
        std::os::unix::fs::symlink(&place, &link).unwrap();

        replace_file(&file, &link).unwrap();

        assert_eq!(std::fs::read(&place).unwrap(), b"new");
        assert_eq!(std::fs::metadata(&place).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(link.is_symlink(), "the link still points at it");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3, "nothing left behind");
    }

    #[test]
    fn the_new_copy_is_handed_nothing_the_old_one_had_open() {
        use std::os::fd::AsRawFd;
        let dir = tempfile::tempdir().unwrap();
        let seen = dir.path().join("seen");
        // As an AppImage's runtime leaves its pipe: open across an exec.
        let held = std::fs::File::create(dir.path().join("held")).unwrap();
        // SAFETY: a descriptor this test owns.
        assert_eq!(unsafe { libc::fcntl(held.as_raw_fd(), libc::F_SETFD, 0) }, 0);
        let mut old = Command::new("true").spawn().unwrap();
        old.wait().unwrap();
        let script = format!("ls -l /proc/$$/fd > '{}'", seen.display());
        let mut new =
            unix::after_exit(old.id(), &["/bin/sh".as_ref(), "-c".as_ref(), script.as_ref()]);
        assert!(new.spawn().unwrap().wait().unwrap().success());
        let seen = std::fs::read_to_string(seen).unwrap();
        assert!(seen.contains("/dev/null"), "{seen}");
        assert!(!seen.contains("held"), "{seen}");
    }

    #[test]
    fn only_the_appimage_this_runs_from_is_replaced() {
        let program = Path::new("/tmp/.mount_JatayuX/usr/bin/jatayu-app");
        let file = Some("/home/me/Jatayu.AppImage".as_ref());
        assert_eq!(
            appimage_of(program, file, Some("/tmp/.mount_JatayuX".as_ref())),
            Some(PathBuf::from("/home/me/Jatayu.AppImage"))
        );
        let editor = Some("/home/me/Editor.AppImage".as_ref());
        assert_eq!(appimage_of(program, editor, Some("/tmp/.mount_EditorY".as_ref())), None);
        assert_eq!(appimage_of(program, editor, None), None);
        assert_eq!(appimage_of(program, None, Some("/tmp/.mount_JatayuX".as_ref())), None);
    }

    #[test]
    fn a_refused_package_says_why() {
        assert!(package_refusal(Some(126), "").contains("password wasn’t given"));
        assert!(package_refusal(Some(127), "").contains("couldn’t be asked for"));
        let said = "Reading package lists...\nE: Unable to correct problems\n\n";
        assert!(package_refusal(Some(100), said).ends_with("E: Unable to correct problems"));
    }
}
