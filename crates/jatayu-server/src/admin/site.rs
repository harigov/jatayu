//! The Server page, in a browser.
//!
//! A household server in a container has no desktop app beside it for its
//! administrator, so the process itself serves one page (`admin.html`, built
//! with the rest of the interface) and the few routes that page needs. They
//! are on the main listener, next to the administrator's own routes, and only
//! when the process was handed the page's files ([`Host::set_admin_site`]);
//! without them `/` is a 404 as it always was.
//!
//! # Who is let in
//!
//! The administrator's passphrase, the one that opens the system vault, and
//! nothing else: there is no token to paste into a browser. A right one opens
//! a session -- a random cookie kept here only as its hash, an hour unused and
//! twelve hours at most, eight at a time -- and a CSRF token the page sends
//! back in a header on everything it asks. The cookie is `HttpOnly` and
//! `SameSite=Strict`; the header and an `Origin` that names this host are two
//! more things a page on another site cannot do. A session is not tied to an
//! address: behind a container's port mapping every browser may look like the
//! gateway.
//!
//! Wrong passphrases are counted per address, apart from the administrator's
//! tokens, and answered after a fixed wait, so neither the count nor the time
//! says how close a guess was.
//!
//! # What a session may do
//!
//! The same operations the shell may ask ([`wire::AdminOp`]) and no others,
//! sent in process into the administrator's routes -- the ones without the
//! gate, which this module stands in front of. The ones the shell confirms
//! natively here need the passphrase again, proved on the spot, so a stolen
//! session cannot invite somebody, change a key or switch a person off. Like
//! those routes, none of this reaches inside anybody's vault.

// A refusal here is the response itself, made once per request and sent
// straight back; boxing it to keep `Result` small would buy nothing.
#![allow(clippy::result_large_err)]

use super::wire::{AdminOp, SiteState, Via};
use super::{Asker, admin_of, admin_routes, failure, refuse};
use crate::auth::{constant_time_eq, hash, random_token};
use crate::host::Host;
use crate::web::Assets;
use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use jatayu_service::error::{CommandError, codes};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// Unused for this long, a session has to type the passphrase again.
const IDLE: Duration = Duration::from_secs(60 * 60);
/// However busy, a session lasts this long.
const MAX_AGE: Duration = Duration::from_secs(12 * 60 * 60);
/// More live sessions than this and the oldest is dropped. An administrator
/// has a browser or two.
const MAX_SESSIONS: usize = 8;
/// The shortest passphrase a new server is made with.
const MIN_PASSPHRASE: usize = 12;
/// The most a request of this page may be, as the administrator's routes'.
const MAX_BODY: usize = 64 * 1024;
/// The most an answer from the routes is read back as: a long people list.
const MAX_ANSWER: usize = 16 * 1024 * 1024;

/// The session cookie on a listener with a certificate: `__Host-` makes the
/// browser refuse it unless `Secure`, `Path=/` and without a `Domain`.
const COOKIE_SECURE: &str = "__Host-jatayu-admin";
/// The same, for a server behind a reverse proxy that does the TLS: the
/// browser sees the proxy's address, so the prefix and `Secure` would be
/// refused by a plain-HTTP proxy hop in front of a test, and are no use to a
/// listener that cannot say it is secure.
const COOKIE_PLAIN: &str = "jatayu-admin";
/// What the page sends the CSRF token in.
const CSRF_HEADER: &str = "x-jatayu-admin-csrf";

/// The least a failed sign-in takes, counted from the request's arrival, so
/// a wrong passphrase costs the same whenever and however it was wrong.
#[cfg(not(test))]
const FAILURE_FLOOR: Duration = Duration::from_millis(1000);
#[cfg(test)]
const FAILURE_FLOOR: Duration = Duration::from_millis(0);
/// Up to this much more, at random, so the floor is not itself a signature.
#[cfg(not(test))]
const FAILURE_JITTER_MS: u16 = 300;
#[cfg(test)]
const FAILURE_JITTER_MS: u16 = 2;

struct Live {
    /// The hash of the cookie: the cookie itself is not kept.
    key: String,
    csrf: String,
    opened: Instant,
    last_used: Instant,
}

impl Live {
    fn live(&self, now: Instant) -> bool {
        now.duration_since(self.last_used) < IDLE && now.duration_since(self.opened) < MAX_AGE
    }
}

