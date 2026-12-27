//! Pushes to the phone app through Apple's push service (APNs), with a key
//! of the person's own.
//!
//! Apple takes a notification for an app only from its developer, so there
//! is no key here that works for everybody: the person makes one at Apple
//! (a `.p8` file with a key id, and their team id), and Settings keeps it
//! sealed in the vault beside the phones ([`super::AppleKey`]). A push is
//! then an HTTP/2 request to Apple's host with a short-lived JWT signed by
//! that key.
//!
//! What Apple sees is unlike a browser's push: the notification is not
//! sealed for the phone, so Apple can read its title and body. What goes in
//! them follows the lock-screen rule of the notices
//! (`notices::channels::may_show_words`), and a ringing call's secret
//! ([`super::Payload::token`]) is never put in one.
//!
//! Only `api.push.apple.com` and `api.sandbox.push.apple.com` are posted to
//! ([`Apple`]); a test points them at a listener of its own.

use jiff::Timestamp;
use reqwest::header::HeaderValue;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use serde_json::json;

use super::{AppleKey, Payload, PayloadKind, Phone, Phones, SEND_TIMEOUT, Sent, Urgency, crypto};

/// How long Apple's provider token is kept before a new one is signed: it
/// refuses one older than an hour, and one renewed more often than every
/// twenty minutes.
pub(super) const TOKEN_KEPT_SECONDS: i64 = 40 * 60;

/// The most a notification may be, in bytes: Apple's limit for an alert.
pub(super) const MAX_BODY_BYTES: usize = 4096;

/// How long Apple keeps trying to deliver a VoIP call push, in seconds.
const VOIP_EXPIRATION_SECONDS: i64 = 45;

/// The most a key file may be, in characters: a `.p8` is a few hundred.
const MAX_KEY_CHARS: usize = 4096;

/// Where Apple takes pushes, by environment.
#[derive(Debug, Clone)]
pub(super) struct Apple {
    pub production: String,
    pub sandbox: String,
}

impl Default for Apple {
    fn default() -> Self {
        Self {
            production: "https://api.push.apple.com".into(),
            sandbox: "https://api.sandbox.push.apple.com".into(),
        }
    }
}

impl Apple {
    fn host(&self, sandbox: bool) -> &str {
        if sandbox { &self.sandbox } else { &self.production }
    }
}

/// The provider token kept between pushes.
pub(super) struct Provider {
    key_id: String,
    team_id: String,
    token: String,
    made: Timestamp,
}

impl Provider {
    fn fits(&self, key: &AppleKey, now: Timestamp) -> bool {
        let age = now.as_second() - self.made.as_second();
        self.key_id == key.key_id
            && self.team_id == key.team_id
            && (0..TOKEN_KEPT_SECONDS).contains(&age)
    }
}

impl Phones {
    /// The token that says this is the developer: kept for
    /// [`TOKEN_KEPT_SECONDS`] and made again when the key changes.
    pub(super) fn provider_token(&self, key: &AppleKey, now: Timestamp) -> Result<String, String> {
        let mut kept = self.provider.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(provider) = kept.as_ref().filter(|p| p.fits(key, now)) {
            return Ok(provider.token.clone());
        }
        let token = sign_provider_token(key, now)?;
        *kept = Some(Provider {
            key_id: key.key_id.clone(),
            team_id: key.team_id.clone(),
            token: token.clone(),
            made: now,
        });
        Ok(token)
    }

    /// Forget the kept token, when it is `expired` (another push may have
    /// made a new one already, which is not to be thrown away).
    fn forget_provider_token(&self, expired: &str) {
        let mut kept = self.provider.lock().unwrap_or_else(|e| e.into_inner());
        if kept.as_ref().is_some_and(|p| p.token == expired) {
            *kept = None;
        }
    }

