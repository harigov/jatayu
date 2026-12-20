//! Apple's push service (APNs), for the iPhone app.
//!
//! An HTTP/2 request for each push, with a short-lived token signed by the
//! developer's key (a `.p8` file). `jatayu-service`'s `push/apns.rs` speaks
//! the same protocol with a key of the person's own, and shows readable
//! words; here they are sealed, and the app's notification service extension
//! opens them on the phone.

use std::sync::Mutex;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use serde_json::json;

use super::{Later, Outcome, Platform, Push, Urgency};
use crate::pass::Address;

/// How long a signed token is used for: Apple refuses one older than an
/// hour, and one made more often than every twenty minutes.
const TOKEN_KEPT_SECONDS: i64 = 40 * 60;

/// Shown when the phone cannot open what was sealed for it.
const TITLE: &str = "Jatayu";
const WORDS: &str = "You have a new notification.";

/// Where Apple takes pushes, by environment.
#[derive(Debug, Clone)]
pub struct Hosts {
    pub production: String,
    pub sandbox: String,
}

impl Default for Hosts {
    fn default() -> Self {
        Self {
            production: "https://api.push.apple.com".into(),
            sandbox: "https://api.sandbox.push.apple.com".into(),
        }
    }
}

pub struct Apple {
    http: reqwest::Client,
    hosts: Hosts,
    key: EcdsaKeyPair,
    key_id: String,
    team_id: String,
    /// The app's bundle id. Never the caller's to choose.
    topic: String,
    /// The token in use, and when it was signed.
    signed: Mutex<Option<(String, i64)>>,
}

/// How Apple answered one request.
enum Answer {
    Ok,
    Unregistered,
    /// Not a phone this environment knows.
    BadDevice,
    /// The key may only be used in the other environment.
    WrongKey,
    /// The signed token is too old.
    Expired,
    Down(String),
    Refused(String),
}

const WRONG_KEY: &str = "the key is not for this environment of Apple's: \
                         make one for both Sandbox and Production";

