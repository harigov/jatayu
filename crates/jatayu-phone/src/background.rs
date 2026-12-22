//! **Time in the background**, as the phone's system hands it out: iOS's
//! background tasks, Android's WorkManager. The native side says through a
//! channel when time was given ([`Wake`]); the shell runs a pass and answers
//! [`Phone::background_done`]. See `docs/plans/phone-own-vault.md`, "Work
//! while the app is closed".

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{
    Runtime,
    ipc::{Channel, InvokeResponseBody},
};

use crate::{NO_ARGS, Phone, Result};

/// What the native side says through the background channel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BackgroundEvent {
    /// The system gave the app `seconds` to work; answer with
    /// [`Phone::background_done`] and this `id`.
    Pass { id: String, seconds: u64 },
    /// The system is taking the time for `id` back now.
    Expired { id: String },
    /// The app came to the front.
    Foreground,
    /// The app went behind.
    Background,
}

/// When to be given time next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wake {
    /// Seconds since 1970; none for "whenever the system likes".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// Also ask for a long pass overnight, on power.
    pub overnight: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Foreground {
    foreground: bool,
    #[serde(default = "protected_data_available")]
    protected_data_available: bool,
}

fn protected_data_available() -> bool {
    true
}

fn event(body: &InvokeResponseBody) -> Option<BackgroundEvent> {
    match body {
        InvokeResponseBody::Json(text) => serde_json::from_str(text).ok(),
        InvokeResponseBody::Raw(_) => None,
    }
}

impl<R: Runtime> Phone<R> {
    /// From now on call `on_event` with what the background channel says.
    pub async fn watch_background(
        &self,
        on_event: impl Fn(BackgroundEvent) + Send + Sync + 'static,
    ) -> Result<()> {
        let channel = Channel::<Value>::new(move |body| {
            if let Some(said) = event(&body) {
                on_event(said);
            }
            Ok(())
        });
        let _: Value = self.run("watchBackground", json!({ "handler": channel })).await?;
        Ok(())
    }

    /// The pass `id` is over; `ok` is whether it did what it meant to.
    pub async fn background_done(&self, id: &str, ok: bool) -> Result<()> {
        let _: Value = self.run("backgroundDone", json!({ "id": id, "ok": ok })).await?;
        Ok(())
    }

    /// Ask the system for time at `wake`, in place of what was asked before.
    pub async fn background_schedule(&self, wake: Wake) -> Result<()> {
        let _: Value = self.run("backgroundSchedule", wake).await?;
        Ok(())
    }

    /// Work that should keep going behind the app is under way (`label`
    /// says what, for the system's own progress), or has ended (`None`).
    /// Said while the app is in front, it is only remembered, and the system
    /// asked the moment the app leaves (iOS takes the request only from an
    /// app still in front); said behind, the system is asked or let go at
    /// once. Coming back to the front lets go of whatever was kept going.
    pub async fn background_busy(&self, label: Option<&str>) -> Result<()> {
        let _: Value = self.run("backgroundBusy", json!({ "label": label })).await?;
        Ok(())
    }

    /// Whether the app is in front now.
    pub async fn app_foreground(&self) -> Result<bool> {
        let answer: Foreground = self.run("appForeground", NO_ARGS).await?;
        Ok(answer.foreground)
    }

    /// Whether the app is in front and the phone's protected data (HealthKit,
    /// keychain) is readable.
    pub async fn app_state(&self) -> Result<(bool, bool)> {
        let answer: Foreground = self.run("appForeground", NO_ARGS).await?;
        Ok((answer.foreground, answer.protected_data_available))
    }

    /// Stop asking for background passes (iOS cancels its refresh and
    /// overnight tasks; Android's worker is a no-op).
    pub async fn background_cancel(&self) -> Result<()> {
        let _: Value = self.run("backgroundCancel", NO_ARGS).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channel_says_what_the_native_side_sends() {
        let read = |text: &str| event(&InvokeResponseBody::Json(text.into()));
        assert_eq!(
            read(r#"{"kind":"pass","id":"a","seconds":30}"#),
            Some(BackgroundEvent::Pass { id: "a".into(), seconds: 30 })
        );
        assert_eq!(
            read(r#"{"kind":"expired","id":"a"}"#),
            Some(BackgroundEvent::Expired { id: "a".into() })
        );
        assert_eq!(read(r#"{"kind":"foreground"}"#), Some(BackgroundEvent::Foreground));
        assert_eq!(read(r#"{"kind":"background"}"#), Some(BackgroundEvent::Background));
        assert_eq!(read("nonsense"), None);
    }

    #[test]
    fn the_native_foreground_answer_reads_camel_case_and_protected_data() {
        let answer: Foreground =
            serde_json::from_str(r#"{"foreground":true,"protectedDataAvailable":false}"#).unwrap();
        assert!(answer.foreground);
        assert!(!answer.protected_data_available);
        let old: Foreground = serde_json::from_str(r#"{"foreground":false}"#).unwrap();
        assert!(!old.foreground);
        assert!(old.protected_data_available, "an older phone's answer defaults to readable");
    }

    #[test]
    fn a_wake_is_sent_in_the_shape_the_native_side_reads() {
        assert_eq!(
            serde_json::to_value(Wake { at: Some(100), overnight: true }).unwrap(),
            json!({ "at": 100, "overnight": true })
        );
        assert_eq!(
            serde_json::to_value(Wake { at: None, overnight: false }).unwrap(),
            json!({ "overnight": false })
        );
    }
}
