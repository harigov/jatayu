//! Putting a downloaded release where this copy of the app is.
//!
//! The file has already been checked against the signed manifest. What
//! happens next depends on how the app got here:
//!
//! | | while the app runs | once it has closed |
//! |---|---|---|
//! | `.deb`, `.rpm` | the package manager, after asking for the administrator's password | started again |
//! | AppImage | the file is replaced in one rename | started again |
//! | macOS | the new app is unpacked beside the old one and the two change places | opened again |
//! | Windows | nothing: a running program cannot be replaced | the installer, which starts the app again |
//!
//! So everywhere but Windows a refusal -- a password not given, a folder that
//! cannot be written -- leaves the app open and as it was.

use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::process::Stdio;

use super::manifest::Kind;

/// What is left to do when the app has closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finish {
    /// Start the app at this path (a Mac's is the `.app`).
    #[cfg_attr(windows, allow(dead_code))]
    Start(PathBuf),
    /// Run this installer.
    #[cfg_attr(not(windows), allow(dead_code))]
    Install(Kind, PathBuf),
}

fn lost(e: std::io::Error) -> String {
    format!("Jatayu could not tell where it is installed: {e}")
}

/// The AppImage `program` is running from: the one the environment names, if
/// `program` is in the folder it is mounted at. Another AppImage that started
/// this one unpacked leaves its own name there, and must not be replaced.
#[cfg(target_os = "linux")]
fn appimage_of(
    program: &Path,
    appimage: Option<&std::ffi::OsStr>,
    appdir: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let mounted = Path::new(appdir?);
    let mounted = mounted.canonicalize().unwrap_or_else(|_| mounted.to_path_buf());
    program.starts_with(mounted).then(|| appimage.map(PathBuf::from)).flatten()
}

/// Where this copy of the app is, in the sense its kind replaces it.
pub fn place(kind: Kind, env: &tauri::Env) -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    if kind == Kind::AppImage {
        let program = std::env::current_exe().map_err(lost)?;
        return appimage_of(&program, env.appimage.as_deref(), env.appdir.as_deref())
            .ok_or_else(|| "This AppImage was unpacked, so it cannot replace itself.".to_string());
    }
    #[cfg(not(target_os = "linux"))]
    let _ = env;
    // Not `tauri::process::current_binary`, which believes `APPIMAGE` even
    // when it was another program's, inherited from a terminal or an editor.
    let program = std::env::current_exe().map_err(lost)?;
    if kind == Kind::App {
        return bundle_of(&program);
    }
    Ok(program)
}

/// The `.app` a Mac's program is in, if it is one that can be replaced.
fn bundle_of(program: &Path) -> Result<PathBuf, String> {
    let bundle = program
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or("This copy of Jatayu is not in an app, so it cannot replace itself.")?;
    // macOS runs a downloaded app that was never moved from a read-only
    // copy somewhere else, and the disk image is read-only itself.
    if bundle.components().any(|c| c.as_os_str() == "AppTranslocation")
        || bundle.starts_with("/Volumes")
    {
        return Err("Move Jatayu to the Applications folder and open it from there, \
                    then update."
            .into());
    }
    Ok(bundle.to_path_buf())
}

/// Do what can be done while the app runs, and say what is left. Blocking,
/// and for a package as long as the person takes over the password.
pub fn now(kind: Kind, file: &Path, place: &Path) -> Result<Finish, String> {
    // Windows' installers find the old copy themselves.
    #[cfg(windows)]
    let _ = place;
    match kind {
        #[cfg(target_os = "linux")]
        Kind::Deb | Kind::Rpm => package(kind, file)?,
        #[cfg(unix)]
        Kind::AppImage => replace_file(file, place)?,
        #[cfg(target_os = "macos")]
        Kind::App => mac::replace(file, place)?,
        #[cfg(windows)]
        Kind::Msi | Kind::Nsis => return Ok(Finish::Install(kind, file.to_path_buf())),
        #[allow(unreachable_patterns)]
        _ => return Err("This kind of installer is not for this system.".into()),
    }
    #[allow(unreachable_code)]
    Ok(Finish::Start(place.to_path_buf()))
}

