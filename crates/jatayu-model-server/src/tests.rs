//! The whole server, over a real connection: what the routes say before any model is
//! needed, asked by hand and by the client a Jatayu asks with. What a model says is
//! in `jatayu-models`.

use super::*;
use jatayu_models::decision::ChoiceOption;
use jatayu_models::local::files::ModelKind;
use jatayu_models::remote::{self, Address};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde_json::{Value, json};

const KEY: &str = "sesame";

/// One that is running, and how to ask it.
struct Running(Server, reqwest::Client);

impl Running {
    async fn new(looked_after_here: bool) -> Self {
        let listen = SocketAddr::from(([127, 0, 0, 1], 0));
        let config = Config {
            listen,
            key: KEY.into(),
            defaults: Arc::new(Defaults::default),
            looked_after_here,
        };
        Self(Server::start(config).await.unwrap(), reqwest::Client::new())
    }

    fn url(&self) -> String {
        format!("http://{}", self.0.address)
    }

    fn bare(&self, method: Method, path: &str) -> RequestBuilder {
        self.1.request(method, self.url() + path)
    }

    fn ask(&self, method: Method, path: &str) -> RequestBuilder {
        self.bare(method, path).bearer_auth(KEY)
    }

    fn jatayu(&self) -> Arc<remote::Server> {
        remote::Server::new(Address::new(&self.url(), KEY).unwrap()).unwrap()
    }
}

async fn said(request: RequestBuilder) -> (StatusCode, Value) {
    let response = request.send().await.unwrap();
    (response.status(), response.json().await.unwrap())
}

