//! The router, served on both transports.
//!
//! Built once and handed to two listeners: TLS over TCP for other machines, and
//! a local socket for processes belonging to the same user. That is not a
//! convenience -- it is what lets a browser extension and the command-line tool
//! reach a vault without either of them holding a token or trusting a
//! certificate, and it is why this file never assumes there is a network under
//! it.
//!
//! # Everything under `/v1`
//!
//! A version in the path as well as [`PROTOCOL`] in a header, because they
//! answer different questions. The path says which shape of API this is; the
//! header says which build of the command table is behind it. A client and a
//! server are the same binary here, so the header is the one that will
//! disagree.
//!
//! # What a request has to carry
//!
//! `Authorization: Bearer <token>` on the TLS transport, and nothing on the
//! socket -- the operating system already said who is on the other end.
//! `X-Jatayu-Protocol` always, with `X-Jatayu-Min-Protocol` from a client that
//! says the oldest it speaks with; two copies too far apart are refused rather
//! than attempted (`wire::speaks`).
//! `X-Jatayu-Request` on a write, which is what makes a retry safe.
//! `X-Jatayu-Window` from a paired desktop, naming the window of its own the
//! call came from, so that the change is stamped `{device}#{window}` and the
//! device's other windows hear it; read only for a paired device on the
//! network and checked by `wire::headers::window_value`.
//!
//! The two screen-time routes are the exception: a heartbeats token and
//! nothing else, because the collectors that call them are not built from
//! this workspace. See `crate::screentime`.

use axum::extract::{ConnectInfo, FromRequestParts, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, post};
use axum::{Json, Router};
use futures::stream::Stream;
use jatayu_core::BlobId;
use jatayu_core::id::{FileId, MailMessageId, StoryId};
use jatayu_service::command::Secret;
use jatayu_service::ctx::{Caller, Ctx, Scope};
use jatayu_service::error::CommandError;
use jatayu_service::{MIN_PROTOCOL, PROTOCOL, Service};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::auth::{Leniency, Registry, bearer};
use crate::host::{Authed, Host, UserRuntime};
use crate::sse::Broadcaster;
use crate::wire::{
    EnrollRequest, Hello, KeyboardToken, KeyboardTokenRequest, KeyboardTokenRevoked, LoginRequest,
    PairRequest, Paired, RecoverRequest, headers as wire_headers, path,
};

mod blobs;
mod caller;
mod command;
mod files;
mod mail;
mod news;
mod pairing;
mod sockets;
mod video;

use blobs::{get_blob, put_blob};
pub(crate) use caller::socket_ctx;
use caller::{Api, Media, Source, authenticate, check_protocol, refuse_write_only};
#[cfg(test)]
use command::is_a_guess;
use command::{call, stream};
#[cfg(test)]
use files::MAX_UPLOAD_CHUNK_BYTES;
pub use files::{
    FILE_PAGE_POLICY, FILE_PAGE_ROUTE, FileSlice, WHOLE_FILE_BYTES, file_cache_control,
    file_content_type, file_plan, read_file_slice,
};
use files::{get_file, get_file_page, upload_file_chunk};
use mail::{
    get_mail_body, get_mail_image, get_mail_image_legacy, get_mail_part, mail_bytes_response,
};
use news::{get_news_body, get_news_image};
use pairing::{
    enroll, hello, keyboard_token, keyboard_token_revoke, login, oauth_callback, pair, recover,
};
use sockets::{
    Holder, desk_socket, dictation, disallowed, listen, listen_audio, listen_timeline, voice,
};
pub use video::{VIDEO_PAGE, VIDEO_PAGE_POLICY};
pub(crate) use video::{VIDEO_PAGE_ROUTE, get_video_page};

/// Largest JSON body a command may arrive in.
///
/// Generous -- a board reorder can carry a few hundred tasks, and an imported
/// calendar is a document -- and finite, which is the point. Attachments do not
/// come this way; they have their own route and their own limit.
const MAX_JSON_BYTES: usize = 32 * 1024 * 1024;

/// Most a body may be buffered to before anybody has proved who they are.
///
/// The router used to set its default limit to the attachment ceiling, half a
/// gigabyte, and `call`, `stream` and `put_blob` took `Bytes` -- which axum
/// buffers before a handler runs -- so anybody who could reach the port could
/// make the server hold that much per request without ever showing a token.
/// Those three now take the raw body and read it themselves once the caller
/// is known (see [`read_body`]). The one body still read beforehand is a
/// pairing request: a code, a device name and a scope list -- and, on a
/// server holding several people, a sign-in or a joining, which are no
/// larger.
pub(crate) const UNAUTHENTICATED_BODY_BYTES: usize = 64 * 1024;

