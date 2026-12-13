//! Finding a Chrome or Chromium on this computer, and starting a private,
//! headless copy of it.
//!
//! The browser is the person's own installation, not one this application
//! ships or downloads: a browser is several hundred megabytes that need
//! security updates every few weeks, and the one already installed gets
//! them. What this application controls is how it is started:
//!
//! - **A throwaway profile.** A fresh `--user-data-dir` in a temporary
//!   directory, made private to this user and deleted when the session
//!   ends. Nothing of the person's own browsing -- cookies, saved logins,
//!   history -- is anywhere the assistant's browser can reach, so a page
//!   that talks it into clicking "buy" or "delete account" finds nobody
//!   signed in.
//! - **No way out but the proxy.** `--proxy-server` points at
//!   [`super::proxy`], `<-loopback>` takes away Chrome's own exception for
//!   `localhost`, and WebRTC may not open a socket of its own. See that
//!   module for why.
//! - **No debugging port.** The browser is driven over a pipe
//!   (`--remote-debugging-pipe`) on file descriptors 3 and 4, which only
//!   this process holds; see [`super::cdp`].
//! - **Nothing that would reach the person.** No permission prompts, no
//!   notifications, no new windows (pop-ups are blocked outright), no
//!   extensions, no sync, no background networking of Chrome's own, and a
//!   basic password store so that it never asks the system keyring.
//! - **Gone when this process is.** On Linux the browser is told to die
//!   with its parent, and on every platform the session kills it on drop.
//!
//! Unix only, for now: the pipe is two inherited file descriptors, and
//! Windows passes handles in a different way this does not implement yet.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod none;
#[cfg(not(unix))]
use none as platform;

// `launch` and `launch_in` start a browser, or say why they cannot;
// `supported` is whether they ever can; `installed` looks for one to start.
pub use platform::{launch, launch_in, supported};

/// The environment variable that names a browser to use instead of looking.
pub const BROWSER_ENV: &str = "JATAYU_BROWSER";

/// The size of the page the browser draws, in CSS pixels. Fixed, so a
/// screenshot's pixel is a page's pixel -- what a model that points at
/// coordinates needs -- and a page lays out the same way every time.
pub const VIEWPORT: (u32, u32) = (1280, 800);

/// The browser to drive, if this computer has one.
///
/// One that was found is remembered for as long as it is still there; not
/// finding one is not, so a browser installed while the app is open -- what
/// the assistant tells somebody to do when there is none -- is found the next
/// time anything asks.
pub fn executable() -> Option<PathBuf> {
    static FOUND: Mutex<Option<PathBuf>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap();
    if found.as_ref().is_none_or(|p| !p.is_file()) {
        *found = find();
    }
    found.clone()
}

fn find() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os(BROWSER_ENV).map(PathBuf::from) {
        return named.is_file().then_some(named);
    }
    platform::installed()
}

/// The command-line switches every session starts with. See the module doc
/// for what each group is for.
pub fn switches(profile: &Path, proxy: std::net::SocketAddr, headless_shell: bool) -> Vec<String> {
    let (width, height) = VIEWPORT;
    let mut out = vec![
        "--remote-debugging-pipe".to_string(),
        format!("--user-data-dir={}", profile.display()),
        if headless_shell { "--headless".into() } else { "--headless=new".into() },
        format!("--window-size={width},{height}"),
        // No way out but the proxy.
        format!("--proxy-server=http://{proxy}"),
        "--proxy-bypass-list=<-loopback>".into(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
        "--disable-quic".into(),
        // Nothing that would reach the person, or phone home.
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--deny-permission-prompts".into(),
        "--disable-notifications".into(),
        "--block-new-web-contents".into(),
        "--disable-extensions".into(),
        "--disable-component-extensions-with-background-pages".into(),
        "--disable-background-networking".into(),
        "--disable-component-update".into(),
        "--disable-sync".into(),
        "--disable-default-apps".into(),
        "--disable-breakpad".into(),
        "--no-pings".into(),
        "--mute-audio".into(),
        "--password-store=basic".into(),
        "--use-mock-keychain".into(),
        "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,\
         InterestFeedContentSuggestions,DialMediaRouteProvider,BackForwardCache"
            .into(),
    ];
    // Never `--no-sandbox`: the sandbox is what keeps a page's exploit of the
    // renderer from being the server's own. Chrome will not start as root
    // with it on, so [`launch_here`] refuses to start at all as root.
    out.push("about:blank".into());
    out
}

/// A browser that has been started: the process, its profile directory, and
/// the two ends of its pipe.
pub struct Launched {
    pub child: std::process::Child,
    pub profile: PathBuf,
    pub reader: std::io::PipeReader,
    pub writer: std::io::PipeWriter,
}

/// End a browser [`launch`] started: every process in its group at once,
/// so no helper outlives it to write into the profile while it is removed,
/// and then the profile.
pub fn end(child: &mut std::process::Child, profile: &Path) {
    jatayu_os::process::end_group(child);
    let _ = child.wait();
    for _ in 0..5 {
        match std::fs::remove_dir_all(profile) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            _ => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_session_is_proxied_private_and_driven_over_a_pipe() {
        let proxy: std::net::SocketAddr = "127.0.0.1:41000".parse().unwrap();
        let switches = switches(Path::new("/tmp/p"), proxy, false);
        for expected in [
            "--remote-debugging-pipe",
            "--user-data-dir=/tmp/p",
            "--proxy-server=http://127.0.0.1:41000",
            "--proxy-bypass-list=<-loopback>",
            "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
            "--block-new-web-contents",
            "--deny-permission-prompts",
            "--password-store=basic",
        ] {
            assert!(switches.iter().any(|s| s == expected), "missing {expected}");
        }
        assert!(!switches.iter().any(|s| s.starts_with("--remote-debugging-port")));
        assert_eq!(switches.last().map(String::as_str), Some("about:blank"));
    }
}
