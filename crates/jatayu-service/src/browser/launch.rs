//! Finding a Chrome or Chromium on this computer, and starting a private copy
//! of it that nobody sees.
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
//!   (`--remote-debugging-pipe`) which only this process holds; see
//!   [`super::cdp`]. How its two ends are handed over is the one thing each
//!   system does its own way: file descriptors 3 and 4 on Unix, inherited
//!   handles named on the command line on Windows.
//! - **Nothing that would reach the person.** No permission prompts, no
//!   notifications, no new windows (pop-ups are blocked outright), no
//!   extensions, no sync, no background networking of Chrome's own, and a
//!   basic password store so that it never asks the system keyring.
//! - **No other program.** A page may go to another page and nowhere else: a
//!   `mailto:` it sends itself to would open the person's mail program, with
//!   the page's words in it ([`set_up`]).
//! - **Gone when this process is.** On Linux the browser is told to die
//!   with its parent, everywhere it ends by itself when its pipe closes, and
//!   the session kills it on drop.
//!
//! # Three ways of not being seen
//!
//! See [`Kind`]. Chrome's headless mode is a browser of its own kind, and many
//! sites turn it away unread. An ordinary browser is let in more often -- not
//! because it hides anything: it says it is Chrome because it is, and that it
//! is being driven, as headless does (`navigator.webdriver`). So where an
//! ordinary one can be run without anything on the person's screen, it is.
//! See `docs/plans/pages-that-refuse.md`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

// `DRIVEN` is what the assistant clicks and types in on this system, and
// `READ` what a page is only read in.
pub use platform::{DRIVEN, READ};

/// The environment variable that names a browser to use instead of looking.
pub const BROWSER_ENV: &str = "JATAYU_BROWSER";

/// The size of the page the browser draws, in CSS pixels. Fixed, so a
/// screenshot's pixel is a page's pixel -- what a model that points at
/// coordinates needs -- and a page lays out the same way every time.
pub const VIEWPORT: (u32, u32) = (1280, 800);

/// How a browser is kept out of sight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Chrome's own headless mode. What draws and prints this application's
    /// pages ([`crate::host::pages::chromium`]), and what the other two fall
    /// back to.
    Headless,
    /// An ordinary browser whose windows are drawn nowhere: Linux's Chrome
    /// can be told there is no display (`--ozone-platform=headless`), with or
    /// without one. It lays pages out, scrolls and clicks as any other.
    Undrawn,
    /// An ordinary browser that opens no window, for one hidden tab. What a
    /// Mac and Windows have, where a window is always the screen's. A hidden
    /// tab is never drawn, so nothing in it can be scrolled, clicked or
    /// photographed: it is only for reading. Chrome 137 and later.
    Windowless,
}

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
pub fn switches(profile: &Path, proxy: std::net::SocketAddr, kind: Kind) -> Vec<String> {
    let (width, height) = VIEWPORT;
    let mut out = vec![
        "--remote-debugging-pipe".to_string(),
        format!("--user-data-dir={}", profile.display()),
        match kind {
            Kind::Headless => "--headless=new".into(),
            Kind::Undrawn => "--ozone-platform=headless".into(),
            Kind::Windowless => "--no-startup-window".into(),
        },
        format!("--window-size={width},{height}"),
        // Chrome throws away keys and clicks until it has drawn a page's first
        // frame, which a window that has just started takes a second over.
        "--allow-pre-commit-input".into(),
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
    // Chrome makes a hidden tab only once something else is running in it,
    // and with no window that is one of its own built-in extensions: without
    // them it says "Hidden target can be created only when remote debugging is
    // enabled" for ever.
    if kind != Kind::Windowless {
        out.push("--disable-component-extensions-with-background-pages".into());
    }
    // Never `--no-sandbox`: the sandbox is what keeps a page's exploit of the
    // renderer from being the server's own. Chrome will not start as root
    // with it on, so on Unix none is started as root at all.
    if kind != Kind::Windowless {
        // An address on the command line would open a window for it.
        out.push("about:blank".into());
    }
    out
}

/// Whether `executable` is Chrome's headless-only build, which can be nothing
/// else.
fn headless_only(executable: &Path) -> bool {
    executable.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains("headless"))
}

/// Start `executable` headless, with a fresh profile, behind `proxy`.
pub fn launch(executable: &Path, proxy: std::net::SocketAddr) -> Result<Launched, String> {
    launch_in(executable, proxy, None, Kind::Headless)
}

/// [`launch`], out of sight in the way `kind` says, with the profile made
/// inside `scratch` -- a person's own scratch directory (`Service::layout`'s
/// `scratch`) on a server holding several people -- instead of the temporary
/// directory.
pub fn launch_in(
    executable: &Path,
    proxy: std::net::SocketAddr,
    scratch: Option<PathBuf>,
    kind: Kind,
) -> Result<Launched, String> {
    let kind = if headless_only(executable) { Kind::Headless } else { kind };
    platform::launch_in(executable, proxy, scratch, kind)
}

