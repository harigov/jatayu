//! The system's own notifications: asking to show them, showing one, hearing
//! that one was tapped, and registering with Apple or Google for pushes.
//!
//! The shell decides what to show and when (`jatayu-app/src/phone/notify.rs`,
//! `docs/plans/phone-notifications.md`); this is only how the phone's system
//! is asked. A notification posted twice with one `id` is one notification
//! that was replaced.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{
    Runtime,
    ipc::{Channel, InvokeResponseBody},
};

use crate::{Error, NO_ARGS, Phone, Result};

/// Whether the app may show notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotifyPermission {
    Granted,
    /// Refused: only the phone's own settings can change that now.
    Denied,
    /// Never asked: [`Phone::notify_ask`] shows the system's question.
    Ask,
    /// This phone cannot show notifications.
    Unsupported,
}

/// What the app may do about notifications, as the system says now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifyStatus {
    pub permission: NotifyPermission,
}

/// What Apple or Google gave this phone to be reached by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushToken {
    /// The device token, in lower-case hex (the FCM token on Android).
    pub token: String,
    /// The app's bundle id (Apple) or package name (Android).
    pub topic: String,
    /// The token is for Apple's development environment, not the real one.
    pub sandbox: bool,
}

/// What the computer seals this phone's notifications with, base64url as a
/// browser's are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushKeys {
    /// The public half of the phone's P-256 key.
    pub p256dh: String,
    /// The 16-byte secret that goes with it.
    pub auth: String,
}

/// The wrapped shape iOS answers: `{ "keys": { "p256dh": .., "auth": .. } }`,
/// with `keys` null in a build that cannot open what is sealed.
#[derive(Deserialize)]
struct MaybeKeys {
    #[serde(default)]
    keys: Option<PushKeys>,
}

/// What the native side answered for `pushKeys`: either the keys themselves,
/// as Android answers, or the wrapped shape with none.
fn keys_in(value: Value) -> Result<Option<PushKeys>> {
    if let Ok(keys) = serde_json::from_value::<PushKeys>(value.clone()) {
        return Ok(Some(keys));
    }
    let wrapped: MaybeKeys =
        serde_json::from_value(value).map_err(|e| Error::Native(e.to_string()))?;
    Ok(wrapped.keys)
}

/// A notification to show now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    /// Its identity: another with the same id replaces it.
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Where a tap goes in the app (`/?notice=...`), handed back by
    /// [`Phone::take_opened`] and the watcher.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Without sound, and without waking the screen where the system allows.
    #[serde(default)]
    pub quiet: bool,
}

/// A notification for later: shown at `at` with the app closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Later {
    #[serde(flatten)]
    pub post: Post,
    /// What it reminds of, as a push of the same reminder is tagged: with
    /// `at`, how an Android phone shows each once.
    pub key: String,
    /// Seconds since 1970.
    pub at: i64,
    /// When the person asks for care (`show_words`), its body gives way to
    /// "Open Jatayu to read this."
    pub private: bool,
}

#[derive(Deserialize)]
struct Opened {
    url: Option<String>,
}

/// The address in what the native side sent through the watcher's channel.
fn opened_url(body: &InvokeResponseBody) -> Option<String> {
    match body {
        InvokeResponseBody::Json(text) => {
            serde_json::from_str::<Opened>(text).ok().and_then(|o| o.url)
        }
        InvokeResponseBody::Raw(_) => None,
    }
}

impl<R: Runtime> Phone<R> {
    /// Whether notifications are allowed, without asking.
    pub async fn notify_status(&self) -> Result<NotifyStatus> {
        self.run("notifyStatus", NO_ARGS).await
    }

    /// Show the system's question when it was never asked (Android 13 and
    /// later, iOS), or the app's page in the phone's settings when it was
    /// refused (Android); answer once the person is back.
    pub async fn notify_ask(&self) -> Result<NotifyStatus> {
        self.run("notifyAsk", NO_ARGS).await
    }

    /// Register with Apple (iPhone) or Google's FCM (Android) for pushes and
    /// answer with what the computer needs to reach this phone. On an iPhone
    /// it waits for Apple, answering an error after fifteen seconds without
    /// it; Android answers `unsupported` when Firebase is not configured.
    pub async fn register_push(&self) -> Result<PushToken> {
        self.run("registerPush", NO_ARGS).await
    }

    /// The keys to seal this phone's pushes with, made the first time they
    /// are asked for. `None` in a build that cannot open what is sealed.
    pub async fn push_keys(&self) -> Result<Option<PushKeys>> {
        let value: Value = self.run("pushKeys", NO_ARGS).await?;
        keys_in(value)
    }

