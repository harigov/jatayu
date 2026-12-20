//! Google's push service (FCM HTTP v1), for the Android app.
//!
//! FCM takes a data message that wakes the app, which opens the sealed
//! payload itself; a call's payload makes the app post a full-screen ringing
//! notification. The relay authenticates with an access token made from a
//! service account's key, or taken from the metadata server when it runs on
//! Cloud Run.

use std::sync::Mutex;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};

use super::{Later, Outcome, Platform, Push, Urgency};
use crate::pass::Address;

/// What an access token may do: post messages through FCM.
const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";

/// How long a signed service-account token asks to live.
const JWT_SECONDS: i64 = 3600;

/// A token is refreshed this long before Google says it expires.
const REFRESH_BEFORE_SECONDS: i64 = 5 * 60;

/// Where the metadata server hands out the default service account's token.
const DEFAULT_METADATA: &str =
    "http://metadata.google.internal/computeMetadata/v1/instance/service-accounts/default/token";

/// Where FCM takes messages for a project.
const DEFAULT_FCM: &str = "https://fcm.googleapis.com";

/// The push service's endpoints, so a test can stand in for them.
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// The base of FCM's HTTP v1 API.
    pub fcm: String,
    /// The metadata server's token URL, used when no credentials are given.
    pub metadata: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self { fcm: DEFAULT_FCM.into(), metadata: DEFAULT_METADATA.into() }
    }
}

struct ServiceAccount {
    client_email: String,
    token_uri: String,
    key: RsaKeyPair,
}

pub struct Google {
    http: reqwest::Client,
    project: String,
    endpoints: Endpoints,
    credentials: Option<ServiceAccount>,
    /// The access token in use, and when it expires, in seconds since 1970.
    tokens: Mutex<Option<(String, i64)>>,
}

impl Google {
    /// `project` is the Firebase/GCP project id; `credentials` is a service
    /// account key's JSON text or a path to it. Without credentials the
    /// metadata server's default service account is used, as on Cloud Run.
    pub fn new(
        http: reqwest::Client,
        project: &str,
        credentials: Option<&str>,
    ) -> Result<Self, String> {
        Self::with_endpoints(http, project, credentials, Endpoints::default())
    }

    pub fn with_endpoints(
        http: reqwest::Client,
        project: &str,
        credentials: Option<&str>,
        endpoints: Endpoints,
    ) -> Result<Self, String> {
        if project.is_empty() || !project.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(format!("{project:?} is not a Google Cloud project id"));
        }
        let credentials = credentials.map(read_credentials).transpose()?;
        Ok(Self { http, project: project.into(), endpoints, credentials, tokens: Mutex::default() })
    }

    async fn access_token(&self, now: i64) -> Result<String, Outcome> {
        {
            let kept = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((token, expires_at)) = kept.as_ref()
                && now + REFRESH_BEFORE_SECONDS < *expires_at
            {
                return Ok(token.clone());
            }
        }
        let (token, expires_at) = match &self.credentials {
            Some(account) => self.token_from_account(account, now).await?,
            None => self.token_from_metadata(now).await?,
        };
        let mut kept = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        *kept = Some((token.clone(), expires_at));
        Ok(token)
    }

    async fn token_from_account(
        &self,
        account: &ServiceAccount,
        now: i64,
    ) -> Result<(String, i64), Outcome> {
        let assertion = signed_jwt(account, now).map_err(Outcome::Refused)?;
        let form = format!(
            "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={assertion}"
        );
        let response = self
            .http
            .post(&account.token_uri)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(form)
            .send()
            .await
            .map_err(|e| {
                Outcome::Down(format!(
                    "Google's token service was not reached: {}",
                    e.without_url()
                ))
            })?;
        read_token(response, now).await
    }

    async fn token_from_metadata(&self, now: i64) -> Result<(String, i64), Outcome> {
        let response = self
            .http
            .get(&self.endpoints.metadata)
            .header("Metadata-Flavor", "Google")
            .send()
            .await
            .map_err(|e| {
                Outcome::Down(format!("the metadata server was not reached: {}", e.without_url()))
            })?;
        read_token(response, now).await
    }

    async fn send_push(&self, to: &Address, push: &Push) -> Outcome {
        let token = match self.access_token(crate::now()).await {
            Ok(token) => token,
            Err(outcome) => return outcome,
        };
        let url = format!(
            "{}/v1/projects/{}/messages:send",
            self.endpoints.fcm.trim_end_matches('/'),
            self.project
        );
        let response = match self
            .http
            .post(url)
            .bearer_auth(&token)
            .json(&message(&to.token, push))
            .send()
            .await
        {
            Ok(response) => response,
            Err(e) => return Outcome::Down(format!("Google was not reached: {}", e.without_url())),
        };
        let status = response.status().as_u16();
        if status == 200 {
            return Outcome::Sent;
        }
        let body = response.json::<Value>().await.unwrap_or(Value::Null);
        outcome(status, &body)
    }
}