/// The prefix every profile directory's name starts with, so a sweep can
/// find ones a crash left behind.
const PROFILE_PREFIX: &str = "jatayu-browser-";

/// A new, empty profile directory inside `root`, only this user's to read.
/// Ones left behind there are cleared away first.
fn new_profile(root: &Path) -> Result<PathBuf, String> {
    sweep(root);
    let profile = root.join(format!(
        "{PROFILE_PREFIX}{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    jatayu_os::file::owner_only_dirs(std::fs::DirBuilder::new().recursive(true))
        .create(&profile)
        .map_err(|e| format!("could not make the browser's profile: {e}"))?;
    if let Err(e) = set_up(&profile) {
        let _ = std::fs::remove_dir_all(&profile);
        return Err(format!("could not set up the browser's profile: {e}"));
    }
    Ok(profile)
}

/// Every kind of address a page may go to. Any other is a program's: Chrome
/// hands `mailto:` to the person's mail program without asking anybody, from
/// a page that nobody clicked in, and offers the rest. The last is Chrome's
/// own built-in extensions, one of which a hidden tab needs (see
/// [`switches`]).
const GOES_TO: [&str; 6] =
    ["http://*", "https://*", "about:*", "blob:*", "data:*", "chrome-extension://*"];

/// Settings a new profile starts with: the lists an administrator would block
/// addresses with, so that a page can open no other program. Most never get
/// this far (`page::STAY_ON_PAGES`).
fn set_up(profile: &Path) -> std::io::Result<()> {
    let settings = serde_json::json!({
        "policy": { "url_blocklist": ["*"], "url_allowlist": GOES_TO },
    });
    let folder = profile.join("Default");
    std::fs::create_dir(&folder)?;
    std::fs::write(folder.join("Preferences"), settings.to_string())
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
        let orphaned = owner.is_some_and(|pid| {
            pid != std::process::id() && jatayu_os::process::is_running(pid) == Some(false)
        });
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

/// A browser that has been started: the process, its profile directory, and
/// the two ends of its pipe.
pub struct Launched {
    pub child: std::process::Child,
    pub kind: Kind,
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
    // On Windows a file somebody still has open cannot be deleted, and the
    // browser's helpers take a moment to notice that it has gone.
    for _ in 0..50 {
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

    const KINDS: [Kind; 3] = [Kind::Headless, Kind::Undrawn, Kind::Windowless];

    fn with(kind: Kind) -> Vec<String> {
        switches(Path::new("/tmp/p"), "127.0.0.1:41000".parse().unwrap(), kind)
    }

    #[test]
    fn every_session_is_proxied_private_and_driven_over_a_pipe() {
        for kind in KINDS {
            let switches = with(kind);
            for expected in [
                "--remote-debugging-pipe",
                "--user-data-dir=/tmp/p",
                "--proxy-server=http://127.0.0.1:41000",
                "--proxy-bypass-list=<-loopback>",
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
                "--allow-pre-commit-input",
                "--block-new-web-contents",
                "--deny-permission-prompts",
                "--password-store=basic",
            ] {
                assert!(switches.iter().any(|s| s == expected), "{kind:?}: missing {expected}");
            }
            assert!(!switches.iter().any(|s| s.starts_with("--remote-debugging-port")));
            assert!(!switches.iter().any(|s| s == "--no-sandbox"));
        }
    }

    /// It never says it is another browser, and never that nobody is driving
    /// it.
    #[test]
    fn no_session_pretends_to_be_something_it_is_not() {
        for kind in KINDS {
            for switch in with(kind) {
                assert!(!switch.starts_with("--user-agent"), "{switch}");
                assert!(!switch.contains("AutomationControlled"), "{switch}");
            }
        }
    }

    /// A browser with no window opens one for any address it is started with.
    #[test]
    fn a_browser_with_no_window_is_started_with_no_address() {
        for kind in KINDS {
            let opens = with(kind).iter().any(|s| s == "about:blank");
            assert_eq!(opens, kind != Kind::Windowless, "{kind:?}");
        }
        assert!(with(Kind::Windowless).iter().any(|s| s == "--no-startup-window"));
    }

    #[test]
    fn a_new_profile_lets_a_page_go_to_pages_only() {
        let root = tempfile::tempdir().unwrap();
        let profile = new_profile(root.path()).unwrap();
        let settings = std::fs::read(profile.join("Default/Preferences")).unwrap();
        let settings: serde_json::Value = serde_json::from_slice(&settings).unwrap();
        assert_eq!(settings["policy"]["url_blocklist"], serde_json::json!(["*"]));
        assert_eq!(settings["policy"]["url_allowlist"], serde_json::json!(GOES_TO));
    }

    #[test]
    fn a_profile_whose_process_has_gone_is_swept_and_a_live_ones_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let ours = root.path().join(format!("{PROFILE_PREFIX}{}-a", std::process::id()));
        // No process has this id: Linux's pid_max is far below it, and
        // Windows' are multiples of four.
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
}