/// The browsers signed in, in memory only: a restart signs everybody out,
/// which is the right thing for a server whose system vault locks with it.
#[derive(Default)]
struct Sessions(Mutex<Vec<Live>>);

impl Sessions {
    fn locked(&self) -> std::sync::MutexGuard<'_, Vec<Live>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A new session: its cookie's value and its CSRF token, each shown once.
    fn open(&self) -> (String, String) {
        let (cookie, csrf) = (random_token(), random_token());
        let now = Instant::now();
        let mut live = self.locked();
        live.retain(|s| s.live(now));
        live.push(Live { key: hash(&cookie), csrf: csrf.clone(), opened: now, last_used: now });
        while live.len() > MAX_SESSIONS {
            live.remove(0);
        }
        (cookie, csrf)
    }

    /// The CSRF token of the session `cookie` belongs to, counting the look
    /// as use; `None` when there is none or it has lapsed.
    fn csrf_of(&self, cookie: &str) -> Option<String> {
        let key = hash(cookie);
        let now = Instant::now();
        let mut live = self.locked();
        live.retain(|s| s.live(now));
        let found = live.iter_mut().find(|s| constant_time_eq(&s.key, &key))?;
        found.last_used = now;
        Some(found.csrf.clone())
    }

    fn close(&self, cookie: &str) {
        let key = hash(cookie);
        self.locked().retain(|s| !constant_time_eq(&s.key, &key));
    }
}

struct Site {
    host: Arc<Host>,
    assets: Assets,
    tls: bool,
    /// The certificate a device is told to pin; empty with no TLS of our own.
    fingerprint: String,
    sessions: Sessions,
    /// The administrator's routes with no gate in front, for in-process use.
    routes: Router,
    /// One passphrase check at a time. Each is a memory-hard key derivation
    /// of a few hundred megabytes, asked by somebody not yet signed in, so
    /// a burst of them must queue rather than run side by side.
    deriving: tokio::sync::Semaphore,
}

/// The port a reverse proxy serves https on when an address names none.
const HTTPS_PORT: u16 = 443;

/// How long a passphrase check waits its turn before it is turned away.
const DERIVE_QUEUE: Duration = Duration::from_secs(30);

/// The page's routes, when there is a page to serve: `None` on a personal
/// server and where [`Host::set_admin_site`] was never called, which then
/// answers exactly what it did before. Its one fallback is the page's files,
/// so the router it is merged into must have none -- the network router has
/// none.
pub fn router(host: Arc<Host>, fingerprint: String) -> Option<Router> {
    if !host.is_multi() {
        return None;
    }
    let (assets, tls) = host.admin_site()?;
    let site = Arc::new(Site {
        routes: admin_routes(host.clone()),
        host,
        assets,
        tls,
        fingerprint,
        sessions: Sessions::default(),
        deriving: tokio::sync::Semaphore::new(1),
    });
    Some(
        Router::new()
            .route("/", get(files))
            .route("/admin", get(files))
            .route("/v1/admin/site/state", get(state))
            .route("/v1/admin/site/setup", post(setup))
            .route("/v1/admin/site/sign-in", post(sign_in))
            .route("/v1/admin/site/sign-out", post(sign_out))
            .route("/v1/admin/op", post(op))
            .fallback(files)
            .with_state(site),
    )
}

// ---- the small parts -------------------------------------------------------------

/// What a request asked, read once: who from, what it said, and its body.
struct Asked {
    peer: Option<SocketAddr>,
    /// Whom it is counted against: see [`Host::client_address`].
    source: Option<IpAddr>,
    headers: HeaderMap,
    host: String,
    body: axum::body::Bytes,
}

impl Asked {
    fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T, Response> {
        serde_json::from_slice(&self.body).map_err(|_| {
            refuse(StatusCode::BAD_REQUEST, codes::INVALID, "That was not understood.")
        })
    }
}

/// The name a request was made to: `Host`, or the authority of an HTTP/2
/// request's address, which has no `Host` header.
fn host_of(headers: &HeaderMap, uri: &Uri) -> String {
    headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or_else(|| uri.authority().map(|a| a.to_string()))
        .unwrap_or_default()
}