    /// Forget the kept token whatever it is: the key was changed or cleared.
    pub(super) fn forget_provider(&self) {
        *self.provider.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// The key file's PKCS#8 document, from the `.p8`'s text: its PEM (with any
/// line endings and spaces), or just the base64 inside it. `Err` is a plain
/// sentence for the person.
pub(super) fn read_key_file(text: &str) -> Result<Vec<u8>, String> {
    let refused = || {
        "That is not an Apple push key. Paste the whole text of the .p8 file, \
         which starts with -----BEGIN PRIVATE KEY-----."
            .to_string()
    };
    if text.chars().count() > MAX_KEY_CHARS {
        return Err(refused());
    }
    let body = match text.find("-----BEGIN") {
        Some(start) => {
            let rest = &text[start..];
            let (label, rest) = rest
                .strip_prefix("-----BEGIN")
                .and_then(|r| r.split_once("-----"))
                .ok_or_else(refused)?;
            if label.trim() != "PRIVATE KEY" {
                return Err(refused());
            }
            let (body, _) = rest.split_once("-----END").ok_or_else(refused)?;
            body.to_string()
        }
        None => text.to_string(),
    };
    let body: String = body.split_whitespace().collect();
    let der = crypto::decode_b64(&body).filter(|d| !d.is_empty()).ok_or_else(refused)?;
    // `ring` wants the public half inside the document, which Apple's files
    // carry. A key that does not is not guessed at.
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &SystemRandom::new())
        .map_err(|_| {
            "That key could not be read. It must be the P-256 key Apple made for push \
             notifications, as downloaded (the .p8 file)."
                .to_string()
        })?;
    Ok(der)
}

/// Ten letters and digits, upper-cased: what Apple's key ids and team ids
/// are. `what` names it in the refusal.
pub(super) fn apple_id(text: &str, what: &str) -> Result<String, String> {
    let id = text.trim().to_ascii_uppercase();
    if id.len() == 10 && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(id)
    } else {
        Err(format!("The {what} is 10 letters and digits, as Apple shows it."))
    }
}

/// Sign the token Apple wants with every push: ES256, saying which key
/// (`kid`) and which developer (`iss`) and when.
fn sign_provider_token(key: &AppleKey, now: Timestamp) -> Result<String, String> {
    let unreadable = || "the Apple push key could not be read".to_string();
    let der = crypto::decode_b64(&key.key).ok_or_else(unreadable)?;
    let pair =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &SystemRandom::new())
            .map_err(|_| unreadable())?;
    let header =
        crypto::encode_b64(json!({ "alg": "ES256", "kid": key.key_id }).to_string().as_bytes());
    let claims = crypto::encode_b64(
        json!({ "iss": key.team_id, "iat": now.as_second() }).to_string().as_bytes(),
    );
    let signing_input = format!("{header}.{claims}");
    let signature = pair
        .sign(&SystemRandom::new(), signing_input.as_bytes())
        .map_err(|_| "could not sign the push".to_string())?;
    Ok(format!("{signing_input}.{}", crypto::encode_b64(signature.as_ref())))
}

/// What goes to Apple for `payload`. Never the call's token: a ringing call
/// is opened by its id alone, and the app proves itself by being signed in.
pub(super) fn body(payload: &Payload, urgency: Urgency) -> Result<Vec<u8>, String> {
    let quiet = urgency == Urgency::Quiet;
    let mut alert = serde_json::Map::new();
    alert.insert("title".into(), payload.title.clone().into());
    if let Some(words) = &payload.body {
        alert.insert("body".into(), words.clone().into());
    }
    let mut aps = json!({
        "alert": alert,
        "thread-id": kind_name(payload.kind),
        "interruption-level": match urgency {
            Urgency::Quiet => "passive",
            Urgency::Normal => "active",
            Urgency::High => "time-sensitive",
        },
    });
    if !quiet {
        aps["sound"] = "default".into();
    }
    let url = match (&payload.call, payload.kind) {
        (Some(call), PayloadKind::Call) => format!("/?call={call}"),
        _ => payload.url.clone(),
    };
    let mut jatayu = json!({ "kind": kind_name(payload.kind), "tag": payload.tag, "url": url });
    if let Some(call) = &payload.call {
        jatayu["call"] = call.clone().into();
    }
    if let Some(conversation) = payload.conversation {
        jatayu["conversation"] = conversation.to_string().into();
    }
    if let Some(notice) = payload.notice {
        jatayu["notice"] = notice.to_string().into();
    }
    serde_json::to_vec(&json!({ "aps": aps, "jatayu": jatayu })).map_err(|e| e.to_string())
}

pub(super) fn kind_name(kind: PayloadKind) -> &'static str {
    match kind {
        PayloadKind::Notice => "notice",
        PayloadKind::Call => "call",
        PayloadKind::MissedCall => "missedCall",
        PayloadKind::Test => "test",
        PayloadKind::Withdraw => "withdraw",
    }
}

