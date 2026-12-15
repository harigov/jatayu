//! LibreLinkUp's API, the parts a follower uses.
//!
//! Every request this source makes to Abbott goes through [`Client`], and
//! through the [`Net`] it is handed. Each rule is a test at the bottom of
//! this file.
//!
//! - **Fixed hosts.** The base of a request is a function of a region name
//!   that passed [`region`]'s table (`api.libreview.io`, `api-<r>.libreview.io`
//!   for the twelve regions Abbott runs, `api.libreview.ru`,
//!   `api-cn.myfreestyle.cn`), never a string LibreLinkUp or a setting
//!   supplied. A region an answer names that is not in the table is refused,
//!   so the password never goes to a host of an answer's choosing, and a
//!   stored region can only be one the table accepted.
//! - **No redirects, https only.** `Net` follows no redirect
//!   and allows only the declared hosts: a 3xx is an error, never read, never
//!   followed. LibreLinkUp's own "go to another region" is an answer
//!   (`data.redirect`), followed here at most twice and only to the table.
//! - **The password only in a sign-in's JSON body**, never a URL, never
//!   logged, never in an error. The session token goes in
//!   `Authorization: Bearer` and the account hash in `Account-Id`. Nothing
//!   here logs a request, an answer or a header.
//! - **Every answer size-capped** by `Net` before it is parsed.
//! - **Errors are ours**, in words for a person ([`LibreError`]); nothing of
//!   an answer is echoed, and a transport failure is described without its
//!   address.
//! - The `User-Agent` is Jatayu's own, which `Net` sets: LibreLinkUp keys on
//!   the `product` and `version` headers, not on it.
//! - **The app version** is `4.17.0` until an answer (any HTTP status) says
//!   `{"status":920,"data":{"minimumVersion":"x.y.z"}}`; a version of three
//!   dot-separated numbers of at most four digits each is then used for the
//!   rest of the process and the request retried once.

use jatayu_sources::{
    ConnectorError, ErrorKind, Method, Net, NetError, NetErrorKind, NetRequest, NetResponse,
};
use jiff::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

/// The version LibreLinkUp is told this client is, until it asks for a newer.
pub const DEFAULT_VERSION: &str = "4.17.0";

/// How many times one sign-in follows "use another region".
pub const MAX_REGION_HOPS: usize = 2;

/// The regions Abbott runs, by the names its sign-in uses. `ru` and `cn`
/// have hosts of their own.
const REGIONS: [&str; 13] =
    ["ae", "ap", "au", "ca", "de", "eu", "eu2", "fr", "jp", "la", "us", "ru", "cn"];

/// The default host, for an account whose region is not yet known.
const DEFAULT_HOST: &str = "https://api.libreview.io";

/// What a lockout or limit waits at least, and what maintenance does.
const LIMITED_FLOOR: Duration = Duration::from_secs(10 * 60);
const MAINTENANCE_FLOOR: Duration = Duration::from_secs(15 * 60);

/// The version asked of LibreLinkUp, process-wide.
fn version_cell() -> &'static RwLock<String> {
    static VERSION: OnceLock<RwLock<String>> = OnceLock::new();
    VERSION.get_or_init(|| RwLock::new(DEFAULT_VERSION.to_string()))
}

fn current_version() -> String {
    version_cell().read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// `x.y.z`: three numbers of one to four digits each, and nothing else.
pub(crate) fn valid_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

fn version_numbers(text: &str) -> Vec<u32> {
    text.split('.').filter_map(|p| p.parse().ok()).collect()
}

/// `region` as the table spells it (lowercase), or `None` when it is not one
/// of Abbott's. The empty region is the default host and is not in the table.
pub(crate) fn region(name: &str) -> Option<&'static str> {
    let lower = name.trim().to_ascii_lowercase();
    REGIONS.iter().copied().find(|r| *r == lower)
}