/// A write that says where it came from must say this server. A browser
/// always does for a page on another site; a script that is not a browser
/// need not, and has the CSRF token to get past instead. A reverse proxy that
/// keeps the browser's `Host` is the same host; one that rewrites it names the
/// browser's in `X-Forwarded-Host`.
fn same_origin(headers: &HeaderMap, host: &str) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else { return true };
    let Ok(origin) = origin.to_str() else { return false };
    let Some((_, authority)) = origin.split_once("://") else { return false };
    let forwarded = headers.get("x-forwarded-host").and_then(|v| v.to_str().ok());
    [Some(host), forwarded].into_iter().flatten().any(|h| h.eq_ignore_ascii_case(authority))
}

/// The cookie's value, if the browser sent one by this name.
fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|part| part.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// Read a write: its origin checked, its body taken.
async fn take(server: &Host, req: Request) -> Result<Asked, Response> {
    let (parts, body) = req.into_parts();
    let host = host_of(&parts.headers, &parts.uri);
    if !same_origin(&parts.headers, &host) {
        return Err(refuse(
            StatusCode::FORBIDDEN,
            codes::FORBIDDEN,
            "That came from another site.",
        ));
    }
    let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let source = server.client_address(peer.map(|p| p.ip()), &parts.headers);
    let body = axum::body::to_bytes(body, MAX_BODY).await.map_err(|_| {
        refuse(StatusCode::PAYLOAD_TOO_LARGE, codes::TOO_LARGE, "That was too large.")
    })?;
    Ok(Asked { peer, source, headers: parts.headers, host, body })
}

/// Wait out [`FAILURE_FLOOR`] (and a little jitter), counted from `started`.
async fn pad_failure(started: Instant) {
    let wait =
        FAILURE_FLOOR + Duration::from_millis(u64::from(rand::random::<u16>() % FAILURE_JITTER_MS));
    tokio::time::sleep(wait.saturating_sub(started.elapsed())).await;
}

/// Whether `e` says a credential did not check out, rather than that
/// something else went wrong.
fn is_wrong(e: &CommandError) -> bool {
    e.code == "unauthorized" || e.code == codes::BAD_PASSWORD
}

fn too_many() -> Response {
    refuse(
        StatusCode::TOO_MANY_REQUESTS,
        "too_many_attempts",
        "too many wrong attempts from that address; try again in a few minutes",
    )
}

fn not_signed_in() -> Response {
    refuse(StatusCode::UNAUTHORIZED, "unauthorized", "Sign in first.")
}

fn wrong_passphrase() -> Response {
    refuse(StatusCode::UNAUTHORIZED, "unauthorized", "That passphrase is not right.")
}

/// An answer no browser or proxy should keep: some of them carry a secret.
fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

impl Site {
    fn cookie_name(&self) -> &'static str {
        if self.tls { COOKIE_SECURE } else { COOKIE_PLAIN }
    }

    fn set_cookie(&self, value: &str, max_age: Duration) -> String {
        let secure = if self.tls { " Secure;" } else { "" };
        format!(
            "{}={value}; Path=/;{secure} HttpOnly; SameSite=Strict; Max-Age={}",
            self.cookie_name(),
            max_age.as_secs()
        )
    }

    /// The CSRF token of the session this request's cookie is, if it is one.
    fn csrf_of(&self, headers: &HeaderMap) -> Option<String> {
        self.sessions.csrf_of(cookie_value(headers, self.cookie_name())?)
    }

    /// A signed-in browser that sent its CSRF token, or the refusal.
    fn authorised(&self, headers: &HeaderMap) -> Result<(), Response> {
        let Some(csrf) = self.csrf_of(headers) else { return Err(not_signed_in()) };
        let sent = headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok()).unwrap_or_default();
        if constant_time_eq(&csrf, sent) {
            Ok(())
        } else {
            Err(refuse(
                StatusCode::FORBIDDEN,
                codes::FORBIDDEN,
                "That page was not the one signed in.",
            ))
        }
    }

    fn site_state(&self, signed_in: bool) -> Result<SiteState, CommandError> {
        let admin = admin_of(&self.host)?;
        Ok(SiteState {
            needs_setup: admin.needs_setup(),
            signed_in,
            system_unlocked: admin.system_unlocked(),
            server: self.host.name.clone(),
            public_address: public_address(&self.host),
        })
    }

    /// Check `passphrase` against the system vault, counting a wrong one
    /// against the address and holding the answer back as a failed sign-in is.
    async fn prove(&self, source: Option<IpAddr>, passphrase: &str) -> Result<(), Response> {
        let started = Instant::now();
        let _turn = self.turn().await?;
        // Asked after the wait, so the guesses queued behind a wrong one
        // see it counted.
        if self.host.page_turned_away(source) {
            return Err(too_many());
        }
        let outcome = admin_of(&self.host).map_err(failure)?.prove_passphrase(passphrase).await;
        match outcome {
            Ok(()) => {
                self.host.page_ok(source);
                Ok(())
            }
            Err(e) if is_wrong(&e) => {
                self.host.page_failed(source);
                pad_failure(started).await;
                Err(wrong_passphrase())
            }
            Err(e) => Err(failure(e)),
        }
    }

    /// Wait for the one passphrase check that may run at a time.
    async fn turn(&self) -> Result<tokio::sync::SemaphorePermit<'_>, Response> {
        match tokio::time::timeout(DERIVE_QUEUE, self.deriving.acquire()).await {
            Ok(Ok(permit)) => Ok(permit),
            _ => Err(too_many()),
        }
    }

    /// Open a session and answer `{csrf, state}` with its cookie.
    fn signed_in(&self) -> Response {
        let (cookie, csrf) = self.sessions.open();
        let state = match self.site_state(true) {
            Ok(state) => state,
            Err(e) => return failure(e),
        };
        let mut response = no_store(Json(json!({ "csrf": csrf, "state": state })).into_response());
        if let Ok(value) = HeaderValue::from_str(&self.set_cookie(&cookie, MAX_AGE)) {
            response.headers_mut().insert(header::SET_COOKIE, value);
        }
        response
    }
}

