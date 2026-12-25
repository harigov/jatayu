//! A computer opens the system browser, and the person closes its page.

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// A desktop's browser says nothing when its page is closed, so `_on_closed`
/// is never called.
pub(super) async fn show(
    app: &AppHandle,
    url: &str,
    _on_closed: impl Fn() + Send + Sync + 'static,
) -> bool {
    match app.opener().open_url(url, None::<&str>) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "oauth: could not hand the sign-in page to the system browser");
            false
        }
    }
}

/// Close the phone's sheet or notification and bring the app to the front.
/// Nothing on a desktop, whose page the person closes.
pub(super) async fn back_to_the_app(_app: &AppHandle) {}
