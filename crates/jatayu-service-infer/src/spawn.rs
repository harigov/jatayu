//! Starting a worker process.
//!
//! The worker's end of a socket pair is its standard input, so there is no
//! file-descriptor juggling between fork and exec and nothing else for it to
//! inherit. Its standard output is nothing (C libraries print to it, and
//! frames never travel on it); its standard error is a pipe the supervisor
//! keeps the tail of, to say how the worker died.
//!
//! # A clean environment
//!
//! The worker is started with its environment cleared and a short allowlist
//! put back ([`env_allowed`]). It must not inherit `JATAYU_PASSWORD` (a
//! `clap` `env` of the command line) or any other `JATAYU_*` setting: a
//! worker that is handed no secret cannot leak one, and the graphics driver
//! needs only the names on the list.
//!
//! # Dying with the server
//!
//! On Linux the child is asked to be killed when its parent goes
//! (`PR_SET_PDEATHSIG`) and puts itself in a process group of its own so the
//! supervisor can kill it and whatever it started in one go. The signal is
//! sent when the *thread* that started the child ends, not the process, and a
//! thread of the runtime's blocking pool ends after ten idle seconds -- so
//! every worker is started from one thread that lives as long as the
//! [`Spawner`] does.

use super::{Config, Kind};
use jatayu_os::process::{end_with_parent, in_own_group};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::sync::mpsc;

/// The environment variable that tells a worker which [`Kind`] it is.
pub(crate) const KIND_VAR: &str = "JATAYU_INFER_KIND";

/// Whether a variable of the server's environment is passed to a worker.
///
/// Locale, search path and home; the standard runtime-directory and
/// graphics-driver families (`XDG_*`, `VK_*`, `MESA_*`); the loader's
/// library path; the logging switches. Nothing that begins `JATAYU_`.
pub(crate) fn env_allowed(name: &str) -> bool {
    const EXACT: &[&str] = &[
        "HOME",
        "PATH",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "TMPDIR",
        "LD_LIBRARY_PATH",
        "RUST_LOG",
        "RUST_BACKTRACE",
    ];
    const PREFIXES: &[&str] = &["XDG_", "VK_", "MESA_", "GGML_"];
    EXACT.contains(&name) || PREFIXES.iter().any(|p| name.starts_with(p))
}

/// A started worker.
pub(crate) struct Spawned {
    pub child: Child,
    /// The server's end of the socket.
    pub stream: UnixStream,
    pub stderr: Option<ChildStderr>,
}

/// Start `config.exe` as a worker of `kind`. Must run on a thread that lives
/// as long as the worker should (see the module doc): use [`Spawner::run`].
fn spawn(config: &Config, kind: Kind) -> io::Result<Spawned> {
    let (mine, theirs) = UnixStream::pair()?;
    let mut command = Command::new(&config.exe);
    command
        .args(&config.args)
        .env_clear()
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for (name, value) in std::env::vars_os() {
        if name.to_str().is_some_and(env_allowed) {
            command.env(name, value);
        }
    }
    command.env(KIND_VAR, kind.as_str());
    for (name, value) in &config.env {
        command.env(name, value);
    }

    // A process group of its own, so the supervisor can end all of it.
    in_own_group(&mut command);
    end_with_parent(&mut command);

    let mut child = command.spawn()?;
    let stderr = child.stderr.take();
    note_started(kind);
    Ok(Spawned { child, stream: mine, stderr })
}

/// Count a worker started, for [`super::workers_started`]. The parse
/// worker is not an engine and is not counted.
fn note_started(kind: Kind) {
    if kind == Kind::Parse {
        return;
    }
    super::STARTED.fetch_add(1, Ordering::Relaxed);
}

type Job = Box<dyn FnOnce() + Send>;

/// One long-lived thread that starts every worker of a pool, so that a
/// worker's parent thread outlives it. Dropped with the pool, which ends the
/// thread -- and, on Linux, every worker with it.
pub(crate) struct Spawner {
    jobs: Mutex<mpsc::Sender<Job>>,
}

impl Spawner {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let started = std::thread::Builder::new().name("infer-spawner".into()).spawn(move || {
            while let Ok(job) = rx.recv() {
                job();
            }
        });
        if let Err(e) = started {
            tracing::error!(error = %e, "could not start the thread that starts engine workers");
        }
        Self { jobs: Mutex::new(tx) }
    }

    /// Start a worker of `kind`, from the spawner's thread.
    pub fn start(&self, config: &Config, kind: Kind) -> io::Result<Spawned> {
        let (tx, rx) = mpsc::channel();
        let config = config.clone();
        let job: Job = Box::new(move || {
            let _ = tx.send(spawn(&config, kind));
        });
        self.jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(job)
            .map_err(|_| io::Error::other("the thread that starts workers has ended"))?;
        rx.recv().map_err(|_| io::Error::other("the thread that starts workers has ended"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parse lane is not an engine: it runs on personal installations
    /// too, so starting its worker is not counted against the rule that
    /// engines never start there (other tests in the process start one).
    #[test]
    fn the_parse_lane_is_not_counted_among_the_engines() {
        let before = super::super::workers_started();
        note_started(Kind::Parse);
        assert_eq!(super::super::workers_started(), before);
    }

    #[test]
    fn the_password_and_every_jatayu_setting_stay_behind() {
        for name in ["JATAYU_PASSWORD", "JATAYU_TOKEN", "JATAYU_INFER_FAKE", "JATAYU_ANYTHING"] {
            assert!(!env_allowed(name), "{name}");
        }
        for name in ["AWS_SECRET_ACCESS_KEY", "OPENAI_API_KEY", "SSH_AUTH_SOCK", "DISPLAY"] {
            assert!(!env_allowed(name), "{name}");
        }
    }

    #[test]
    fn what_the_driver_and_the_loader_need_is_passed() {
        for name in [
            "HOME",
            "PATH",
            "LANG",
            "LD_LIBRARY_PATH",
            "VK_ICD_FILENAMES",
            "VK_DRIVER_FILES",
            "MESA_SHADER_CACHE_DIR",
            "XDG_RUNTIME_DIR",
            "XDG_DATA_HOME",
            "RUST_LOG",
        ] {
            assert!(env_allowed(name), "{name}");
        }
    }

    #[test]
    fn a_prefix_is_not_a_substring() {
        assert!(!env_allowed("MY_VK_THING"));
        assert!(!env_allowed("NOT_XDG_HOME"));
        assert!(!env_allowed("HOMEPAGE"));
    }
}
