//! WebView2 has a switch of its own for where WebRTC may connect, held beside
//! the script.

use tauri::{Manager, Runtime, WebviewWindowBuilder};

/// What wry passes when nothing is said, which saying anything replaces, and
/// then ours. Every window is given the same: WebView2 refuses a second window
/// on one profile with different arguments.
const ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
     --autoplay-policy=no-user-gesture-required \
     --force-webrtc-ip-handling-policy=disable_non_proxied_udp";

pub(super) fn window<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    builder.additional_browser_args(ARGUMENTS)
}
