//! Calls ringing the phone: the VoIP token an iPhone registers with PushKit,
//! and the answers and endings that come back from the system's call screen.
//!
//! The shell decides what a call is and which conversation it opens
//! (`jatayu-app/src/phone/calls.rs`); this only carries the commands between
//! it and the native side. An iPhone takes a VoIP push through PushKit and
//! shows it with CallKit; Android takes an FCM data message and shows a
//! full-screen ringing notification. Both answer with `answer` or `end`, sent
//! through [`Phone::watch_calls`] or kept for [`Phone::take_call_action`].

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{
    Runtime,
    ipc::{Channel, InvokeResponseBody},
};

use crate::{NO_ARGS, Phone, Result};

/// What PushKit gave this iPhone to be reached by for calls: lower-case hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoipToken {
    pub token: String,
}

/// What the person did on the system's call screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallAction {
    /// `answer` or `end`.
    pub action: String,
    /// The call it was for.
    pub call: String,
}

/// The action in what the native side sent through the watcher's channel.
fn call_action(body: &InvokeResponseBody) -> Option<CallAction> {
    match body {
        InvokeResponseBody::Json(text) => serde_json::from_str::<CallAction>(text).ok(),
        InvokeResponseBody::Raw(_) => None,
    }
}

impl<R: Runtime> Phone<R> {
    /// iOS: register with PushKit for VoIP pushes and answer this iPhone's
    /// token. Android answers [`crate::Error::Unsupported`].
    pub async fn register_voip(&self) -> Result<VoipToken> {
        self.run("registerVoip", NO_ARGS).await
    }

    /// From now on call `on_call` with each answer or end from the system's
    /// call screen while the app runs.
    pub async fn watch_calls(
        &self,
        on_call: impl Fn(CallAction) + Send + Sync + 'static,
    ) -> Result<()> {
        let channel = Channel::<Value>::new(move |body| {
            if let Some(action) = call_action(&body) {
                on_call(action);
            }
            Ok(())
        });
        // `handler`, as every other watcher's channel is called on both sides.
        let _: Value = self.run("watchCalls", serde_json::json!({ "handler": channel })).await?;
        Ok(())
    }

    /// The last answer or end that happened before anything was watching
    /// (the app was started by a ring), handed out once.
    pub async fn take_call_action(&self) -> Result<Option<CallAction>> {
        self.run("takeCallAction", NO_ARGS).await
    }

    /// Close the system's ringing or in-call screen for `call`. Resolves even
    /// for a call the system no longer knows.
    pub async fn end_call(&self, call: &str) -> Result<()> {
        let _: Value = self.run("endCall", serde_json::json!({ "call": call })).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voip_token_reads_what_the_phone_sends() {
        let token: VoipToken = serde_json::from_str(r#"{"token":"ab12"}"#).unwrap();
        assert_eq!(token.token, "ab12");
    }

    #[test]
    fn a_call_action_is_the_action_and_call() {
        let answer: CallAction =
            serde_json::from_str(r#"{"action":"answer","call":"c1"}"#).unwrap();
        assert_eq!((answer.action.as_str(), answer.call.as_str()), ("answer", "c1"));
        let ended: CallAction = serde_json::from_str(r#"{"action":"end","call":"c2"}"#).unwrap();
        assert_eq!((ended.action.as_str(), ended.call.as_str()), ("end", "c2"));
        let none: Option<CallAction> = serde_json::from_str("null").unwrap();
        assert_eq!(none, None);
    }

    #[test]
    fn an_action_is_read_from_the_channels_message() {
        let json = |text: &str| InvokeResponseBody::Json(text.into());
        assert_eq!(
            call_action(&json(r#"{"action":"answer","call":"c1"}"#)),
            Some(CallAction { action: "answer".into(), call: "c1".into() })
        );
        assert_eq!(call_action(&json(r#"{"action":"mute"}"#)), None);
        assert_eq!(call_action(&json("nonsense")), None);
        assert_eq!(call_action(&InvokeResponseBody::Raw(vec![1])), None);
    }
}
