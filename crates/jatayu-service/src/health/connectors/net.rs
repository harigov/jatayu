//! The real [`Net`]: the network a source is handed, the only way it
//! reaches anything.
//!
//! A connector says which hosts it talks to
//! ([`ConnectorInfo::hosts`](jatayu_core::health::ConnectorInfo)) and gets a
//! [`Net`] that goes there and nowhere else. The rules are the ones Money's
//! and Libre's clients each kept for themselves, kept once here:
//!
//! - **https only**, to a host that is exactly one of the declared ones, on
//!   its default port, with no user name or password in the address. A test
//!   registry's `Net` may also reach `127.0.0.1` or `localhost` over plain
//!   http, for a fake server; nothing else gets that.
//! - **No redirects followed.** A 3xx comes back as an answer with its
//!   status and no body, so a connector cannot be walked to another host.
//! - **Every answer capped** ([`MAX_ANSWER_BYTES`] unless the connector asks
//!   for less) before a byte of it is kept.
//! - **Headers that steer the connection are refused**: `Host`,
//!   `Content-Length`, `Transfer-Encoding`, `Connection`. The client sets
//!   them.
//! - The shared timeouts, and Jatayu's own `User-Agent` unless the connector
//!   names one.
//! - **Errors carry no address.** What failed is said in [`NetError`]'s
//!   kind; the connector turns it into words that name its own service.
//!
//! A plugin would get the same `Net`, as a host import: what it declared is
//! then a rule the host keeps, not a promise the plugin makes.

use crate::http;
use jatayu_sources::{
    BoxFuture, MAX_ANSWER_BYTES, Method, Net, NetError, NetErrorKind, NetRequest, NetResponse,
    REFUSED_HEADERS,
};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// See the module's doc.
#[derive(Clone)]
pub struct HostNet {
    hosts: Arc<[String]>,
    max_bytes: usize,
    loopback: bool,
}

impl std::fmt::Debug for HostNet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostNet")
            .field("hosts", &self.hosts)
            .field("loopback", &self.loopback)
            .finish()
    }
}

impl HostNet {
    /// A network to `hosts` (lowercased, exact). `loopback` also allows plain
    /// http to `127.0.0.1` and `localhost`, for tests.
    pub(crate) fn new(hosts: &[String], loopback: bool) -> Self {
        let hosts: Vec<String> = hosts.iter().map(|h| h.trim().to_ascii_lowercase()).collect();
        HostNet { hosts: hosts.into(), max_bytes: MAX_ANSWER_BYTES, loopback }
    }

    /// The same network with a smaller cap on each answer. Never larger than
    /// [`MAX_ANSWER_BYTES`].
    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes.min(MAX_ANSWER_BYTES);
        self
    }

    /// Whether `url` is one this network reaches; for a connector that wants
    /// to check an address before it builds a request on it.
    pub fn allows(&self, url: &str) -> bool {
        reqwest::Url::parse(url).is_ok_and(|u| self.check(&u).is_ok())
    }

    fn check(&self, url: &reqwest::Url) -> Result<(), NetError> {
        let refuse = || NetError::new(NetErrorKind::NotAllowed, "that address is not allowed");
        if !url.username().is_empty() || url.password().is_some() {
            return Err(refuse());
        }
        let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
        let declared =
            url.scheme() == "https" && url.port().is_none() && self.hosts.contains(&host);
        let test_server = self.loopback
            && matches!(url.scheme(), "http" | "https")
            && matches!(host.as_str(), "127.0.0.1" | "localhost");
        if declared || test_server { Ok(()) } else { Err(refuse()) }
    }

    /// Send `request` and read its answer. See the module's doc for what is
    /// refused.
    async fn send_now(&self, request: NetRequest) -> Result<NetResponse, NetError> {
        let url = reqwest::Url::parse(&request.url)
            .map_err(|_| NetError::new(NetErrorKind::NotAllowed, "that is not an address"))?;
        self.check(&url)?;
        let https_only = url.scheme() == "https" && !self.loopback;
        let client = client(https_only)?;
        let method = match request.method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
        };
        let mut builder = client.request(method, url);
        for (name, value) in &request.headers {
            if REFUSED_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
                return Err(NetError::new(NetErrorKind::NotAllowed, "that header is not allowed"));
            }
            let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| NetError::new(NetErrorKind::NotAllowed, "that is not a header"))?;
            let value = reqwest::header::HeaderValue::from_str(value)
                .map_err(|_| NetError::new(NetErrorKind::NotAllowed, "that is not a header"))?;
            builder = builder.header(name, value);
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }
        let response = builder.send().await.map_err(|e| transport(&e))?;
        let status = response.status().as_u16();
        let headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .filter_map(|(n, v)| Some((n.as_str().to_ascii_lowercase(), v.to_str().ok()?.into())))
            .collect();
        if response.status().is_redirection() {
            // Never followed and never read.
            return Ok(NetResponse { status, headers, body: Vec::new() });
        }
        let body = http::read_capped(response, self.max_bytes, String::new).await.map_err(|e| {
            if e.code == crate::error::codes::TOO_LARGE {
                NetError::new(NetErrorKind::TooLarge, "the answer was too large")
            } else {
                NetError::new(NetErrorKind::Failed, e.message)
            }
        })?;
        Ok(NetResponse { status, headers, body })
    }
}

