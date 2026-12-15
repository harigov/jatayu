//! For a source's tests, and the host's: a network in memory that keeps the
//! host's rules, and the checks every source must pass.

use crate::{
    Batch, ConnectorError, ErrorKind, Fetch, FieldKind, Form, Import, MAX_ANSWER_BYTES, MAX_ID,
    Method, Net, NetError, NetErrorKind, NetRequest, NetResponse, REFUSED_HEADERS, SignedIn,
    SourceInfo, SourceWay,
};
use serde_json::Value;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

// ── FakeNet ──────────────────────────────────────────────────────────────

/// One request that reached a [`FakeNet`]'s script.
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: Method,
    /// Lower case.
    pub host: String,
    pub path: String,
    /// After the `?`, as sent; empty for none.
    pub query: String,
    /// Names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body as sent.
    pub raw: Vec<u8>,
    /// The body read as JSON; `Null` for none or for anything else.
    pub body: Value,
}

impl Seen {
    /// A header's value, by name in any case.
    pub fn header(&self, name: &str) -> Option<String> {
        let name = name.to_ascii_lowercase();
        self.headers.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())
    }
}

/// What a script answers.
pub type Answer = Result<NetResponse, NetError>;

type Script = dyn Fn(&Seen, usize) -> Answer + Send + Sync;

/// A network in memory: [`Net`] for tests, keeping the rules the host's
/// does -- https only, exactly the declared hosts, default port, no user
/// name in the address, no steering headers, redirects not followed,
/// answers capped. A request it allows goes to the script; one it refuses
/// is counted in [`FakeNet::refused`] and never reaches it.
#[derive(Clone)]
pub struct FakeNet {
    inner: Arc<Inner>,
}

struct Inner {
    hosts: Vec<String>,
    script: Box<Script>,
    seen: Mutex<Vec<Seen>>,
    refused: Mutex<Vec<String>>,
}

impl FakeNet {
    /// Answer each request to one of `hosts` with `script(&request, n)`, `n`
    /// counting the requests so far to that path, from 0.
    pub fn serve(
        hosts: &[impl AsRef<str>],
        script: impl Fn(&Seen, usize) -> Answer + Send + Sync + 'static,
    ) -> FakeNet {
        let hosts = hosts.iter().map(|h| h.as_ref().trim().to_ascii_lowercase()).collect();
        FakeNet {
            inner: Arc::new(Inner {
                hosts,
                script: Box::new(script),
                seen: Mutex::default(),
                refused: Mutex::default(),
            }),
        }
    }

    /// A network that lets nothing out.
    pub fn refusing() -> FakeNet {
        FakeNet::serve(&[] as &[&str], |_, _| status(500, Value::Null))
    }

    /// Every request that reached the script, in order.
    pub fn seen(&self) -> Vec<Seen> {
        lock(&self.inner.seen).clone()
    }

    /// How many requests reached `path`.
    pub fn hits(&self, path: &str) -> usize {
        lock(&self.inner.seen).iter().filter(|s| s.path == path).count()
    }

    /// Why each refused request was refused.
    pub fn refused(&self) -> Vec<String> {
        lock(&self.inner.refused).clone()
    }

    /// Whether a request to `url` would be let out.
    pub fn allows(&self, url: &str) -> bool {
        self.check(url).is_ok()
    }

    fn check(&self, url: &str) -> Result<Parts, String> {
        let parts = Parts::of(url).ok_or("not an address")?;
        if parts.scheme != "https" {
            return Err(format!("{} is not https", parts.scheme));
        }
        if parts.userinfo || parts.port.is_some() {
            return Err("a user name or port in the address".into());
        }
        if !self.inner.hosts.contains(&parts.host) {
            return Err(format!("{} was not declared", parts.host));
        }
        Ok(parts)
    }

