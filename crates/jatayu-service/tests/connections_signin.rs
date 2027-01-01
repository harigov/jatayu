//! Signing a connection in, the whole way, against a service on this computer
//! that both reads a page saying what Jatayu is and lets it register.
//!
//! What is checked is what the service sees: which client asks, where it says
//! to come back to, and that no code is sent anywhere once somebody other than
//! the service that was asked has answered.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use jatayu_service::ctx::Ctx;
use jatayu_service::{Service, error::CommandError};
use serde_json::{Value, json};

#[allow(dead_code)]
mod support;

const DOCUMENT: &str = "https://getjatayu.app/oauth/client.json";
const REGISTERED: &str = "registered-on-the-spot";
const ACCESS: &str = "access-7c1d-DISTINCTIVE";

/// The service, and what it was sent.
#[derive(Clone, Default)]
struct Fake {
    base: String,
    registrations: Arc<Mutex<Vec<Value>>>,
    /// The forms its token address was given.
    exchanges: Arc<Mutex<Vec<HashMap<String, String>>>>,
}

impl Fake {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake =
            Self { base: format!("http://{}", listener.local_addr().unwrap()), ..Self::default() };
        let router = Router::new()
            .route("/mcp", post(mcp))
            .route("/.well-known/oauth-protected-resource/mcp", get(resource))
            .route("/.well-known/oauth-authorization-server", get(metadata))
            .route("/register", post(register))
            .route("/token", post(token))
            .with_state(fake.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        fake
    }

    fn exchanges(&self) -> Vec<HashMap<String, String>> {
        self.exchanges.lock().unwrap().clone()
    }
}

async fn resource(State(fake): State<Fake>) -> Json<Value> {
    Json(json!({
        "resource": format!("{}/mcp", fake.base),
        "authorization_servers": [fake.base],
    }))
}

async fn metadata(State(fake): State<Fake>) -> Json<Value> {
    let base = &fake.base;
    Json(json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/authorize"),
        "token_endpoint": format!("{base}/token"),
        "registration_endpoint": format!("{base}/register"),
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
    }))
}

async fn register(State(fake): State<Fake>, Json(sent): Json<Value>) -> Response {
    fake.registrations.lock().unwrap().push(sent);
    let answer = json!({ "client_id": REGISTERED, "token_endpoint_auth_method": "none" });
    (StatusCode::CREATED, Json(answer)).into_response()
}

async fn token(State(fake): State<Fake>, body: String) -> Json<Value> {
    let form = url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
    fake.exchanges.lock().unwrap().push(form);
    Json(json!({ "access_token": ACCESS, "token_type": "Bearer", "expires_in": 3600 }))
}

async fn mcp(State(fake): State<Fake>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let signed_in = headers
        .get("authorization")
        .is_some_and(|v| v.to_str().is_ok_and(|v| v == format!("Bearer {ACCESS}")));
    if !signed_in {
        let page = format!("{}/.well-known/oauth-protected-resource/mcp", fake.base);
        return (
            StatusCode::UNAUTHORIZED,
            [("www-authenticate", format!("Bearer resource_metadata=\"{page}\""))],
        )
            .into_response();
    }
    let Some(id) = body.get("id").cloned() else {
        return StatusCode::ACCEPTED.into_response();
    };
    let result = match body["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": body["params"]["protocolVersion"],
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "fake", "version": "1" },
        }),
        _ => json!({ "tools": [] }),
    };
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response()
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Result<Value, CommandError> {
    svc.call(Ctx::local(), name, args).await
}

async fn add(svc: &Arc<Service>, fake: &Fake, name: &str) -> Value {
    add_on(svc, fake, name, None).await
}

/// One whose service was told the port it comes back to.
async fn add_on(svc: &Arc<Service>, fake: &Fake, name: &str, port: Option<u16>) -> Value {
    let args = json!({
        "name": name,
        "transport": { "type": "http", "url": format!("{}/mcp", fake.base), "headers": [] },
        "auth": { "type": "oAuth", "redirectPort": port },
    });
    call(svc, "add_connection", args).await.unwrap()["connection"]["id"].clone()
}

/// A sign-in begun: its id, and what the page it opens was asked with.
async fn begin(svc: &Arc<Service>, args: Value) -> (Value, HashMap<String, String>) {
    let begun = call(svc, "begin_connection_sign_in", args).await.unwrap();
    let url = url::Url::parse(begun["url"].as_str().unwrap()).unwrap();
    (begun["signInId"].clone(), url.query_pairs().into_owned().collect())
}

/// The browser coming back from the service, as `iss`.
async fn come_back(asked: &HashMap<String, String>, iss: &str) {
    let mut back = url::Url::parse(&asked["redirect_uri"]).unwrap();
    back.query_pairs_mut()
        .append_pair("code", "the-code")
        .append_pair("state", &asked["state"])
        .append_pair("iss", iss);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    client.get(back).send().await.unwrap();
}