    /// How much this phone shows from now on in what is already scheduled,
    /// and on an iPhone in a sealed push too. `hidden`: that title, over
    /// "Something new in Jatayu.", in place of every one; `careful`: "Open
    /// Jatayu to read this." for the body where the words are private.
    /// What was left out of a scheduled one comes back when it is scheduled
    /// again.
    pub async fn show_words(&self, hidden: Option<(&str, &str)>, careful: bool) -> Result<()> {
        let words = hidden.map(|(title, body)| serde_json::json!({ "title": title, "body": body }));
        let args = serde_json::json!({ "hidden": words, "careful": careful });
        let _: Value = self.run("showWords", args).await?;
        Ok(())
    }

    /// Tell Apple this iPhone, or Google this Android, that it no longer
    /// wants pushes.
    pub async fn unregister_push(&self) -> Result<()> {
        let _: Value = self.run("unregisterPush", NO_ARGS).await?;
        Ok(())
    }

    /// Show `post` through the system.
    pub async fn post_notification(&self, post: Post) -> Result<()> {
        let _: Value = self.run("postNotification", post).await?;
        Ok(())
    }

    /// Show these at their times, in place of every one scheduled before:
    /// iOS's own scheduled notifications, Android's alarms.
    pub async fn schedule_notifications(&self, items: Vec<Later>) -> Result<()> {
        let items = serde_json::json!({ "items": items });
        let _: Value = self.run("scheduleNotifications", items).await?;
        Ok(())
    }

    /// Take down the notifications with these ids, if they are up, and on iOS
    /// the scheduled ones that are: theirs are `<id>-<when>`.
    pub async fn clear_notifications(&self, ids: Vec<String>) -> Result<()> {
        let _: Value = self.run("clearNotifications", serde_json::json!({ "ids": ids })).await?;
        Ok(())
    }

    /// iOS: keep `url` and tell the watcher, as a tapped notification's
    /// address is: for a link that opened the app.
    pub async fn open_address(&self, url: &str) -> Result<()> {
        let _: Value = self.run("openAddress", serde_json::json!({ "url": url })).await?;
        Ok(())
    }

    /// The address of the last notification that was tapped, once: a tap
    /// that started the app is here for the page to find when it is up.
    pub async fn take_opened(&self) -> Result<Option<String>> {
        let answer: Opened = self.run("takeOpened", NO_ARGS).await?;
        Ok(answer.url)
    }

    /// From now on call `on_open` with the address of each notification
    /// tapped while the app runs. The address is still there for
    /// [`Phone::take_opened`] until that takes it.
    pub async fn watch_opened(
        &self,
        on_open: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<()> {
        let channel = Channel::<Value>::new(move |body| {
            if let Some(url) = opened_url(&body) {
                on_open(url);
            }
            Ok(())
        });
        let _: Value = self.run("watchOpened", serde_json::json!({ "handler": channel })).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_post_is_sent_in_the_shape_the_native_side_reads() {
        let post = Post {
            id: "notice:7".into(),
            title: "Lunch".into(),
            body: None,
            url: Some("/?notice=7".into()),
            quiet: true,
        };
        assert_eq!(
            serde_json::to_value(&post).unwrap(),
            serde_json::json!({
                "id": "notice:7", "title": "Lunch", "url": "/?notice=7", "quiet": true
            })
        );
    }

    #[test]
    fn answers_read_what_the_phone_sends() {
        let status: NotifyStatus = serde_json::from_str(r#"{"permission":"ask"}"#).unwrap();
        assert_eq!(status.permission, NotifyPermission::Ask);
        let token: PushToken =
            serde_json::from_str(r#"{"token":"ab12","topic":"app.jatayu.Jatayu","sandbox":true}"#)
                .unwrap();
        assert_eq!(token.token, "ab12");
        assert!(token.sandbox);
    }

    #[test]
    fn a_build_that_cannot_open_sealed_pushes_has_no_keys() {
        let none: Value = serde_json::from_str(r#"{"keys":null}"#).unwrap();
        assert_eq!(keys_in(none).unwrap(), None);
        let some: Value = serde_json::from_str(r#"{"keys":{"p256dh":"BC","auth":"AA"}}"#).unwrap();
        assert_eq!(keys_in(some).unwrap().unwrap().p256dh, "BC");
        let bare: Value = serde_json::from_str(r#"{"p256dh":"BC","auth":"AA"}"#).unwrap();
        assert_eq!(keys_in(bare).unwrap().unwrap().p256dh, "BC");
    }

    #[test]
    fn a_tap_is_the_address_in_the_channels_message() {
        let tapped = InvokeResponseBody::Json(r#"{"url":"/?notice=7"}"#.into());
        assert_eq!(opened_url(&tapped).as_deref(), Some("/?notice=7"));
        assert_eq!(opened_url(&InvokeResponseBody::Json(r#"{"url":null}"#.into())), None);
        assert_eq!(opened_url(&InvokeResponseBody::Json("nonsense".into())), None);
        assert_eq!(opened_url(&InvokeResponseBody::Raw(vec![1])), None);
    }
}
