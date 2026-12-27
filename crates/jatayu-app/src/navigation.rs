//! Where this application's own windows may navigate to.
//!
//! A window that loads the interface never has a reason to leave it. The
//! interface is one document, every link that goes out to the web is meant
//! for the system browser (`ui/src/lib/open-external.ts`), and a message,
//! story or invitation is drawn inside a sandboxed `srcdoc` frame that
//! cannot navigate anything but itself. So a top-level navigation anywhere
//! else is either a link that forgot to go through `openExternal` or
//! somebody else's address doing the steering -- a subscribed calendar's
//! event URL, say -- and neither should replace the window.
//!
//! It matters more than a lost page would suggest, because Tauri decides
//! who may call the shell's commands by the *document's* origin: the app's
//! own and every custom scheme it registers (`jatayu:`) count as local
//! and get the main window's full IPC. A stranger's page in the main window
//! is a frameless phishing screen with no address bar and no way back; one
//! of the vault's own blobs loaded as a document would be running with the
//! application's own authority. `protocol/mod.rs` sends every `jatayu:`
//! response with a `sandbox` content security policy for the second case;
//! this is the wall in front of both.
//!
//! What stays allowed is exactly what the interface does on its own:
//!
//! * its own origin -- `tauri://localhost`, or `http(s)://tauri.localhost`
//!   where Tauri maps custom schemes onto `http` (Windows, Android) --
//!   and, under `tauri dev`, the dev server's;
//! * `about:` -- `about:srcdoc` is how every sandboxed body frame loads,
//!   and WebKit asks about subframes too;
//! * `blob:` -- an export or an OPML file handed to the person through a
//!   `<a download>` on an object URL the interface made itself;
//! * `jatayu:` -- a file attached to a note is a plain `<a>` to its blob,
//!   which opens or downloads it. That response carries the `sandbox` policy,
//!   so whatever the bytes are, nothing in them runs;
//! * the player for a video -- the project's own page at
//!   `https://getjatayu.app/watch/`, framed by `jatayu://video/`, and
//!   YouTube's player inside it -- because WebKit asks about a frame's
//!   navigations here as well, without saying that they are a frame's. Should something steer the *window* to one of them,
//!   what is there is a video: neither is local to Tauri, so neither can call a
//!   command, and neither says anything of an address's choosing. What else
//!   YouTube's player would load in frames of its own (advertisements, a sign-in)
//!   is refused.
//!
//! Anything else is refused and logged. Nothing is opened in its place: a
//! navigation can come from a frame or a script rather than a click, and
//! opening the system browser on a stranger's say-so would only move the
//! problem.

//!
//! A link that asks for a window of its own is the other way out, and the only
//! one that goes anywhere: every link in a message or a story has
//! `target="_blank"` (`sanitize.rs` puts it there, and the frame's `<base>` says
//! the same). WebKitGTK answers one by asking the application for a new view,
//! and an application with nothing to say about that gets no window, no
//! navigation and no error, so the link is simply dead. WebKit on a Mac puts the
//! request to the navigation policy first, which wry as published hands to
//! [`guard`] -- which refuses it, so the window was never asked for. The wry in
//! `vendor/wry` lets a request with no target frame through to the UI delegate
//! instead, as WebKitGTK does, and on iOS and Android, where wry as published
//! drops the handler altogether, asks it too. [`new_window`] hands the web's
//! addresses to the system browser, a `mailto:` to the interface, which has a
//! composer, and refuses the rest -- `tel:` and `sms:` too, which a stranger's
//! message could aim at any number. That is safe to do where the top-level case
//! above is not, because such a request can only come from a click: the frames
//! it can come from have no script to fake one with, and the sandbox's
//! `allow-popups` lets nothing else ask. The one frame that does run a script
//! is a playing video's, and there the webview's own rule holds: a script may
//! ask only while answering a click. On Android that rule is the patch's own,
//! which answers nothing but a gesture.

#[cfg(desktop)]
use tauri::Manager;
use tauri::webview::NewWindowResponse;
use tauri::{Emitter, Url};
use tauri_plugin_opener::OpenerExt;

/// The guard both windows are built with. `dev` is the dev server's address
/// when this is a `tauri dev` build, and `None` otherwise.
pub fn guard(dev: Option<Url>) -> impl Fn(&Url) -> bool + Send + 'static {
    move |url| {
        let ok = allowed(url, dev.as_ref());
        if !ok {
            tracing::warn!(%url, "refused to navigate an application window away from the interface");
        }
        ok
    }
}

/// The dev server's address, when this build loads the interface from one.
pub fn dev_url<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<Url> {
    if tauri::is_dev() { app.config().build.dev_url.clone() } else { None }
}