    fn answer(&self, request: NetRequest) -> Answer {
        let refuse = |why: String| {
            lock(&self.inner.refused).push(why);
            Err(NetError::new(NetErrorKind::NotAllowed, "that address is not allowed"))
        };
        let parts = match self.check(&request.url) {
            Ok(parts) => parts,
            Err(why) => return refuse(why),
        };
        let mut headers = Vec::new();
        for (name, value) in &request.headers {
            let name = name.to_ascii_lowercase();
            if REFUSED_HEADERS.contains(&name.as_str()) {
                return refuse(format!("the {name} header"));
            }
            headers.push((name, value.clone()));
        }
        let raw = request.body.unwrap_or_default();
        let seen = Seen {
            method: request.method,
            host: parts.host,
            path: parts.path,
            query: parts.query,
            headers,
            body: serde_json::from_slice(&raw).unwrap_or(Value::Null),
            raw,
        };
        let n = {
            let mut all = lock(&self.inner.seen);
            let n = all.iter().filter(|s| s.path == seen.path).count();
            all.push(seen.clone());
            n
        };
        let mut response = (self.inner.script)(&seen, n)?;
        response.headers =
            response.headers.into_iter().map(|(n, v)| (n.to_ascii_lowercase(), v)).collect();
        if (300..400).contains(&response.status) {
            response.body.clear();
        } else if response.body.len() > MAX_ANSWER_BYTES {
            return Err(NetError::new(NetErrorKind::TooLarge, "the answer was too large"));
        }
        Ok(response)
    }
}

impl Net for FakeNet {
    fn send<'a>(
        &'a self,
        request: NetRequest,
    ) -> crate::BoxFuture<'a, Result<NetResponse, NetError>> {
        let answer = self.answer(request);
        Box::pin(async move { answer })
    }
}

/// `200` with `value` as JSON.
pub fn json(value: Value) -> Answer {
    status(200, value)
}

/// `code` with `value` as JSON.
pub fn status(code: u16, value: Value) -> Answer {
    Ok(NetResponse {
        status: code,
        headers: vec![("content-type".into(), "application/json".into())],
        body: serde_json::to_vec(&value).unwrap_or_default(),
    })
}

/// Nothing came back, for `kind`.
pub fn fails(kind: NetErrorKind) -> Answer {
    Err(NetError::new(kind, "the fake network failed"))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// An address in pieces, enough to keep the rules by.
struct Parts {
    scheme: String,
    userinfo: bool,
    host: String,
    port: Option<String>,
    path: String,
    query: String,
}

impl Parts {
    fn of(url: &str) -> Option<Parts> {
        let (scheme, rest) = url.split_once("://")?;
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        let userinfo = authority.contains('@');
        let hostport = authority.rsplit('@').next()?;
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (h, Some(p.to_string())),
            None => (hostport, None),
        };
        if host.is_empty() {
            return None;
        }
        let tail = tail.split('#').next().unwrap_or("");
        let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
        Some(Parts {
            scheme: scheme.to_ascii_lowercase(),
            userinfo,
            host: host.to_ascii_lowercase(),
            port,
            path: if path.is_empty() { "/".into() } else { path.into() },
            query: query.into(),
        })
    }
}

// ── Catching a panic ─────────────────────────────────────────────────────

/// A panic, caught.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panicked;

/// What `call` answers, with a panic -- in the call itself or in the future
/// it answers -- answered as `Err` rather than unwound.
pub fn catch_panic<F: Future>(
    call: impl FnOnce() -> F,
) -> impl Future<Output = Result<F::Output, Panicked>> {
    match std::panic::catch_unwind(AssertUnwindSafe(call)) {
        Ok(future) => CatchPanic::Running(Box::pin(future)),
        Err(_) => CatchPanic::Fell,
    }
}

enum CatchPanic<F> {
    Running(Pin<Box<F>>),
    Fell,
}

impl<F: Future> Future for CatchPanic<F> {
    type Output = Result<F::Output, Panicked>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let inner = match self.get_mut() {
            CatchPanic::Running(inner) => inner,
            CatchPanic::Fell => return Poll::Ready(Err(Panicked)),
        };
        match std::panic::catch_unwind(AssertUnwindSafe(|| inner.as_mut().poll(cx))) {
            Ok(Poll::Ready(v)) => Poll::Ready(Ok(v)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(Err(Panicked)),
        }
    }
}

// ── Conformance ──────────────────────────────────────────────────────────

/// The checks every source passes: run by the host over every source it
/// has, and by a source's own tests. Each answers what is wrong, in words;
/// empty is a pass.
pub mod conformance {
    use super::*;

