//! What the relay answers: a phone asking for its pass, a computer sending a
//! push, and whoever runs it asking whether it works. `docs/relay.md` is the
//! contract.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::extract::rejection::JsonRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::Config;
use crate::limit::Limit;
use crate::pass::{Address, Passes, Refused};
use crate::platform::{Outcome, Platform, Push, Urgency};

/// The longest sealed notification, in characters of base64url: what fits in
/// the 4 KB both Apple and Google take, with room for what goes around it.
pub const MAX_SEALED_CHARS: usize = 3_600;

/// Larger than any request the protocol has.
const MAX_REQUEST_BYTES: usize = 8 * 1024;

const DAY: u32 = 24 * 60 * 60;
/// The longest a push may wait for a phone that is off.
const MAX_TTL: u32 = 28 * DAY;

struct Relay {
    behind_proxy: bool,
    passes: Passes,
    platforms: BTreeMap<&'static str, Arc<dyn Platform>>,
    /// What each push service said of the relay's key.
    checked: RwLock<BTreeMap<&'static str, &'static str>>,
    /// By phone.
    pushes: Limit<(String, String)>,
    /// By the address that asks.
    registrations: Limit<IpAddr>,
}

/// The relay's routes, and the start of asking each push service whether it
/// accepts the relay's key (so this is called inside a runtime).
pub fn router(config: Config) -> Router {
    let platforms: BTreeMap<_, _> = config.platforms.into_iter().map(|p| (p.name(), p)).collect();
    let relay = Arc::new(Relay {
        behind_proxy: config.behind_proxy,
        passes: config.passes,
        checked: RwLock::new(platforms.keys().map(|name| (*name, "checking")).collect()),
        platforms,
        // More than a person is sent, and no more than a nuisance.
        pushes: Limit::new(60, Duration::from_secs(30)),
        // An office or a mobile network may be one address.
        registrations: Limit::new(60, Duration::from_secs(30)),
    });
    for platform in relay.platforms.values() {
        tokio::spawn(check(Arc::clone(&relay), Arc::clone(platform)));
    }
    Router::new()
        .route("/health", get(health))
        .route("/v1/phones", post(register))
        .route("/v1/push", post(push))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .with_state(relay)
}

/// Ask now and go on asking, so that a key cancelled at Apple shows in
/// `/health` within the hour, and one put right shows soon.
async fn check(relay: Arc<Relay>, platform: Arc<dyn Platform>) {
    let name = platform.name();
    loop {
        let (state, again) = match platform.check().await {
            Outcome::Sent => ("ready", 60 * 60),
            Outcome::Down(why) => {
                tracing::warn!(platform = name, %why, "could not check the key");
                ("unreachable", 30)
            }
            Outcome::Refused(why) => {
                tracing::error!(platform = name, %why, "the push service refuses the key");
                ("refused", 5 * 60)
            }
            Outcome::Gone => ("refused", 5 * 60),
        };
        let before = relay.checked.write().unwrap_or_else(|e| e.into_inner()).insert(name, state);
        if state == "ready" && before != Some("ready") {
            tracing::info!(platform = name, "the push service accepts the key");
        }
        tokio::time::sleep(Duration::from_secs(again)).await;
    }
}

/// An answer that is not a yes. `code` is for the caller's program, and
/// `message` for a person reading its log.
#[derive(Debug)]
struct Problem {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
    retry_after: Option<u64>,
}

impl Problem {
    fn new(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self { status, code, message, retry_after: None }
    }

    fn invalid(message: &'static str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid", message)
    }

    fn too_many(seconds: u64) -> Self {
        Self {
            retry_after: Some(seconds),
            ..Self::new(StatusCode::TOO_MANY_REQUESTS, "too_many", "Too many requests.")
        }
    }
}

impl From<JsonRejection> for Problem {
    fn from(why: JsonRejection) -> Self {
        if why.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return Self::new(why.status(), "too_large", "The request is too large.");
        }
        Self::invalid("The request is not the JSON this takes.")
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let body = Json(json!({ "error": self.code, "message": self.message }));
        let mut response = (self.status, body).into_response();
        if let Some(seconds) = self.retry_after {
            response.headers_mut().insert(header::RETRY_AFTER, seconds.into());
        }
        response
    }
}

