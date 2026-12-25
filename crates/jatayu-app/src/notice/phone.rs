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
    private: bool,
) -> bool {
    use jatayu_phone::{PhoneExt, Post};

    use crate::phone::native::{NATIVE_LIMIT, ask};
    use crate::phone::notify::tap_address;

    if !crate::phone::notify_shell::may_post(app).await {
        return false;
    }
    // This phone is showing that reminder by itself.
    if crate::phone::notify_shell::holds(app, key) {
        return true;
    }
    let (title, body) = crate::phone::notify_shell::shown(app, summary, body, private);
    let post = Post {
        id: jatayu_service::push::collapse_id(key),
        title,
        body: Some(body).filter(|b| !b.is_empty()),
        url: Some(tap_address(url, key, None)),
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