    /// A token no source would make up, put in every form field and every
    /// file, and looked for wherever it must never appear.
    pub const SENTINEL: &str = "conformance-7f3a91";

    /// Whether `info` is a description the host can run and show.
    pub fn description(info: &SourceInfo) -> Vec<String> {
        let mut problems = Vec::new();
        let mut problem = |p: String| problems.push(format!("{}: {p}", info.id));
        let id_ok = (1..=MAX_ID).contains(&info.id.len())
            && info.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !id_ok {
            problem("its id is not 1 to 40 of A-Z a-z 0-9 -".into());
        }
        if [&info.name, &info.describe, &info.icon].iter().any(|t| t.trim().is_empty()) {
            problem("it has no name, description or icon".into());
        }
        if info.writes.readings.is_empty() {
            problem("it declares nothing it writes".into());
        }
        let mut metrics = info.writes.readings.clone();
        metrics.sort();
        metrics.dedup();
        if metrics.len() != info.writes.readings.len() {
            problem("it declares a metric twice".into());
        }
        if metrics.iter().any(|m| {
            m.is_empty()
                || !m.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        }) {
            problem("a metric it declares is not a Health metric name".into());
        }
        match info.way {
            SourceWay::Fetched => {
                if info.every_minutes == 0 {
                    problem("it is fetched but says not how often".into());
                }
                if info.hosts.is_empty() {
                    problem("it is fetched but declares no hosts".into());
                }
                for host in &info.hosts {
                    let plain = host.contains('.')
                        && !host.starts_with(['.', '-'])
                        && !host.ends_with(['.', '-'])
                        && host.bytes().all(|b| {
                            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-'
                        });
                    if !plain {
                        problem(format!("{host:?} is not a plain lower-case host name"));
                    }
                }
                match &info.sign_in {
                    None => problem("it is fetched but has no sign-in form".into()),
                    Some(form) if form.fields.is_empty() => {
                        problem("its sign-in form has no fields".into())
                    }
                    Some(form) => {
                        let mut keys: Vec<&str> =
                            form.fields.iter().map(|f| f.key.as_str()).collect();
                        keys.sort();
                        keys.dedup();
                        if keys.len() != form.fields.len() {
                            problem("its sign-in form has a key twice".into());
                        }
                        for field in &form.fields {
                            if field.key.is_empty()
                                || !field
                                    .key
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                            {
                                problem(format!("{:?} is not a plain field key", field.key));
                            }
                            if field.label.trim().is_empty()
                                || !(1..=10_000).contains(&field.max_len)
                            {
                                problem(format!(
                                    "the {} field has no label or no sensible length",
                                    field.key
                                ));
                            }
                        }
                    }
                }
                if info.import.is_some() {
                    problem("it is fetched but has an import form".into());
                }
            }
            SourceWay::Imported => {
                match &info.import {
                    None => problem("it is imported but has no import form".into()),
                    Some(form) => {
                        if form.accept.is_empty() || form.max_bytes == 0 {
                            problem("its import form accepts nothing".into());
                        }
                        if form.title.trim().is_empty() || form.button.trim().is_empty() {
                            problem("its import form has no title or button".into());
                        }
                    }
                }
                if !info.hosts.is_empty() || info.sign_in.is_some() || info.every_minutes != 0 {
                    problem("it is imported but declares hosts, a sign-in or a schedule".into());
                }
            }
        }
        problems
    }

    /// Every reading in `batch` is of a metric `info` declared.
    pub fn writes_only_declared(info: &SourceInfo, batch: &Batch) -> Vec<String> {
        let mut stray: Vec<&str> = batch
            .readings
            .iter()
            .map(|r| r.metric.as_str())
            .filter(|m| !info.writes.readings.iter().any(|d| d == m))
            .collect();
        stray.sort();
        stray.dedup();
        stray
            .into_iter()
            .map(|m| format!("{}: sent {m}, which it did not declare", info.id))
            .collect()
    }

    /// The form `info` asks for, every field holding the [`SENTINEL`].
    pub fn sentinel_form(info: &SourceInfo) -> Form {
        let fields = info.sign_in.iter().flat_map(|f| &f.fields).map(|field| {
            let value = match field.kind {
                FieldKind::Email => format!("{SENTINEL}-{}@example.com", field.key),
                FieldKind::Text | FieldKind::Password => format!("{SENTINEL}-{}", field.key),
            };
            (field.key.clone(), value)
        });
        Form::new(fields.collect())
    }