#[tokio::test]
async fn jatayus_own_page_introduces_it_and_registering_is_the_second_try() {
    let fake = Fake::start().await;
    let (svc, _dir) = support::vault::service(None);
    let id = add(&svc, &fake, "Fake").await;

    let (first, asked) = begin(&svc, json!({ "id": id })).await;
    assert_eq!(asked["client_id"], DOCUMENT);
    assert!(asked["redirect_uri"].starts_with("http://127.0.0.1:"), "{asked:?}");
    assert!(fake.registrations.lock().unwrap().is_empty());

    // Another service answering with this sign-in's `state`: the code is not
    // this service's, so it goes nowhere.
    come_back(&asked, "https://somebody.example").await;
    let e = call(&svc, "await_connection_sign_in", json!({ "signInId": first })).await.unwrap_err();
    assert_eq!(e.code, "forbidden", "{e}");
    assert!(fake.exchanges().is_empty());

    // The page got nowhere, so this time it registers.
    let (second, asked) = begin(&svc, json!({ "id": id })).await;
    assert_eq!(asked["client_id"], REGISTERED);
    let registered = fake.registrations.lock().unwrap().clone();
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0]["application_type"], "native");
    assert_eq!(registered[0]["redirect_uris"], json!([asked["redirect_uri"]]));

    come_back(&asked, &fake.base).await;
    let view = call(&svc, "await_connection_sign_in", json!({ "signInId": second })).await.unwrap();
    assert_eq!(view["secrets"]["signedIn"], true, "{view}");
    assert!(!view.to_string().contains(ACCESS));
    let exchanged = fake.exchanges();
    assert_eq!(exchanged.len(), 1);
    assert_eq!(exchanged[0]["client_id"], REGISTERED);
    assert_eq!(exchanged[0]["code"], "the-code");
    assert_eq!(exchanged[0]["resource"], format!("{}/mcp", fake.base));

    let checked = call(&svc, "check_connection", json!({ "id": id })).await.unwrap();
    assert_eq!(checked["status"], "ready", "{checked}");
}

#[tokio::test]
async fn the_only_port_is_taken_from_a_sign_in_nobody_finished() {
    let fake = Fake::start().await;
    let (svc, _dir) = support::vault::service(None);
    // A port nobody has, found by taking one and giving it back.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let left = add_on(&svc, &fake, "Left open", Some(port)).await;
    let next = add_on(&svc, &fake, "Next", Some(port)).await;
    let any = add(&svc, &fake, "Any port").await;

    let (left, _) = begin(&svc, json!({ "id": left })).await;
    let (next, asked) = begin(&svc, json!({ "id": next })).await;
    assert_eq!(asked["redirect_uri"], format!("http://127.0.0.1:{port}/callback"));
    let ended = call(&svc, "await_connection_sign_in", json!({ "signInId": left })).await;
    assert!(ended.is_err(), "{ended:?}");

    // One that can use any port ends nobody's.
    begin(&svc, json!({ "id": any })).await;
    come_back(&asked, &fake.base).await;
    let view = call(&svc, "await_connection_sign_in", json!({ "signInId": next })).await.unwrap();
    assert_eq!(view["secrets"]["signedIn"], true, "{view}");
}

#[tokio::test]
async fn a_code_caught_on_another_device_is_taken_only_from_the_service_asked() {
    let fake = Fake::start().await;
    let (svc, _dir) = support::vault::service(None);
    // A phone's own address, which the page covers whatever its port.
    let phone = "http://127.0.0.1:45871/callback";

    let cases = [
        ("Other", Some("https://somebody.example".to_string()), false),
        ("Nameless", Some(String::new()), false),
        ("Right", Some(fake.base.clone()), true),
        // An app from before the name was passed on.
        ("Older app", None, true),
    ];
    for (name, iss, taken) in cases {
        let id = add(&svc, &fake, name).await;
        let (sign_in, asked) = begin(&svc, json!({ "id": id, "redirect": phone })).await;
        assert_eq!(asked["client_id"], DOCUMENT);
        assert_eq!(asked["redirect_uri"], phone);

        let mut code = json!({ "state": asked["state"], "code": name });
        if let Some(iss) = iss {
            code["iss"] = json!(iss);
        }
        let answer = call(&svc, "deliver_oauth_code", code).await.unwrap();
        assert_eq!(answer["delivered"], taken, "{name}");
        let ended = call(&svc, "await_connection_sign_in", json!({ "signInId": sign_in })).await;
        assert_eq!(ended.is_ok(), taken, "{name}: {ended:?}");
    }
    let sent: Vec<_> = fake.exchanges().iter().map(|form| form["code"].clone()).collect();
    assert_eq!(sent, ["Right", "Older app"]);
    assert!(fake.exchanges().iter().all(|form| form["client_id"] == DOCUMENT));
}
