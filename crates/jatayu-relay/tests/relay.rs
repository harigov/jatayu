//! The whole relay over HTTP, with a listener of the test's own as Apple and
//! a made-up second platform.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use jatayu_relay::config::Config;
use jatayu_relay::pass::{Address, Passes};
use jatayu_relay::platform::apple::{Apple, AppleVoip, Hosts};
use jatayu_relay::platform::google::{Endpoints, Google};
use jatayu_relay::platform::{Later, Outcome, Platform, Push};
use jatayu_relay::{http_client, routes};
use serde_json::{Value, json};

/// A throwaway key that signs nothing real.
const KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgc4pGBIk5K3JU6y2Q\
    LYReJj4z936n7+fdtBzwETRoQ/uhRANCAASdT61WUOLjqtXXRp+AHozr7M+V1WNb\
    XZG/3RSgAqdb2DiCkew1dG/vLAbK5CBdlYb82iecluGhV+y7hjXez4Cy";
const SECRET: [u8; 32] = [3; 32];

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}")
}

/// One of Apple's environments: answers by a rule, and keeps what it got.
#[derive(Clone)]
struct Pretend {
    rule: fn(&str, usize) -> (u16, &'static str),
    seen: Arc<Mutex<Vec<(String, HeaderMap, Value)>>>,
}

impl Pretend {
    async fn start(rule: fn(&str, usize) -> (u16, &'static str)) -> (Self, String) {
        let me = Self { rule, seen: Arc::default() };
        let app = Router::new().route("/3/device/{token}", post(Self::take)).with_state(me.clone());
        (me, serve(app).await)
    }

    async fn take(
        State(me): State<Self>,
        Path(token): Path<String>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        // The relay's own check of its key is nobody's push.
        if token.bytes().all(|b| b == b'0') {
            return (StatusCode::BAD_REQUEST, Json(json!({ "reason": "BadDeviceToken" })));
        }
        let mut seen = me.seen.lock().unwrap();
        let (status, reason) = (me.rule)(&token, seen.len());
        seen.push((token, headers, body));
        (StatusCode::from_u16(status).unwrap(), Json(json!({ "reason": reason })))
    }

    fn count(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}

fn apple(production: String, sandbox: String) -> Arc<dyn Platform> {
    let hosts = Hosts { production, sandbox };
    let http = http_client().unwrap();
    Arc::new(Apple::new(http, hosts, KEY, "ABC123DEFG", "TEAM123456", "app.example").unwrap())
}

fn apple_voip(production: String, sandbox: String) -> Arc<dyn Platform> {
    let hosts = Hosts { production, sandbox };
    let http = http_client().unwrap();
    Arc::new(AppleVoip::new(http, hosts, KEY, "ABC123DEFG", "TEAM123456", "app.example").unwrap())
}

async fn relay(platforms: Vec<Arc<dyn Platform>>) -> String {
    serve(routes::router(Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        behind_proxy: false,
        passes: Passes::new(&SECRET),
        platforms,
    }))
    .await
}

async fn register(relay: &str, body: Value) -> (u16, Value) {
    let sent = http_client().unwrap().post(format!("{relay}/v1/phones")).json(&body).send().await;
    let response = sent.unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

async fn push(relay: &str, pass: &str, body: Value) -> (u16, Value) {
    let request = http_client().unwrap().post(format!("{relay}/v1/push")).bearer_auth(pass);
    let response = request.json(&body).send().await.unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

async fn pass(relay: &str) -> String {
    let (status, body) =
        register(relay, json!({ "platform": "ios", "token": "AB".repeat(32) })).await;
    assert_eq!(status, 200, "{body}");
    body["pass"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_phone_registers_and_its_computer_pushes_to_it() {
    let (production, url) = Pretend::start(|_, _| (200, "")).await;
    let (sandbox, sandbox_url) = Pretend::start(|_, _| (200, "")).await;
    let relay = relay(vec![apple(url, sandbox_url)]).await;
    let pass = pass(&relay).await;
    let body = json!({ "sealed": "c2VhbGVk", "urgency": "urgent", "collapse": "n-1", "ttl": 60 });
    assert_eq!(push(&relay, &pass, body).await, (200, json!({ "sent": true })));

    assert_eq!((production.count(), sandbox.count()), (1, 0));
    let (token, headers, body) = production.seen.lock().unwrap()[0].clone();
    assert_eq!(token, "ab".repeat(32));
    assert_eq!(headers["apns-topic"], "app.example");
    assert_eq!(headers["apns-priority"], "10");
    assert_eq!(headers["apns-collapse-id"], "n-1");
    assert!(headers["authorization"].to_str().unwrap().starts_with("Bearer ey"));
    assert_eq!(body["jatayu"]["sealed"], "c2VhbGVk");
    assert_eq!(body["aps"]["alert"]["title"], "Jatayu");
}

#[tokio::test]
async fn a_phone_wrong_about_its_environment_is_found_in_the_other() {
    let (_, url) = Pretend::start(|_, _| (400, "BadDeviceToken")).await;
    let (sandbox, sandbox_url) = Pretend::start(|_, _| (200, "")).await;
    let relay = relay(vec![apple(url, sandbox_url)]).await;
    let pass = pass(&relay).await;
    assert_eq!(push(&relay, &pass, json!({ "sealed": "x" })).await.0, 200);
    assert_eq!(sandbox.count(), 1);
}

#[tokio::test]
async fn what_apple_refuses_is_told_apart() {
    for (rule, status, code) in [
        ((|_, _| (410, "Unregistered")) as fn(&str, usize) -> _, 410, "gone"),
        (|_, _| (400, "BadDeviceToken"), 410, "gone"),
        (|_, _| (503, "Shutdown"), 503, "platform_down"),
        (|_, _| (429, "TooManyRequests"), 503, "platform_down"),
        (|_, _| (403, "InvalidProviderToken"), 502, "platform_refused"),
        (|_, _| (403, "BadEnvironmentKeyInToken"), 502, "platform_refused"),
    ] {
        let (_, url) = Pretend::start(rule).await;
        let relay = relay(vec![apple(url.clone(), url)]).await;
        let pass = pass(&relay).await;
        let (got, body) = push(&relay, &pass, json!({ "sealed": "x" })).await;
        assert_eq!((got, body["error"].as_str()), (status, Some(code)), "{body}");
    }
    // Nobody there at all.
    let nobody = "http://127.0.0.1:1".to_string();
    let relay = relay(vec![apple(nobody.clone(), nobody)]).await;
    let pass = pass(&relay).await;
    assert_eq!(push(&relay, &pass, json!({ "sealed": "x" })).await.0, 503);
}

#[tokio::test]
async fn a_token_apple_calls_old_is_signed_again_once() {
    let (production, url) = Pretend::start(|_, n| match n {
        0 => (403, "ExpiredProviderToken"),
        _ => (200, ""),
    })
    .await;
    let relay = relay(vec![apple(url.clone(), url)]).await;
    let pass = pass(&relay).await;
    assert_eq!(push(&relay, &pass, json!({ "sealed": "x" })).await.0, 200);
    assert_eq!(production.count(), 2);
}

#[tokio::test]
async fn what_is_not_a_proper_request_is_refused_before_apple_hears_of_it() {
    let (production, url) = Pretend::start(|_, _| (200, "")).await;
    let relay = relay(vec![apple(url.clone(), url)]).await;
    for (body, code) in [
        (json!({ "platform": "ios", "token": "not hex" }), "invalid"),
        (json!({ "platform": "ios", "token": "../../etc" }), "invalid"),
        (json!({ "platform": "ios" }), "invalid"),
        (json!({ "platform": "toaster", "token": "ab" }), "unknown_platform"),
    ] {
        let (status, answer) = register(&relay, body).await;
        assert_eq!((status, answer["error"].as_str()), (400, Some(code)));
    }
    let good = pass(&relay).await;
    for (pass, body, status, code) in [
        ("", json!({ "sealed": "x" }), 401, "bad_pass"),
        ("nonsense", json!({ "sealed": "x" }), 401, "bad_pass"),
        (&good, json!({ "sealed": "" }), 400, "invalid"),
        (&good, json!({ "sealed": "two words" }), 400, "invalid"),
        (&good, json!({ "sealed": "x", "title": "Readable" }), 400, "invalid"),
        (&good, json!({ "sealed": "x", "collapse": "a\nb" }), 400, "invalid"),
        (&good, json!({ "sealed": "x".repeat(4_000) }), 413, "too_large"),
        (&good, json!({ "sealed": "x".repeat(40_000) }), 413, "too_large"),
    ] {
        let (got, answer) = push(&relay, pass, body).await;
        assert_eq!((got, answer["error"].as_str()), (status, Some(code)), "{answer}");
    }
    let phone = Address { platform: "ios".into(), token: "ab".repeat(32), sandbox: false };
    let (old, _) = Passes::new(&SECRET).make(&phone, 0).unwrap();
    let (status, answer) = push(&relay, &old, json!({ "sealed": "x" })).await;
    assert_eq!((status, answer["error"].as_str()), (401, Some("expired_pass")));
    assert_eq!(production.count(), 0);
}

#[tokio::test]
async fn one_phone_cannot_be_flooded() {
    let (production, url) = Pretend::start(|_, _| (200, "")).await;
    let relay = relay(vec![apple(url.clone(), url)]).await;
    // Two passes of one phone are still one phone.
    let passes = [pass(&relay).await, pass(&relay).await];
    let mut refused = None;
    for n in 0..70 {
        let request = http_client().unwrap().post(format!("{relay}/v1/push"));
        let request = request.bearer_auth(&passes[n % 2]).json(&json!({ "sealed": "x" }));
        let response = request.send().await.unwrap();
        if response.status() == 429 {
            refused = Some((n, response.headers()["retry-after"].to_str().unwrap().to_string()));
            break;
        }
    }
    let (after, wait) = refused.expect("a limit");
    assert_eq!((after, production.count()), (60, 60));
    assert!((1..=30).contains(&wait.parse::<u32>().unwrap()));
}

/// A second platform needs nothing but this.
struct Toaster(Arc<Mutex<Vec<String>>>);

impl Platform for Toaster {
    fn name(&self) -> &'static str {
        "toaster"
    }
    fn token(&self, token: &str) -> Option<String> {
        token.starts_with("slot:").then(|| token.to_string())
    }
    fn send<'a>(&'a self, to: &'a Address, push: &'a Push) -> Later<'a, Outcome> {
        self.0.lock().unwrap().push(format!("{} {}", to.token, push.sealed));
        Box::pin(async { Outcome::Sent })
    }
    fn check(&self) -> Later<'_, Outcome> {
        Box::pin(async { Outcome::Sent })
    }
}

#[tokio::test]
async fn another_platform_works_beside_apple_with_the_same_protocol() {
    let (production, url) = Pretend::start(|_, _| (200, "")).await;
    let toasted = Arc::new(Mutex::new(Vec::new()));
    let relay = relay(vec![apple(url.clone(), url), Arc::new(Toaster(toasted.clone()))]).await;
    let (status, answer) =
        register(&relay, json!({ "platform": "toaster", "token": "slot:1" })).await;
    assert_eq!(status, 200);
    let pass = answer["pass"].as_str().unwrap();
    assert_eq!(push(&relay, pass, json!({ "sealed": "bread" })).await.0, 200);
    assert_eq!(*toasted.lock().unwrap(), ["slot:1 bread"]);
    assert_eq!(production.count(), 0);
}

#[tokio::test]
async fn health_says_whether_apple_accepts_the_key() {
    async fn settled(relay: &str) -> (u16, Value) {
        for _ in 0..100 {
            let response =
                http_client().unwrap().get(format!("{relay}/health")).send().await.unwrap();
            let (status, body) =
                (response.status().as_u16(), response.json::<Value>().await.unwrap());
            if body["platforms"]["ios"] != "checking" {
                return (status, body);
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("never checked");
    }
    let (_, url) = Pretend::start(|_, _| (200, "")).await;
    let good = relay(vec![apple(url.clone(), url)]).await;
    let (status, body) = settled(&good).await;
    assert_eq!(
        (status, &body["ok"], &body["platforms"]["ios"]),
        (200, &json!(true), &json!("ready"))
    );

    let refusing = serve(Router::new().fallback(|| async {
        (StatusCode::FORBIDDEN, Json(json!({ "reason": "InvalidProviderToken" })))
    }))
    .await;
    let bad = relay(vec![apple(refusing.clone(), refusing)]).await;
    let (status, body) = settled(&bad).await;
    assert_eq!((status, &body["platforms"]["ios"]), (503, &json!("refused")));
}

#[tokio::test]
async fn a_voip_push_goes_to_the_voip_topic_with_no_aps_and_urgent_priority() {
    let (production, url) = Pretend::start(|_, _| (200, "")).await;
    let (_, sandbox_url) = Pretend::start(|_, _| (200, "")).await;
    let relay = relay(vec![apple_voip(url, sandbox_url)]).await;
    let (status, answer) =
        register(&relay, json!({ "platform": "ios-voip", "token": "CD".repeat(32) })).await;
    assert_eq!(status, 200, "{answer}");
    let pass = answer["pass"].as_str().unwrap();
    let body = json!({ "sealed": "c2VhbGVk", "urgency": "quiet", "collapse": "n-1", "ttl": 45 });
    assert_eq!(push(&relay, pass, body).await, (200, json!({ "sent": true })));

    assert_eq!(production.count(), 1);
    let (token, headers, body) = production.seen.lock().unwrap()[0].clone();
    assert_eq!(token, "cd".repeat(32));
    assert_eq!(headers["apns-topic"], "app.example.voip");
    assert_eq!(headers["apns-push-type"], "voip");
    assert_eq!(headers["apns-priority"], "10");
    assert!(headers.get("apns-collapse-id").is_none());
    assert_eq!(body, json!({ "jatayu": { "sealed": "c2VhbGVk" } }));
}

#[derive(Clone)]
struct FcmPretend {
    status: u16,
    answer: Value,
    token_headers: Arc<Mutex<Vec<HeaderMap>>>,
    seen: Arc<Mutex<Vec<(HeaderMap, Value)>>>,
}

impl FcmPretend {
    async fn start(status: u16, answer: Value) -> (Self, String) {
        let me = Self { status, answer, token_headers: Arc::default(), seen: Arc::default() };
        let app = Router::new()
            .route("/token", get(Self::token))
            .route("/v1/projects/{project}/messages:send", post(Self::send))
            .with_state(me.clone());
        (me, serve(app).await)
    }

    async fn token(State(me): State<Self>, headers: HeaderMap) -> Json<Value> {
        me.token_headers.lock().unwrap().push(headers);
        Json(json!({ "access_token": "ya29.test", "expires_in": 3600 }))
    }

    async fn send(
        State(me): State<Self>,
        Path(project): Path<String>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        assert_eq!(project, "jatayu-cloud");
        me.seen.lock().unwrap().push((headers, body));
        (StatusCode::from_u16(me.status).unwrap(), Json(me.answer.clone()))
    }

    fn google(&self, base: &str) -> Arc<dyn Platform> {
        let endpoints = Endpoints { fcm: base.to_string(), metadata: format!("{base}/token") };
        Arc::new(
            Google::with_endpoints(http_client().unwrap(), "jatayu-cloud", None, endpoints)
                .unwrap(),
        )
    }
}

#[tokio::test]
async fn a_google_phone_gets_an_fcm_data_message() {
    let (fcm, url) =
        FcmPretend::start(200, json!({ "name": "projects/jatayu-cloud/messages/1" })).await;
    let relay = relay(vec![fcm.google(&url)]).await;
    let (status, answer) =
        register(&relay, json!({ "platform": "android", "token": "fcmToken_1:2-3" })).await;
    assert_eq!(status, 200, "{answer}");
    let pass = answer["pass"].as_str().unwrap();
    let body = json!({ "sealed": "c2VhbGVk", "urgency": "urgent", "collapse": "n-1", "ttl": 60 });
    assert_eq!(push(&relay, pass, body).await, (200, json!({ "sent": true })));

    let metadata = fcm.token_headers.lock().unwrap().clone();
    assert_eq!(metadata[0]["metadata-flavor"], "Google");
    let seen = fcm.seen.lock().unwrap().clone();
    let (headers, sent) = &seen[0];
    assert_eq!(headers["authorization"], "Bearer ya29.test");
    assert_eq!(sent["message"]["token"], "fcmToken_1:2-3");
    assert_eq!(sent["message"]["data"]["sealed"], "c2VhbGVk");
    assert_eq!(sent["message"]["android"]["priority"], "HIGH");
    assert_eq!(sent["message"]["android"]["ttl"], "60s");
    assert_eq!(sent["message"]["android"]["collapse_key"], "n-1");
}

#[tokio::test]
async fn what_fcm_refuses_is_told_apart() {
    let unregistered = json!({ "error": {
        "code": 404,
        "status": "NOT_FOUND",
        "details": [{ "errorCode": "UNREGISTERED" }],
    }});
    let invalid = json!({ "error": {
        "code": 400,
        "status": "INVALID_ARGUMENT",
        "details": [{ "errorCode": "INVALID_ARGUMENT" }],
    }});
    for (status, answer, want_status, want_code) in [
        (404, unregistered, 410, "gone"),
        (400, invalid, 502, "platform_refused"),
        (401, json!({}), 502, "platform_refused"),
        (429, json!({}), 503, "platform_down"),
        (503, json!({}), 503, "platform_down"),
    ] {
        let (fcm, url) = FcmPretend::start(status, answer).await;
        let relay = relay(vec![fcm.google(&url)]).await;
        let (got, body) =
            register(&relay, json!({ "platform": "android", "token": "tok_1-2:3" })).await;
        assert_eq!(got, 200, "{body}");
        let pass = body["pass"].as_str().unwrap();
        let (got, body) = push(&relay, pass, json!({ "sealed": "x" })).await;
        assert_eq!((got, body["error"].as_str()), (want_status, Some(want_code)), "{body}");
    }
}

#[tokio::test]
async fn an_android_token_is_checked_at_registration() {
    let (fcm, url) = FcmPretend::start(200, json!({})).await;
    let relay = relay(vec![fcm.google(&url)]).await;
    for token in ["", &"a".repeat(4097), "has space", "has/slash", "has.dot"] {
        let (status, answer) =
            register(&relay, json!({ "platform": "android", "token": token })).await;
        assert_eq!((status, answer["error"].as_str()), (400, Some("invalid")));
    }
}

/// `cargo test -p jatayu-relay apple_itself -- --ignored`: Apple's own
/// servers, over HTTP/2, with a key they do not know.
#[tokio::test]
#[ignore = "needs the internet"]
async fn apple_itself_refuses_a_key_it_does_not_know() {
    let hosts = Hosts::default();
    match apple(hosts.production, hosts.sandbox).check().await {
        Outcome::Refused(why) => assert!(why.contains("InvalidProviderToken"), "{why}"),
        other => panic!("{other:?}"),
    }
}
