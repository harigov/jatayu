//! What no page in any window of the app may do.
//!
//! The app's windows hold pages other people wrote, in frames -- an
//! infographic the assistant wrote, a video's player -- and a content policy
//! does not cover the sockets a script can open for itself. So every frame of
//! every window starts without them, before any script of its own runs. The
//! interface uses none of them.
//!
//! The same list is kept, one copy a language, in `jatayu-phone`'s `Reader.kt`
//! (`LOCKS`) and `Reader.swift` (`SiteReader.locks`), for the pages a phone
//! reads and draws. Change the three together.

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(not(target_os = "windows"))]
mod other;
#[cfg(not(target_os = "windows"))]
use other as platform;

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime, WebviewWindowBuilder};

/// Gone, and not to be put back.
const LOCKS: &str = r"
for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebTransport']) {
  try { Object.defineProperty(window, name, { value: undefined, writable: false, configurable: false }) } catch (e) {}
}
try { Object.defineProperty(Navigator.prototype, 'geolocation', { get: () => undefined, configurable: false }) } catch (e) {}
";

/// [`LOCKS`], in every frame of every window. A plugin's script, so that a
/// window built later has it without asking.
pub(crate) fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("webview-locks").js_init_script_on_all_frames(LOCKS).build()
}

/// `builder` with what this system's webview is also told when it is made.
/// Every window of the app goes through here.
pub(crate) fn window<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    platform::window(builder)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_phones_pages_are_locked_by_the_same_names() {
        let kotlin =
            include_str!("../../jatayu-phone/android/src/main/java/app/jatayu/phone/Reader.kt");
        let swift = include_str!("../../jatayu-phone/ios/Sources/Reader.swift");
        for name in
            ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "WebTransport"]
        {
            let quoted = format!("'{name}'");
            for source in [super::LOCKS, kotlin, swift] {
                assert!(source.contains(&quoted), "{name}");
            }
        }
    }

    /// Saying any argument to WebView2 replaces the ones wry would have said.
    #[test]
    fn webview2_is_still_told_what_wry_would_have_told_it() {
        let ours = include_str!("webview_locks/windows.rs");
        let wry = include_str!("../../../vendor/wry/src/webview2/mod.rs");
        for argument in [
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
            "--autoplay-policy=no-user-gesture-required",
        ] {
            assert!(wry.contains(argument), "wry no longer says {argument}");
            assert!(ours.contains(argument), "{argument} is missing");
        }
    }
}