/// The client every connector's requests go over: no redirects, the shared
/// timeouts, https only unless this is a test registry's loopback.
impl Net for HostNet {
    fn send<'a>(&'a self, request: NetRequest) -> BoxFuture<'a, Result<NetResponse, NetError>> {
        Box::pin(self.send_now(request))
    }
}

fn client(https_only: bool) -> Result<&'static reqwest::Client, NetError> {
    static HTTPS: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    static LOOPBACK: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    let cell = if https_only { &HTTPS } else { &LOOPBACK };
    cell.get_or_init(|| {
        let mut builder = reqwest::Client::builder()
            .timeout(FETCH_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .https_only(https_only)
            .user_agent(http::USER_AGENT);
        if !https_only {
            builder = builder.no_proxy();
        }
        builder.build().map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(|_| NetError::new(NetErrorKind::Failed, "the network client could not start"))
}

fn transport(e: &reqwest::Error) -> NetError {
    if e.is_timeout() {
        NetError::new(NetErrorKind::TimedOut, "no answer in time")
    } else if e.is_connect() {
        NetError::new(NetErrorKind::Unreachable, "could not be reached")
    } else {
        NetError::new(NetErrorKind::Failed, http::strip_url(&e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::get;

    fn net(hosts: &[&str]) -> HostNet {
        HostNet::new(&hosts.iter().map(|h| h.to_string()).collect::<Vec<_>>(), false)
    }

    #[test]
    fn only_the_declared_hosts_over_https_on_their_own_port() {
        let n = net(&["api.libreview.io", "API-EU.libreview.io"]);
        assert!(n.allows("https://api.libreview.io/llu/auth/login"));
        assert!(n.allows("https://api-eu.libreview.io/x"), "hosts are compared in lowercase");
        for refused in [
            "http://api.libreview.io/x",
            "https://api.libreview.io:8443/x",
            "https://evil.example/x",
            "https://api.libreview.io.evil.example/x",
            "https://user:pw@api.libreview.io/x",
            "https://127.0.0.1/x",
            "file:///etc/passwd",
            "not a url",
        ] {
            assert!(!n.allows(refused), "{refused}");
        }
    }

    #[test]
    fn loopback_is_for_test_registries_only() {
        assert!(!net(&[]).allows("http://127.0.0.1:9/x"));
        let test = HostNet::new(&[], true);
        assert!(test.allows("http://127.0.0.1:9/x") && test.allows("http://localhost:9/x"));
        assert!(!test.allows("http://10.0.0.1/x"));
    }

    async fn serve(router: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn a_redirect_is_answered_not_followed_and_answers_are_capped() {
        let base = serve(
            Router::new()
                .route(
                    "/hop",
                    get(|| async {
                        (StatusCode::FOUND, [("location", "https://evil.example/")], "secret")
                            .into_response()
                    }),
                )
                .route("/big", get(|| async { "x".repeat(2048) }))
                .route("/ok", get(|| async { ([("x-thing", "yes")], "fine") })),
        )
        .await;
        let n = HostNet::new(&[], true);
        let hop = n.send_now(NetRequest::get(format!("{base}/hop"))).await.unwrap();
        assert_eq!(hop.status, 302);
        assert!(hop.body.is_empty(), "a redirect's body is never read");

        let small = n.clone().with_max_bytes(1024);
        let big = small.send_now(NetRequest::get(format!("{base}/big"))).await;
        assert_eq!(big.err().map(|e| e.kind), Some(NetErrorKind::TooLarge));

        let ok = n.send_now(NetRequest::get(format!("{base}/ok"))).await.unwrap();
        assert_eq!((ok.status, ok.body.as_slice()), (200, b"fine".as_slice()));
        assert_eq!(ok.header("X-Thing"), Some("yes"));
    }

    #[tokio::test]
    async fn steering_headers_are_refused_before_anything_is_sent() {
        let n = HostNet::new(&[], true);
        for name in ["Host", "content-length", "Transfer-Encoding", "connection"] {
            let request = NetRequest::get("http://127.0.0.1:9/x").header(name, "x");
            let refused = n.send_now(request).await.err().map(|e| e.kind);
            assert_eq!(refused, Some(NetErrorKind::NotAllowed), "{name}");
        }
    }

    #[tokio::test]
    async fn a_refusal_or_failure_never_names_the_address() {
        let n = net(&["api.libreview.io"]);
        let e = n.send_now(NetRequest::get("https://evil.example/secret-path")).await.unwrap_err();
        assert!(!e.detail.contains("evil") && !e.detail.contains("secret"));
        let closed = HostNet::new(&[], true);
        let e =
            closed.send_now(NetRequest::get("http://127.0.0.1:9/secret-path")).await.unwrap_err();
        assert!(!e.detail.contains("secret-path") && !e.detail.contains("127.0.0.1"), "{e:?}");
    }
}