impl From<Response> for Refusal {
    fn from(r: Response) -> Self {
        Refusal(r)
    }
}

/// Lets `?` carry a ready-made refusal out of a handler.
struct Refusal(Response);

impl From<CommandError> for Refusal {
    fn from(e: CommandError) -> Self {
        Refusal(failure(e))
    }
}

/// The address devices reach this server by, when the administrator has said.
fn public_address(host: &Host) -> Option<String> {
    let view = admin_of(host).ok()?.server_settings().ok()?;
    view.settings.public_address.map(|a| a.trim().to_string()).filter(|a| !a.is_empty())
}

// ---- state, setup, sign-in and sign-out --------------------------------------------

/// `GET /v1/admin/site/state`: asked before anything else, with no session.
async fn state(State(site): State<Arc<Site>>, headers: HeaderMap) -> Response {
    let signed_in = site.csrf_of(&headers).is_some();
    match site.site_state(signed_in) {
        Ok(state) => no_store(Json(state).into_response()),
        Err(e) => failure(e),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetupBody {
    setup_code: String,
    passphrase: String,
    #[serde(default)]
    public_address: Option<String>,
}

/// `POST /v1/admin/site/setup`: claim a new server with the code its log
/// printed, make its system vault under a passphrase, and sign in.
async fn setup(State(site): State<Arc<Site>>, req: Request) -> Response {
    let outcome: Result<Response, Refusal> = async {
        let asked = take(&site.host, req).await?;
        let body: SetupBody = asked.json()?;
        let admin = admin_of(&site.host)?;
        if !admin.needs_setup() {
            return Err(refuse(
                StatusCode::CONFLICT,
                codes::CONFLICT,
                "This server is already set up.",
            )
            .into());
        }
        if body.passphrase.chars().count() < MIN_PASSPHRASE {
            return Err(CommandError::new(
                codes::INVALID,
                format!("The passphrase needs at least {MIN_PASSPHRASE} characters."),
            )
            .into());
        }
        let source = asked.source;
        let started = Instant::now();
        let _turn = site.turn().await?;
        if site.host.page_turned_away(source) {
            return Err(too_many().into());
        }
        match admin.create_system_vault(body.setup_code.trim(), &body.passphrase).await {
            Ok(()) => site.host.page_ok(source),
            Err(e) => {
                // A wrong setup code is a guess at a secret like any other.
                if is_wrong(&e) || e.code == "bad_code" || e.code == codes::FORBIDDEN {
                    site.host.page_failed(source);
                    pad_failure(started).await;
                }
                return Err(e.into());
            }
        }
        if let Some(address) =
            body.public_address.map(|a| a.trim().to_string()).filter(|a| !a.is_empty())
        {
            let mut settings = admin.server_settings().map(|v| v.settings).unwrap_or_default();
            settings.public_address = Some(address);
            if let Err(e) = admin.save_server_settings(settings) {
                // The server is made; the address can be set again on the page.
                tracing::warn!(code = %e.code, "the public address was not kept at setup");
            }
        }
        tracing::info!("a server was set up from a browser");
        Ok(site.signed_in())
    }
    .await;
    outcome.unwrap_or_else(|Refusal(r)| r)
}

#[derive(Deserialize)]
struct SignInBody {
    passphrase: String,
}

/// `POST /v1/admin/site/sign-in`: the passphrase, once.
async fn sign_in(State(site): State<Arc<Site>>, req: Request) -> Response {
    let outcome: Result<Response, Refusal> = async {
        let asked = take(&site.host, req).await?;
        let body: SignInBody = asked.json()?;
        site.prove(asked.source, &body.passphrase).await?;
        Ok(site.signed_in())
    }
    .await;
    outcome.unwrap_or_else(|Refusal(r)| r)
}

/// `POST /v1/admin/site/sign-out`.
async fn sign_out(State(site): State<Arc<Site>>, req: Request) -> Response {
    let outcome: Result<Response, Refusal> = async {
        let asked = take(&site.host, req).await?;
        site.authorised(&asked.headers)?;
        if let Some(cookie) = cookie_value(&asked.headers, site.cookie_name()) {
            site.sessions.close(cookie);
        }
        let mut response = no_store(Json(json!({})).into_response());
        if let Ok(value) = HeaderValue::from_str(&site.set_cookie("", Duration::ZERO)) {
            response.headers_mut().insert(header::SET_COOKIE, value);
        }
        Ok(response)
    }
    .await;
    outcome.unwrap_or_else(|Refusal(r)| r)
}

// ---- the operations --------------------------------------------------------------------

#[derive(Deserialize)]
struct OpBody {
    op: AdminOp,
    #[serde(default)]
    passphrase: Option<String>,
}

/// `POST /v1/admin/op`: one operation of the administrator's, sent in process
/// into the routes the shell's operations name.
async fn op(State(site): State<Arc<Site>>, req: Request) -> Response {
    let outcome: Result<Response, Refusal> = async {
        let asked = take(&site.host, req).await?;
        site.authorised(&asked.headers)?;
        let body: OpBody = asked.json()?;
        let op = body.op;
        if op.confirm().is_some() {
            let Some(passphrase) = body.passphrase.as_deref().filter(|p| !p.is_empty()) else {
                return Err(refuse(
                    StatusCode::FORBIDDEN,
                    "passphrase_required",
                    "This needs the passphrase typed again.",
                )
                .into());
            };
            site.prove(asked.source, passphrase).await?;
        }
        let (method, path, payload) =
            op.route().map_err(|e| refuse(StatusCode::BAD_REQUEST, codes::INVALID, &e))?;

        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(match payload {
                Some(value) => Body::from(serde_json::to_vec(&value).unwrap_or_default()),
                None => Body::empty(),
            })
            .map_err(|_| {
                refuse(StatusCode::BAD_REQUEST, codes::INVALID, "That was not understood.")
            })?;
        request.extensions_mut().insert(Asker {
            via: Via::Browser,
            token_id: None,
            token_name: "browser".into(),
        });
        if let Some(peer) = asked.peer {
            request.extensions_mut().insert(ConnectInfo(peer));
        }
        let response = match site.routes.clone().oneshot(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        };
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, MAX_ANSWER).await.map_err(|_| {
            refuse(StatusCode::INTERNAL_SERVER_ERROR, codes::INTERNAL, "That answer was too large.")
        })?;
        let mut answer: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if parts.status.is_success() {
            word_invitation(&site, &op, &asked.host, &mut answer);
        }
        Ok(no_store((parts.status, Json(answer)).into_response()))
    }
    .await;
    outcome.unwrap_or_else(|Refusal(r)| r)
}

/// Give an invitation's answer the link and QR code the page shows: built
/// from the address typed beside the invitation, else the one the
/// administrator saved, else the one this page was reached by, with the
/// certificate a device is to pin. An address with no port takes the port
/// this page was reached on, as the command line's invitations take the
/// listening one; with no certificate of the server's own a reverse proxy
/// answers, so it takes https's. The server cannot know its own public
/// address -- in a container it sees only its own -- so what the directory
/// made is replaced.
fn word_invitation(site: &Site, op: &AdminOp, reached_by: &str, answer: &mut Value) {
    let typed = match op {
        AdminOp::Invite { host, .. } | AdminOp::Reinvite { host, .. } => host.as_deref(),
        _ => return,
    };
    let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_string);
    let (Some(code), Some(handle)) = (text("code"), text("handle")) else { return };
    let address = typed
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .map(str::to_string)
        .or_else(|| public_address(&site.host))
        .or_else(|| Some(reached_by.to_string()).filter(|h| !h.is_empty()));
    let Some(mut address) = address else { return };
    let serving = if site.tls { port_of(reached_by) } else { Some(HTTPS_PORT) };
    if let Some(port) = serving
        && port_of(&address).is_none()
    {
        address = crate::addresses::with_port(&address, port);
    }
    let invitation = crate::pairing::enroll_invitation(
        &address,
        &site.fingerprint,
        &code,
        &handle,
        &site.host.name,
    );
    if let Some(object) = answer.as_object_mut() {
        object.insert("link".into(), Value::String(invitation.url));
        object.insert("qrSvg".into(), Value::String(invitation.qr_svg));
    }
}

