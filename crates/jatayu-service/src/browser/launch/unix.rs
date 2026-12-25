//! Starting a browser on a system with processes in groups and descriptors
//! to hand on: Linux, macOS, iOS, Android.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jatayu_os::process::{end_with_parent, in_own_group, is_root};

use super::{Kind, Launched, new_profile, switches};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as lookup;
#[cfg(not(target_os = "macos"))]
mod path;
#[cfg(not(target_os = "macos"))]
use path as lookup;

pub(super) use lookup::installed;
pub use lookup::{DRIVEN, READ};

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

/// See [`super::launch_in`].
///
/// On a thread kept for nothing else, for the life of the process. Linux's
/// "die with your parent" (`PR_SET_PDEATHSIG`) is about the parent *thread*,
/// not the process: a browser forked from one of tokio's blocking threads
/// would be killed the moment that thread retired, ten idle seconds later.
pub fn launch_in(
    executable: &Path,
    proxy: std::net::SocketAddr,
    scratch: Option<PathBuf>,
    kind: Kind,
) -> Result<Launched, String> {
    type Request = (
        PathBuf,
        std::net::SocketAddr,
        Option<PathBuf>,
        Kind,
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
                    for (executable, proxy, scratch, kind, answer) in rx {
                        let started = launch_here(&executable, proxy, scratch.as_deref(), kind);
                        let _ = answer.send(started);
                    }
                })
                .expect("a thread can be started");
            tx
        });
        sender
            .send((executable.to_path_buf(), proxy, scratch, kind, answer))
            .map_err(|_| "the browser launcher has stopped".to_string())?;
    }
    answered.recv().map_err(|_| "the browser launcher has stopped".to_string())?
}

fn launch_here(
    executable: &Path,
    proxy: std::net::SocketAddr,
    scratch: Option<&Path>,
    kind: Kind,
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
    let profile = new_profile(&profile_root(executable, scratch))?;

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

    let mut command = Command::new(executable);
    // Nothing of the server's environment but what a browser needs to run:
    // `JATAYU_*` and every key and token a deployment hands the server must
    // not be readable by a page that gets into the renderer.
    command.env_clear();
    command.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(env_allowed)));
    command
        .args(switches(&profile, proxy, kind))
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
    Ok(Launched { child, kind, profile, reader, writer })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing the deployment configured for the server reaches a page's
    /// browser.
    #[test]
    fn the_browser_gets_no_secrets() {
        assert!(env_allowed("PATH") && env_allowed("XDG_RUNTIME_DIR"));
        for name in
            ["JATAYU_MASTER_KEY", "JATAYU_BROWSER", "AWS_SECRET_ACCESS_KEY", "OPENAI_API_KEY"]
        {
            assert!(!env_allowed(name), "{name}");
        }
    }
}