/// How many requests one device may have in flight.
///
/// Each one can be holding a blocking thread, so an unbounded client could
/// exhaust the pool and stall every other device. Eight is more parallelism than
/// a window ever needs and less than a runaway loop wants.
const MAX_IN_FLIGHT: usize = 8;

/// The listener's own cap on requests in flight, across everybody. One
/// person's cap under it ([`UserRuntime::in_flight`]) is this much on a
/// personal server, so that it admits exactly what it always did.
pub(crate) const GLOBAL_IN_FLIGHT: usize = MAX_IN_FLIGHT * 4;

pub struct Server {
    /// Whose vaults this answers for: one person's on a personal server, a
    /// directory of them on a shared one. Every handler reaches a vault only
    /// through the runtime a request authenticated as.
    pub host: Arc<Host>,
    /// The host's device list, kept here too so that what has always minted
    /// a pairing code through `server.registry` still does.
    pub registry: Arc<Registry>,
    /// What this vault is called, for the pairing screen.
    pub name: String,
    /// The certificate a client should pin. Empty when TLS is terminated
    /// somewhere else.
    pub fingerprint: String,
    in_flight: Arc<tokio::sync::Semaphore>,
    /// What running turns are waiting for a browser tab to answer. See
    /// `crate::extension`.
    pub(crate) tab_calls: Arc<crate::extension::TabCalls>,
    /// The browsers signed in, for a server answering `Transport::Web`.
    /// `None` everywhere else, where nothing could be signed in.
    sessions: Option<Arc<crate::web::session::Sessions>>,
    /// Set when the listener answering for this server stops (`start`): what
    /// a connection that outlives its request -- a voice session -- watches,
    /// since the listener's graceful shutdown does not reach an upgraded one.
    pub(crate) closing: tokio::sync::watch::Sender<bool>,
}

impl Server {
    pub fn new(
        service: Arc<Service>,
        registry: Arc<Registry>,
        broadcaster: Arc<Broadcaster>,
        name: String,
        fingerprint: String,
        allow_remote_unlock: bool,
    ) -> Arc<Self> {
        let host = Host::personal(service, registry, broadcaster, name);
        if let Some(rt) = host.sole() {
            rt.set_allow_remote_unlock(allow_remote_unlock);
        }
        Self::for_host(host, fingerprint, None)
    }

    /// The server behind web access: the same routes, answering signed-in
    /// browsers from `sessions` instead of paired devices from tokens. No
    /// fingerprint -- a browser pins nothing -- and remote unlock is web
    /// access's own setting, decided at its login, not here.
    pub fn for_web(
        service: Arc<Service>,
        registry: Arc<Registry>,
        broadcaster: Arc<Broadcaster>,
        name: String,
        sessions: Arc<crate::web::session::Sessions>,
    ) -> Arc<Self> {
        let host = Host::personal(service, registry, broadcaster, name);
        Self::for_host(host, String::new(), Some(sessions))
    }

    /// A server answering for `host`, which may hold several people. With
    /// `sessions` it answers browsers, tagged by person, as
    /// [`Server::for_web`] does. A personal host keeps what it always had:
    /// [`Server::new`] and [`Server::for_web`] are this over
    /// [`Host::personal`].
    pub fn for_host(
        host: Arc<Host>,
        fingerprint: String,
        sessions: Option<Arc<crate::web::session::Sessions>>,
    ) -> Arc<Self> {
        if let Some(sessions) = &sessions {
            host.registry().watch_sessions(sessions);
        }
        Arc::new(Self {
            registry: host.registry(),
            name: host.name.clone(),
            host,
            fingerprint,
            in_flight: Arc::new(tokio::sync::Semaphore::new(GLOBAL_IN_FLIGHT)),
            tab_calls: Arc::default(),
            sessions,
            closing: tokio::sync::watch::channel(false).0,
        })
    }

    /// The service of a personal server's one person. For callers that only
    /// ever have one -- sharing's status, the tests -- and never a shared
    /// server, which has no such thing: every request there reaches its own
    /// person's through [`Authed`].
    ///
    /// # Panics
    ///
    /// On a shared host.
    pub fn service(&self) -> Arc<Service> {
        self.host
            .sole()
            .expect("a server holding several people's vaults has no one service")
            .service
            .clone()
    }