/// The event a window is told of a `mailto:` link with; the address is the
/// payload. Heard by `onMailLink` in `ui/src/lib/api`.
const MAIL_LINK_EVENT: &str = "jatayu://mail-link";

/// Where an address a new window was asked for goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destination {
    Browser,
    Mail,
    Refused,
}

fn destination(url: &Url) -> Destination {
    match url.scheme() {
        "http" | "https"
            if !url.host_str().is_some_and(|host| {
                host.eq_ignore_ascii_case("tauri.localhost")
                    || host.eq_ignore_ascii_case("jatayu.localhost")
            }) =>
        {
            Destination::Browser
        }
        "mailto" => Destination::Mail,
        _ => Destination::Refused,
    }
}

/// What the window labelled `window` does when something in it asks for
/// another. No window is ever made: see the module docs.
pub fn new_window(
    app: tauri::AppHandle,
    window: &str,
) -> impl Fn(Url, tauri::webview::NewWindowFeatures) -> NewWindowResponse<tauri::Wry>
+ Send
+ use<>
+ 'static {
    let window = window.to_string();
    move |url, _| {
        match destination(&url) {
            Destination::Refused => {
                tracing::warn!(%url, "refused a link that is neither a web nor a mail address");
            }
            to => {
                let app = app.clone();
                let window = window.clone();
                // Never on this thread: on a phone it is the interface's own,
                // and the system browser is asked for through a plugin call
                // that waits for that thread.
                tauri::async_runtime::spawn_blocking(move || follow(&app, &window, to, &url));
            }
        }
        NewWindowResponse::Deny
    }
}

fn follow(app: &tauri::AppHandle, window: &str, to: Destination, url: &Url) {
    if to == Destination::Mail && tell_of_mail(app, window, url) {
        return;
    }
    if let Err(e) = app.opener().open_url(url.as_str(), None::<&str>) {
        tracing::warn!(error = %e, "could not hand a link to the system");
    }
}

/// Hand a `mailto:` link to the interface that can write the message: the
/// window it was pressed in, or, from a floating window, the main one, brought
/// forward. `false` where there is none, as in the panel's own process.
fn tell_of_mail(app: &tauri::AppHandle, window: &str, url: &Url) -> bool {
    #[cfg(desktop)]
    let window = if crate::overlay::is_popup(window) {
        if app.get_webview_window(crate::MAIN_WINDOW).is_none() {
            return false;
        }
        crate::tray::raise_window(app);
        crate::MAIN_WINDOW
    } else {
        window
    };
    app.emit_to(window, MAIL_LINK_EVENT, url.as_str()).is_ok()
}

fn allowed(url: &Url, dev: Option<&Url>) -> bool {
    match url.scheme() {
        "tauri" | "about" | "blob" | "jatayu" => true,
        "http" | "https" => {
            let host = url.host_str().unwrap_or_default();
            if host.eq_ignore_ascii_case("tauri.localhost")
                || host.eq_ignore_ascii_case("jatayu.localhost")
            {
                return true;
            }
            plays_video(url) || dev.is_some_and(|dev| same_origin(url, dev))
        }
        _ => false,
    }
}