/// The port a `Host` header names, if it names one: `name:port`,
/// `1.2.3.4:port` or `[v6]:port`.
fn port_of(host: &str) -> Option<u16> {
    let (before, port) = host.trim().rsplit_once(':')?;
    if before.contains(':') && !before.ends_with(']') {
        return None; // a bare IPv6 address, all colons and no port
    }
    port.parse().ok()
}

// ---- the page's files --------------------------------------------------------------------

/// The page for `/`, `/admin` and any place in it, and its built files. Never
/// under `/v1/`, and never the person's own page.
async fn files(State(site): State<Arc<Site>>, method: Method, uri: Uri) -> Response {
    let gone = || refuse(StatusCode::NOT_FOUND, codes::NOT_FOUND, "Nothing is here.");
    if !matches!(method, Method::GET | Method::HEAD) {
        return gone();
    }
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("v1/") || path == "index.html" {
        return gone();
    }
    let last = path.rsplit('/').next().unwrap_or(path);
    let wanted =
        if path.is_empty() || path == "admin" || !last.contains('.') { "admin.html" } else { path };
    let Some(asset) = site.assets.get(wanted) else {
        return if path == "favicon.ico" { StatusCode::NO_CONTENT.into_response() } else { gone() };
    };
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, asset.mime.as_str())
        .header(
            header::CACHE_CONTROL,
            // Built files are named after their contents; the page is not.
            if wanted.starts_with("assets/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            },
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::REFERRER_POLICY, "no-referrer")
        .header(header::X_FRAME_OPTIONS, "DENY");
    if asset.mime.starts_with("text/html") {
        response = response.header(header::CONTENT_SECURITY_POLICY, crate::web::routes::CSP);
    }
    response
        .body(Body::from(asset.bytes.into_owned()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{UserBackend, UserEntry, UserRuntime};
    use crate::{Registry, admin::Invited, admin::Person, admin::UserAdmin};
    use futures::future::BoxFuture;
    use jatayu_core::id::UserId;
    use jatayu_service::error::CommandResult;
    use std::borrow::Cow;

    const PASSPHRASE: &str = "correct horse battery";

    /// A directory with nobody in it and a system vault that is "made" when
    /// the setup code is right.
    struct Fake {
        set_up: Mutex<bool>,
    }

    impl UserAdmin for Fake {
        fn people(&self) -> CommandResult<Vec<Person>> {
            Ok(Vec::new())
        }
        fn invite(&self, _: &str, _: &str, _: u32) -> CommandResult<Invited> {
            Ok(Invited { user: UserId::new(), code: "CODE-1".into(), link: "jatayu://x".into() })
        }
        fn set_active(&self, _: &str, _: bool) -> BoxFuture<'static, CommandResult<UserId>> {
            Box::pin(async { Ok(UserId::new()) })
        }
        fn remove(&self, _: &str) -> BoxFuture<'static, CommandResult<UserId>> {
            Box::pin(async { Ok(UserId::new()) })
        }
        fn needs_setup(&self) -> bool {
            !*self.set_up.lock().unwrap()
        }
        fn create_system_vault(
            &self,
            code: &str,
            _: &str,
        ) -> BoxFuture<'static, CommandResult<()>> {
            let ok = code == "SETUP-1";
            Box::pin(async move {
                if ok { Ok(()) } else { Err(CommandError::new("unauthorized", "no")) }
            })
        }
        fn prove_passphrase(&self, p: &str) -> BoxFuture<'static, CommandResult<()>> {
            let ok = p == PASSPHRASE;
            Box::pin(async move {
                if ok { Ok(()) } else { Err(CommandError::new("unauthorized", "no")) }
            })
        }
    }

    struct Backend(Arc<Fake>);

    impl UserBackend for Backend {
        fn by_handle(&self, _: &str) -> Option<UserEntry> {
            None
        }
        fn by_id(&self, _: &UserId) -> Option<UserEntry> {
            None
        }
        fn list(&self) -> Vec<UserEntry> {
            Vec::new()
        }
        fn enroll(
            &self,
            _: &str,
            _: &str,
            _: Option<&str>,
        ) -> BoxFuture<'static, CommandResult<(UserId, String)>> {
            Box::pin(async { Err(CommandError::new("bad_code", "no")) })
        }
        fn runtime(&self, _: &UserId) -> BoxFuture<'static, CommandResult<Arc<UserRuntime>>> {
            Box::pin(async { Err(CommandError::new(codes::NOT_FOUND, "none")) })
        }
        fn admin(&self) -> Option<Arc<dyn UserAdmin>> {
            Some(self.0.clone())
        }
    }

    fn host(dir: &tempfile::TempDir) -> Arc<Host> {
        let registry = Arc::new(Registry::open(dir.path().join("devices.json")).unwrap());
        let fake = Arc::new(Fake { set_up: Mutex::new(true) });
        Host::multi(registry, Arc::new(Backend(fake)), "Shared".into())
    }

    fn page() -> Assets {
        Assets::new(|path| {
            (path == "admin.html").then(|| crate::web::Asset {
                bytes: Cow::Borrowed(b"<!doctype html>admin"),
                mime: "text/html; charset=utf-8".into(),
            })
        })
    }

    fn app(tls: bool) -> (Router, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let host = host(&dir);
        host.set_admin_site(page(), tls);
        (router(host, "ab12".into()).unwrap(), dir)
    }

    async fn send(
        app: &Router,
        method: &str,
        path: &str,
        extra: &[(&str, &str)],
        body: Value,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut request =
            Request::builder().method(method).uri(path).header("host", "box.example:7397");
        for (k, v) in extra {
            request = request.header(*k, *v);
        }
        let body = if body.is_null() {
            Body::empty()
        } else {
            request = request.header("content-type", "application/json");
            Body::from(serde_json::to_vec(&body).unwrap())
        };
        let response = app.clone().oneshot(request.body(body).unwrap()).await.unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// Sign in; the cookie to send back and the CSRF token.
    async fn sign_in_as_admin(app: &Router, tls: bool) -> (String, String) {
        let (status, headers, body) =
            send(app, "POST", "/v1/admin/site/sign-in", &[], json!({ "passphrase": PASSPHRASE }))
                .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let set = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
        assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict"), "{set}");
        assert_eq!(set.contains("Secure"), tls, "{set}");
        let pair = set.split(';').next().unwrap().to_string();
        (pair, body["csrf"].as_str().unwrap().to_string())
    }

    #[tokio::test]
    async fn the_state_is_told_to_anybody_and_says_nobody_is_signed_in() {
        let (app, _dir) = app(false);
        let (status, _, body) = send(&app, "GET", "/v1/admin/site/state", &[], Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["signedIn"], false);
        assert_eq!(body["needsSetup"], false);
        assert_eq!(body["server"], "Shared");
    }

    #[tokio::test]
    async fn a_wrong_passphrase_is_refused_and_the_right_one_opens_a_session() {
        let (app, _dir) = app(false);
        let (status, headers, body) = send(
            &app,
            "POST",
            "/v1/admin/site/sign-in",
            &[],
            json!({ "passphrase": "wrong wrong wrong" }),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["code"], "unauthorized");
        assert!(headers.get(header::SET_COOKIE).is_none());

        let (cookie, csrf) = sign_in_as_admin(&app, false).await;
        assert!(cookie.starts_with("jatayu-admin="), "{cookie}");
        assert!(!csrf.is_empty());
        let (_, _, state) =
            send(&app, "GET", "/v1/admin/site/state", &[("cookie", &cookie)], Value::Null).await;
        assert_eq!(state["signedIn"], true);
    }

    #[tokio::test]
    async fn with_a_certificate_the_cookie_is_a_host_cookie_and_secure() {
        let (app, _dir) = app(true);
        let (cookie, _) = sign_in_as_admin(&app, true).await;
        assert!(cookie.starts_with("__Host-jatayu-admin="), "{cookie}");
    }

    #[tokio::test]
    async fn an_operation_needs_the_session_and_its_csrf_token() {
        let (app, _dir) = app(false);
        let whoami = json!({ "op": { "op": "whoami" } });
        let (status, _, _) = send(&app, "POST", "/v1/admin/op", &[], whoami.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (cookie, csrf) = sign_in_as_admin(&app, false).await;
        let (status, _, body) =
            send(&app, "POST", "/v1/admin/op", &[("cookie", &cookie)], whoami.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        let (status, _, _) = send(
            &app,
            "POST",
            "/v1/admin/op",
            &[("cookie", &cookie), ("x-jatayu-admin-csrf", "not it")],
            whoami.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let right = [("cookie", cookie.as_str()), ("x-jatayu-admin-csrf", csrf.as_str())];
        let (status, _, body) = send(&app, "POST", "/v1/admin/op", &right, whoami.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["via"], "browser");

        // A write that says it came from another site is turned away whatever
        // else it carries.
        let foreign = [right[0], right[1], ("origin", "https://evil.example")];
        let (status, _, _) = send(&app, "POST", "/v1/admin/op", &foreign, whoami.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let home = [right[0], right[1], ("origin", "https://box.example:7397")];
        let (status, _, _) = send(&app, "POST", "/v1/admin/op", &home, whoami).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_confirmed_operation_wants_the_passphrase_again() {
        let (app, _dir) = app(false);
        let (cookie, csrf) = sign_in_as_admin(&app, false).await;
        let headers = [("cookie", cookie.as_str()), ("x-jatayu-admin-csrf", csrf.as_str())];
        let invite = json!({ "op": { "op": "invite", "handle": "alma" } });
        let (status, _, body) = send(&app, "POST", "/v1/admin/op", &headers, invite).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], "passphrase_required");

        let wrong = json!({ "op": { "op": "invite", "handle": "alma" }, "passphrase": "nope" });
        let (status, _, body) = send(&app, "POST", "/v1/admin/op", &headers, wrong).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["code"], "unauthorized");

        let right = json!({ "op": { "op": "invite", "handle": "alma", "host": "me.example:7397" },
            "passphrase": PASSPHRASE });
        let (status, _, body) = send(&app, "POST", "/v1/admin/op", &headers, right).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert!(body["link"].as_str().unwrap().starts_with("jatayu://enroll?host=me.example"));
        assert!(body["qrSvg"].as_str().unwrap().contains("<svg"));
    }

    #[tokio::test]
    async fn signing_out_ends_the_session() {
        let (app, _dir) = app(false);
        let (cookie, csrf) = sign_in_as_admin(&app, false).await;
        let headers = [("cookie", cookie.as_str()), ("x-jatayu-admin-csrf", csrf.as_str())];
        let (status, _, _) =
            send(&app, "POST", "/v1/admin/site/sign-out", &headers, json!({})).await;
        assert_eq!(status, StatusCode::OK);
        let (_, _, state) =
            send(&app, "GET", "/v1/admin/site/state", &[("cookie", &cookie)], Value::Null).await;
        assert_eq!(state["signedIn"], false);
    }

    #[tokio::test]
    async fn the_page_is_served_with_its_policy_and_nothing_under_v1() {
        let (app, _dir) = app(false);
        for path in ["/", "/admin", "/people/alma"] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let headers = response.headers();
            assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
            assert!(headers.contains_key(header::CONTENT_SECURITY_POLICY));
            assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
        }
        for path in ["/v1/anything", "/index.html", "/assets/missing.js"] {
            let (status, _, _) = send(&app, "GET", path, &[], Value::Null).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        }
    }

    #[test]
    fn with_no_page_set_there_are_no_site_routes() {
        let dir = tempfile::tempdir().unwrap();
        assert!(router(host(&dir), String::new()).is_none());
    }

    #[test]
    fn sessions_are_few_and_found_by_their_cookie_alone() {
        let sessions = Sessions::default();
        let (first, _) = sessions.open();
        for _ in 0..MAX_SESSIONS {
            sessions.open();
        }
        assert!(sessions.csrf_of(&first).is_none(), "the oldest was dropped");
        let (kept, csrf) = sessions.open();
        assert_eq!(sessions.csrf_of(&kept), Some(csrf));
        sessions.close(&kept);
        assert!(sessions.csrf_of(&kept).is_none());
        assert_eq!(sessions.locked().len(), MAX_SESSIONS - 1);
    }
}