    /// May a client unlock the vault over the wire? A personal server's own
    /// setting; always on for a shared one, where nobody sits at the machine.
    pub fn allow_remote_unlock(&self) -> bool {
        self.host.is_multi() || self.host.sole().is_some_and(|rt| rt.allow_remote_unlock())
    }

    /// Change it, without restarting the server: restarting to flip one
    /// boolean meant rebinding the port, which meant racing the old
    /// listener's shutdown -- and losing that race left sharing switched off
    /// with an "address already in use" behind it. A shared server ignores
    /// it.
    pub fn set_allow_remote_unlock(&self, allow: bool) {
        if let Some(rt) = self.host.sole() {
            rt.set_allow_remote_unlock(allow);
        }
    }
}

/// How a request arrived, which decides how it is authenticated.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// TLS over TCP. A token is required.
    Network,
    /// A local socket. The operating system vouched for the peer.
    Socket,
    /// A browser, through web access's gatekeeper -- see
    /// `crate::web::routes`. The session it found is in two headers only
    /// the gatekeeper sets.
    Web,
}

/// A route that answers media: an attachment, a rendered body and the pictures
/// in it, a file, something read aloud. Its handler takes [`Media`].
pub(crate) struct MediaRoute {
    /// The path as the router knows it.
    path: &'static str,
    /// Every address beginning with this is one a browser's media token
    /// reaches.
    pub(crate) under: &'static str,
    serve: fn(Transport) -> MethodRouter<(Arc<Server>, Transport)>,
}

/// Every media route, once. The router serves these, and web access's
/// gatekeeper (`crate::web::routes`) reads the same list to decide where the
/// media token is enough. So a new one is reached from a browser as soon as it
/// is served, rather than answering 404 there until a second list is edited.
pub(crate) const MEDIA_ROUTES: &[MediaRoute] = &[
    MediaRoute { path: path::BLOB_ROUTE, under: "/v1/blob/", serve: |_| get(get_blob) },
    MediaRoute {
        path: path::MAIL_BODY_ROUTE,
        under: "/v1/mail/",
        serve: |transport| over_the_wire(get(get_mail_body), transport),
    },
    MediaRoute { path: path::MAIL_PART_ROUTE, under: "/v1/mail/", serve: |_| get(get_mail_part) },
    MediaRoute { path: path::MAIL_IMAGE_ROUTE, under: "/v1/mail/", serve: |_| get(get_mail_image) },
    // The image address's first shape, with the message id in a query
    // parameter instead of the path -- kept so a body sanitised before
    // `jatayu-mail::sanitize` started writing the new shape still resolves.
    // See `get_mail_image_legacy`'s own docs.
    MediaRoute {
        path: path::MAIL_IMAGE_LEGACY_ROUTE,
        under: "/v1/mail/",
        serve: |_| get(get_mail_image_legacy),
    },
    MediaRoute {
        path: path::NEWS_BODY_ROUTE,
        under: "/v1/news/",
        serve: |transport| over_the_wire(get(get_news_body), transport),
    },
    MediaRoute { path: path::NEWS_IMAGE_ROUTE, under: "/v1/news/", serve: |_| get(get_news_image) },
    // A file in the files catalog, with ranges, and an infographic's page,
    // framed by the app. Not `/v1/files/upload/`, which is a POST and goes
    // through the cookie like every other write.
    MediaRoute { path: path::FILE_ROUTE, under: "/v1/files/file/", serve: |_| get(get_file) },
    MediaRoute { path: FILE_PAGE_ROUTE, under: "/v1/files/page/", serve: |_| get(get_file_page) },
    // Listen in a browser, as an audio file still being made, and where each of
    // its sentences begins: see `crate::listen_stream`. A browser plays it in
    // a `<video>`.
    MediaRoute {
        path: path::LISTEN_AUDIO,
        under: "/v1/listen/audio",
        serve: |_| get(listen_audio),
    },
    MediaRoute {
        path: path::LISTEN_TIMELINE,
        under: "/v1/listen/timeline",
        serve: |_| get(listen_timeline),
    },
];

