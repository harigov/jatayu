//! Against a server that answers what the test says. The real one is tried with
//! this client in `jatayu-model-server`'s own tests.

use super::*;
use axum::Router;
use axum::extract::{Multipart, Path as At, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

const KEY: &str = "sesame";

/// What the server was asked, in order.
type Asked = Arc<Mutex<Vec<(String, Value)>>>;

/// Serve `routes` on this computer, and a [`Server`] that knows its key.
async fn serving(routes: impl FnOnce(Router<Asked>) -> Router<Asked>) -> (Arc<Server>, Asked) {
    let asked = Asked::default();
    let app = routes(Router::new()).with_state(asked.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (Server::new(Address::new(&address, KEY).unwrap()).unwrap(), asked)
}

fn note(asked: &Asked, what: &str, headers: &HeaderMap, body: Value) {
    assert_eq!(headers["authorization"], format!("Bearer {KEY}"));
    assert_eq!(headers[wire::EXACT], "1", "a Jatayu is never given another model");
    asked.lock().unwrap().push((what.to_string(), body));
}

#[test]
fn an_address_is_taken_as_it_is_typed() {
    let url = |typed: &str| Address::new(typed, " key ").map(|a| (a.url, a.key));
    let plain = Ok(("http://127.0.0.1:7396".to_string(), "key".to_string()));
    for typed in ["http://127.0.0.1:7396", " http://127.0.0.1:7396/ ", "http://127.0.0.1:7396/v1/"]
    {
        assert_eq!(url(typed).map_err(|e| e.message), plain, "{typed}");
    }
    assert!(Address::new("https://models.example.com", "").is_ok());
    // The key would cross the internet where anybody could read it.
    assert!(Address::new("http://models.example.com:7396", "").is_err());
    for not_one in ["", "studio", "ftp://studio.local", "http://studio.local:7396/?a=b"] {
        assert!(Address::new(not_one, "").is_err(), "{not_one}");
    }
}

#[tokio::test]
async fn a_clip_is_sent_with_what_to_expect_and_how_to_hear_it() {
    let (server, asked) = serving(|app| {
        app.route(
            "/v1/audio/transcriptions",
            post(
                |State(asked): State<Asked>, headers: HeaderMap, mut form: Multipart| async move {
                    let mut fields = serde_json::Map::new();
                    while let Some(field) = form.next_field().await.unwrap() {
                        let name = field.name().unwrap().to_string();
                        let value = match name.as_str() {
                            "file" => json!(
                                wav::decode(&field.bytes().await.unwrap()).unwrap().samples.len()
                            ),
                            "jatayu" => serde_json::from_str(&field.text().await.unwrap()).unwrap(),
                            _ => json!(field.text().await.unwrap()),
                        };
                        fields.insert(name, value);
                    }
                    note(&asked, "hear", &headers, Value::Object(fields));
                    Json(json!({ "text": "good morning",
                    "jatayu": { "token_timestamps_ms": [0, 400], "confidence": 0.5 } }))
                },
            ),
        )
    })
    .await;
    let expected = Expected { boosted: vec!["Jatayu".into()], prompt: "About birds.".into() };
    let hearing = server.clone();
    let heard = tokio::task::spawn_blocking(move || {
        hearing.hear("qwen3Asr06b", &[0; 1600], Some("en"), &expected, RecMode::Together)
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(heard.text, "good morning");
    assert_eq!(heard.jatayu.token_timestamps_ms, Some(vec![0, 400]));
    assert_eq!(heard.jatayu.confidence, Some(0.5));
    let sent = json!({
        "file": 1600, "model": "qwen3Asr06b", "language": "en", "prompt": "About birds.",
        "jatayu": { "how": "together", "boosted": ["Jatayu"] },
    });
    assert_eq!(*asked.lock().unwrap(), [("hear".to_string(), sent)]);
    assert!(server.loaded("qwen3Asr06b"), "it has just answered");
    assert!(!server.loaded("whisperTurbo"));
}

#[tokio::test]
async fn a_choice_comes_back_with_how_sure_it_was() {
    let (server, asked) = serving(|app| {
        app.route(
            "/v1/decisions",
            post(|State(asked): State<Asked>, headers: HeaderMap, body: Json<Value>| async move {
                note(&asked, "choose", &headers, body.0);
                Json(json!({ "answers": [{ "name": "choice", "choice": "later", "confidence": 0.7,
                    "probabilities": [{ "value": "now", "probability": 0.15 },
                                      { "value": "later", "probability": 0.85 }] }] }))
            }),
        )
    })
    .await;
    let options =
        ["now", "later"].map(|name| ChoiceOption { name: name.into(), description: String::new() });
    let choice = server.choose("d3Nano", "a letter", "When?", &options, true).await.unwrap();
    assert_eq!(choice.name, "later");
    assert_eq!((choice.confidence, choice.probability), (Some(0.7), Some(0.85)));
    let asked = asked.lock().unwrap();
    assert_eq!(asked[0].1["jatayu"]["interactive"], true);
    assert_eq!(asked[0].1["questions"][0]["choices"][1]["value"], "later");
}

/// What the server says is wrong reaches the person in its own words, with the
/// code the rest of Jatayu acts on.
#[tokio::test]
async fn a_refusal_keeps_its_sentence_and_its_code() {
    let refusing = |status: StatusCode, code: &'static str| {
        move || async move {
            let body = json!({ "error": { "message": "d3 Nano is not downloaded.",
                "type": "invalid_request_error", "param": "model", "code": code } });
            (status, Json(body)).into_response()
        }
    };
    let (server, _) = serving(|app| {
        app.route("/v1/jatayu/models/gone/load", post(refusing(StatusCode::NOT_FOUND, "not_found")))
            .route("/v1/jatayu/models/odd/load", post(refusing(StatusCode::CONFLICT, "novel")))
            .route("/v1/jatayu/models/locked/load", post(|| async { StatusCode::UNAUTHORIZED }))
            .route("/v1/jatayu/models/page/load", post(|| async { "<html>" }))
    })
    .await;
    let err = server.load("gone", 0).await.unwrap_err();
    assert_eq!(err.code, codes::NOT_FOUND);
    assert_eq!(err.message, "d3 Nano is not downloaded.");
    assert_eq!(server.load("odd", 0).await.unwrap_err().code, codes::PROVIDER);
    let err = server.load("locked", 0).await.unwrap_err();
    assert_eq!(err.code, codes::FORBIDDEN);
    assert!(err.message.contains("key"), "{}", err.message);
    let err = server.load("page", 0).await.unwrap_err();
    assert!(err.message.contains("not a Jatayu model server"), "{}", err.message);
}

/// Questions that cannot wait are answered from the last status, and a model
/// nothing is known of yet is not called missing.
#[tokio::test]
async fn what_is_there_is_answered_without_waiting() {
    let (server, _) = serving(|app| {
        app.route("/v1/jatayu/models/{id}/download", post(|At(_): At<String>| async { "{}" }))
            .route(
                "/v1/jatayu/status",
                get(|| async {
                    Json(json!({ "version": "9", "novel": 1, "models": [
                        { "id": "kokoro", "installed": true, "runs": true, "loaded": true },
                        { "id": "phonon", "progress": [1, 2] },
                    ] }))
                }),
            )
    })
    .await;
    assert!(server.model("kokoro").is_none(), "asked before anything was heard");
    assert!(server.unreachable().is_none());
    server.download("phonon").await.unwrap();
    let kokoro = server.model("kokoro").unwrap();
    assert!(kokoro.installed && kokoro.runs && server.loaded("kokoro"));
    let phonon = server.model("phonon").unwrap();
    assert_eq!((phonon.installed, phonon.progress), (false, Some((1, 2))));
}

#[tokio::test]
async fn a_server_that_is_off_says_so_and_what_to_do() {
    // A port nobody listens on, held on to so that no other test is given it.
    let held = tokio::net::TcpSocket::new_v4().unwrap();
    held.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = format!("http://{}", held.local_addr().unwrap());
    let server = Server::new(Address::new(&address, KEY).unwrap()).unwrap();
    let err = server.refresh().await.unwrap_err();
    assert_eq!(err.code, codes::UNREACHABLE);
    assert!(err.message.contains("isn’t answering"), "{}", err.message);
    assert!(err.message.contains("Settings → Models"), "{}", err.message);
    assert_eq!(server.unreachable(), Some(err.message));
}

/// A listener that takes each request and hangs up on it after `wait`, counting them.
async fn hanging_up_after(wait: Duration) -> (Arc<Server>, Arc<Mutex<usize>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let taken = Arc::new(Mutex::new(0));
    let count = taken.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            *count.lock().unwrap() += 1;
            let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut [0; 4096]).await;
            tokio::time::sleep(wait).await;
        }
    });
    (Server::new(Address::new(&address, KEY).unwrap()).unwrap(), taken)
}

