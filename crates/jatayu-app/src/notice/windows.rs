//! Windows: the toast is posted here rather than through the plugin, so that a
//! click on it is heard. Anything that goes wrong falls back to the plugin's
//! path, which posts the same words and hears nothing. No buttons.

use std::path::Path;

use tauri::AppHandle;
use tauri_winrt_notification::Toast;

use super::plugin;

/// The application id Windows files the toast under: the installed app's, or
/// for a copy run out of a build folder, which has none registered, one that
/// every Windows has. The plugin's own rule.
fn app_id(app: &AppHandle) -> String {
    let built = std::env::current_exe().ok().is_some_and(|program| {
        program.parent().is_some_and(|folder: &Path| {
            ["target/debug", "target/release", "target/checked"]
                .iter()
                .any(|end| folder.ends_with(end))
        })
    });
    if built { Toast::POWERSHELL_APP_ID.to_string() } else { app.config().identifier.clone() }
}

/// Whether Windows took it. `opens` is where a click on it goes in the app.
fn toast(app: &AppHandle, key: &str, summary: &str, body: &str, opens: Option<&str>) -> bool {
    let (heard, key, opens) = (app.clone(), key.to_string(), opens.map(str::to_string));
    let shown = Toast::new(&app_id(app))
        .title(summary)
        .text2(body)
        .on_activated(move |_| {
            crate::offers::on_notice_action(&heard, &key, "default", opens.as_deref(), None);
            Ok(())
        })
        .show();
    if let Err(e) = &shown {
        tracing::debug!(error = %e, "a notification could not be posted with its click");
    }
    shown.is_ok()
}

pub(super) async fn deliver(
    app: &AppHandle,
    key: &str,
    summary: &str,
    body: &str,
    url: Option<&str>,
    private: bool,
) -> bool {
    toast(app, key, summary, body, url)
        || plugin::deliver(app, key, summary, body, url, private).await
}

pub(super) fn show(
    app: &AppHandle,
    key: &str,
    summary: &str,
    body: &str,
    actions: &[(&str, &str)],
) {
    if !toast(app, key, summary, body, None) {
        plugin::show(app, key, summary, body, actions);
    }
}

pub(super) fn alarm(app: &AppHandle, key: &str, summary: &str, body: &str) {
    if !toast(app, key, summary, body, None) {
        plugin::alarm(app, key, summary, body);
    }
}

pub(super) fn withdraw(app: &AppHandle, key: &str) {
    plugin::withdraw(app, key);
}
