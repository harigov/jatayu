//! What a source is: what it is handed, what it answers, what went wrong.

use crate::{Batch, ConnectChoice, Net};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// A boxed future, so the traits stay object-safe.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the person typed into a source's sign-in form, by the keys its
/// [`SignInForm`](crate::SignInForm) declares. Checked against
/// the form before a source sees it: only declared keys, every one there
/// and not empty, none longer than its `max_len`. `Debug` names the keys and
/// never a value: one of them is a password.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(transparent)]
pub struct Form(BTreeMap<String, String>);

impl Form {
    pub fn new(fields: BTreeMap<String, String>) -> Self {
        Form(fields)
    }

    /// The value typed for `key`; empty when there is none.
    pub fn get(&self, key: &str) -> &str {
        self.0.get(key).map(String::as_str).unwrap_or("")
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

impl std::fmt::Debug for Form {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

/// What a sign-in came to.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SignedIn {
    /// Signed in. `state` is everything the source needs to fetch from now
    /// on, sealed by the host beside the source; `name` is what a new source
    /// is called (the person it follows, the account's name), or empty for
    /// the source's own name.
    Done { state: Value, name: String },
    /// There is more than one thing this sign-in could connect -- the people
    /// a LibreLinkUp account follows -- and nothing was chosen. Nothing is
    /// stored; the person picks, and the same form comes back with `choice`.
    Choose(Vec<ConnectChoice>),
}

impl std::fmt::Debug for SignedIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SignedIn::Done { name, .. } => {
                f.debug_struct("Done").field("state", &"[sealed]").field("name", name).finish()
            }
            SignedIn::Choose(choices) => f.debug_tuple("Choose").field(choices).finish(),
        }
    }
}

/// A source Jatayu fetches from on a timer, after the person signs in.
pub trait Fetch: Send + Sync {
    /// Sign in with what the person typed. `choice` is what they picked from
    /// an earlier [`SignedIn::Choose`]; it must be one of the choices this
    /// sign-in finds, or [`ErrorKind::Refused`]. `previous` is the source's
    /// stored state when it is signing in again, so a source can keep
    /// what was chosen before (the same person followed) when it still can.
    ///
    /// Nothing is stored unless this answers [`SignedIn::Done`].
    fn sign_in<'a>(
        &'a self,
        net: &'a dyn Net,
        form: &'a Form,
        choice: Option<&'a str>,
        previous: Option<&'a Value>,
    ) -> BoxFuture<'a, Result<SignedIn, ConnectorError>>;

    /// One fetch: what is new, or everything the service still keeps -- the
    /// vault recognises a reading it already has. `state` is what the
    /// sign-in, or the last fetch, left; a source may change it (a renewed
    /// session) and the host seals it again whatever the outcome, so a
    /// session that works is kept even when what came after it failed.
    fn fetch<'a>(
        &'a self,
        net: &'a dyn Net,
        state: &'a mut Value,
        now: Timestamp,
    ) -> BoxFuture<'a, Result<Batch, ConnectorError>>;
}

/// A source that reads a file the person chose. No network.
pub trait Import: Send + Sync {
    /// Read `content`, the whole file, whose times are in `zone` unless the
    /// file says otherwise.
    fn read(&self, content: &str, zone: &TimeZone) -> Result<Batch, ConnectorError>;
}

// ── what went wrong ────────────────────────────────────────────────────────

/// What a failure means for what happens next. The host decides the rest:
/// what the card says, when to try again, what the command answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ErrorKind {
    /// Only the person can fix it: a password refused, terms to accept in the
    /// service's own app. The source is left alone until they sign in again,
    /// since asking again with a refused password is how accounts get locked.
    NeedsPerson,
    /// What was asked cannot be done: nothing to follow, a choice that is not
    /// one, a file that is not this source's.
    Refused,
    /// Too many requests: try again no sooner than `at_least`.
    Limited { at_least: Duration },
    /// The service is down for now (maintenance): no sooner than `at_least`.
    Unavailable { at_least: Duration },
    /// Not reached, or no answer in time.
    Unreachable,
    /// Anything else: an answer not as expected, a failure on the way.
    Failed,
}

/// A failure, in words for a person: nothing secret, no address, nothing of
/// an answer echoed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ConnectorError {
    pub kind: ErrorKind,
    pub words: String,
}

impl ConnectorError {
    pub fn new(kind: ErrorKind, words: impl Into<String>) -> Self {
        Self { kind, words: words.into() }
    }

    pub fn needs_person(words: impl Into<String>) -> Self {
        Self::new(ErrorKind::NeedsPerson, words)
    }

    pub fn refused(words: impl Into<String>) -> Self {
        Self::new(ErrorKind::Refused, words)
    }

    pub fn failed(words: impl Into<String>) -> Self {
        Self::new(ErrorKind::Failed, words)
    }

    /// Must the person sign in again before anything more is asked?
    pub fn needs_person_now(&self) -> bool {
        self.kind == ErrorKind::NeedsPerson
    }

    /// The least to wait before asking again, whatever the backoff says.
    pub fn wait(&self) -> Duration {
        match self.kind {
            ErrorKind::Limited { at_least } | ErrorKind::Unavailable { at_least } => at_least,
            _ => Duration::ZERO,
        }
    }
}