async fn read_token(response: reqwest::Response, now: i64) -> Result<(String, i64), Outcome> {
    let status = response.status().as_u16();
    if status != 200 {
        return Err(if status == 429 || (500..=599).contains(&status) {
            Outcome::Down(format!("Google's token service answered {status}"))
        } else {
            Outcome::Refused(format!("Google's token service answered {status}"))
        });
    }
    let body = response.json::<Value>().await.map_err(|e| {
        Outcome::Down(format!("Google's token answer was not JSON: {}", e.without_url()))
    })?;
    let token = body["access_token"]
        .as_str()
        .ok_or_else(|| Outcome::Refused("Google's token answer had no access_token".into()))?
        .to_string();
    let lifetime = body["expires_in"]
        .as_i64()
        .or_else(|| body["expires_in"].as_u64().map(|v| v.min(i64::MAX as u64) as i64))
        .unwrap_or(JWT_SECONDS);
    Ok((token, now + lifetime.max(0)))
}

fn read_credentials(text: &str) -> Result<ServiceAccount, String> {
    let json_text = if text.trim_start().starts_with('{') {
        text.to_string()
    } else {
        std::fs::read_to_string(text)
            .map_err(|_| "the Google credentials file could not be read".to_string())?
    };
    let unreadable = "the Google credentials are not a service account key's JSON";
    let value: Value = serde_json::from_str(&json_text).map_err(|_| unreadable.to_string())?;
    let field = |name: &str| {
        value.get(name).and_then(Value::as_str).map(str::to_string).filter(|s| !s.is_empty())
    };
    let client_email = field("client_email").ok_or(unreadable.to_string())?;
    let private_key = field("private_key").ok_or(unreadable.to_string())?;
    let token_uri =
        field("token_uri").unwrap_or_else(|| "https://oauth2.googleapis.com/token".to_string());
    let unreadable_key = "the Google service account key could not be read";
    let base64: String = private_key
        .lines()
        .filter(|line| !line.trim_start().starts_with("-----"))
        .flat_map(str::split_whitespace)
        .collect();
    let der = STANDARD_NO_PAD
        .decode(base64.trim_end_matches('='))
        .map_err(|_| unreadable_key.to_string())?;
    let key = RsaKeyPair::from_pkcs8(&der).map_err(|_| unreadable_key.to_string())?;
    Ok(ServiceAccount { client_email, token_uri, key })
}