/// What goes to Apple for a VoIP call push: the payload readable, with no
/// `aps`, and never the call's token.
pub(super) fn voip_body(payload: &Payload) -> Result<Vec<u8>, String> {
    let url = match (&payload.call, payload.kind) {
        (Some(call), PayloadKind::Call) => format!("/?call={call}"),
        _ => payload.url.clone(),
    };
    let mut jatayu = json!({
        "kind": kind_name(payload.kind),
        "title": payload.title,
        "tag": payload.tag,
        "url": url,
    });
    if let Some(call) = &payload.call {
        jatayu["call"] = call.clone().into();
    }
    if let Some(conversation) = payload.conversation {
        jatayu["conversation"] = conversation.to_string().into();
    }
    serde_json::to_vec(&json!({ "jatayu": jatayu })).map_err(|e| e.to_string())
}

/// What one push to Apple is made of, the same for every phone.
pub(super) struct Push<'a> {
    pub phones: &'a Phones,
    pub apple: &'a Apple,
    pub key: &'a AppleKey,
    /// The provider token made for this push.
    pub token: String,
    pub body: Vec<u8>,
    pub collapse: String,
    pub ttl: u32,
    pub urgency: Urgency,
    pub now: Timestamp,
}

/// How Apple answered one request.
enum Answer {
    Ok,
    /// 410: the app was removed from the phone.
    Unregistered,
    /// The token is not one this environment knows.
    BadDevice,
    /// The key may only be used in the other environment.
    WrongKey,
    /// The provider token is too old.
    ExpiredToken,
    /// Apple was not reached, or is in trouble itself.
    Down(String),
    /// Anything else, in words.
    Refused(String),
}

const EXPIRED: &str = "Apple said the push key’s sign-in had expired";
const WRONG_KEY: &str = "Apple does not let this key send to this phone: make the key for both \
                         Sandbox and Production";

/// The headers and address one Apple push is sent with.
struct Request<'a> {
    endpoint: &'a str,
    topic: &'a str,
    push_type: &'a str,
    priority: &'a str,
    expires: i64,
    collapse: Option<&'a str>,
}

/// Post `push` to `phone`, trying the other environment once when this one
/// does not know its token.
pub(super) async fn send(push: &Push<'_>, phone: &Phone) -> Sent {
    let Some(topic) = phone.topic.as_deref() else {
        return Sent::Failed("the app did not say which app it is".into());
    };
    let priority = if push.urgency == Urgency::Quiet { "5" } else { "10" };
    let request = Request {
        endpoint: &phone.endpoint,
        topic,
        push_type: "alert",
        priority,
        expires: push.now.as_second() + i64::from(push.ttl),
        collapse: Some(&push.collapse),
    };
    deliver(push, phone, &request).await
}

/// Post `push` to `phone` as a VoIP push, which rings a call screen. The
/// token is the phone's VoIP token and the topic its app's `.voip`.
pub(super) async fn send_voip(push: &Push<'_>, phone: &Phone) -> Sent {
    let (Some(topic), Some(endpoint)) = (phone.topic.as_deref(), phone.voip.as_deref()) else {
        return Sent::Failed("the app did not say which app it is".into());
    };
    let topic = format!("{topic}.voip");
    let request = Request {
        endpoint,
        topic: &topic,
        push_type: "voip",
        priority: "10",
        expires: push.now.as_second() + VOIP_EXPIRATION_SECONDS,
        collapse: None,
    };
    deliver(push, phone, &request).await
}

async fn deliver(push: &Push<'_>, phone: &Phone, request: &Request<'_>) -> Sent {
    let client = match crate::http::public_client() {
        Ok(client) => client,
        Err(e) => return Sent::Failed(e.message),
    };
    let mut token = push.token.clone();
    let mut answer = attempt(client, push, request, phone.sandbox, &token).await;
    if matches!(answer, Answer::ExpiredToken) {
        push.phones.forget_provider_token(&token);
        token = match push.phones.provider_token(push.key, push.now) {
            Ok(token) => token,
            Err(why) => return Sent::Failed(why),
        };
        answer = attempt(client, push, request, phone.sandbox, &token).await;
    }
    match answer {
        Answer::Ok => Sent::Ok,
        Answer::Unregistered => Sent::Gone,
        Answer::Refused(why) => Sent::Failed(why),
        Answer::Down(why) => Sent::Unsent(why),
        Answer::ExpiredToken => Sent::Failed(EXPIRED.into()),
        first @ (Answer::BadDevice | Answer::WrongKey) => {
            let other = attempt(client, push, request, !phone.sandbox, &token).await;
            match (first, other) {
                (_, Answer::Ok) => Sent::OkOther,
                (_, Answer::Unregistered) | (Answer::BadDevice, Answer::BadDevice) => Sent::Gone,
                // One environment does not know the phone, and the key may
                // not be used in the other: the phone is fine.
                (_, Answer::BadDevice | Answer::WrongKey) => Sent::Failed(WRONG_KEY.into()),
                (_, Answer::ExpiredToken) => Sent::Failed(EXPIRED.into()),
                (_, Answer::Refused(why)) => Sent::Failed(why),
                (_, Answer::Down(why)) => Sent::Unsent(why),
            }
        }
    }
}