#[tokio::test]
async fn nothing_is_answered_without_the_key_but_that_it_is_running() {
    let server = Running::new(true).await;
    let health = server.bare(Method::GET, "/health").send().await.unwrap();
    assert_eq!(health.text().await.unwrap(), "ok");
    for path in ["/v1/models", "/v1/jatayu/status", "/v1/nothing"] {
        let (status, body) = said(server.bare(Method::GET, path)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(body["error"]["type"], "authentication_error");
    }
    // A new one, and the one before is no good any more.
    assert_eq!(said(server.ask(Method::GET, "/v1/models")).await.0, StatusCode::OK);
    server.0.set_key("another".into());
    assert_eq!(said(server.ask(Method::GET, "/v1/models")).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_web_page_is_refused_even_with_the_key() {
    let server = Running::new(true).await;
    let page = server.ask(Method::GET, "/v1/models").header("origin", "https://example.com");
    assert_eq!(said(page).await.0, StatusCode::FORBIDDEN);
    let renamed = server.ask(Method::GET, "/v1/models").header("host", "evil.example.com");
    assert_eq!(said(renamed).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_models_are_listed_as_openai_lists_them() {
    let server = Running::new(true).await;
    let (_, list) = said(server.ask(Method::GET, "/v1/models")).await;
    assert_eq!(list["object"], "list");
    assert!(list["data"].is_array() && list["has_more"] == false);
    let (status, body) = said(server.ask(Method::GET, "/v1/models/gpt-9")).await;
    assert_eq!((status, &body["error"]["param"]), (StatusCode::NOT_FOUND, &json!("model")));
}

#[tokio::test]
async fn what_there_is_no_answer_to_says_why_in_openai_s_shape() {
    let server = Running::new(true).await;
    let post = |path: &str, body: Value| server.ask(Method::POST, path).json(&body);
    let choices = json!(["a", "b"]);
    for (request, param) in [
        (post("/v1/audio/speech", json!({ "input": "  " })), "input"),
        (post("/v1/audio/speech", json!({ "voice": "alloy" })), "input"),
        (post("/v1/decisions", json!({ "questions": [] })), "questions"),
        (post("/v1/decisions", json!({ "questions": [{ "choices": ["a"] }] })), "questions"),
        (
            post(
                "/v1/decisions",
                json!({ "questions": [{ "type": "number", "choices": choices }] }),
            ),
            "questions",
        ),
        (post("/v1/images/generations", json!({ "prompt": "" })), "prompt"),
        (post("/v1/audio/transcriptions", json!({})), "file"),
        (
            server
                .ask(Method::POST, "/v1/audio/transcriptions")
                .multipart(reqwest::multipart::Form::new().text("model", "whisper-1")),
            "file",
        ),
    ] {
        let (status, body) = said(request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"]["param"], param, "{body}");
        assert!(!body["error"]["message"].as_str().unwrap().is_empty());
    }
    // There is no chat model, and who looks for one is told what there is.
    let (status, body) = said(post("/v1/chat/completions", json!({}))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body["error"]["message"].as_str().unwrap().contains("no chat model"));
    let too_long = json!({ "input": "a".repeat(MAX_REQUEST + 1) });
    assert_ne!(said(post("/v1/audio/speech", too_long)).await.0, StatusCode::OK);
}

#[tokio::test]
async fn a_jatayu_reads_what_is_here_and_is_never_given_another_model() {
    let server = Running::new(false).await;
    let jatayu = server.jatayu();
    let status = jatayu.refresh().await.unwrap();
    assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
    let phonon = jatayu.model("phonon").expect("the whole catalogue is there");
    // Asked of the library: another crate in the same build may have turned `speech` on.
    assert_eq!(phonon.runs, jatayu_models::place::can_run(ModelKind::Voice));
    let options = ["a", "b"].map(|name| ChoiceOption { name: name.into(), description: "".into() });
    let missing = jatayu.choose("d9", "state", "which", &options, true).await.unwrap_err();
    assert_eq!(missing.code, codes::NOT_FOUND);
    let missing = jatayu.paint("dall-e-9", "a kite", (512, 512)).await.unwrap_err();
    assert_eq!(missing.code, codes::NOT_FOUND);
    for missing in [jatayu.load("nothing", 0).await.map(drop), jatayu.download("nothing").await] {
        assert_eq!(missing.unwrap_err().code, codes::NOT_FOUND);
    }
}

#[tokio::test]
async fn in_the_app_no_other_program_downloads_or_deletes_a_model() {
    let server = Running::new(true).await;
    let model = "/v1/jatayu/models/phonon";
    for (method, path) in [
        (Method::POST, format!("{model}/download")),
        (Method::DELETE, format!("{model}/download")),
        (Method::DELETE, model.to_string()),
    ] {
        let (status, body) = said(server.ask(method, &path)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert!(body["error"]["message"].as_str().unwrap().contains("Settings"));
    }
}

#[tokio::test]
async fn the_port_is_free_again_once_it_has_stopped() {
    let mut again = None;
    // Another test may be given the port in the moment nobody has it: not every time.
    for _ in 0..3 {
        let server = Running::new(true).await;
        let listen = server.0.address;
        let config = || Config {
            listen,
            key: KEY.into(),
            defaults: Arc::new(Defaults::default),
            looked_after_here: true,
        };
        let taken = Server::start(config()).await.err().unwrap();
        assert!(taken.message.contains("another program"), "{}", taken.message);
        server.0.stop().await;
        again = Server::start(config()).await.ok();
        if again.is_some() {
            break;
        }
    }
    again.expect("the port was not let go of").stop().await;
}

/// Or the sound that a program is still sending, or is being heard, would be heard on
/// the model server that Jatayu went over to.
#[tokio::test]
async fn what_is_being_answered_when_it_stops_is_given_up() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = Running::new(true).await;
    let mut program = tokio::net::TcpStream::connect(server.0.address).await.unwrap();
    let begun = format!(
        "POST /v1/audio/transcriptions HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {KEY}\r\n\
         Content-Type: multipart/form-data; boundary=x\r\nContent-Length: 9999\r\n\r\n--x\r\n"
    );
    program.write_all(begun.as_bytes()).await.unwrap();
    while server.0.shared.lines.hear.is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let shared = server.0.shared.clone();
    server.0.stop().await;
    assert!(shared.lines.hear.is_empty(), "nobody is being answered any more");
    let mut answer = [0; 12];
    program.read_exact(&mut answer).await.unwrap();
    assert!(answer.ends_with(b"503"), "{}", String::from_utf8_lossy(&answer));
}