/// The production base for a region the table accepted; `""` is the default.
/// Anything else is the default too, so that even a caller that skipped the
/// table cannot make a host out of it.
pub(crate) fn production_base(region_name: &str) -> String {
    match region(region_name) {
        None => DEFAULT_HOST.to_string(),
        Some("ru") => "https://api.libreview.ru".to_string(),
        Some("cn") => "https://api-cn.myfreestyle.cn".to_string(),
        Some(other) => format!("https://api-{other}.libreview.io"),
    }
}

/// What went wrong, as far as what to do about it differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The email and password were refused. Never asked again with them.
    BadSignIn,
    /// Abbott has terms (or a verification) the person must accept in its own
    /// app. Never accepted on their behalf.
    Terms,
    /// Too many sign-ins: a lockout or a rate limit.
    Limited {
        retry_after: Option<Duration>,
    },
    Maintenance,
    /// The session token stopped working.
    SessionEnded,
    /// The account follows nobody, or not the person asked for.
    NotFollowing,
    /// LibreLinkUp named a region that is not in the table.
    UnknownRegion,
    /// Not reached, or no answer in time.
    Network {
        unreachable: bool,
    },
    /// An answer that was not the shape expected, or too large.
    Answer,
}

/// A failure, in words for a person. Nothing secret, no address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LibreError {
    pub(crate) kind: Kind,
    pub(crate) message: String,
}

impl LibreError {
    pub(crate) fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }

    pub(crate) fn answer(message: impl Into<String>) -> Self {
        Self::new(Kind::Answer, message)
    }

    pub(crate) fn bad_sign_in() -> Self {
        Self::new(Kind::BadSignIn, "LibreLinkUp didn't accept that email and password.")
    }

    pub(crate) fn not_following(message: impl Into<String>) -> Self {
        Self::new(Kind::NotFollowing, message)
    }

    /// The least to wait before asking again, whatever the failure count's
    /// own backoff says: a lockout is at least ten minutes or what the
    /// answer said, maintenance at least fifteen.
    pub(crate) fn wait(&self) -> Duration {
        match &self.kind {
            Kind::Limited { retry_after } => retry_after.unwrap_or_default().max(LIMITED_FLOOR),
            Kind::Maintenance => MAINTENANCE_FLOOR,
            _ => Duration::ZERO,
        }
    }
}

impl From<LibreError> for ConnectorError {
    fn from(e: LibreError) -> Self {
        let kind = match &e.kind {
            Kind::BadSignIn | Kind::Terms => ErrorKind::NeedsPerson,
            Kind::NotFollowing => ErrorKind::Refused,
            Kind::Limited { .. } => ErrorKind::Limited { at_least: e.wait() },
            Kind::Maintenance => ErrorKind::Unavailable { at_least: e.wait() },
            Kind::Network { unreachable: true } => ErrorKind::Unreachable,
            Kind::SessionEnded | Kind::UnknownRegion | Kind::Network { .. } | Kind::Answer => {
                ErrorKind::Failed
            }
        };
        ConnectorError::new(kind, e.message)
    }
}

/// What a sign-in gave.
#[derive(Clone, PartialEq)]
pub(crate) struct Session {
    pub(crate) token: String,
    pub(crate) expires: Timestamp,
    /// The SHA-256, lowercase hex, of the account's user id.
    pub(crate) account_id: String,
    /// The region whose host the sign-in ended at; `""` for the default.
    pub(crate) region: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("token", &"[redacted]")
            .field("expires", &self.expires)
            .field("region", &self.region)
            .finish()
    }
}

/// A client for LibreLinkUp. Not `Debug`: what it sends carries a password.
pub(crate) struct Client<'a> {
    net: &'a dyn Net,
}

fn lowercase_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// What a request's answer was, after it was read.
struct Answer {
    status: u16,
    /// LibreLinkUp's own `status`, when the body had one.
    api_status: Option<i64>,
    body: Value,
    retry_after: Option<Duration>,
}

