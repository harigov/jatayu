//! The phone shell on an iPhone.

/// Let the page run from edge to edge on an iPhone, as it does on Android.
///
/// A WKWebView's scroll view insets its content by the safe area on its own
/// (`contentInsetAdjustmentBehavior` is `.automatic`, and wry leaves it so),
/// which made the page only as tall as the screen less the status bar and
/// the home indicator -- 778 of an iPhone 17's 874 points -- while the page
/// pads itself for those same edges through `env(safe-area-inset-*)`
/// (`--safe-*`, see `ui/src/lib/phone.svelte.ts`). Both at once left a band
/// of nothing under the bar of apps. `.never` leaves the edges to the page.
///
/// And let a person put the keyboard away. `disableInputAccessoryView` in
/// `tauri.conf.json` takes off the bar above the keyboard (the form arrows
/// and Done), which is where Done was; tapping outside a field blurs it
/// (`ui/src/lib/keyboard-away.ts`), and here dragging the page down closes it
/// as it follows the finger (`keyboardDismissMode` interactive).
pub fn window_built(window: &tauri::WebviewWindow) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;

    /// `UIScrollViewContentInsetAdjustmentNever`.
    const NEVER: isize = 2;
    /// `UIScrollViewKeyboardDismissModeInteractive`.
    const DISMISS_INTERACTIVELY: isize = 2;

    let set = window.with_webview(|webview| {
        let wk = webview.inner().cast::<AnyObject>();
        if wk.is_null() {
            return;
        }
        // SAFETY: `inner` is the window's WKWebView, alive for the length of
        // this closure, which Tauri runs on the main thread as UIKit wants;
        // `scrollView` is a UIScrollView it owns, checked before use.
        unsafe {
            let scroll: *mut AnyObject = msg_send![wk, scrollView];
            if !scroll.is_null() {
                let _: () = msg_send![scroll, setContentInsetAdjustmentBehavior: NEVER];
                let _: () = msg_send![scroll, setKeyboardDismissMode: DISMISS_INTERACTIVELY];
            }
        }
    });
    if let Err(e) = set {
        tracing::warn!(error = %e, "the webview was not there to lay out edge to edge");
    }
}

/// An iPhone has no folder for the app to be given.
pub fn install_folder_access(_app: &tauri::AppHandle) {}

/// A tap on the session on the Lock Screen opens the app with this
/// (`SittingWidget.swift`). Nothing else is taken from a link.
const SESSIONS_LINK: &str = "jatayu://open?sessions=1";

pub(super) fn on_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    use jatayu_phone::PhoneExt;

    if let tauri::RunEvent::Opened { urls } = event
        && urls.iter().any(|url| url.as_str() == SESSIONS_LINK)
    {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // Waiting and told, as a tapped notification's address is.
            if let Err(e) = app.phone().open_address("/?sessions=1").await {
                tracing::debug!(error = %e, "phone: the session could not be opened");
            }
        });
    }
}