async fn attempt(
    client: &reqwest::Client,
    push: &Push<'_>,
    request: &Request<'_>,
    sandbox: bool,
    token: &str,
) -> Answer {
    let url = format!("{}/3/device/{}", push.apple.host(sandbox), request.endpoint);
    let Ok(authorization) = HeaderValue::from_str(&format!("bearer {token}")) else {
        return Answer::Refused("the notification could not be addressed".into());
    };
    let Ok(topic) = HeaderValue::from_str(request.topic) else {
        return Answer::Refused("the notification could not be addressed".into());
    };
    let mut builder = client
        .post(url)
        .timeout(SEND_TIMEOUT)
        .header("authorization", authorization)
        .header("apns-topic", topic)
        .header("apns-push-type", request.push_type)
        .header("apns-priority", request.priority)
        .header("apns-expiration", request.expires.to_string())
        .header("content-type", "application/json")
        .body(push.body.clone());
    if let Some(collapse) = request.collapse {
        let Ok(collapse) = HeaderValue::from_str(collapse) else {
            return Answer::Refused("the notification could not be addressed".into());
        };
        builder = builder.header("apns-collapse-id", collapse);
    }
    let response = match builder.send().await {
        Ok(response) => response,
        Err(e) => {
            // Without the address, which is the phone's own.
            let why = e.without_url();
            return Answer::Down(format!("Apple’s push service could not be reached: {why}"));
        }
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
        (403, "ExpiredProviderToken") => Answer::ExpiredToken,
        (429 | 500..=599, _) => Answer::Down(explain(status, &reason)),
        _ => Answer::Refused(explain(status, &reason)),
    }
}