impl Apple {
    /// `key` is the `.p8` file's text, or only the base64 inside it.
    pub fn new(
        http: reqwest::Client,
        hosts: Hosts,
        key: &str,
        key_id: &str,
        team_id: &str,
        topic: &str,
    ) -> Result<Self, String> {
        for (id, what) in [(key_id, "key id"), (team_id, "team id")] {
            if id.len() != 10 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(format!("Apple's {what} is 10 letters and digits, not {id:?}"));
            }
        }
        if topic.is_empty() || !topic.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(format!("{topic:?} is not an app's bundle id"));
        }
        let unreadable = "the Apple key could not be read: it must be the text of the .p8 file \
                          Apple made for push notifications";
        let base64: String = key
            .lines()
            .filter(|line| !line.trim_start().starts_with("-----"))
            .flat_map(str::split_whitespace)
            .collect();
        let der = STANDARD_NO_PAD.decode(base64.trim_end_matches('=')).map_err(|_| unreadable)?;
        let key =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &SystemRandom::new())
                .map_err(|_| unreadable)?;
        Ok(Self {
            http,
            hosts,
            key,
            key_id: key_id.to_ascii_uppercase(),
            team_id: team_id.to_ascii_uppercase(),
            topic: topic.into(),
            signed: Mutex::default(),
        })
    }

    /// The token that says this is the developer, made again once it is old.
    fn signed(&self, now: i64) -> Result<String, String> {
        let mut kept = self.signed.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((token, made)) = kept.as_ref()
            && (0..TOKEN_KEPT_SECONDS).contains(&(now - made))
        {
            return Ok(token.clone());
        }
        let part = |v: serde_json::Value| URL_SAFE_NO_PAD.encode(v.to_string());
        let said = format!(
            "{}.{}",
            part(json!({ "alg": "ES256", "kid": self.key_id })),
            part(json!({ "iss": self.team_id, "iat": now })),
        );
        let signature = self
            .key
            .sign(&SystemRandom::new(), said.as_bytes())
            .map_err(|_| "could not sign for Apple".to_string())?;
        let token = format!("{said}.{}", URL_SAFE_NO_PAD.encode(signature));
        *kept = Some((token.clone(), now));
        Ok(token)
    }

    /// Drop the token Apple called too old, unless it was replaced already.
    fn drop_signed(&self, old: &str) {
        let mut kept = self.signed.lock().unwrap_or_else(|e| e.into_inner());
        if kept.as_ref().is_some_and(|(token, _)| token == old) {
            *kept = None;
        }
    }

    /// One push to one environment, signing again once if Apple says the
    /// token is too old.
    async fn ask(&self, sandbox: bool, device: &str, push: &Push, voip: bool) -> Answer {
        for _ in 0..2 {
            let token = match self.signed(crate::now()) {
                Ok(token) => token,
                Err(why) => return Answer::Refused(why),
            };
            match self.request(sandbox, device, push, &token, voip).await {
                Answer::Expired => self.drop_signed(&token),
                answer => return answer,
            }
        }
        Answer::Refused("Apple said a token just signed was too old: check the clock".into())
    }

    async fn request(
        &self,
        sandbox: bool,
        device: &str,
        push: &Push,
        token: &str,
        voip: bool,
    ) -> Answer {
        let host = if sandbox { &self.hosts.sandbox } else { &self.hosts.production };
        let quiet = push.urgency == Urgency::Quiet;
        let topic = if voip { format!("{}.voip", self.topic) } else { self.topic.clone() };
        let mut request = self
            .http
            .post(format!("{host}/3/device/{device}"))
            .bearer_auth(token)
            .header("apns-topic", topic)
            .header("apns-push-type", if voip { "voip" } else { "alert" })
            .header("apns-priority", if voip || !quiet { "10" } else { "5" })
            .header("apns-expiration", (crate::now() + i64::from(push.ttl)).to_string())
            .json(&if voip { voip_body(push) } else { body(push) });
        if !voip && let Some(collapse) = &push.collapse {
            request = request.header("apns-collapse-id", collapse);
        }
        let response = match request.send().await {
            Ok(response) => response,
            // Without the URL, which has the phone's address in it.
            Err(e) => return Answer::Down(format!("Apple was not reached: {}", e.without_url())),
        };
        let status = response.status().as_u16();
        if status == 200 {
            return Answer::Ok;
        }
        let reason = response
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v["reason"].as_str().map(str::to_string))
            .unwrap_or_default();
        match (status, reason.as_str()) {
            (410, _) => Answer::Unregistered,
            (_, "BadDeviceToken") => Answer::BadDevice,
            (_, "BadEnvironmentKeyInToken") => Answer::WrongKey,
            (403, "ExpiredProviderToken") => Answer::Expired,
            (429 | 500..=599, _) => Answer::Down(format!("Apple answered {status} {reason}")),
            _ => Answer::Refused(format!("Apple answered {status} {reason}")),
        }
    }

    async fn push(&self, to: &Address, push: &Push, voip: bool) -> Outcome {
        // A phone can be wrong about which environment it is in, so the other
        // is tried before it is taken to be gone.
        let first = self.ask(to.sandbox, &to.token, push, voip).await;
        if !matches!(first, Answer::BadDevice | Answer::WrongKey) {
            return outcome(first);
        }
        match (first, self.ask(!to.sandbox, &to.token, push, voip).await) {
            (Answer::BadDevice, Answer::BadDevice) => Outcome::Gone,
            // One environment does not know the phone and the key is not for
            // the other: that is the key's fault, not the phone's.
            (_, Answer::BadDevice | Answer::WrongKey) => Outcome::Refused(WRONG_KEY.into()),
            (_, second) => outcome(second),
        }
    }
}

fn outcome(answer: Answer) -> Outcome {
    match answer {
        Answer::Ok => Outcome::Sent,
        Answer::Unregistered | Answer::BadDevice => Outcome::Gone,
        Answer::WrongKey => Outcome::Refused(WRONG_KEY.into()),
        Answer::Expired => Outcome::Refused("Apple called the token too old".into()),
        Answer::Down(why) => Outcome::Down(why),
        Answer::Refused(why) => Outcome::Refused(why),
    }
}

/// What Apple is sent. `mutable-content` is what lets the app's extension put
/// the sealed words in place of the fixed ones before anything is shown.
fn body(push: &Push) -> serde_json::Value {
    let mut aps = json!({
        "alert": { "title": TITLE, "body": WORDS },
        "mutable-content": 1,
        "interruption-level": match push.urgency {
            Urgency::Quiet => "passive",
            Urgency::Normal => "active",
            Urgency::Urgent => "time-sensitive",
        },
    });
    if push.urgency != Urgency::Quiet {
        aps["sound"] = "default".into();
    }
    json!({ "aps": aps, "jatayu": { "sealed": push.sealed } })
}