    /// A fetched source, on its sign-in and on a state it cannot read.
    ///
    /// - A state it cannot read needs the person, is left as it was, and
    ///   sends nothing.
    /// - A sign-in its service turns away, or that cannot leave at all, is
    ///   an error -- never a panic -- that never repeats what was typed.
    /// - Nothing typed travels in an address, and nothing goes anywhere
    ///   undeclared.
    pub async fn fetch(source: &dyn Fetch, info: &SourceInfo) -> Vec<String> {
        let mut problems = Vec::new();
        let id = &info.id;
        let now = jiff::Timestamp::UNIX_EPOCH;

        for bad in [
            Value::Null,
            serde_json::json!({ "nonsense": true }),
            Value::String(SENTINEL.into()),
            serde_json::json!(42),
            serde_json::json!([]),
        ] {
            let net = FakeNet::serve(&info.hosts, |_, _| status(500, Value::Null));
            let mut state = bad.clone();
            match catch_panic(|| source.fetch(&net, &mut state, now)).await {
                Err(Panicked) => {
                    problems.push(format!("{id}: panicked fetching with the state {bad}"))
                }
                Ok(Ok(_)) => problems.push(format!("{id}: fetched with the state {bad}")),
                Ok(Err(e)) if e.kind != ErrorKind::NeedsPerson => {
                    problems.push(format!("{id}: the state {bad} is {:?}, not NeedsPerson", e.kind))
                }
                Ok(Err(_)) => {}
            }
            if state != bad {
                problems.push(format!("{id}: changed the state {bad} it could not read"));
            }
            if !net.seen().is_empty() || !net.refused().is_empty() {
                problems.push(format!("{id}: sent something with the state {bad}"));
            }
        }

        let form = sentinel_form(info);
        let turned_away = FakeNet::serve(&info.hosts, |_, _| status(401, serde_json::json!({})));
        for (net, what) in
            [(&turned_away, "turned away"), (&FakeNet::refusing(), "let nothing out")]
        {
            match catch_panic(|| source.sign_in(net, &form, None, None)).await {
                Err(Panicked) => {
                    problems.push(format!("{id}: panicked signing in where it was {what}"))
                }
                Ok(Ok(signed)) => {
                    problems.push(format!("{id}: signed in where it was {what}: {signed:?}"))
                }
                Ok(Err(e)) => problems.extend(leaks(id, &e)),
            }
        }
        for seen in turned_away.seen() {
            if seen.path.contains(SENTINEL) || seen.query.contains(SENTINEL) {
                problems.push(format!("{id}: sent what was typed in an address"));
            }
        }
        for why in turned_away.refused() {
            problems.push(format!("{id}: tried to send where it may not: {why}"));
        }
        problems
    }

    /// An imported source, on files that are not its own: refused or empty,
    /// never a panic, the same answer twice, and never repeating the file.
    pub fn import(source: &dyn Import, info: &SourceInfo) -> Vec<String> {
        let mut problems = Vec::new();
        let id = &info.id;
        let line = format!("{SENTINEL},{SENTINEL},{SENTINEL}");
        let files = [
            String::new(),
            "\u{feff}".to_string(),
            format!("{SENTINEL}\n"),
            format!("a,b,c\n{line}\n{line}\n"),
            "\0\u{1}\u{2}\u{ff}".to_string(),
            format!("{{\"{SENTINEL}\": [1, 2, 3]}}"),
        ];
        for file in &files {
            let read = || {
                std::panic::catch_unwind(AssertUnwindSafe(|| {
                    source.read(file, &jiff::tz::TimeZone::UTC)
                }))
            };
            let (first, second) = (read(), read());
            match (&first, &second) {
                (Err(_), _) | (_, Err(_)) => {
                    problems.push(format!("{id}: panicked reading {file:?}"));
                    continue;
                }
                (Ok(a), Ok(b)) if a != b => problems.push(format!("{id}: read {file:?} two ways")),
                _ => {}
            }
            match first {
                Ok(Ok(batch)) if !batch.readings.is_empty() => {
                    problems.push(format!("{id}: found readings in {file:?}"))
                }
                Ok(Err(e)) => {
                    if e.kind != ErrorKind::Refused {
                        problems.push(format!("{id}: {file:?} is {:?}, not Refused", e.kind));
                    }
                    problems.extend(leaks(id, &e));
                }
                _ => {}
            }
        }
        problems
    }