/// The program and arguments that install a package as the administrator.
///
/// `apt-get` rather than `dpkg`, which leaves the package broken when a new
/// version needs a library the old one did not. Both are told that going to a
/// "lower" version is meant: to them `1.0.0` comes before `1.0.0-alpha.9`.
/// `rpm` checks what is missing before it touches anything. It is told not to
/// ask for a signature in the package, since the packages carry none: the
/// file was checked against the signed manifest.
#[cfg(target_os = "linux")]
fn package_command(kind: Kind, file: &Path) -> Vec<std::ffi::OsString> {
    let mut line: Vec<std::ffi::OsString> = match kind {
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

#[cfg(target_os = "linux")]
fn package(kind: Kind, file: &Path) -> Result<(), String> {
    // A file rather than a pipe. Should the app be closed meanwhile, a package
    // manager writing to a pipe nobody reads stops half-way through.
    let said = file.with_extension("log");
    let log = std::fs::File::create(&said)
        .map_err(|e| format!("The new version could not be installed: {e}"))?;
    let status = Command::new("pkexec")
        .args(package_command(kind, file))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .status()
        .map_err(|e| {
            tracing::warn!(error = %e, "pkexec did not start");
            "This desktop has no way to ask for the administrator's password. \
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
#[cfg(target_os = "linux")]
fn package_refusal(code: Option<i32>, said: &str) -> String {
    match code {
        Some(126) => "The password was not given, so nothing was changed.".into(),
        Some(127) => "The administrator's password could not be asked for. Download the new \
                      version and install it yourself."
            .into(),
        _ => match said.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
            Some(line) => format!("The system did not install the new version: {line}"),
            None => "The system did not install the new version.".into(),
        },
    }
}

/// Put `file` where `place` is, in one step: a copy beside it first, so there
/// is never half a program there.
#[cfg(unix)]
fn replace_file(file: &Path, place: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    // The file itself, not a link somebody made to it.
    let place = place.canonicalize().map_err(|e| format!("{}: {e}", place.display()))?;
    let folder = place.parent().ok_or("Jatayu is not in a folder.")?;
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
        format!("{} could not be replaced: {e}", place.display())
    })
}

/// Waits for the process `$1` to go, for twenty seconds at most, then becomes
/// the rest of its arguments. Starting the new copy while the old one is
/// still closing would have it turned away as a second launch, or find the
/// vault still locked by the first.
#[cfg(unix)]
const AFTER: &str = "pid=$1; shift; n=0; \
     while kill -0 \"$pid\" 2>/dev/null && [ $n -lt 100 ]; do sleep 0.2; n=$((n+1)); done; \
     exec \"$@\"";

#[cfg(unix)]
fn after_exit(old: u32, program: &[&std::ffi::OsStr]) -> Command {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", AFTER, "jatayu-update"])
        .arg(old.to_string())
        .args(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Out of this process's group, so that what ends one spares the other.
        .process_group(0);
    #[cfg(target_os = "linux")]
    // SAFETY: one system call between fork and exec, which allocates nothing.
    unsafe {
        command.pre_exec(|| {
            // Nothing this app had open goes with it. An AppImage's runtime
            // leaves every process a pipe, and keeps the old file mounted --
            // and so on the disk -- until the last of them has closed it.
            // A kernel too old for this only leaves it there until the next
            // time the app is closed.
            libc::syscall(libc::SYS_close_range, 3, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC);
            Ok(())
        });
    }
    command
}

/// Do what was left until the app had closed. Called as the process ends, so
/// there is nobody to tell of a failure but the log.
pub fn finish(finish: &Finish) {
    let started = match finish {
        #[cfg(target_os = "macos")]
        Finish::Start(app) => {
            after_exit(std::process::id(), &["/usr/bin/open".as_ref(), app.as_os_str()]).spawn()
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        Finish::Start(program) => {
            let mut command = after_exit(std::process::id(), &[program.as_os_str()]);
            // An AppImage's own folders are gone once it has closed, and the
            // new one sets its own. What was set for this app is kept: some
            // graphics drivers show nothing without a `WEBKIT_*` switch.
            if std::env::var_os("APPIMAGE").is_some() {
                crate::desk::clean_environment(&mut command);
                for (name, value) in std::env::vars_os() {
                    let text = name.to_string_lossy();
                    if text.starts_with("JATAYU_") || text.starts_with("WEBKIT_") {
                        command.env(name, value);
                    }
                }
            }
            command.spawn()
        }
        #[cfg(not(unix))]
        Finish::Start(program) => Command::new(program).spawn(),
        Finish::Install(kind, file) => {
            let (program, arguments) = windows_command(*kind, file);
            Command::new(program).args(arguments).spawn()
        }
    };
    if let Err(e) = started {
        tracing::error!(error = %e, ?finish, "the update could not be finished");
        // Windows' installer did not start: the app that was here still is.
        if matches!(finish, Finish::Install(..))
            && let Ok(program) = std::env::current_exe()
        {
            let _ = Command::new(program).spawn();
        }
    }
}

/// How Tauri's two Windows installers are asked to update and start the app
/// again: showing how far they have got, and asking nothing.
fn windows_command(kind: Kind, file: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    if kind == Kind::Msi {
        let root = std::env::var_os("SYSTEMROOT").unwrap_or_else(|| r"C:\Windows".into());
        let program = PathBuf::from(root).join("System32").join("msiexec.exe");
        let arguments = vec![
            "/i".into(),
            file.into(),
            "/passive".into(),
            "/promptrestart".into(),
            "AUTOLAUNCHAPP=True".into(),
        ];
        return (program, arguments);
    }
    (file.to_path_buf(), vec!["/P".into(), "/UPDATE".into(), "/R".into()])
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::ffi::{CString, c_char, c_int, c_uint};
    use std::os::unix::ffi::OsStrExt;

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
    pub fn replace(archive: &Path, place: &Path) -> Result<(), String> {
        let folder = place.parent().ok_or("Jatayu is not in a folder.")?;
        let beside = folder.join(format!(".jatayu-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&beside);
        std::fs::create_dir(&beside).map_err(|e| {
            format!(
                "Jatayu cannot change what is in {}: {e}. Download the new version and put it \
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
        run(
            "/usr/bin/tar",
            &["-xzf".as_ref(), archive.as_os_str(), "-C".as_ref(), beside.as_os_str()],
        )
        .map_err(|why| format!("The new version could not be unpacked: {why}"))?;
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
        let failed = |e: std::io::Error| format!("{} could not be replaced: {e}", place.display());
        std::fs::rename(place, &old).map_err(failed)?;
        std::fs::rename(new, place).map_err(|e| {
            let _ = std::fs::rename(&old, place);
            failed(e)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_app_is_found_from_its_program() {
        let found = bundle_of(Path::new("/Applications/Jatayu.app/Contents/MacOS/jatayu-app"));
        assert_eq!(found.unwrap(), Path::new("/Applications/Jatayu.app"));
        for elsewhere in [
            "/private/var/folders/x/T/AppTranslocation/1-2/d/Jatayu.app/Contents/MacOS/jatayu-app",
            "/Volumes/Jatayu/Jatayu.app/Contents/MacOS/jatayu-app",
        ] {
            assert!(bundle_of(Path::new(elsewhere)).unwrap_err().contains("Applications"));
        }
        assert!(bundle_of(Path::new("/usr/local/bin/jatayu-app")).is_err());
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
    #[test]
    fn the_new_copy_waits_for_the_old_one_to_close() {
        let dir = tempfile::tempdir().unwrap();
        let done = dir.path().join("done");
        // This process does not end, so what is waited for is another.
        let mut old = Command::new("sleep").arg("0.7").spawn().unwrap();
        let mut new = Command::new("/bin/sh")
            .args(["-c", AFTER, "jatayu-update", &old.id().to_string(), "touch"])
            .arg(&done)
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert!(!done.exists(), "it did not wait");
        old.wait().unwrap();
        assert!(new.wait().unwrap().success());
        assert!(done.exists());
    }

    #[cfg(target_os = "linux")]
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
        let mut new = after_exit(old.id(), &["/bin/sh".as_ref(), "-c".as_ref(), script.as_ref()]);
        assert!(new.spawn().unwrap().wait().unwrap().success());
        let seen = std::fs::read_to_string(seen).unwrap();
        assert!(seen.contains("/dev/null"), "{seen}");
        assert!(!seen.contains("held"), "{seen}");
    }

    #[cfg(target_os = "linux")]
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

    #[cfg(target_os = "linux")]
    #[test]
    fn a_refused_package_says_why() {
        assert!(package_refusal(Some(126), "").contains("password was not given"));
        assert!(package_refusal(Some(127), "").contains("could not be asked for"));
        let said = "Reading package lists...\nE: Unable to correct problems\n\n";
        assert!(package_refusal(Some(100), said).ends_with("E: Unable to correct problems"));
    }

    #[test]
    fn windows_installers_are_told_to_start_the_app_again() {
        let file = Path::new("Jatayu.exe");
        let (program, arguments) = windows_command(Kind::Nsis, file);
        assert_eq!(program, file);
        assert!(arguments.contains(&"/R".into()));
        let (program, arguments) = windows_command(Kind::Msi, Path::new("Jatayu.msi"));
        assert!(program.ends_with("msiexec.exe"));
        assert!(arguments.contains(&"AUTOLAUNCHAPP=True".into()));
    }
}
