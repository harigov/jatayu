//! Every system but Linux: the plain title-and-body notification of
//! `tauri-plugin-notification`, with no buttons. See the module doc of
//! [`super`] for why buttons are Linux-only.

use tauri::AppHandle;
#[cfg(desktop)]
use tauri_plugin_notification::NotificationExt;

/// [`super::show`] with no buttons, answering whether the desktop took it.
#[cfg(desktop)]
pub(super) async fn deliver(app: &AppHandle, key: &str, summary: &str, body: &str) -> bool {
    let _ = key;
    app.notification().builder().title(summary).body(body).show().is_ok()
}

/// The phone's own notification centre, through the `jatayu-phone` plugin:
/// `tauri-plugin-notification` is not loaded on a phone, since its delegate
/// would take over from the plugin's, which shows pushes and hears taps.
/// `key` is the identity, as Apple's collapse id is, so a push and this
/// replace one another. Nothing is posted with the person's switch off or
/// the system's permission missing.
#[cfg(mobile)]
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

#[cfg(desktop)]
pub(super) fn show(
    app: &AppHandle,
    key: &str,
    summary: &str,
    body: &str,
    actions: &[(&str, &str)],
) {
    // No buttons to give: see the module doc. `key` and `actions` have
    // nothing to attach to.
    let _ = (key, actions);
    if let Err(e) = app.notification().builder().title(summary).body(body).show() {
        tracing::debug!(error = %e, "a notification could not be shown");
    }
}

#[cfg(desktop)]
pub(super) fn alarm(app: &AppHandle, key: &str, summary: &str, body: &str) {
    show(app, key, summary, body, &[]);
}

#[cfg(desktop)]
pub(super) fn withdraw(app: &AppHandle, key: &str) {
    let _ = (app, key);
}
