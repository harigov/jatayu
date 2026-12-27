//! Pushes to the phone app through the project's relay (`docs/relay.md`),
//! which needs no key of the person's own.
//!
//! The phone registers with the relay and gets a *pass*; it gives the pass to
//! the computer with the public key it made. The computer seals each
//! notification for that phone, exactly as it does for a browser
//! ([`super::crypto::encrypt`]), and posts it to the relay with the pass. The
//! relay and Apple see that something was sent, not what.
//!
//! The relay's address is built in ([`URL`]), never taken from a phone: a
//! paired device does not get to say where this computer posts to.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{Payload, PayloadKind, SEND_TIMEOUT, Sent, Urgency, clip, crypto};

/// The relay every build uses: the one line of `push-relay.txt`. Empty -- until
/// the project's has an address -- means the phone app is reached with a key of
/// the person's own, as before. A file and not a variable of the build's,
/// because the Tauri CLI hands Xcode's build of the iPhone app none of those.
const URL: &str = include_str!("../../push-relay.txt");

/// The app the relay pushes to: the project's. One somebody builds under
/// another id is reached with an Apple key of their own. Who runs a relay for
/// their own app changes this with the address.
pub const APP: &str = "app.jatayu.Jatayu";

/// The most a sealed notification may be before sealing, in bytes. The relay
/// takes 3,600 characters of base64url, and sealing adds 103 bytes.
pub(super) const MAX_PLAIN_BYTES: usize = 2_500;

/// The longest pass kept.
pub(super) const MAX_PASS_CHARS: usize = 2_048;

/// How long before trying a second time a relay that did not answer, as it
/// does not for the seconds an update of it takes.
const AGAIN_AFTER: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 3_000 });

/// The relay's address, if this build has one.
pub fn url() -> Option<&'static str> {
    // A test names its own, or has none: never the real one.
    if cfg!(test) {
        return None;
    }
    Some(URL.trim().trim_end_matches('/')).filter(|u| !u.is_empty())
}

/// What the relay gave a phone to be reached by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pass {
    pub pass: String,
    /// When it stops working, in seconds since 1970.
    pub expires: i64,
}

/// Ask the relay for a pass, as the phone app does for itself. `platform` is
/// `"ios"`, `"ios-voip"` or `"android"`; an error is a sentence for the
/// person.
pub async fn register(
    relay: &str,
    platform: &str,
    token: &str,
    sandbox: bool,
) -> Result<Pass, String> {
    const FAILED: &str = "Jatayu’s notification service could not be reached. It is tried again \
                          the next time the app opens";
    let response = crate::http::public_client()
        .map_err(|e| e.message)?
        .post(format!("{relay}/v1/phones"))
        .timeout(SEND_TIMEOUT)
        .json(&json!({ "platform": platform, "token": token, "sandbox": sandbox }))
        .send()
        .await
        .map_err(|e| {
            tracing::info!(error = %e.without_url(), "the relay was not reached");
            FAILED.to_string()
        })?;
    let status = response.status();
    if !status.is_success() {
        tracing::info!(%status, "the relay gave no pass");
        return Err(FAILED.to_string());
    }
    response.json().await.map_err(|_| FAILED.to_string())
}

/// What the phone is sealed: what it shows, what a tap opens, and for a call
/// the call it rings for. Never a call's token, as with Apple: the app proves
/// itself by being signed in.
pub(super) fn plain(payload: &Payload) -> Result<Vec<u8>, String> {
    let url = match (&payload.call, payload.kind) {
        (Some(call), PayloadKind::Call) => format!("/?call={call}"),
        _ => payload.url.clone(),
    };
    let mut words = json!({
        "kind": super::apns::kind_name(payload.kind),
        "title": payload.title,
        "thread": super::apns::kind_name(payload.kind),
        "tag": payload.tag,
        "url": url,
    });
    // Left out rather than `null`, which Android's JSON reads as the word.
    if let Some(body) = &payload.body {
        words["body"] = body.clone().into();
    }
    if let Some(call) = &payload.call {
        words["call"] = call.clone().into();
    }
    if let Some(conversation) = payload.conversation {
        words["conversation"] = conversation.to_string().into();
    }
    // Moments in seconds, as the phone keeps them: what to cancel, or the one
    // reminder this is, which the phone may have scheduled and shows once.
    match (payload.kind, payload.stands_for.as_slice()) {
        (PayloadKind::Withdraw, gone) => {
            let gone = gone.iter().map(|h| json!({ "key": h.key, "at": h.at.as_second() }));
            words["withdraw"] = gone.collect::<Vec<_>>().into();
        }
        (_, [one]) => words["at"] = one.at.as_second().into(),
        _ => {}
    }
    serde_json::to_vec(&words).map_err(|e| e.to_string())
}

/// Post one sealed notification with the phone's `pass`.
pub(super) async fn send(
    relay: &str,
    pass: &str,
    sealed: &[u8],
    collapse: &str,
    ttl: u32,
    urgency: Urgency,
) -> Sent {
    let body = json!({
        "sealed": crypto::encode_b64(sealed),
        "urgency": match urgency {
            Urgency::Quiet => "quiet",
            Urgency::Normal => "normal",
            Urgency::High => "urgent",
        },
        "collapse": collapse,
        "ttl": ttl,
    });
    let sent = post(relay, pass, &body).await;
    if !matches!(sent, Sent::Unsent(_)) {
        return sent;
    }
    // Sent twice, should the first have gone after all, it is one
    // notification: the second has the same collapse id.
    tokio::time::sleep(AGAIN_AFTER).await;
    post(relay, pass, &body).await
}

async fn post(relay: &str, pass: &str, body: &serde_json::Value) -> Sent {
    let client = match crate::http::public_client() {
        Ok(client) => client,
        Err(e) => return Sent::Failed(e.message),
    };
    let request =
        client.post(format!("{relay}/v1/push")).timeout(SEND_TIMEOUT).bearer_auth(pass).json(body);
    let response = match request.send().await {
        Ok(response) => response,
        Err(e) => {
            let why = e.without_url();
            return Sent::Unsent(format!("the notification service could not be reached: {why}"));
        }
    };
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        return Sent::Ok;
    }
    let said: serde_json::Value = response.json().await.unwrap_or_default();
    let why = said["message"].as_str().map_or_else(
        || format!("the notification service answered {status}"),
        |m| format!("the notification service said: {}", clip(m, 200)),
    );
    match (status, said["error"].as_str().unwrap_or_default()) {
        (410, "gone") => Sent::Gone,
        (401, _) => Sent::NewPass,
        (429 | 500..=599, code) if code != "platform_refused" => Sent::Unsent(why),
        _ => Sent::Failed(why),
    }
}

/// The id a newer notification for the same thing replaces the older one by:
/// on Apple's side and in the app's own notification centre. A hash, because
/// the relay and Apple see it, and a tag can say what a notice is about.
pub fn collapse_id(tag: &str) -> String {
    Sha256::digest(tag.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect()
}