/// The page a video plays in, or the player inside it. The path is part of the
/// match, and the page takes nothing that its server would be sent: which
/// video it is comes after the `#`.
fn plays_video(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && match url.host_str() {
            Some("getjatayu.app") => url.path() == "/watch/" && url.query().is_none(),
            Some("www.youtube-nocookie.com") => url.path().starts_with("/embed/"),
            _ => false,
        }
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).expect("a test URL is well formed")
    }

    #[test]
    fn the_interface_and_its_own_frames_and_downloads_stay_allowed() {
        for ok in [
            "tauri://localhost/",
            "tauri://localhost/writing.html",
            "http://tauri.localhost/index.html",
            "https://tauri.localhost/",
            "about:srcdoc",
            "about:blank",
            "blob:tauri://localhost/5e1b0c4a-8d0e-4b8e-9d61-0c4b3c1f2a77",
            "jatayu://localhost/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "http://jatayu.localhost/0123456789abcdef",
        ] {
            assert!(allowed(&url(ok), None), "{ok} should be allowed");
        }
    }

    #[test]
    fn a_new_window_goes_to_the_browser_the_composer_or_nowhere() {
        for web in ["https://example.com/a?b=1", "http://example.com/"] {
            assert_eq!(destination(&url(web)), Destination::Browser, "{web}");
        }
        assert_eq!(destination(&url("mailto:someone@example.com")), Destination::Mail);
        for no in [
            "jatayu://mail/part/m/0",
            "http://jatayu.localhost/mail/part/m/0",
            "https://tauri.localhost/",
            "tel:+15550100",
            "sms:+15550100",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "intent://example#Intent;scheme=https;end",
            "about:blank",
        ] {
            assert_eq!(destination(&url(no)), Destination::Refused, "{no}");
        }
    }

    #[test]
    fn the_web_and_other_schemes_are_refused() {
        for bad in [
            "https://evil.example/",
            "http://localhost:5273/",
            "https://tauri.localhost.evil.example/",
            "file:///etc/passwd",
            "data:text/html,<script>alert(1)</script>",
            "javascript:alert(1)",
            "mailto:someone@example.com",
        ] {
            assert!(!allowed(&url(bad), None), "{bad} should be refused");
        }
    }

    /// On a Mac, a link's request for a new window reaches [`new_window`] only
    /// through the patched wry in `vendor/wry` (see its CHANGELOG): the one
    /// published puts it to [`guard`] first, which refuses it, and every link in
    /// a mail is dead. A wry from the registry in `Cargo.lock` means Tauri has
    /// moved on and the patch is no longer applied -- carry it forward, or drop
    /// it if upstream now tells a new window from a navigation.
    #[test]
    fn the_wry_in_use_is_the_one_patched_for_links_on_a_mac() {
        let lock =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock"))
                .expect("the workspace has a Cargo.lock");
        let wry: Vec<&str> = lock
            .split("[[package]]")
            .filter(|package| package.contains("\nname = \"wry\"\n"))
            .collect();
        assert_eq!(wry.len(), 1, "one wry in the lock");
        assert!(
            !wry[0].contains("\nsource = "),
            "wry comes from the registry, not vendor/wry: the macOS link patch is not applied"
        );
    }

    /// The same patched wry keeps a script meant for the main frame, the one
    /// with the invoke key among them, out of every other frame on Android.
    #[test]
    fn the_wry_in_use_keeps_main_frame_scripts_to_the_main_frame_on_android() {
        let android = include_str!("../../../vendor/wry/src/android/mod.rs");
        assert!(
            android.contains("= keep_to_main_frame(initialization_scripts);"),
            "vendor/wry no longer keeps a main-frame script to the main frame: see its CHANGELOG"
        );
    }

    /// The same patched wry is what asks [`new_window`] at all on a phone, and
    /// on Android asks it only for a tap.
    #[test]
    fn the_wry_in_use_is_the_one_patched_for_links_on_a_phone() {
        let ios =
            include_str!("../../../vendor/wry/src/wkwebview/class/wry_web_view_ui_delegate.rs");
        let policy = include_str!("../../../vendor/wry/src/wkwebview/navigation.rs");
        let android = include_str!("../../../vendor/wry/src/android/kotlin/RustWebChromeClient.kt");
        let pipe = include_str!("../../../vendor/wry/src/android/main_pipe.rs");
        assert!(ios.contains("fn create_web_view_on_ios("));
        assert!(policy.contains("has_new_window_handler && action.targetFrame().is_none()"));
        assert!(android.contains("if (!isUserGesture) return false"));
        assert!(android.contains("Rust.onNewWindow("));
        assert!(pipe.contains("\"setSupportMultipleWindows\""));
    }

    #[test]
    fn a_video_plays_in_its_frame_and_nothing_else_of_those_sites_opens() {
        for ok in [
            "https://getjatayu.app/watch/#youtube=Q9NqGd7464U&start=90",
            "https://www.youtube-nocookie.com/embed/Q9NqGd7464U?autoplay=1",
        ] {
            assert!(allowed(&url(ok), None), "{ok} should be allowed");
        }
        for bad in [
            "https://getjatayu.app/",
            "https://getjatayu.app/watching",
            "https://getjatayu.app/watch/?said=what-the-page-holds",
            "https://getjatayu.app/watch/../learn/",
            "http://getjatayu.app/watch/",
            "https://getjatayu.app:8443/watch/",
            "https://getjatayu.app.evil.example/watch/",
            "https://www.youtube.com/embed/Q9NqGd7464U",
            "https://www.youtube-nocookie.com/watch?v=Q9NqGd7464U",
            "https://googleads.g.doubleclick.net/pagead/id",
        ] {
            assert!(!allowed(&url(bad), None), "{bad} should be refused");
        }
    }

    #[test]
    fn the_dev_server_is_allowed_only_when_this_build_uses_one() {
        let dev = url("http://localhost:5273");
        assert!(allowed(&url("http://localhost:5273/index.html"), Some(&dev)));
        assert!(!allowed(&url("http://localhost:5274/"), Some(&dev)));
        assert!(!allowed(&url("https://localhost:5273/"), Some(&dev)));
        assert!(!allowed(&url("http://localhost:5273/"), None));
    }
}
