//! A conversation with the assistant, shown live outside the app: the
//! Dynamic Island and the Lock Screen on an iPhone (a Live Activity), the
//! status bar and the ongoing notification on Android (a Live Update, from
//! Android 16; a richer ongoing notification before it).
//!
//! What is shown is only what the conversation is doing -- starting,
//! listening, hearing, thinking, speaking, waiting on a click -- whether the
//! microphone is muted, and how long it has gone on. Never a word of it: the
//! Lock Screen is seen by whoever holds the phone, and the app lock is there
//! to keep the conversation from them. Two buttons, Mute (or Unmute) and End,
//! come back to the app through [`Phone::watch_live`].
//!
//! The shell sends the whole state each time ([`Phone::live_voice`]), and
//! `None` when the conversation is over; each call replaces the last.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{
    Runtime,
    ipc::{Channel, InvokeResponseBody},
};

use crate::{Phone, Result};

/// What a conversation is doing, as the island draws it. Fewer than the
/// session's own states (`jatayu_service::voice::VoiceState`): the island has
/// a word and a mark for each, and some of the session's look the same from
/// outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LivePhase {
    /// The models are loading.
    Starting,
    /// Waiting for the person to talk -- or for a yes or a no.
    Listening,
    /// The person is talking.
    Hearing,
    /// What they said is being understood and answered.
    Thinking,
    /// The assistant is talking.
    Speaking,
    /// The assistant waits on something only a tap in the app can answer.
    Waiting,
    /// The microphone was taken -- a phone call, another app -- and the
    /// conversation waits for it to be back.
    Paused,
}

/// The whole of what the island shows. On the wire as
/// `{"phase":"listening","muted":false,"sinceMs":1765900000000}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveVoice {
    pub phase: LivePhase,
    /// Nothing the person says is heard.
    pub muted: bool,
    /// When the conversation began, in milliseconds since the Unix epoch: the
    /// island counts up from it by itself, so the shell need not send a tick.
    pub since_ms: i64,
}

/// A button pressed on the island or the notification. Sent by the native
/// side as `{"action":"mute"}` or `{"action":"end"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LivePress {
    /// Mute, or unmute: the other of what the island last showed.
    Mute,
    /// End the conversation.
    End,
}

#[derive(Deserialize)]
struct Pressed {
    action: LivePress,
}

/// The press in what the native side sent through the watcher's channel;
/// none for anything else.
fn pressed(body: &InvokeResponseBody) -> Option<LivePress> {
    match body {
        InvokeResponseBody::Json(text) => {
            serde_json::from_str::<Pressed>(text).ok().map(|p| p.action)
        }
        InvokeResponseBody::Raw(_) => None,
    }
}

#[derive(Serialize)]
struct LiveArgs {
    live: Option<LiveVoice>,
}

impl<R: Runtime> Phone<R> {
    /// Show the conversation live, change what is shown, or -- `None` --
    /// take it down. Answers an error where the phone cannot show it (an
    /// iPhone before iOS 16.2 or with Live Activities turned off for the
    /// app), which the shell lives with: the conversation goes on regardless.
    pub async fn live_voice(&self, live: Option<LiveVoice>) -> Result<()> {
        let _: Value = self.run("liveVoice", LiveArgs { live }).await?;
        Ok(())
    }

    /// From now on call `on_press` with each button pressed on the island or
    /// the notification, while the app runs. Called once, as the app starts.
    pub async fn watch_live(
        &self,
        on_press: impl Fn(LivePress) + Send + Sync + 'static,
    ) -> Result<()> {
        let channel = Channel::<Value>::new(move |body| {
            if let Some(press) = pressed(&body) {
                on_press(press);
            }
            Ok(())
        });
        let _: Value = self.run("watchLive", serde_json::json!({ "handler": channel })).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_is_sent_in_the_shape_both_phones_read() {
        let live =
            LiveVoice { phase: LivePhase::Speaking, muted: true, since_ms: 1_765_900_000_000 };
        assert_eq!(
            serde_json::to_value(LiveArgs { live: Some(live) }).unwrap(),
            serde_json::json!({
                "live": { "phase": "speaking", "muted": true, "sinceMs": 1_765_900_000_000_i64 }
            })
        );
        assert_eq!(
            serde_json::to_value(LiveArgs { live: None }).unwrap(),
            serde_json::json!({ "live": null })
        );
    }

    #[test]
    fn every_phase_has_the_name_the_phones_know() {
        let names: Vec<Value> = [
            LivePhase::Starting,
            LivePhase::Listening,
            LivePhase::Hearing,
            LivePhase::Thinking,
            LivePhase::Speaking,
            LivePhase::Waiting,
            LivePhase::Paused,
        ]
        .into_iter()
        .map(|p| serde_json::to_value(p).unwrap())
        .collect();
        assert_eq!(
            names,
            ["starting", "listening", "hearing", "thinking", "speaking", "waiting", "paused"]
                .map(Value::from)
                .to_vec()
        );
    }

    #[test]
    fn a_press_is_the_action_in_the_channels_message() {
        let json = |text: &str| InvokeResponseBody::Json(text.into());
        assert_eq!(pressed(&json(r#"{"action":"mute"}"#)), Some(LivePress::Mute));
        assert_eq!(pressed(&json(r#"{"action":"end"}"#)), Some(LivePress::End));
        assert_eq!(pressed(&json(r#"{"action":"dance"}"#)), None);
        assert_eq!(pressed(&json("{}")), None);
        assert_eq!(pressed(&InvokeResponseBody::Raw(vec![1])), None);
    }
}