pub fn router(server: Arc<Server>, transport: Transport) -> Router {
    use axum::extract::DefaultBodyLimit;
    let mut router = Router::new();
    // A browser does not pair, has its own handshake (`/web/hello`) and its
    // own event stream (`/web/events`, which ends with the session), and is
    // not a screen-time collector. Everything else is the same for it.
    if transport != Transport::Web {
        router = router
            .route(path::HELLO, get(hello))
            // Its own limit, not only the router's below, so that widening the
            // default for some later route can never widen what a stranger with
            // no token may make this server buffer.
            .route(path::PAIR, post(pair).layer(DefaultBodyLimit::max(UNAUTHENTICATED_BODY_BYTES)))
            .route(
                path::RECOVER,
                post(recover).layer(DefaultBodyLimit::max(UNAUTHENTICATED_BODY_BYTES)),
            )
            .route(path::KEYBOARD_TOKEN, post(keyboard_token).delete(keyboard_token_revoke))
            .route(path::EVENTS, get(events))
            // The two routes collectors speak to, for a machine with no copy of
            // this application running: a heartbeats token, no protocol header,
            // and a body that must name its device. Their handlers are shared
            // with the shell's loopback listener -- see `crate::screentime`.
            .route(path::SCREENTIME_HELLO, get(crate::screentime::shared_hello))
            .route(path::SCREENTIME_HEARTBEATS, post(crate::screentime::shared_heartbeats))
            // The browser extension's own, on the same terms with a
            // scope of their own each -- see `crate::extension`.
            .route(path::EXTENSION_LINK, post(crate::extension::shared_link))
            .route(path::EXTENSION_NOTE, post(crate::extension::shared_note))
            .route(path::EXTENSION_ASK, post(crate::extension::shared_ask))
            .route(path::EXTENSION_RESULT, post(crate::extension::shared_result))
            .route(path::EXTENSION_WANTED, post(crate::extension::shared_wanted))
            .route(path::EXTENSION_PAGE, post(crate::extension::shared_page));
        // Only a server holding several people has a way in by name, a way
        // to join, and (below, for every transport) a callback for the providers
        // that send somebody back:
        // on a personal one none of them is a route at all, so it answers
        // what it always did. Their bodies are held to the same limit as a
        // pairing's, for the same reason.
        if server.host.is_multi() {
            router = router
                .route(
                    path::LOGIN,
                    post(login).layer(DefaultBodyLimit::max(UNAUTHENTICATED_BODY_BYTES)),
                )
                .route(
                    path::ENROLL,
                    post(enroll).layer(DefaultBodyLimit::max(UNAUTHENTICATED_BODY_BYTES)),
                );
        }
    }
    // The provider sends the person's browser back to wherever the redirect
    // was set -- web access's address on a server that has it -- so the
    // callback is a route there too. It needs no session: `state` is the only
    // thing that authenticates it, and the gatekeeper passes a request with no
    // cookie through unmarked.
    if server.host.is_multi() {
        router = router.route(path::OAUTH_CALLBACK, get(oauth_callback));
    }
    // Everything a page draws or plays: see [`MEDIA_ROUTES`].
    let router = MEDIA_ROUTES
        .iter()
        .fold(router, |router, media| router.route(media.path, (media.serve)(transport)));
    let router = router
        // Health Auto Export push was retired in favour of the Jatayu iPhone
        // app. Keep the path answering 410 so an old automation gets a useful
        // answer instead of a 404.
        .route(path::HEALTH_PUSH_ROUTE, post(health_push_retired))
        .route(path::CALL_ROUTE, over_the_wire(post(call), transport))
        .route(path::STREAM_ROUTE, post(stream))
        // Talking to the assistant from another device: see `crate::voice`.
        .route(path::VOICE, get(voice))
        // Dictating into, and listening on, a desktop connected from another
        // computer: its microphone and speakers, this computer's models.
        .route(path::DICTATION, get(dictation))
        .route(path::LISTEN, get(listen))
        // A paired desktop lending its desk. Only one paired as a desk gets
        // past the handler; see `desk_socket`.
        .route(path::DESK, get(desk_socket))
        .route(path::BLOB, post(put_blob))
        // One chunk of an upload to a file in the files catalog. The chunk's
        // body is raw bytes read by the handler after `authenticate`, like
        // `put_blob`'s, so no default limit governs it.
        .route(path::UPLOAD_ROUTE, post(upload_file_chunk))
        // What an extractor that buffers -- `Json`, `Bytes` -- may take when a
        // route says nothing. It does not govern a raw `Body`, which is why
        // `call`, `stream` and `put_blob` can still take up to their own
        // limits: they read through `read_body`, after `authenticate`.
        .layer(DefaultBodyLimit::max(UNAUTHENTICATED_BODY_BYTES))
        .with_state((server.clone(), transport));
    // The administrator's routes ride the same listener as everybody's, but
    // only on a server holding several people and only over the network: the
    // socket and the browser's gatekeeper never reach them, and on a
    // personal server `/v1/admin` is a plain 404 as it always was. They carry
    // their own gate -- an administrator's token or the admin socket.
    if transport == Transport::Network && server.host.is_multi() {
        let router = router.merge(crate::admin::admin_router(server.host.clone()));
        // The Server page in a browser, when the process was given one: its
        // own routes and the page's files, behind its own sign-in. This
        // router has no fallback of its own, so the page's may be the one.
        match crate::admin::site::router(server.host.clone(), server.fingerprint.clone()) {
            Some(site) => router.merge(site),
            None => router,
        }
    } else {
        router
    }
}

