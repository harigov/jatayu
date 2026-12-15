//! The network a source is handed: the only way it reaches anything.
//!
//! The host's [`Net`] keeps these rules, whatever the source asks:
//!
//! - **https only**, to a host that is exactly one of
//!   [`SourceInfo::hosts`](crate::SourceInfo::hosts), on its default port,
//!   with no user name or password in the address.
//! - **No redirects followed.** A 3xx comes back as an answer with its status
//!   and no body, so a source cannot be walked to another host.
//! - **Every answer capped** at [`MAX_ANSWER_BYTES`] before a byte of it is
//!   kept.
//! - **Headers that steer the connection are refused**: `Host`,
//!   `Content-Length`, `Transfer-Encoding`, `Connection`.
//! - **Errors carry no address.** What failed is said in [`NetError`]'s kind;
//!   the source turns it into words that name its own service.
//!
//! [`FakeNet`](crate::testing::FakeNet) keeps the same rules for tests.

use crate::BoxFuture;
use serde::{Deserialize, Serialize};

/// The most an answer may be.
pub const MAX_ANSWER_BYTES: usize = 4 * 1024 * 1024;

/// Headers a source may not set: the host's client sets them.
pub const REFUSED_HEADERS: [&str; 4] =
    ["host", "content-length", "transfer-encoding", "connection"];

/// The only door out. Handed to every call that may need it; a source keeps
/// no other.
pub trait Net: Send + Sync {
    /// Send `request` and answer what came back, or why nothing did.
    fn send<'a>(&'a self, request: NetRequest) -> BoxFuture<'a, Result<NetResponse, NetError>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Get,
    Post,
}

/// One request. No `Debug`: its headers and body are where a token or a
/// password travels.
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NetRequest {
    pub method: Method,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Vec<u8>>,
}

impl NetRequest {
    pub fn get(url: impl Into<String>) -> Self {
        NetRequest { method: Method::Get, url: url.into(), headers: Vec::new(), body: None }
    }

    pub fn post(url: impl Into<String>, body: Vec<u8>) -> Self {
        NetRequest { method: Method::Post, url: url.into(), headers: Vec::new(), body: Some(body) }
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

/// What came back. Header names are lower case.
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NetResponse {
    pub status: u16,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: Vec<u8>,
}

/// The status and the size: never the body, which may carry a token.
impl std::fmt::Debug for NetResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetResponse")
            .field("status", &self.status)
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

impl NetResponse {
    /// The same answer with one more header: a fake's `Retry-After`, say.
    pub fn with_header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_ascii_lowercase(), value.into()));
        self
    }

    /// A header's value, by name in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_str())
    }
}

/// Why nothing came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum NetErrorKind {
    /// Refused before anything was sent: a host not declared, not https, a
    /// header that is not allowed.
    NotAllowed,
    /// The host could not be reached.
    Unreachable,
    /// No answer in time.
    TimedOut,
    /// The answer was over the cap.
    TooLarge,
    /// Anything else.
    Failed,
}

/// What failed, and a few words on it that never carry the address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NetError {
    pub kind: NetErrorKind,
    pub detail: String,
}

impl NetError {
    pub fn new(kind: NetErrorKind, detail: impl Into<String>) -> Self {
        NetError { kind, detail: detail.into() }
    }
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}