impl<'a> Client<'a> {
    pub(crate) fn new(net: &'a dyn Net) -> Self {
        Self { net }
    }

    /// Sign in with the email and password, starting at `region`'s host (`""`
    /// for the default) and following LibreLinkUp's "your account is in
    /// another region" at most [`MAX_REGION_HOPS`] times, only to hosts in
    /// the table.
    pub(crate) async fn login(
        &self,
        email: &str,
        password: &str,
        region_name: &str,
    ) -> Result<Session, LibreError> {
        let mut at = if region_name.is_empty() {
            ""
        } else {
            region(region_name).ok_or_else(unknown_region_error)?
        };
        let body = json!({ "email": email, "password": password });
        for hop in 0..=MAX_REGION_HOPS {
            let answer = self.call("POST", at, "/llu/auth/login", Some(&body), None).await?;
            let data = &answer["data"];
            if data["redirect"].as_bool() == Some(true) {
                let named = data["region"].as_str().unwrap_or_default();
                let Some(next) = region(named) else {
                    return Err(unknown_region(named));
                };
                if hop == MAX_REGION_HOPS {
                    return Err(LibreError::answer(
                        "LibreLinkUp kept sending this account from one region to another.",
                    ));
                }
                at = next;
                continue;
            }
            return session_from(&answer, at);
        }
        Err(LibreError::answer("LibreLinkUp kept sending this account to other regions."))
    }

    /// `GET /llu/connections`: the whole body.
    pub(crate) async fn connections(&self, session: &Session) -> Result<Value, LibreError> {
        self.call("GET", &session.region, "/llu/connections", None, Some(session)).await
    }

    /// `GET /llu/connections/{patientId}/graph`: the whole body. A 401 is
    /// [`Kind::SessionEnded`]. A patient id that is not a plain identifier is
    /// refused before it reaches a path.
    pub(crate) async fn graph(
        &self,
        session: &Session,
        patient_id: &str,
    ) -> Result<Value, LibreError> {
        if !plain_id(patient_id) {
            return Err(LibreError::not_following("That is not a LibreLinkUp patient id."));
        }
        let path = format!("/llu/connections/{patient_id}/graph");
        self.call("GET", &session.region, &path, None, Some(session)).await
    }

    /// One request, with the version retry, answered as the body of a
    /// successful answer or the failure it was.
    async fn call(
        &self,
        method: &str,
        region_name: &str,
        path: &str,
        body: Option<&Value>,
        session: Option<&Session>,
    ) -> Result<Value, LibreError> {
        let mut retried = false;
        loop {
            let version = current_version();
            let answer = self.send(method, region_name, path, body, session, &version).await?;
            if answer.api_status == Some(920) {
                let asked = answer.body["data"]["minimumVersion"].as_str().unwrap_or_default();
                if !retried && valid_version(asked) && newer(asked, &version) {
                    *version_cell().write().unwrap_or_else(|p| p.into_inner()) = asked.to_string();
                    retried = true;
                    continue;
                }
                return Err(LibreError::answer(
                    "LibreLinkUp wants a newer app version than Jatayu can offer; \
                     FreeStyle Libre may not work here until Jatayu is updated.",
                ));
            }
            return classify(answer, session.is_some()).map(|a| a.body);
        }
    }