type Ctxt = State<(Arc<Server>, Transport)>;

/// `route`, its answers compressed for a client on another machine: a
/// command's JSON or a rendered body is five to ten times smaller, which is
/// felt over a relayed tailnet or a phone's connection. Not over the socket,
/// where the client is this machine and the work would buy nothing; and only
/// on routes that answer whole -- never a turn's stream or the events, which
/// compressing would hold back, nor media, already as small as it gets.
fn over_the_wire(
    route: MethodRouter<(Arc<Server>, Transport)>,
    transport: Transport,
) -> MethodRouter<(Arc<Server>, Transport)> {
    match transport {
        Transport::Socket => route,
        Transport::Network | Transport::Web => {
            route.layer(axum::middleware::from_fn_with_state(QUICKLY, compress))
        }
    }
}

/// How [`compress`] packs an answer.
#[derive(Clone)]
pub(crate) struct Packing {
    /// gzip's level, 0 to 9.
    pub(crate) level: u32,
    /// Where an answer whose address names its bytes for good -- `immutable`,
    /// as the interface's built files are -- is kept once packed, so it is
    /// packed once rather than once for every browser that asks.
    pub(crate) keep: Option<Arc<Packed>>,
}

/// How hard [`compress`] works on a command's answer: the quickest, since one
/// is made for every call and most of the saving comes at the first level.
const QUICKLY: Packing = Packing { level: 1, keep: None };

/// The least worth compressing: under it, the header costs what is saved.
const COMPRESS_FROM: usize = 1024;

/// Most bytes [`Packed`] holds: the interface is about one megabyte packed,
/// so this is room for a few builds of it; past it nothing more is kept.
const PACKED_BYTES: usize = 16 * 1024 * 1024;

/// Answers already packed, by path. See [`Packing::keep`].
#[derive(Default)]
pub(crate) struct Packed(Mutex<(HashMap<String, axum::body::Bytes>, usize)>);

impl Packed {
    fn get(&self, path: &str) -> Option<axum::body::Bytes> {
        self.0.lock().unwrap().0.get(path).cloned()
    }

    fn put(&self, path: String, packed: axum::body::Bytes) {
        let mut held = self.0.lock().unwrap();
        if held.1 + packed.len() > PACKED_BYTES || held.0.contains_key(&path) {
            return;
        }
        held.1 += packed.len();
        held.0.insert(path, packed);
    }
}