fn signed_jwt(account: &ServiceAccount, now: i64) -> Result<String, String> {
    let part = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
    let said = format!(
        "{}.{}",
        part(json!({ "alg": "RS256", "typ": "JWT" })),
        part(json!({
            "iss": account.client_email,
            "scope": SCOPE,
            "aud": account.token_uri,
            "iat": now,
            "exp": now + JWT_SECONDS,
        })),
    );
    let mut signature = vec![0u8; account.key.public().modulus_len()];
    account
        .key
        .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), said.as_bytes(), &mut signature)
        .map_err(|_| "could not sign for Google".to_string())?;
    Ok(format!("{said}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

/// What FCM is sent: a data message with no words in it, the phone opening
/// the sealed payload itself. Quiet ones do not wake the app urgently.
fn message(token: &str, push: &Push) -> Value {
    let priority = match push.urgency {
        Urgency::Quiet => "NORMAL",
        Urgency::Normal | Urgency::Urgent => "HIGH",
    };
    let mut android = json!({ "priority": priority, "ttl": format!("{}s", push.ttl) });
    if let Some(collapse) = &push.collapse {
        android["collapse_key"] = collapse.clone().into();
    }
    json!({
        "message": {
            "token": token,
            "data": { "sealed": push.sealed },
            "android": android,
        }
    })
}

/// What an FCM error answer means. `UNREGISTERED` comes in a detail's
/// `errorCode`, while a plain invalid message is in `error.status`.
fn outcome(status: u16, body: &Value) -> Outcome {
    let detail = body
        .pointer("/error/details")
        .and_then(Value::as_array)
        .and_then(|details| details.iter().find_map(|d| d.get("errorCode").and_then(Value::as_str)))
        .unwrap_or_default();
    let error_status = body.pointer("/error/status").and_then(Value::as_str).unwrap_or_default();
    let reason = if detail.is_empty() { error_status } else { detail };
    match (status, reason) {
        // Only FCM's own word for a token that is no more: a bare 404 is
        // also a wrong project id or the API switched off, which must not
        // make every computer forget its phones.
        (_, "UNREGISTERED") => Outcome::Gone,
        (400, "INVALID_ARGUMENT") | (401 | 403, _) => {
            Outcome::Refused(format!("Google answered {status} {reason}"))
        }
        (429 | 500..=599, _) => Outcome::Down(format!("Google answered {status} {reason}")),
        _ => Outcome::Refused(format!("Google answered {status} {reason}")),
    }
}

impl Platform for Google {
    fn name(&self) -> &'static str {
        "android"
    }

    /// An FCM registration token: 1 to 4096 of A-Z a-z 0-9 _ : -.
    fn token(&self, token: &str) -> Option<String> {
        let valid_char = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'-');
        ((1..=4096).contains(&token.len()) && token.bytes().all(valid_char))
            .then(|| token.to_string())
    }

    fn send<'a>(&'a self, to: &'a Address, push: &'a Push) -> Later<'a, Outcome> {
        Box::pin(self.send_push(to, push))
    }

    /// Getting an access token is proof enough that the credentials work.
    fn check(&self) -> Later<'_, Outcome> {
        Box::pin(async {
            match self.access_token(crate::now()).await {
                Ok(_) => Outcome::Sent,
                Err(outcome) => outcome,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(urgency: Urgency) -> Push {
        Push { sealed: "c2VhbGVk".into(), urgency, collapse: None, ttl: 60 }
    }

    #[test]
    fn a_message_is_a_data_message_with_priority_and_ttl() {
        let quiet = message("tok:1_2-3", &example(Urgency::Quiet));
        assert_eq!(quiet["message"]["token"], "tok:1_2-3");
        assert_eq!(quiet["message"]["data"]["sealed"], "c2VhbGVk");
        assert_eq!(quiet["message"]["android"]["priority"], "NORMAL");
        assert_eq!(quiet["message"]["android"]["ttl"], "60s");
        assert!(quiet["message"]["android"].get("collapse_key").is_none());

        let normal = message("t", &example(Urgency::Normal));
        assert_eq!(normal["message"]["android"]["priority"], "HIGH");
        let urgent = message("t", &example(Urgency::Urgent));
        assert_eq!(urgent["message"]["android"]["priority"], "HIGH");

        let mut with_collapse = example(Urgency::Urgent);
        with_collapse.collapse = Some("n-1".into());
        let collapsed = message("t", &with_collapse);
        assert_eq!(collapsed["message"]["android"]["collapse_key"], "n-1");
    }

    #[test]
    fn fcm_errors_are_told_apart() {
        let unregistered = json!({ "error": {
            "code": 404,
            "status": "NOT_FOUND",
            "details": [{ "errorCode": "UNREGISTERED" }],
        }});
        assert_eq!(outcome(404, &unregistered), Outcome::Gone);
        let wrong_project = json!({ "error": { "code": 404, "status": "NOT_FOUND" } });
        assert_eq!(
            outcome(404, &wrong_project),
            Outcome::Refused("Google answered 404 NOT_FOUND".into()),
            "not a phone gone"
        );
        assert_eq!(
            outcome(
                400,
                &json!({ "error": {
                    "code": 400,
                    "status": "INVALID_ARGUMENT",
                    "details": [{ "errorCode": "INVALID_ARGUMENT" }],
                }}),
            ),
            Outcome::Refused("Google answered 400 INVALID_ARGUMENT".into()),
        );
        assert!(matches!(outcome(401, &json!({})), Outcome::Refused(_)));
        assert!(matches!(outcome(403, &json!({})), Outcome::Refused(_)));
        assert!(matches!(outcome(429, &json!({})), Outcome::Down(_)));
        assert!(matches!(outcome(503, &json!({})), Outcome::Down(_)));
        let gone_by_detail =
            outcome(400, &json!({ "error": { "details": [{ "errorCode": "UNREGISTERED" }] } }));
        assert_eq!(gone_by_detail, Outcome::Gone);
    }

    #[test]
    fn a_token_is_fcm_shaped_and_nothing_else() {
        let google = Google::new(crate::http_client().unwrap(), "jatayu-cloud", None).unwrap();
        assert_eq!(google.token("abcDEF012_-:xyz").as_deref(), Some("abcDEF012_-:xyz"));
        assert_eq!(google.token(""), None);
        assert_eq!(google.token("with space"), None);
        assert_eq!(google.token("with/slash"), None);
        assert_eq!(google.token(&"a".repeat(4096)).map(|t| t.len()), Some(4096));
        assert_eq!(google.token(&"a".repeat(4097)), None);
    }
}