    async fn send(
        &self,
        method: &str,
        region_name: &str,
        path: &str,
        body: Option<&Value>,
        session: Option<&Session>,
        version: &str,
    ) -> Result<Answer, LibreError> {
        // Checked here, on every request, and not only at sign-in: a data
        // request's region comes from the sealed sign-in, and nothing but a
        // name in the table may ever become part of a host.
        let region_name = if region_name.is_empty() {
            ""
        } else {
            region(region_name).ok_or_else(|| unknown_region(region_name))?
        };
        let url = format!("{}{path}", production_base(region_name));
        let method = if method == "POST" { Method::Post } else { Method::Get };
        let mut request = match (method, body) {
            (Method::Post, body) => {
                NetRequest::post(url, body.map(|b| b.to_string().into_bytes()).unwrap_or_default())
            }
            (Method::Get, _) => NetRequest::get(url),
        }
        .header("product", "llu.android")
        .header("version", version)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("cache-control", "no-cache");
        if let Some(session) = session {
            request = request
                .header("Authorization", format!("Bearer {}", session.token))
                .header("Account-Id", &session.account_id);
        }
        let response = self.net.send(request).await.map_err(|e| transport(&e))?;
        if (300..400).contains(&response.status) {
            // Never followed and never read: `Net` hands back no body.
            return Err(LibreError::answer(format!("LibreLinkUp answered {}.", response.status)));
        }
        Ok(answer_of(&response))
    }
}

/// What a read answer says: its status, LibreLinkUp's own, its body.
fn answer_of(response: &NetResponse) -> Answer {
    let retry_after = response
        .header("retry-after")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    let api_status = body["status"].as_i64();
    Answer { status: response.status, api_status, body, retry_after }
}

fn newer(candidate: &str, current: &str) -> bool {
    version_numbers(candidate) > version_numbers(current)
}

/// Only what a LibreLinkUp patient id is made of: it is put in a path.
fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(crate) fn valid_patient_id(id: &str) -> bool {
    plain_id(id)
}

fn unknown_region_error() -> LibreError {
    unknown_region("")
}

/// The region an answer named, cut to what a region name is made of, so
/// nothing but a short word is repeated.
fn unknown_region(named: &str) -> LibreError {
    let shown: String =
        named.chars().filter(|c| c.is_ascii_alphanumeric()).take(12).collect::<String>();
    LibreError::new(
        Kind::UnknownRegion,
        format!(
            "LibreLinkUp sent this account to a region Jatayu does not know: {}",
            if shown.is_empty() { "(none)" } else { &shown }
        ),
    )
}

fn transport(e: &NetError) -> LibreError {
    match e.kind {
        NetErrorKind::TimedOut => LibreError::new(
            Kind::Network { unreachable: true },
            "LibreLinkUp did not answer in time.",
        ),
        NetErrorKind::Unreachable => LibreError::new(
            Kind::Network { unreachable: true },
            "LibreLinkUp could not be reached.",
        ),
        NetErrorKind::TooLarge => LibreError::answer("LibreLinkUp's answer was too large to read."),
        NetErrorKind::NotAllowed | NetErrorKind::Failed => LibreError::new(
            Kind::Network { unreachable: false },
            format!("The request to LibreLinkUp failed: {}", e.detail),
        ),
    }
}

/// LibreLinkUp's answer as success or the failure it states.
fn classify(answer: Answer, authenticated: bool) -> Result<Answer, LibreError> {
    let api = answer.api_status;
    if answer.status == 429 || api == Some(429) {
        let data = &answer.body["data"];
        let lockout = data["data"]["lockout"]
            .as_u64()
            .or_else(|| data["lockout"].as_u64())
            .map(Duration::from_secs);
        let retry_after = lockout.or(answer.retry_after);
        let message = match retry_after.map(|d| d.max(LIMITED_FLOOR)) {
            Some(wait) => format!(
                "LibreLinkUp is limiting sign-ins for this account; Jatayu will try again in {} \
                 minutes.",
                wait.as_secs().div_ceil(60)
            ),
            None => "LibreLinkUp is limiting sign-ins for this account; Jatayu will try again in \
                     10 minutes."
                .to_string(),
        };
        return Err(LibreError::new(Kind::Limited { retry_after }, message));
    }
    if answer.status == 911 || api == Some(911) {
        return Err(LibreError::new(Kind::Maintenance, "LibreLinkUp is down for maintenance."));
    }
    if api == Some(4) {
        return Err(LibreError::new(
            Kind::Terms,
            "Abbott has new terms to accept: open the LibreLinkUp app, accept them, then sign in \
             here again.",
        ));
    }
    if api == Some(2) || (answer.status == 401 && !authenticated) {
        return Err(LibreError::bad_sign_in());
    }
    if answer.status == 401 && authenticated {
        return Err(LibreError::new(Kind::SessionEnded, "LibreLinkUp ended the session."));
    }
    if !(200..300).contains(&answer.status) || api.is_some_and(|s| s != 0) {
        return Err(LibreError::answer(format!(
            "LibreLinkUp answered {}.",
            api.filter(|s| *s != 0).unwrap_or(i64::from(answer.status))
        )));
    }
    Ok(answer)
}