    /// The same file read twice gives the same batch: for a source's own
    /// tests, with a file of its own.
    pub fn import_twice(source: &dyn Import, content: &str) -> Vec<String> {
        let zone = jiff::tz::TimeZone::UTC;
        if source.read(content, &zone) == source.read(content, &zone) {
            Vec::new()
        } else {
            vec!["the same file read twice gave two answers".into()]
        }
    }

    fn leaks(id: &str, e: &ConnectorError) -> Vec<String> {
        if e.words.contains(SENTINEL) || format!("{e:?}").contains(SENTINEL) {
            vec![format!("{id}: its error repeats what it was given: {:?}", e.words)]
        } else {
            Vec::new()
        }
    }

    #[allow(unused)]
    fn _assert_object_safe(_: &dyn Fetch, _: &dyn Import, _: SignedIn) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn net() -> FakeNet {
        FakeNet::serve(&["api.example.com"], |seen, n| {
            json(json!({ "path": seen.path, "n": n, "query": seen.query }))
        })
    }

    async fn send(net: &FakeNet, request: NetRequest) -> Answer {
        net.send(request).await
    }

    #[tokio::test]
    async fn only_https_to_a_declared_host_on_its_own_port_gets_out() {
        let net = net();
        let ok = send(&net, NetRequest::get("https://API.example.com/a?b=1")).await.unwrap();
        let body: Value = serde_json::from_slice(&ok.body).unwrap();
        assert_eq!(body, json!({ "path": "/a", "n": 0, "query": "b=1" }));
        for url in [
            "http://api.example.com/a",
            "https://api.example.com:8443/a",
            "https://me:pw@api.example.com/a",
            "https://other.example.com/a",
            "https://api.example.com.evil.example/a",
            "not an address",
        ] {
            let e = send(&net, NetRequest::get(url)).await.unwrap_err();
            assert_eq!(e.kind, NetErrorKind::NotAllowed, "{url}");
            assert!(!e.detail.contains("example"), "no address in {e:?}");
        }
        assert_eq!(net.seen().len(), 1);
        assert_eq!(net.refused().len(), 6);
    }

    #[tokio::test]
    async fn a_steering_header_is_refused_and_a_redirect_is_not_followed() {
        let net = FakeNet::serve(&["api.example.com"], |_, _| {
            status(302, json!({ "to": "elsewhere" }))
                .map(|r| r.with_header("Location", "https://x"))
        });
        let e = send(&net, NetRequest::get("https://api.example.com/").header("Host", "x"))
            .await
            .unwrap_err();
        assert_eq!(e.kind, NetErrorKind::NotAllowed);
        let moved = send(&net, NetRequest::get("https://api.example.com/")).await.unwrap();
        assert_eq!((moved.status, moved.body.len()), (302, 0));
        assert_eq!(moved.header("location"), Some("https://x"));
    }

    #[tokio::test]
    async fn requests_are_counted_by_path_and_their_bodies_read() {
        let net = net();
        let post = NetRequest::post("https://api.example.com/p", br#"{"a":1}"#.to_vec());
        send(&net, post.clone()).await.unwrap();
        let second = send(&net, post).await.unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&second.body).unwrap()["n"], 1);
        assert_eq!(net.hits("/p"), 2);
        assert_eq!(net.seen()[0].body, json!({ "a": 1 }));
        assert_eq!(net.seen()[0].method, Method::Post);
    }

    #[tokio::test]
    async fn a_panic_is_caught() {
        let caught = catch_panic(|| async { panic!("boom") }).await;
        assert!(caught.is_err());
        let eager = catch_panic(|| -> std::future::Ready<u8> { panic!("before a future") });
        assert!(eager.await.is_err());
        assert_eq!(catch_panic(|| async { 7 }).await, Ok(7));
    }
}