/// What Apple's answer means, in words for Settings.
fn explain(status: u16, reason: &str) -> String {
    match reason {
        "InvalidProviderToken" | "MissingProviderToken" => {
            "Apple did not accept the push key: check its key id and team id".to_string()
        }
        "TopicDisallowed" | "BadTopic" | "MissingTopic" => {
            "this key is not allowed to send to this app: it must be made for the app’s team \
             with push notifications on"
                .to_string()
        }
        "DeviceTokenNotForTopic" => "this phone’s address is for another app".to_string(),
        "TooManyRequests" => "Apple asked for fewer notifications".to_string(),
        "TooManyProviderTokenUpdates" => "Apple saw the key sign in too often".to_string(),
        "PayloadTooLarge" => "the notification was too long".to_string(),
        "Forbidden" => "Apple refused the key".to_string(),
        "" => format!("Apple answered {status}"),
        other => format!("Apple answered {status}: {other}"),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};

    // A throwaway test key, made with `openssl genpkey -algorithm EC
    // -pkeyopt ec_paramgen_curve:P-256` and written as a `.p8` the way Apple
    // hands one out. It signs nothing real.
    pub(crate) const TEST_P8: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgc4pGBIk5K3JU6y2Q
LYReJj4z936n7+fdtBzwETRoQ/uhRANCAASdT61WUOLjqtXXRp+AHozr7M+V1WNb
XZG/3RSgAqdb2DiCkew1dG/vLAbK5CBdlYb82iecluGhV+y7hjXez4Cy
-----END PRIVATE KEY-----
";

    /// Its public half, as `openssl pkey -pubout` says it.
    const TEST_PUBLIC: &str = "049d4fad5650e2e3aad5d7469f801e8cebeccf95d5635b5d91bfdd14a002a75b\
         d8388291ec35746fef2c06cae4205d9586fcda279c96e1a157ecbb8635decf80b2";

    /// The same key with its public half left out, as `openssl ec -no_public`
    /// then `pkcs8 -topk8 -nocrypt` writes it.
    const NO_PUBLIC_P8: &str = "-----BEGIN PRIVATE KEY-----
MEECAQAwEwYHKoZIzj0CAQYIKoZIzj0DAQcEJzAlAgEBBCDT163nHveJOBTWS5qH
aN73U1y+qmDprjNnyWUcZy0GMQ==
-----END PRIVATE KEY-----
";

    pub(crate) fn test_key() -> AppleKey {
        AppleKey {
            key_id: "ABC123DEFG".into(),
            team_id: "TEAM123456".into(),
            key: crypto::encode_b64(&read_key_file(TEST_P8).unwrap()),
        }
    }

    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn a_p8_file_is_read_however_it_was_pasted() {
        let der = read_key_file(TEST_P8).unwrap();
        assert_eq!(der.len(), 138);
        // Windows line endings, spaces at the ends of lines, a blank line,
        // and text around it.
        let messy = TEST_P8.replace('\n', " \r\n").replace("MIGH", "\r\n  MIGH");
        assert_eq!(read_key_file(&format!("\u{feff}\n {messy}\n\n")).unwrap(), der);
        // Only the base64 inside.
        let bare: String = TEST_P8.lines().filter(|l| !l.starts_with("-----")).collect();
        assert_eq!(read_key_file(&bare).unwrap(), der);
        assert_eq!(read_key_file(&bare.replace('+', "-")).unwrap(), der, "URL-safe too");
    }

    #[test]
    fn what_is_not_an_apple_key_is_refused_in_plain_words() {
        for text in [
            "",
            "hello",
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----",
            "-----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIA==\n-----END EC PRIVATE KEY-----",
            "-----BEGIN ENCRYPTED PRIVATE KEY-----\nMIGHAgEA\n-----END ENCRYPTED PRIVATE KEY-----",
            "-----BEGIN PRIVATE KEY-----\nMIGHAgEA",
            &"A".repeat(5000),
            // A key whose public half is missing is not guessed at.
            NO_PUBLIC_P8,
        ] {
            let why = read_key_file(text).expect_err(text);
            assert!(why.contains("Apple") && !why.contains("MIGH"), "{why}");
        }
        // A public key is not a private one.
        let public = "-----BEGIN PUBLIC KEY-----\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEnU+tVlDi46rV10afgB6M6+zPldVj\nW12Rv90UoAKnW9g4gpHsNXRv7ywGyuQgXZWG/NonnJbhoVfsu4Y13s+Asg==\n-----END PUBLIC KEY-----";
        assert!(read_key_file(public).is_err());
    }

    #[test]
    fn the_provider_token_names_the_key_and_the_team_and_is_signed_by_the_key() {
        let key = test_key();
        let now = Timestamp::from_second(1_800_000_000).unwrap();
        let token = sign_provider_token(&key, now).unwrap();
        let mut parts = token.split('.');
        let (h, c, sig) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
        assert!(parts.next().is_none());
        let header: serde_json::Value =
            serde_json::from_slice(&crypto::decode_b64(h).unwrap()).unwrap();
        assert_eq!(header, json!({ "alg": "ES256", "kid": "ABC123DEFG" }));
        let claims: serde_json::Value =
            serde_json::from_slice(&crypto::decode_b64(c).unwrap()).unwrap();
        assert_eq!(claims, json!({ "iss": "TEAM123456", "iat": 1_800_000_000 }));
        let signature = crypto::decode_b64(sig).unwrap();
        assert_eq!(signature.len(), 64, "r and s, not DER");
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, unhex(TEST_PUBLIC))
            .verify(format!("{h}.{c}").as_bytes(), &signature)
            .expect("an ES256 signature that the key's own public half checks");
    }

    #[test]
    fn the_provider_token_is_kept_for_forty_minutes_and_for_one_key() {
        let phones = Phones::default();
        let key = test_key();
        let at = |minutes: i64| Timestamp::from_second(1_800_000_000 + minutes * 60).unwrap();
        let first = phones.provider_token(&key, at(0)).unwrap();
        assert_eq!(phones.provider_token(&key, at(39)).unwrap(), first, "kept");
        let second = phones.provider_token(&key, at(41)).unwrap();
        assert_ne!(second, first, "made again once it is old");
        // A token expired as Apple says is dropped, but only that one.
        phones.forget_provider_token(&first);
        assert_eq!(phones.provider_token(&key, at(42)).unwrap(), second);
        phones.forget_provider_token(&second);
        let third = phones.provider_token(&key, at(42)).unwrap();
        assert_ne!(third, second);
        let other = AppleKey { key_id: "ZZZ123DEFG".into(), ..key.clone() };
        assert_ne!(phones.provider_token(&other, at(43)).unwrap(), third, "another key id");
        phones.forget_provider();
        assert_ne!(phones.provider_token(&other, at(43)).unwrap(), third);
    }

    #[test]
    fn key_and_team_ids_are_ten_letters_and_digits() {
        assert_eq!(apple_id(" ab12cd34ef ", "key id").unwrap(), "AB12CD34EF");
        assert!(apple_id("short", "key id").is_err());
        assert!(apple_id("AB12CD34E!", "key id").is_err());
        assert!(apple_id("AB12CD34EFG", "team id").is_err());
        assert!(apple_id("", "team id").unwrap_err().contains("team id"));
    }

    fn payload(kind: PayloadKind) -> Payload {
        Payload {
            kind,
            title: "Evening review".into(),
            body: Some("Ready".into()),
            tag: "notice-1".into(),
            url: "/?notice=n1".into(),
            call: None,
            token: None,
            conversation: None,
            notice: None,
            full: None,
            stands_for: Vec::new(),
        }
    }

    #[test]
    fn a_notification_says_what_apple_needs_and_what_the_app_opens() {
        let notice = jatayu_core::NoticeId::new();
        let conversation = jatayu_core::ConversationId::new();
        let mut p = payload(PayloadKind::Notice);
        p.notice = Some(notice);
        p.conversation = Some(conversation);
        let loud: serde_json::Value =
            serde_json::from_slice(&body(&p, Urgency::Normal).unwrap()).unwrap();
        assert_eq!(loud["aps"]["alert"], json!({ "title": "Evening review", "body": "Ready" }));
        assert_eq!(loud["aps"]["sound"], "default");
        assert_eq!(loud["aps"]["interruption-level"], "active");
        assert_eq!(loud["aps"]["thread-id"], "notice");
        assert_eq!(loud["jatayu"]["url"], "/?notice=n1");
        assert_eq!(loud["jatayu"]["tag"], "notice-1");
        assert_eq!(loud["jatayu"]["notice"], notice.to_string());
        assert_eq!(loud["jatayu"]["conversation"], conversation.to_string());
        let quiet: serde_json::Value =
            serde_json::from_slice(&body(&p, Urgency::Quiet).unwrap()).unwrap();
        assert_eq!(quiet["aps"]["interruption-level"], "passive");
        assert!(quiet["aps"].get("sound").is_none());
    }

    #[test]
    fn a_ring_never_carries_its_token_to_apple() {
        let mut ring = payload(PayloadKind::Call);
        ring.call = Some("c1".into());
        ring.token = Some("secret-ring-token".into());
        ring.url = "/?call=c1&token=secret-ring-token".into();
        let bytes = body(&ring, Urgency::High).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains("secret-ring-token"), "{text}");
        assert!(!text.contains("token"), "{text}");
        let sent: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(sent["jatayu"]["url"], "/?call=c1");
        assert_eq!(sent["jatayu"]["call"], "c1");
    }

    #[test]
    fn what_the_relay_seals_names_the_call_but_never_its_token() {
        let mut ring = payload(PayloadKind::Call);
        ring.call = Some("c1".into());
        ring.token = Some("secret-ring-token".into());
        ring.url = "/?call=c1&token=secret-ring-token".into();
        let text = String::from_utf8(super::super::relay::plain(&ring).unwrap()).unwrap();
        assert!(!text.contains("secret-ring-token"), "{text}");
        let sealed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(sealed["kind"], "call");
        assert_eq!(sealed["call"], "c1");
        assert_eq!(sealed["url"], "/?call=c1");
        // The iPhone's extension groups by `thread`.
        assert_eq!(sealed["thread"], "call");
    }

    #[test]
    fn a_voip_push_is_readable_with_no_aps_and_no_token() {
        let conversation = jatayu_core::ConversationId::new();
        let mut ring = payload(PayloadKind::Call);
        ring.call = Some("c1".into());
        ring.token = Some("secret-ring-token".into());
        ring.tag = "call-c1".into();
        ring.url = "/?call=c1&token=secret-ring-token".into();
        ring.conversation = Some(conversation);
        let text = String::from_utf8(voip_body(&ring).unwrap()).unwrap();
        assert!(!text.contains("secret-ring-token"), "{text}");
        let sent: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(sent.get("aps").is_none(), "{text}");
        assert_eq!(
            sent,
            json!({ "jatayu": {
                "kind": "call",
                "title": "Evening review",
                "tag": "call-c1",
                "url": "/?call=c1",
                "call": "c1",
                "conversation": conversation.to_string(),
            } })
        );
    }
}