#[tokio::test]
async fn what_was_being_answered_is_not_asked_for_twice() {
    let (server, taken) = hanging_up_after(Duration::ZERO).await;
    assert_eq!(server.paint("p", "a kite", (512, 512)).await.unwrap_err().code, codes::UNREACHABLE);
    assert_eq!(*taken.lock().unwrap(), 2, "dead at once: asked again");
    let (server, taken) = hanging_up_after(AT_ONCE + Duration::from_millis(200)).await;
    assert_eq!(server.paint("p", "a kite", (512, 512)).await.unwrap_err().code, codes::UNREACHABLE);
    assert_eq!(*taken.lock().unwrap(), 1, "it was being painted");
}

/// A server that was restarted has nothing in memory, whatever answered before.
#[tokio::test]
async fn a_model_is_not_taken_to_be_loaded_once_the_server_says_it_is_not() {
    let (server, _) = serving(|app| {
        app.route("/v1/jatayu/models/{id}/load", post(|At(_): At<String>| async { "{}" })).route(
            "/v1/jatayu/status",
            get(|| async { Json(json!({ "models": [{ "id": "d3Nano", "installed": true }] })) }),
        )
    })
    .await;
    server.load("d3Nano", 0).await.unwrap();
    server.refresh().await.unwrap();
    assert!(!server.loaded("d3Nano"));
    server.load("d3Nano", 0).await.unwrap();
    server.seen().gone("off".into());
    assert!(!server.loaded("d3Nano"));
}