/// Compress, with gzip, an answer that is text, whole and worth it, for a
/// client that said it reads gzip. Only on routes that answer whole -- the
/// body is read into memory first -- so never the stream or the events.
pub(crate) async fn compress(
    State(how): State<Packing>,
    request: Request,
    next: axum::middleware::Next,
) -> Response {
    let accepted = accepts_gzip(request.headers());
    let path = how.keep.as_ref().map(|_| request.uri().path().to_string());
    let response = next.run(request).await;
    if !accepted
        || !text(response.status(), response.headers())
        || response.headers().contains_key(header::CONTENT_ENCODING)
    {
        return response;
    }
    // Named for good by its address, so packed once and kept.
    let lasting = how.keep.zip(path).filter(|_| {
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("immutable"))
    });
    let (mut parts, body) = response.into_parts();
    let known = lasting.as_ref().and_then(|(keep, path)| keep.get(path));
    let packed = match known {
        Some(packed) => packed,
        None => {
            let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            if bytes.len() < COMPRESS_FROM {
                return Response::from_parts(parts, axum::body::Body::from(bytes));
            }
            // A command's answer is usually small enough to pack where it is;
            // the interface's scripts are megabytes, and go to the blocking
            // pool.
            let level = how.level;
            let packed = if bytes.len() < 64 * 1024 {
                jatayu_service::mail::view::gzip(&bytes, level)
            } else {
                let whole = bytes.clone();
                tokio::task::spawn_blocking(move || jatayu_service::mail::view::gzip(&whole, level))
                    .await
                    .ok()
                    .flatten()
            };
            let Some(packed) = packed else {
                return Response::from_parts(parts, axum::body::Body::from(bytes));
            };
            let packed = axum::body::Bytes::from(packed);
            if let Some((keep, path)) = lasting {
                keep.put(path, packed.clone());
            }
            packed
        }
    };
    parts.headers.insert(header::CONTENT_ENCODING, header::HeaderValue::from_static("gzip"));
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.append(header::VARY, header::HeaderValue::from_static("accept-encoding"));
    Response::from_parts(parts, axum::body::Body::from(packed))
}

/// Does a request's `Accept-Encoding` take gzip? Named (or `*`), and not
/// with `q=0`, which is a refusal.
fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|coding| {
            let mut parts = coding.split(';');
            let name = parts.next().unwrap_or("").trim();
            let refused = parts.any(|p| {
                p.trim()
                    .strip_prefix("q=")
                    .and_then(|q| q.trim().parse::<f32>().ok())
                    .is_some_and(|q| q <= 0.0)
            });
            !refused && (name.eq_ignore_ascii_case("gzip") || name == "*")
        })
}

/// Text worth compressing, and whole: a part of something (a `206`) is left
/// as it is, and so is everything that is not one of these types.
fn text(status: StatusCode, headers: &HeaderMap) -> bool {
    if status == StatusCode::PARTIAL_CONTENT || headers.contains_key(header::CONTENT_RANGE) {
        return false;
    }
    let kind = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let base = kind.split(';').next().unwrap_or("").trim();
    matches!(
        base,
        "application/json"
            | "text/html"
            | "text/css"
            | "text/javascript"
            | "application/javascript"
            | "text/plain"
            | "image/svg+xml"
            | "application/manifest+json"
    )
}

// ---- errors --------------------------------------------------------------

/// A command error, as a response.
///
/// The status is derived from the code rather than chosen at each call site, so
/// a new error code cannot accidentally arrive as a 200 with a body nobody
/// checks. The body is the same `{ code, message }` the interface already knows
/// how to route on, which is what lets a remote client hand the window the
/// error the server raised rather than flattening everything into "network".
struct Failure(CommandError);

impl From<CommandError> for Failure {
    fn from(e: CommandError) -> Self {
        Failure(e)
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (status_for(&self.0.code), Json(self.0)).into_response()
    }
}

