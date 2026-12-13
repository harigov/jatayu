//! Starting a browser on a system with processes in groups and descriptors
//! to hand on: Linux, macOS, iOS, Android.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jatayu_os::process::{end_with_parent, in_own_group, is_root, is_running};

use super::{Launched, switches};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as lookup;
#[cfg(not(target_os = "macos"))]
mod path;
#[cfg(not(target_os = "macos"))]
use path as lookup;

pub(super) use lookup::installed;

fn is_snap(path: &Path) -> bool {
    path.starts_with("/snap/")
}

/// Where a session's throwaway profile goes. A snap's browser cannot see the
/// system's temporary directory -- it has a private one of its own -- so its
/// profile goes where the snap can write.
///
/// On a server holding several people, `scratch` is the person's own scratch
/// directory (memory-backed, owner-only, wiped at lock): what the browser
/// writes -- cookies, a page's contents -- is theirs, and must not reach a
/// disk the administrator can read. It wins over the snap's place; a snap
/// browser that cannot write there fails to start, which is the safe way to
/// fail.
fn profile_root(executable: &Path, scratch: Option<&Path>) -> PathBuf {
    if let Some(scratch) = scratch {
        return scratch.to_path_buf();
    }
    if is_snap(executable)
        && let Some(home) = std::env::var_os("HOME")
    {
        let name = executable.file_name().and_then(|n| n.to_str()).unwrap_or("chromium");
        return PathBuf::from(home).join("snap").join(name).join("common");
    }
    std::env::temp_dir()
}

/// The prefix every profile directory's name starts with, so a sweep can
/// find ones a crash left behind.
const PROFILE_PREFIX: &str = "jatayu-browser-";

/// Whether a variable of the server's environment reaches the browser.
///
/// The same short list the inference workers get (`infer::spawn`'s), plus
/// the display and fonts a browser reads. Nothing that begins `JATAYU_`.
fn env_allowed(name: &str) -> bool {
    const EXACT: &[&str] = &[
        "HOME",
        "PATH",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "TMPDIR",
        "LD_LIBRARY_PATH",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "RUST_LOG",
    ];
    const PREFIXES: &[&str] = &["XDG_", "VK_", "MESA_", "FONTCONFIG_"];
    EXACT.contains(&name) || PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Start `executable` headless, with a fresh profile, behind `proxy`.
///
/// On a thread kept for nothing else, for the life of the process. Linux's
/// "die with your parent" (`PR_SET_PDEATHSIG`) is about the parent *thread*,
/// not the process: a browser forked from one of tokio's blocking threads
/// would be killed the moment that thread retired, ten idle seconds later.
pub fn launch(executable: &Path, proxy: std::net::SocketAddr) -> Result<Launched, String> {
    launch_in(executable, proxy, None)
}

/// [`launch`], with the profile made inside `scratch` -- a person's own
/// scratch directory (`Service::layout`'s `scratch`) on a server holding
/// several people -- instead of the temporary directory. `None` is exactly
/// [`launch`].
pub fn launch_in(
    executable: &Path,
    proxy: std::net::SocketAddr,
    scratch: Option<PathBuf>,
) -> Result<Launched, String> {
    type Request = (
        PathBuf,
        std::net::SocketAddr,
        Option<PathBuf>,
        std::sync::mpsc::Sender<Result<Launched, String>>,
    );
    static LAUNCHER: Mutex<Option<std::sync::mpsc::Sender<Request>>> = Mutex::new(None);
    let (answer, answered) = std::sync::mpsc::channel();
    {
        let mut launcher = LAUNCHER.lock().unwrap();
        let sender = launcher.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel::<Request>();
            std::thread::Builder::new()
                .name("browser-launcher".into())
                .spawn(move || {
                    for (executable, proxy, scratch, answer) in rx {
                        let _ = answer.send(launch_here(&executable, proxy, scratch.as_deref()));
                    }
                })
                .expect("a thread can be started");
            tx
        });
        sender
            .send((executable.to_path_buf(), proxy, scratch, answer))
            .map_err(|_| "the browser launcher has stopped".to_string())?;
    }
    answered.recv().map_err(|_| "the browser launcher has stopped".to_string())?
}

