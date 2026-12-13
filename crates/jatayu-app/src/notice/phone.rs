//! A phone: its own notification centre, through the `jatayu-phone` plugin.

use tauri::AppHandle;

/// The phone's own notification centre, through the `jatayu-phone` plugin:
/// `tauri-plugin-notification` is not loaded on a phone, since its delegate
/// would take over from the plugin's, which shows pushes and hears taps.
/// `key` is the identity, as Apple's collapse id is, so a push and this
/// replace one another. Nothing is posted with the person's switch off or
/// the system's permission missing.
pub(super) async fn deliver(
    app: &AppHandle,
    key: &str,
    summary: &str,
    body: &str,
    url: Option<&str>,
) -> bool {
    use jatayu_phone::{PhoneExt, Post};

    use crate::phone::native::{NATIVE_LIMIT, ask};
    use crate::phone::notify::clean_url;

    if !crate::phone::notify_shell::may_post(app).await {
        return false;
    }
    let post = Post {
        id: jatayu_service::push::collapse_id(key),
        title: summary.to_string(),
        body: Some(body.to_string()).filter(|b| !b.is_empty()),
        url: url.and_then(clean_url),
        quiet: false,
    };
    let shown =
        ask(
            app,
            Some(NATIVE_LIMIT),
            |app| async move { app.phone().post_notification(post).await },
        )
        .await;
    match shown {
        Ok(()) => true,
        Err(e) => {
            tracing::debug!(error = %e, "a notification was not shown");
            false
        }
    }
}