/// The status a command error's code is answered with.
///
/// Its own function rather than the body of [`Failure`]'s `into_response`
/// so the screen-time ingest routes (see `crate::screentime`) answer every
/// code the way every other route does, and differ only where their
/// contract says so.
pub(crate) fn status_for(code: &str) -> StatusCode {
    use jatayu_service::error::codes;
    match code {
        // This server's own codes, from `auth.rs` and `client.rs` --
        // `bad_password` joins `unauthorized` here because both say the
        // same thing about a credential: it did not check out.
        "unauthorized" | codes::BAD_PASSWORD => StatusCode::UNAUTHORIZED,
        codes::FORBIDDEN => StatusCode::FORBIDDEN,
        // Concurrency limits, not authentication: `busy` is `jatayu-service`'s
        // own transfer-slot ceiling, the same shape as a pairing code's
        // attempt limit. `rate_limited` joins them: the assistant or an
        // MCP client asked for more mail ops than its per-turn or
        // per-minute budget allows, the same "slow down" answer as the
        // other two.
        "too_many_attempts" | codes::BUSY | codes::RATE_LIMITED => StatusCode::TOO_MANY_REQUESTS,
        // Malformed input, whether the shape came from JSON that would
        // not deserialise or from a vault descriptor naming a backend or
        // a cipher this build has never heard of.
        // `invalid_client` joins them: a wrong client id or secret is a
        // malformed request in the same sense a bad backend name is --
        // the fix is the caller's, not a retry.
        "bad_code"
        | codes::INVALID
        | codes::UNKNOWN_BACKEND
        | codes::UNKNOWN_CIPHER
        | codes::INVALID_CLIENT => StatusCode::BAD_REQUEST,
        codes::UNKNOWN_COMMAND | codes::UNKNOWN_TOOL | codes::NOT_FOUND => StatusCode::NOT_FOUND,
        // `already_initialised` is a conflict for the same reason a
        // stale save is: the thing this call assumed did not exist,
        // does. `retry` joins it because the answer is the same one a
        // conflict gets -- ask again, deliberately, with a fresh id.
        codes::CONFLICT | codes::TAKEN | codes::ALREADY_INITIALISED | codes::RETRY => StatusCode::CONFLICT,
        codes::TOO_LARGE => StatusCode::PAYLOAD_TOO_LARGE,
        // A version older or newer than this build understands.
        // `unsupported_version` is a vault's on-disk format saying the
        // same thing `protocol` says about the wire: upgrade the build
        // rather than retry the call.
        "protocol" | codes::UNSUPPORTED_VERSION => StatusCode::UPGRADE_REQUIRED,
        // Understood, but this vault or this input cannot honour it --
        // `not_an_image` is the same shape as `unsupported`: a caller
        // that gave a well-formed request pointed at the wrong thing.
        // `invalid_grant` says the same thing about an account that
        // `locked` says about a vault: understood, cannot be honoured
        // as it stands, and there is a specific known step -- sign in
        // again -- that fixes it.
        // `no_location` says the same thing about `weather` (the
        // command) that `invalid_grant` says about an account: a
        // specific, known step -- adding a location in Settings → About
        // You -- fixes it.
        codes::LOCKED
        | codes::NO_VAULT
        | codes::UNSUPPORTED
        | codes::CONFIRM_REQUIRED
        | codes::NOT_AN_IMAGE
        | codes::NO_LOCATION
        | codes::INVALID_GRANT
        // `no_device_key` and `bad_device_key` are a device's own unlock
        // key not being there or not being right: understood, and the
        // known step -- enter the password -- fixes it. Not a 401, which a
        // client reads as its token being refused and signs out on.
        | codes::NO_DEVICE_KEY
        | codes::BAD_DEVICE_KEY => StatusCode::UNPROCESSABLE_ENTITY,
        // Another copy of this process holds the write claim. Distinct
        // from `conflict`'s optimistic-concurrency meaning -- nothing
        // about the record changed, the vault itself is spoken for --
        // which is what the WebDAV status name actually means.
        codes::VAULT_IN_USE => StatusCode::LOCKED,
        // A request this server could not carry out because something
        // beyond it did not answer, or answered with something that
        // could not be used: the web, or the model behind the assistant
        // and the quick model, whichever endpoint a person configured.
        // `provider` joins them: the OAuth endpoint on the other end of
        // the socket answered with something other than a token or one
        // of the two named failures above, which is exactly the shape
        // of "something beyond this server did not behave".
        codes::NETWORK
        | codes::UNREACHABLE
        | codes::AGENT
        | codes::QUICK
        | codes::UNREADABLE
        | codes::PROVIDER => StatusCode::BAD_GATEWAY,
        // Nobody's browser came back inside the sign-in's own window.
        codes::TIMED_OUT => StatusCode::REQUEST_TIMEOUT,
        // A person's share of the server's AI for the month is used up. Not
        // 429: clients retry that, and retrying cannot help until the month
        // turns. The code is spelled out because it is added to
        // `jatayu-service` beside this change.
        "quota_reached" => StatusCode::PAYMENT_REQUIRED,
        // The flow this call named was withdrawn -- `cancel_oauth_sign_in`
        // -- and, unlike `not_found`, once existed and will not answer
        // again under the same id.
        codes::CANCELLED => StatusCode::GONE,
        // Everything left is this side's own failure to make sense of
        // its own data or finish its own work: `decrypt_failed` is
        // ciphertext that does not check out against the key that
        // opened it, which is a corruption question rather than a
        // caller's mistake; `internal`, `panic`, `io`, `serde` and
        // `backend` are this process failing at something with no
        // caller-facing shape at all.
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

type Answer<T> = Result<T, Failure>;

/// Read a request's body, refusing it once it passes `limit`.
///
/// For the three routes that take a body worth having -- `call`, `stream` and
/// `put_blob` -- and only ever called after [`authenticate`], which is the
/// point: see [`UNAUTHENTICATED_BODY_BYTES`]. They take the raw `Body`, which
/// no `DefaultBodyLimit` governs, so this is the only limit on it.
///
/// Its own loop rather than `axum::body::to_bytes`, whose error says whether
/// the limit was hit or the client went away only through a type from
/// `http-body-util`, which this crate does not depend on -- and the two want
/// different answers.
///
/// Answers a [`CommandError`] rather than a [`Failure`] so the screen-time
/// ingest routes in `crate::screentime`, which answer some codes their own
/// way, read their bodies through this too; `?` turns it into a `Failure`
/// everywhere else.
pub(crate) async fn read_body(
    body: axum::body::Body,
    limit: usize,
) -> Result<Vec<u8>, CommandError> {
    use futures::StreamExt;
    let too_large = || CommandError::new("too_large", "that request is too large");
    // A declared length past the limit is refused without reading a byte.
    let declared = axum::body::HttpBody::size_hint(&body).lower();
    if declared > limit as u64 {
        return Err(too_large());
    }
    let mut out = Vec::with_capacity(declared as usize);
    let mut chunks = body.into_data_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|e| {
            CommandError::new("invalid", format!("the request did not arrive whole: {e}"))
        })?;
        // ...and an undeclared one at the chunk that would carry it past.
        if out.len() + chunk.len() > limit {
            return Err(too_large());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// What `Cache-Control` a response carrying decrypted vault bytes is sent
/// with, given the one `desktop` would use.
///
/// A browser reached over the network or through web access keeps what it is
/// told it may, in a cache on its own disk that outlives the session, the
/// pairing and the vault's lock. A passport scan or a lab report opened on a
/// borrowed laptop would stay there for the year the blob and file routes
/// used to allow, readable by whoever sat down next. So for those two
/// transports nothing the vault decrypted is kept: `no-store`, and no
/// `max-age` or `immutable` beside it, because that is what lets a browser
/// answer without asking again.
///
/// The local socket is the same user's own process -- the command line, not
/// a browser -- and keeps what the route would have said. The desktop's own
/// `jatayu://` handler does not come through here at all.
fn vault_cache_control(transport: Transport, desktop: &'static str) -> &'static str {
    match transport {
        Transport::Network | Transport::Web => "no-store",
        Transport::Socket => desktop,
    }
}

// ---- events --------------------------------------------------------------

/// Everything the service says, as it says it.
///
/// One stream per connected client. A client is told about writes it did not
/// make -- the origin is compared here rather than in the interface, so a
/// window never reloads under its own cursor.
///
/// And only about what it may read. A new-mail notice carries a sender, a
/// subject and the first words of the message; a reminder names a medicine; a
/// meeting offer carries a join link. A token that holds only
/// [`Scope::Heartbeats`] or [`Scope::HealthIngest`] is documented as one that
/// "can read nothing", and sits in a browser profile or an app on a phone, so
/// it is refused the stream outright -- the same refusal [`get_blob`] gives it
/// -- and any other token's stream is filtered by its scopes (see
/// `crate::sse::is_for`).
///
/// It ends when a socket opened by the same caller would ([`disallowed`]).
async fn events(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    Api(Authed { ctx, rt, .. }): Api,
) -> Answer<Sse<impl Stream<Item = Result<Event, std::convert::Infallible>> + use<>>> {
    refuse_write_only(&ctx)?;
    let me = ctx.caller.origin().unwrap_or("").to_string();
    // The token was looked at once, to open the stream; the device is looked
    // for again for as long as it stays open.
    let holder = Holder::of(transport, &ctx, &headers);
    let ended = disallowed(server, holder, rt.clone());
    let records = headers.contains_key(wire_headers::RECORDS);
    Ok(rt.broadcaster.stream_while(me, ctx.scopes, records, ended))
}

// ---- the parts every route shares ----------------------------------------

fn header_str(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

/// A write's id, which is what makes a retry safe.
fn request_id(headers: &HeaderMap) -> Option<String> {
    header_str(headers, wire_headers::REQUEST)
}

#[cfg(test)]
mod tests;

/// The retired Health Auto Export push endpoint: answer 410 instead of 404
/// so an old automation's log says what to do.
async fn health_push_retired() -> Response {
    (
        StatusCode::GONE,
        Json(json!({
            "code": "gone",
            "message": "Health Auto Export support was removed. Connect Apple Health from the Jatayu iPhone app in Health → Sources."
        })),
    )
        .into_response()
}