fn launch_here(
    executable: &Path,
    proxy: std::net::SocketAddr,
    scratch: Option<&Path>,
) -> Result<Launched, String> {
    use std::os::fd::{AsRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    // A browser run as root cannot keep its sandbox, and one without it hands
    // a page's exploit the whole server. Better no browser than that one.
    if is_root() {
        return Err("the assistant's browser will not start as root, because Chrome \
                    cannot run its sandbox there; run the server as a normal user"
            .into());
    }
    let root = profile_root(executable, scratch);
    sweep(&root);
    let profile = root.join(format!(
        "{PROFILE_PREFIX}{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    jatayu_os::file::owner_only_dirs(std::fs::DirBuilder::new().recursive(true))
        .create(&profile)
        .map_err(|e| format!("could not make the browser's profile: {e}"))?;

    // Ours to read what the browser writes, and the browser's to read what
    // we write.
    let (reader, browser_writes) = std::io::pipe().map_err(|e| e.to_string())?;
    let (browser_reads, writer) = std::io::pipe().map_err(|e| e.to_string())?;
    // Moved clear of 3 and 4 first, so the `dup2`s below cannot overwrite
    // one end with the other. Close-on-exec, like every descriptor this
    // process opens: only the two `dup2` copies reach the browser.
    let lift = |fd: OwnedFd| -> Result<OwnedFd, String> {
        // SAFETY: `fcntl(F_DUPFD_CLOEXEC)` on a descriptor we own returns a
        // new descriptor, also ours, or -1.
        let raw = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 10) };
        if raw < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: `raw` was just returned by the kernel and nothing else
        // owns it.
        Ok(unsafe { <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(raw) })
    };
    let browser_reads = lift(browser_reads.into())?;
    let browser_writes = lift(browser_writes.into())?;
    let (child_in, child_out) = (browser_reads.as_raw_fd(), browser_writes.as_raw_fd());

    let headless_shell =
        executable.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains("headless"));
    let mut command = Command::new(executable);
    // Nothing of the server's environment but what a browser needs to run:
    // `JATAYU_*` and every key and token a deployment hands the server must
    // not be readable by a page that gets into the renderer.
    command.env_clear();
    command.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(env_allowed)));
    command
        .args(switches(&profile, proxy, headless_shell))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // A process group of its own, so that the browser and every helper it
    // starts -- renderers, the GPU process -- can be ended together. See
    // `end`.
    in_own_group(&mut command);
    // SAFETY: only async-signal-safe calls between fork and exec: `dup2`.
    unsafe {
        command.pre_exec(move || {
            if libc::dup2(child_in, 3) < 0 || libc::dup2(child_out, 4) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    // Last, so that it is the launcher thread's end that ends the browser,
    // and a launcher that has gone by then fails the start.
    end_with_parent(&mut command);
    let child = command.spawn().map_err(|e| {
        let _ = std::fs::remove_dir_all(&profile);
        format!("could not start the browser at {}: {e}", executable.display())
    })?;
    // The browser's ends are its own now; ours are closed so that the pipe
    // ends when the browser does.
    drop(browser_reads);
    drop(browser_writes);
    Ok(Launched { child, profile, reader, writer })
}

pub fn supported() -> bool {
    true
}

/// Remove profiles left behind by a process that has gone -- one that
/// crashed, or quit with a browser open -- and any of ours older than a day.
/// A profile's name carries the id of the process that made it.
fn sweep(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(rest) = name.to_str().and_then(|n| n.strip_prefix(PROFILE_PREFIX)) else {
            continue;
        };
        let owner = rest.split('-').next().and_then(|pid| pid.parse::<u32>().ok());
        let orphaned =
            owner.is_some_and(|pid| pid != std::process::id() && is_running(pid) == Some(false));
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > day);
        if orphaned || old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_whose_process_has_gone_is_swept_and_a_live_ones_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let ours = root.path().join(format!("{PROFILE_PREFIX}{}-a", std::process::id()));
        // No process has this id: Linux's pid_max is far below it.
        let gone = root.path().join(format!("{PROFILE_PREFIX}{}-b", i32::MAX - 1));
        let other = root.path().join("someone-elses");
        for dir in [&ours, &gone, &other] {
            std::fs::create_dir(dir).unwrap();
        }
        sweep(root.path());
        assert!(ours.exists());
        assert!(!gone.exists());
        assert!(other.exists());
    }

    /// Nothing the deployment configured for the server reaches a page's
    /// browser, and no session ever turns the sandbox off.
    #[test]
    fn the_browser_gets_no_secrets_and_keeps_its_sandbox() {
        assert!(env_allowed("PATH") && env_allowed("XDG_RUNTIME_DIR"));
        for name in
            ["JATAYU_MASTER_KEY", "JATAYU_BROWSER", "AWS_SECRET_ACCESS_KEY", "OPENAI_API_KEY"]
        {
            assert!(!env_allowed(name), "{name}");
        }
        let proxy: std::net::SocketAddr = "127.0.0.1:41000".parse().unwrap();
        assert!(!switches(Path::new("/tmp/p"), proxy, false).iter().any(|s| s == "--no-sandbox"));
    }
}