async fn health(State(relay): State<Arc<Relay>>) -> Response {
    let platforms = relay.checked.read().unwrap_or_else(|e| e.into_inner()).clone();
    let ok = platforms.values().all(|state| *state == "ready");
    let status = if ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    let body = json!({ "ok": ok, "version": env!("CARGO_PKG_VERSION"), "platforms": platforms });
    (status, Json(body)).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Register {
    platform: String,
    token: String,
    #[serde(default)]
    sandbox: bool,
}

#[derive(Serialize)]
struct Registered {
    pass: String,
    expires: i64,
}

async fn register(
    State(relay): State<Arc<Relay>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<Register>, JsonRejection>,
) -> Result<Json<Registered>, Problem> {
    let from = caller(peer.ip(), &headers, relay.behind_proxy);
    relay.registrations.take(from, Instant::now()).map_err(Problem::too_many)?;
    let Json(asked) = body?;
    let Some(platform) = relay.platforms.get(asked.platform.as_str()) else {
        return Err(Problem::new(
            StatusCode::BAD_REQUEST,
            "unknown_platform",
            "This relay does not push to that kind of phone.",
        ));
    };
    let token = platform
        .token(&asked.token)
        .ok_or_else(|| Problem::invalid("That is not a push token of this platform's."))?;
    let address = Address { platform: platform.name().into(), token, sandbox: asked.sandbox };
    let (pass, expires) = relay.passes.make(&address, crate::now()).map_err(|why| {
        tracing::error!(%why, "no pass was made");
        Problem::new(StatusCode::INTERNAL_SERVER_ERROR, "broken", "The relay is in trouble.")
    })?;
    Ok(Json(Registered { pass, expires }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Send {
    sealed: String,
    #[serde(default)]
    urgency: Urgency,
    #[serde(default)]
    collapse: Option<String>,
    #[serde(default = "a_day")]
    ttl: u32,
}

fn a_day() -> u32 {
    DAY
}

impl Send {
    /// `deny_unknown_fields` is above so that a computer that puts readable
    /// words beside the sealed ones is told at once, not quietly obliged.
    fn checked(self) -> Result<Push, Problem> {
        let base64url = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        if self.sealed.is_empty() || !self.sealed.bytes().all(base64url) {
            return Err(Problem::invalid("`sealed` must be base64url, without padding."));
        }
        if self.sealed.len() > MAX_SEALED_CHARS {
            return Err(Problem::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                "The sealed notification is too long.",
            ));
        }
        if let Some(collapse) = &self.collapse
            && !((1..=64).contains(&collapse.len()) && collapse.bytes().all(base64url))
        {
            return Err(Problem::invalid("`collapse` must be 1 to 64 of A-Z a-z 0-9 - _."));
        }
        Ok(Push {
            sealed: self.sealed,
            urgency: self.urgency,
            collapse: self.collapse,
            ttl: self.ttl.min(MAX_TTL),
        })
    }
}

async fn push(
    State(relay): State<Arc<Relay>>,
    headers: HeaderMap,
    body: Result<Json<Send>, JsonRejection>,
) -> Result<Json<serde_json::Value>, Problem> {
    let pass = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    let unauthorized = |code, message| Problem::new(StatusCode::UNAUTHORIZED, code, message);
    let to = relay.passes.open(pass, crate::now()).map_err(|why| match why {
        Refused::Unknown => unauthorized("bad_pass", "This relay did not make that pass."),
        Refused::Expired => unauthorized("expired_pass", "The phone must ask for a new pass."),
    })?;
    let push = body?.0.checked()?;
    let platform = relay.platforms.get(to.platform.as_str()).ok_or_else(|| {
        Problem::new(
            StatusCode::BAD_REQUEST,
            "unknown_platform",
            "This relay no longer pushes to that kind of phone.",
        )
    })?;
    let phone = (to.platform.clone(), to.token.clone());
    relay.pushes.take(phone, Instant::now()).map_err(Problem::too_many)?;
    match platform.send(&to, &push).await {
        Outcome::Sent => Ok(Json(json!({ "sent": true }))),
        Outcome::Gone => {
            Err(Problem::new(StatusCode::GONE, "gone", "The app is no longer on that phone."))
        }
        Outcome::Down(why) => {
            tracing::warn!(platform = platform.name(), %why, "not sent");
            Err(Problem {
                retry_after: Some(30),
                ..Problem::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "platform_down",
                    "The push service is not answering.",
                )
            })
        }
        Outcome::Refused(why) => {
            tracing::error!(platform = platform.name(), %why, "refused");
            Err(Problem::new(
                StatusCode::BAD_GATEWAY,
                "platform_refused",
                "The push service refused the notification.",
            ))
        }
    }
}

/// Who is asking. Behind a proxy that is the last address in
/// `X-Forwarded-For`, the one the proxy itself wrote. Everybody has a whole
/// /64 of IPv6 to ask from, so one counts as one.
fn caller(peer: IpAddr, headers: &HeaderMap, behind_proxy: bool) -> IpAddr {
    let said = || {
        let last = headers.get_all("x-forwarded-for").iter().next_back()?;
        last.to_str().ok()?.rsplit(',').next()?.trim().parse().ok()
    };
    let ip: IpAddr = if behind_proxy { said().unwrap_or(peer) } else { peer };
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let s = v6.segments();
            IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
        }
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caller_is_who_the_proxy_says_and_only_when_there_is_one() {
        let peer: IpAddr = "10.0.0.1".parse().unwrap();
        let mut headers = HeaderMap::new();
        assert_eq!(caller(peer, &headers, true), peer);
        headers.insert("x-forwarded-for", "6.6.6.6, 203.0.113.9".parse().unwrap());
        assert_eq!(caller(peer, &headers, false), peer);
        assert_eq!(caller(peer, &headers, true), "203.0.113.9".parse::<IpAddr>().unwrap());
        headers.insert("x-forwarded-for", "2001:db8:1:2:3:4:5:6".parse().unwrap());
        assert_eq!(caller(peer, &headers, true), "2001:db8:1:2::".parse::<IpAddr>().unwrap());
    }
}