/// The session a successful sign-in answered with.
fn session_from(body: &Value, region_name: &str) -> Result<Session, LibreError> {
    let unexpected =
        || LibreError::answer("LibreLinkUp's sign-in answer was not what Jatayu expected.");
    let data = &body["data"];
    let user = data["user"]["id"].as_str().filter(|s| !s.is_empty()).ok_or_else(unexpected)?;
    let token =
        data["authTicket"]["token"].as_str().filter(|s| !s.is_empty()).ok_or_else(unexpected)?;
    let expires = data["authTicket"]["expires"]
        .as_i64()
        .and_then(|s| Timestamp::from_second(s).ok())
        .ok_or_else(unexpected)?;
    Ok(Session {
        token: token.to_string(),
        expires,
        account_id: lowercase_hex(&Sha256::digest(user.as_bytes())),
        region: region_name.to_string(),
    })
}

#[cfg(test)]
pub(crate) mod fake {
    use jatayu_sources::testing::{Answer, json};

    pub(crate) const USER_ID: &str = "11111111-2222-3333-4444-555555555555";
    pub(crate) const TOKEN: &str = "token-0123456789abcdef";

    /// A sign-in that worked, expiring at `expires` (epoch seconds).
    pub(crate) fn login_ok(expires: i64) -> Answer {
        json(serde_json::json!({
            "status": 0,
            "data": {
                "user": { "id": USER_ID },
                "authTicket": { "token": TOKEN, "expires": expires, "duration": 15552000 }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{TOKEN, USER_ID, login_ok};
    use super::*;
    use crate::linkup::HOSTS;
    use jatayu_sources::testing::{FakeNet, fails, json, status};
    use serde_json::json;

    const FAR: i64 = 4_000_000_000;

    fn net(
        script: impl Fn(&jatayu_sources::testing::Seen, usize) -> jatayu_sources::testing::Answer
        + Send
        + Sync
        + 'static,
    ) -> FakeNet {
        FakeNet::serve(&HOSTS, script)
    }

    async fn login(net: &FakeNet) -> Result<Session, LibreError> {
        Client::new(net).login("a@b.example", "hunter2-password", "").await
    }

    #[tokio::test]
    async fn a_sign_in_answers_a_session_and_sends_the_headers_and_only_the_body_carries_the_password()
     {
        let fake = net(|_, _| login_ok(FAR));
        let session = login(&fake).await.unwrap();
        assert_eq!(session.token, TOKEN);
        assert_eq!(session.expires.as_second(), FAR);
        assert_eq!(session.region, "");
        let expected = lowercase_hex(&Sha256::digest(USER_ID.as_bytes()));
        assert_eq!(session.account_id, expected);
        assert_eq!(expected.len(), 64);

        let seen = fake.seen();
        assert_eq!(seen.len(), 1);
        let hit = &seen[0];
        assert_eq!(hit.method, Method::Post);
        assert_eq!(hit.host, "api.libreview.io");
        assert_eq!(hit.path, "/llu/auth/login");
        assert!(hit.query.is_empty(), "nothing typed travels in an address");
        assert_eq!(hit.header("product").as_deref(), Some("llu.android"));
        assert!(valid_version(&hit.header("version").unwrap()));
        assert_eq!(hit.header("accept").as_deref(), Some("application/json"));
        assert_eq!(hit.header("content-type").as_deref(), Some("application/json"));
        assert_eq!(hit.header("cache-control").as_deref(), Some("no-cache"));
        assert!(hit.header("authorization").is_none());
        assert_eq!(hit.body["email"], "a@b.example");
        assert_eq!(hit.body["password"], "hunter2-password");
    }

    #[tokio::test]
    async fn later_requests_carry_the_token_and_the_hash_of_the_user_id() {
        let fake = net(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ => json(json!({ "status": 0, "data": [] })),
        });
        let libre = Client::new(&fake);
        let session = login(&fake).await.unwrap();
        libre.connections(&session).await.unwrap();
        libre.graph(&session, "abc-123").await.unwrap();
        let expected = lowercase_hex(&Sha256::digest(USER_ID.as_bytes()));
        for hit in fake.seen().iter().skip(1) {
            assert_eq!(hit.method, Method::Get);
            assert_eq!(hit.header("authorization"), Some(format!("Bearer {TOKEN}")));
            assert_eq!(hit.header("account-id").as_deref(), Some(expected.as_str()));
        }
        assert_eq!(fake.hits("/llu/connections/abc-123/graph"), 1);
    }

    #[tokio::test]
    async fn a_patient_id_that_is_not_plain_never_reaches_a_path() {
        let fake = net(|_, _| login_ok(FAR));
        let libre = Client::new(&fake);
        let session = login(&fake).await.unwrap();
        for bad in ["", "../x", "a/b", "a?b", "a b", "é"] {
            assert!(libre.graph(&session, bad).await.is_err(), "{bad:?}");
        }
        assert_eq!(fake.seen().len(), 1, "only the sign-in was sent");
    }

    #[tokio::test]
    async fn a_region_redirect_is_followed_to_the_table_and_the_region_kept() {
        let fake = net(|_, n| {
            if n == 0 {
                json(json!({ "status": 0, "data": { "redirect": true, "region": "EU" } }))
            } else {
                login_ok(FAR)
            }
        });
        let session = login(&fake).await.unwrap();
        assert_eq!(fake.hits("/llu/auth/login"), 2);
        assert_eq!(session.region, "eu", "stored lowercase");
        let hosts: Vec<_> = fake.seen().into_iter().map(|s| s.host).collect();
        assert_eq!(hosts, ["api.libreview.io", "api-eu.libreview.io"]);
    }

    #[tokio::test]
    async fn a_region_not_in_the_table_is_refused_and_nothing_more_is_sent() {
        let fake = net(|_, _| {
            json(json!({ "status": 0, "data": { "redirect": true, "region": "evil.example" } }))
        });
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::UnknownRegion);
        assert!(e.message.contains("does not know"));
        assert_eq!(fake.seen().len(), 1);
        // A stored region that is not in the table is refused before any request.
        let e = Client::new(&fake).login("a", "b", "nowhere").await.unwrap_err();
        assert_eq!(e.kind, Kind::UnknownRegion);
        assert_eq!(fake.seen().len(), 1);
        assert!(fake.refused().is_empty());
    }

    #[tokio::test]
    async fn more_than_two_region_hops_is_refused() {
        let fake =
            net(|_, _| json(json!({ "status": 0, "data": { "redirect": true, "region": "eu" } })));
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::Answer);
        assert_eq!(fake.hits("/llu/auth/login"), 3, "the first and two hops");
    }

    #[test]
    fn the_region_table_and_hosts_are_fixed() {
        assert_eq!(production_base(""), "https://api.libreview.io");
        for r in ["ae", "ap", "au", "ca", "de", "eu", "eu2", "fr", "jp", "la", "us"] {
            assert_eq!(region(r), Some(r));
            assert_eq!(production_base(r), format!("https://api-{r}.libreview.io"));
        }
        assert_eq!(production_base("ru"), "https://api.libreview.ru");
        assert_eq!(production_base("cn"), "https://api-cn.myfreestyle.cn");
        assert_eq!(region(" Eu2 "), Some("eu2"));
        for bad in ["", "xx", "eu.evil.example", "eu/x", "api"] {
            assert_eq!(region(bad), None, "{bad}");
            // Not a host of its own making, even past the table.
            assert_eq!(production_base(bad), "https://api.libreview.io", "{bad}");
        }
    }

    #[tokio::test]
    async fn a_stored_region_not_in_the_table_never_reaches_a_request() {
        let session = Session {
            token: "t".into(),
            expires: Timestamp::from_second(FAR).unwrap(),
            account_id: "a".into(),
            region: "evil.example/".into(),
        };
        // A network that lets nothing out: refused before anything is sent.
        let fake = FakeNet::refusing();
        let err = Client::new(&fake).connections(&session).await.unwrap_err();
        assert_eq!(err.kind, Kind::UnknownRegion);
        assert!(fake.seen().is_empty() && fake.refused().is_empty());
    }

    #[tokio::test]
    async fn a_refused_password_is_a_bad_sign_in_that_needs_the_person() {
        let fake = net(|_, _| json(json!({ "status": 2 })));
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::BadSignIn);
        assert!(ConnectorError::from(e.clone()).needs_person_now());
        assert_eq!(ConnectorError::from(e).kind, ErrorKind::NeedsPerson);

        let fake = net(|_, _| status(401, json!({})));
        assert_eq!(login(&fake).await.unwrap_err().kind, Kind::BadSignIn);
    }

    #[tokio::test]
    async fn terms_to_accept_are_never_accepted_for_the_person() {
        let fake = net(|_, _| json(json!({ "status": 4, "data": { "step": { "type": "tou" } } })));
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::Terms);
        assert!(ConnectorError::from(e.clone()).needs_person_now());
        assert!(e.message.contains("accept"));
        assert_eq!(fake.seen().len(), 1, "no second request to accept anything");
    }

