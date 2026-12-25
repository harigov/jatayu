//! Starting a browser on Windows, where the two ends of the pipe are
//! inherited handles named on the command line
//! (`--remote-debugging-io-pipes`) rather than descriptors 3 and 4.
//!
//! There is nothing here to end a browser this process left behind by
//! crashing: Chrome quits by itself when its pipe closes, which it does when
//! this process is gone.

use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use jatayu_os::process::inheritable;

use super::{Kind, Launched, new_profile, switches};

/// A window on Windows is on the screen, so what is clicked and typed in is
/// Chrome's headless mode.
pub const DRIVEN: Kind = Kind::Headless;
/// A page that is only read needs no window.
pub const READ: Kind = Kind::Windowless;

/// Where Windows keeps its browsers: for everybody, or for this person only.
/// Edge comes with Windows, so there is nearly always one.
pub fn installed() -> Option<PathBuf> {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)", "LocalAppData"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    [
        r"Google\Chrome\Application\chrome.exe",
        r"Chromium\Application\chrome.exe",
        r"Microsoft\Edge\Application\msedge.exe",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ]
    .iter()
    .flat_map(|browser| roots.iter().map(move |root| root.join(browser)))
    .find(|path| path.is_file())
}

/// Whether a variable of this process's environment reaches the browser: what
/// Windows itself and a program's own folders need, and nothing that begins
/// `JATAYU_`. A variable's name is the same in any case here.
fn env_allowed(name: &str) -> bool {
    const EXACT: &[&str] = &[
        "ALLUSERSPROFILE",
        "APPDATA",
        "COMSPEC",
        "HOMEDRIVE",
        "HOMEPATH",
        "LOCALAPPDATA",
        "NUMBER_OF_PROCESSORS",
        "OS",
        "PATH",
        "PATHEXT",
        "PROCESSOR_ARCHITECTURE",
        "PROGRAMDATA",
        "PROGRAMFILES",
        "PROGRAMFILES(X86)",
        "PROGRAMW6432",
        "SYSTEMDRIVE",
        "SYSTEMROOT",
        "TEMP",
        "TMP",
        "USERDOMAIN",
        "USERNAME",
        "USERPROFILE",
        "WINDIR",
    ];
    EXACT.contains(&name.to_ascii_uppercase().as_str())
}

/// See [`super::launch_in`].
pub fn launch_in(
    executable: &Path,
    proxy: std::net::SocketAddr,
    scratch: Option<PathBuf>,
    kind: Kind,
) -> Result<Launched, String> {
    let profile = new_profile(&scratch.unwrap_or_else(std::env::temp_dir))?;
    start(executable, proxy, &profile, kind).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&profile);
    })
}

fn start(
    executable: &Path,
    proxy: std::net::SocketAddr,
    profile: &Path,
    kind: Kind,
) -> Result<Launched, String> {
    // Ours to read what the browser writes, and the browser's to read what
    // we write.
    let (reader, browser_writes) = std::io::pipe().map_err(|e| e.to_string())?;
    let (browser_reads, writer) = std::io::pipe().map_err(|e| e.to_string())?;

    let mut command = Command::new(executable);
    // Nothing of this process's environment but what a browser needs to run:
    // no key or token may be readable by a page that gets into the renderer.
    command.env_clear();
    command.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(env_allowed)));
    command
        .arg(format!(
            "--remote-debugging-io-pipes={},{}",
            browser_reads.as_raw_handle() as usize,
            browser_writes.as_raw_handle() as usize
        ))
        .args(switches(profile, proxy, kind))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    // A handle marked inheritable goes to whatever is started while it is, so
    // it is marked for this one start and no longer, and no two browsers are
    // started at once: one holding the other's pipe would keep it from ever
    // closing.
    static STARTING: Mutex<()> = Mutex::new(());
    let child = {
        let _one = STARTING.lock().unwrap_or_else(|e| e.into_inner());
        let _reads = inheritable(&browser_reads).map_err(|e| e.to_string())?;
        let _writes = inheritable(&browser_writes).map_err(|e| e.to_string())?;
        command.spawn()
    }
    .map_err(|e| format!("could not start the browser at {}: {e}", executable.display()))?;
    // The browser's ends are its own now; ours are closed as they go out of
    // scope, so that the pipe ends when the browser does.
    Ok(Launched { child, kind, profile: profile.to_path_buf(), reader, writer })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_gets_what_windows_needs_and_no_secrets() {
        for name in ["SystemRoot", "Path", "ProgramFiles(x86)", "LocalAppData", "TEMP"] {
            assert!(env_allowed(name), "{name}");
        }
        for name in ["JATAYU_MASTER_KEY", "AWS_SECRET_ACCESS_KEY", "OPENAI_API_KEY"] {
            assert!(!env_allowed(name), "{name}");
        }
    }
}
