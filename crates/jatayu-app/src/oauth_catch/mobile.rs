//! A phone shows the page in a sheet of its own, and is brought back to the
//! app when the wait ends.

use jatayu_phone::PhoneExt;
use tauri::AppHandle;

use crate::phone::native::{NATIVE_LIMIT, ask};

pub(super) async fn show(
    app: &AppHandle,
    url: &str,
    on_closed: impl Fn() + Send + Sync + 'static,
) -> bool {
    let url = url.to_string();
    let shown = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().auth_session_open(&url, on_closed).await
    })
    .await;
    shown.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "oauth: the phone could not show the sign-in page");
        false
    })
}

/// Close the phone's sheet or notification and bring the app to the front.
pub(super) async fn back_to_the_app(app: &AppHandle) {
    let closed =
        ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().auth_session_close().await })
            .await;
    if let Err(e) = closed {
        tracing::warn!(error = %e, "oauth: the phone did not close the sign-in page");
    }
}