    #[tokio::test]
    async fn a_lockout_waits_what_it_said_and_at_least_ten_minutes() {
        let fake = net(|_, _| {
            status(
                429,
                json!({ "status": 429, "data": { "code": 60,
                    "data": { "failures": 3, "interval": 60, "lockout": 1200 }, "message": "locked" } }),
            )
        });
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::Limited { retry_after: Some(Duration::from_secs(1200)) });
        assert_eq!(e.wait(), Duration::from_secs(1200));
        assert!(e.message.contains("20 minutes"), "{}", e.message);
        assert!(!ConnectorError::from(e.clone()).needs_person_now());
        assert_eq!(
            ConnectorError::from(e).kind,
            ErrorKind::Limited { at_least: Duration::from_secs(1200) }
        );

        let fake = net(|_, _| {
            status(429, json!({ "status": 429, "data": { "data": { "lockout": 60 } } }))
        });
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.wait(), Duration::from_secs(600), "never less than ten minutes");

        let fake = net(|_, _| status(429, json!({})).map(|r| r.with_header("retry-after", "900")));
        assert_eq!(login(&fake).await.unwrap_err().wait(), Duration::from_secs(900));
    }

    #[tokio::test]
    async fn maintenance_is_unreachable_and_waits_fifteen_minutes() {
        let fake = net(|_, _| status(911, json!({})));
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::Maintenance);
        assert_eq!(e.wait(), Duration::from_secs(900));
        assert_eq!(
            ConnectorError::from(e).kind,
            ErrorKind::Unavailable { at_least: Duration::from_secs(900) }
        );
        let fake = net(|_, _| json(json!({ "status": 911 })));
        assert_eq!(login(&fake).await.unwrap_err().kind, Kind::Maintenance);
    }

    #[tokio::test]
    async fn a_920_is_retried_once_with_the_new_version_and_the_version_kept() {
        const NEWER: &str = "4.97.3";
        let fake = net(|req, _| {
            if req.header("version").as_deref() == Some(NEWER) {
                login_ok(FAR)
            } else {
                status(403, json!({ "status": 920, "data": { "minimumVersion": NEWER } }))
            }
        });
        login(&fake).await.unwrap();
        let seen = fake.seen();
        assert_eq!(seen.len(), 2);
        assert_ne!(seen[0].header("version").as_deref(), Some(NEWER));
        assert_eq!(seen[1].header("version").as_deref(), Some(NEWER));
        assert_eq!(current_version(), NEWER, "kept for the rest of the process");
    }

    #[tokio::test]
    async fn a_920_asking_for_something_that_is_not_a_version_is_not_obeyed() {
        for bad in ["4.18.0\r\nX: 1", "4.18", "4.18.0.1", "99999.1.1", "a.b.c", ""] {
            let fake =
                net(move |_, _| json(json!({ "status": 920, "data": { "minimumVersion": bad } })));
            let e = login(&fake).await.unwrap_err();
            assert_eq!(e.kind, Kind::Answer, "{bad:?}");
            assert_eq!(fake.seen().len(), 1, "{bad:?}: not retried");
        }
        assert!(valid_version("4.17.0") && valid_version("10.0.1234"));
        assert!(!valid_version("4.18.0\r\nX: 1"));
    }

    #[tokio::test]
    async fn a_401_on_a_graph_is_a_session_that_ended() {
        let fake = net(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ => status(401, json!({ "status": 401 })),
        });
        let libre = Client::new(&fake);
        let session = login(&fake).await.unwrap();
        let e = libre.graph(&session, "abc").await.unwrap_err();
        assert_eq!(e.kind, Kind::SessionEnded);
        assert!(!ConnectorError::from(e.clone()).needs_person_now());
    }

    #[tokio::test]
    async fn a_redirect_is_an_error_and_never_followed() {
        let fake = net(|req, _| {
            if req.path == "/elsewhere" {
                return login_ok(FAR);
            }
            status(307, json!({})).map(|r| r.with_header("location", "/elsewhere"))
        });
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::Answer);
        assert_eq!(fake.seen().len(), 1);
        assert_eq!(fake.hits("/elsewhere"), 0);
    }

    #[tokio::test]
    async fn an_answer_over_the_cap_is_refused() {
        let fake = net(|_, _| {
            Ok(NetResponse {
                status: 200,
                headers: Vec::new(),
                body: vec![b'x'; jatayu_sources::MAX_ANSWER_BYTES + 1],
            })
        });
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::Answer);
        assert!(e.message.contains("too large"), "{}", e.message);
    }

    #[tokio::test]
    async fn a_transport_failure_is_said_without_an_address() {
        let fake = net(|_, _| fails(NetErrorKind::Unreachable));
        let e = login(&fake).await.unwrap_err();
        assert_eq!(e.kind, Kind::Network { unreachable: true });
        assert_eq!(ConnectorError::from(e.clone()).kind, ErrorKind::Unreachable);
        assert!(!e.message.contains("libreview"), "{}", e.message);
        let fake = net(|_, _| fails(NetErrorKind::TimedOut));
        assert_eq!(login(&fake).await.unwrap_err().kind, Kind::Network { unreachable: true });
    }

    #[tokio::test]
    async fn errors_never_carry_the_password_or_the_token() {
        let fake = net(|_, _| status(500, json!({ "echo": "hunter2-password" })));
        let e = login(&fake).await.unwrap_err();
        assert!(!e.message.contains("hunter2"));
        assert!(!e.message.contains("libreview"));
        assert!(!format!("{e:?}").contains("hunter2"));
    }

    #[test]
    fn a_session_in_debug_hides_its_token() {
        let s = Session {
            token: "sekret-token".into(),
            expires: Timestamp::UNIX_EPOCH,
            account_id: "abc".into(),
            region: "eu".into(),
        };
        assert!(!format!("{s:?}").contains("sekret"));
    }
}