/// What Apple is sent for a VoIP push: no `aps`, since PushKit wakes the app
/// and CallKit shows the call, and the app opens the sealed payload itself.
fn voip_body(push: &Push) -> serde_json::Value {
    json!({ "jatayu": { "sealed": push.sealed } })
}

impl Platform for Apple {
    fn name(&self) -> &'static str {
        "ios"
    }

    /// Hex. Apple says not to count on a length; today's are 64 digits.
    fn token(&self, token: &str) -> Option<String> {
        let fits = (32..=400).contains(&token.len()) && token.len().is_multiple_of(2);
        (fits && token.bytes().all(|b| b.is_ascii_hexdigit())).then(|| token.to_ascii_lowercase())
    }

    fn send<'a>(&'a self, to: &'a Address, push: &'a Push) -> Later<'a, Outcome> {
        Box::pin(self.push(to, push, false))
    }

    /// Pushes to a phone that cannot exist: Apple checks who is asking before
    /// it looks at the phone, so "no such phone" means the key was accepted.
    fn check(&self) -> Later<'_, Outcome> {
        Box::pin(async {
            let nobody = "0".repeat(64);
            let push =
                Push { sealed: String::new(), urgency: Urgency::Quiet, collapse: None, ttl: 0 };
            for sandbox in [false, true] {
                match self.ask(sandbox, &nobody, &push, false).await {
                    Answer::BadDevice | Answer::Unregistered | Answer::Ok => {}
                    answer => return outcome(answer),
                }
            }
            Outcome::Sent
        })
    }
}

/// Apple's VoIP push service (PushKit), for a call that rings the iPhone.
///
/// The same key and settings as [`Apple`], and the same signed token; only
/// the topic, headers and body differ. The app's PushKit callback reports the
/// call to CallKit, which is what rings when the phone is locked.
pub struct AppleVoip {
    inner: Apple,
}

impl AppleVoip {
    /// `key` is the `.p8` file's text, or only the base64 inside it.
    pub fn new(
        http: reqwest::Client,
        hosts: Hosts,
        key: &str,
        key_id: &str,
        team_id: &str,
        topic: &str,
    ) -> Result<Self, String> {
        Ok(Self { inner: Apple::new(http, hosts, key, key_id, team_id, topic)? })
    }
}

impl Platform for AppleVoip {
    fn name(&self) -> &'static str {
        "ios-voip"
    }

    fn token(&self, token: &str) -> Option<String> {
        self.inner.token(token)
    }

    fn send<'a>(&'a self, to: &'a Address, push: &'a Push) -> Later<'a, Outcome> {
        Box::pin(self.inner.push(to, push, true))
    }

    /// Apple's key is the same one, so its check is Apple's check.
    fn check(&self) -> Later<'_, Outcome> {
        self.inner.check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routes::MAX_SEALED_CHARS;

    #[test]
    fn the_longest_notification_fits_in_what_apple_takes() {
        let push = Push {
            sealed: "A".repeat(MAX_SEALED_CHARS),
            urgency: Urgency::Urgent,
            collapse: None,
            ttl: 0,
        };
        let bytes = serde_json::to_vec(&body(&push)).unwrap();
        assert!(bytes.len() <= 4096, "{}", bytes.len());
    }

    #[test]
    fn a_quiet_one_makes_no_sound_and_an_urgent_one_is_time_sensitive() {
        let push = |urgency| Push { sealed: "x".into(), urgency, collapse: None, ttl: 0 };
        let quiet = body(&push(Urgency::Quiet));
        assert_eq!(quiet["aps"]["interruption-level"], "passive");
        assert!(quiet["aps"].get("sound").is_none());
        let urgent = body(&push(Urgency::Urgent));
        assert_eq!(urgent["aps"]["interruption-level"], "time-sensitive");
        assert_eq!(urgent["aps"]["sound"], "default");
        assert_eq!(urgent["aps"]["mutable-content"], 1);
        assert_eq!(urgent["jatayu"]["sealed"], "x");
    }
}
