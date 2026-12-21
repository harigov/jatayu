//! Health connectors: the host every way of getting health data in runs
//! under, and the registry of the ones this build has.
//!
//! A connector is a [`ConnectorInfo`] -- what it is called, how it looks,
//! how its data arrives, what it writes, what its sign-in form asks, which
//! hosts it may reach -- and, unless it is one of the application's own ways
//! in ([`Way::Native`]), a source behind it: a `jatayu-source-*` crate
//! written to the `jatayu-sources` contract.
//!
//! - [`Fetch`]: signed in to once, then fetched on a timer by [`fetcher`],
//!   the one loop every fetched source shares.
//! - [`Import`]: reads a file the person chose.
//!
//! The contract is the whole boundary: a source is handed the form the
//! person filled in, what they chose, its own opaque state (sealed here, in
//! the vault) and a [`Net`] that goes only to the hosts it declared, and it
//! answers a [`Batch`]. What this module keeps on its side of it:
//!
//! - [`intake`]: a batch is filed only if everything in it is what the
//!   source declared it [`Writes`](jatayu_core::health::Writes).
//! - [`guarded`]: a panic or a hang inside a source is an error on that
//!   source, never the application's.
//! - [`check_form`]: a source sees only the fields its form declares.
//! - The fetcher hands a source only its own sealed state.
//!
//! See `docs/plans/health-connectors.md`.
//!
//! ```text
//!   mod      the registry, intake, the guard, the form check
//!   net      HostNet, the real Net: https, declared hosts, no redirects,
//!            capped answers
//!   fetcher  connecting, "Sync now" and the background loop, for every
//!            Fetch: turn locks, the schedule, backoff, notices
//! ```

pub mod fetcher;
pub mod net;

#[cfg(all(test, feature = "source-libre"))]
mod libre_end_to_end;

pub use jatayu_sources::{
    Batch, BoxFuture, ConnectorError, ErrorKind, Fetch, Form, Import, Method, Net, NetError,
    NetErrorKind, NetRequest, NetResponse, Reading, SignedIn,
};
pub use net::HostNet;

use crate::error::{CommandError, codes};
use jatayu_core::health::{
    Connector, ConnectorInfo, ConnectorWay, FieldKind, HealthBatch, Metric, RawSample,
};
use jatayu_sources::SourceInfo;
use jiff::tz::TimeZone;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

// ── what a source is handed ──────────────────────────────────────────────

/// The fields a person sent for `info`'s sign-in form, checked: only keys
/// the form declares, every declared one there and not empty, none longer
/// than its `max_len`. An email or text field is trimmed; a password is
/// kept exactly. Refusals name the field by its label, never its value.
pub fn check_form(
    info: &ConnectorInfo,
    mut fields: BTreeMap<String, String>,
) -> Result<Form, CommandError> {
    let invalid = |words: String| CommandError::new(codes::INVALID, words);
    let Some(form) = &info.sign_in else {
        return Err(invalid(format!("{} is not signed in to", info.name)));
    };
    if let Some(stray) = fields.keys().find(|k| !form.fields.iter().any(|f| &f.key == *k)) {
        let shown: String = stray.chars().filter(|c| c.is_ascii_alphanumeric()).take(40).collect();
        return Err(invalid(format!("{} has no field called {shown:?}", info.name)));
    }
    let mut checked = BTreeMap::new();
    for field in &form.fields {
        let value = fields.remove(&field.key).unwrap_or_default();
        let value = match field.kind {
            FieldKind::Password => value,
            FieldKind::Email | FieldKind::Text => value.trim().to_string(),
        };
        if value.is_empty() {
            return Err(invalid(format!("{} is needed", field.label)));
        }
        if value.chars().count() > field.max_len as usize {
            return Err(invalid(format!(
                "{} is at most {} characters",
                field.label, field.max_len
            )));
        }
        checked.insert(field.key.clone(), value);
    }
    Ok(Form::new(checked))
}

impl From<ConnectorError> for CommandError {
    fn from(e: ConnectorError) -> Self {
        let code = match e.kind {
            ErrorKind::NeedsPerson | ErrorKind::Refused => codes::INVALID,
            ErrorKind::Limited { .. } => codes::RATE_LIMITED,
            ErrorKind::Unavailable { .. } | ErrorKind::Unreachable => codes::UNREACHABLE,
            ErrorKind::Failed => codes::NETWORK,
        };
        CommandError::new(code, e.words)
    }
}

// ── what a source sends in ───────────────────────────────────────────────

/// A source's batch, as Health files it: refused whole if anything in it is
/// of a kind `info` did not declare, or a metric Health does not have. The
/// count of a batch is `Vault::ingest_health`'s to cap.
pub fn intake(info: &ConnectorInfo, batch: Batch) -> Result<HealthBatch, ConnectorError> {
    let mut samples = Vec::with_capacity(batch.readings.len());
    for reading in batch.readings {
        if !info.writes.readings.contains(&reading.metric) {
            tracing::warn!(connector = %info.id, "a source sent readings it did not declare");
            return Err(ConnectorError::failed(format!(
                "{} sent readings it did not say it would; nothing was kept.",
                info.name
            )));
        }
        let metric: Metric =
            serde_json::from_value(Value::String(reading.metric)).map_err(|_| {
                ConnectorError::failed(format!(
                    "{} sent readings Jatayu does not know; nothing was kept.",
                    info.name
                ))
            })?;
        samples.push(RawSample {
            metric,
            start: reading.start,
            end: reading.end,
            value: reading.value,
            unit: reading.unit,
            source: reading.device,
            offset_min: reading.offset_min,
        });
    }
    Ok(HealthBatch {
        samples,
        skipped: batch.skipped,
        rejected: batch.rejected,
        ..HealthBatch::default()
    })
}

// ── the guard ────────────────────────────────────────────────────────────

/// The longest a sign-in may take, every request in it included.
pub const SIGN_IN_LIMIT: Duration = Duration::from_secs(2 * 60);
/// The longest one fetch may take.
pub const FETCH_LIMIT: Duration = Duration::from_secs(5 * 60);
/// The longest reading one file may take.
pub const READ_LIMIT: Duration = Duration::from_secs(5 * 60);

/// The guard tripped: the source panicked or ran past its limit. What it
/// was working on -- a state it was renewing -- is not to be trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tripped(pub ConnectorError);

/// `call`, into a source: a panic inside it -- in the call itself or in the
/// future it answers -- or a run past `limit` is [`Tripped`], said in words
/// that name the source, and nothing else.
pub async fn guarded<T, F>(
    info: &ConnectorInfo,
    limit: Duration,
    call: impl FnOnce() -> F,
) -> Result<Result<T, ConnectorError>, Tripped>
where
    F: Future<Output = Result<T, ConnectorError>>,
{
    use futures::FutureExt;
    let panicked = || {
        tracing::error!(connector = %info.id, "a source panicked");
        Tripped(ConnectorError::failed(format!(
            "{} stopped working. Jatayu will try again later.",
            info.name
        )))
    };
    let Ok(future) = std::panic::catch_unwind(AssertUnwindSafe(call)) else {
        return Err(panicked());
    };
    match tokio::time::timeout(limit, AssertUnwindSafe(future).catch_unwind()).await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(_)) => Err(panicked()),
        Err(_) => {
            tracing::warn!(connector = %info.id, "a source ran past its time");
            Err(Tripped(ConnectorError::failed(format!("{} took too long to answer.", info.name))))
        }
    }
}

/// [`Import::read`], guarded: on the blocking pool, a panic or a run past
/// [`READ_LIMIT`] an error. The read is not stopped by the limit -- nothing
/// can stop a thread -- but nothing waits for it, and what it answers late
/// is thrown away.
pub async fn read_guarded(
    info: &ConnectorInfo,
    importer: Arc<dyn Import>,
    content: String,
    zone: TimeZone,
) -> Result<Batch, ConnectorError> {
    let read = tokio::task::spawn_blocking(move || {
        std::panic::catch_unwind(AssertUnwindSafe(|| importer.read(&content, &zone)))
    });
    let tripped = |words: String| Err(ConnectorError::failed(words));
    match tokio::time::timeout(READ_LIMIT, read).await {
        Ok(Ok(Ok(answer))) => answer,
        Ok(Ok(Err(_)) | Err(_)) => {
            tracing::error!(connector = %info.id, "a source panicked reading a file");
            tripped(format!("{} could not read that file.", info.name))
        }
        Err(_) => tripped(format!("{} took too long to read that file.", info.name)),
    }
}

// ── the registry ─────────────────────────────────────────────────────────

/// What a connector does, beyond describing itself.
#[derive(Clone)]
pub enum Way {
    /// One of the application's own ways in; its data comes through its own
    /// commands and endpoints.
    Native,
    Fetch(Arc<dyn Fetch>),
    Import(Arc<dyn Import>),
}

/// One connector the application knows.
#[derive(Clone)]
pub struct Entry {
    pub info: ConnectorInfo,
    pub way: Way,
}

impl Entry {
    /// A source's entry, its description checked and made into what the
    /// interface is sent; or why it cannot be offered.
    pub fn source(info: &SourceInfo, way: Way) -> Result<Entry, String> {
        Ok(Entry { info: ConnectorInfo::from_source(info)?, way })
    }
}

type NetFor = dyn Fn(&ConnectorInfo) -> Arc<dyn Net> + Send + Sync;

/// Every connector the application knows. The process has one
/// ([`registry`]); tests build their own, with fakes in it.
pub struct Registry {
    entries: Vec<Entry>,
    /// The network each connector is handed.
    net: Box<NetFor>,
}

impl Registry {
    /// The connectors this build has: the application's own, and every
    /// source whose `source-*` feature is on.
    pub fn built_in() -> Self {
        let mut entries: Vec<Entry> =
            native_infos().into_iter().map(|info| Entry { info, way: Way::Native }).collect();
        for (info, way) in sources() {
            match Entry::source(&info, way) {
                Ok(entry) => entries.push(entry),
                Err(why) => tracing::error!(%why, "a source this build carries is not offered"),
            }
        }
        Registry {
            entries,
            net: Box::new(|info| Arc::new(HostNet::new(&info.hosts, false)) as Arc<dyn Net>),
        }
    }

    /// A registry of exactly `entries`, every one handed `net`. Tests only.
    #[cfg(test)]
    pub fn for_tests(entries: Vec<Entry>, net: jatayu_sources::testing::FakeNet) -> Self {
        Registry { entries, net: Box::new(move |_| Arc::new(net.clone()) as Arc<dyn Net>) }
    }

    pub fn get(&self, id: &Connector) -> Option<&Entry> {
        self.entries.iter().find(|e| &e.info.id == id)
    }

    /// Every connector's description, in the registry's order.
    pub fn infos(&self) -> Vec<ConnectorInfo> {
        self.entries.iter().map(|e| e.info.clone()).collect()
    }

    /// Every entry, in the registry's order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// A fetched connector, by id.
    pub fn fetcher(&self, id: &Connector) -> Option<(&ConnectorInfo, Arc<dyn Fetch>)> {
        self.get(id).and_then(|e| match &e.way {
            Way::Fetch(f) => Some((&e.info, f.clone())),
            _ => None,
        })
    }

    /// An imported connector, by id.
    pub fn importer(&self, id: &Connector) -> Option<(&ConnectorInfo, Arc<dyn Import>)> {
        self.get(id).and_then(|e| match &e.way {
            Way::Import(i) => Some((&e.info, i.clone())),
            _ => None,
        })
    }

    /// The network a connector described by `info` may use: its hosts and
    /// nothing else.
    pub fn net(&self, info: &ConnectorInfo) -> Arc<dyn Net> {
        (self.net)(info)
    }

    /// Everything wrong with the registry, as sentences: two entries with one
    /// id, an info whose `way` is not what the entry does, a fetched one
    /// with no sign-in form, no hosts or no interval, an imported one with no
    /// import form, a source that declares nothing it writes. Empty when it
    /// is sound; `built_in`'s is, by test.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut seen = HashSet::new();
        for Entry { info, way } in &self.entries {
            let id = info.id.as_str();
            if !seen.insert(id.to_string()) {
                problems.push(format!("{id} is in the registry twice"));
            }
            let way_is = match way {
                Way::Native => ConnectorWay::Native,
                Way::Fetch(_) => ConnectorWay::Fetched,
                Way::Import(_) => ConnectorWay::Imported,
            };
            if info.way != way_is {
                problems.push(format!("{id} says it is {:?} but is {way_is:?}", info.way));
            }
            if info.name.trim().is_empty() || info.describe.trim().is_empty() {
                problems.push(format!("{id} has no name or description"));
            }
            if way_is != ConnectorWay::Native && info.writes.readings.is_empty() {
                problems.push(format!("{id} declares nothing it writes"));
            }
            match way_is {
                ConnectorWay::Fetched => {
                    if info.sign_in.as_ref().is_none_or(|f| f.fields.is_empty()) {
                        problems.push(format!("{id} is fetched but has no sign-in form"));
                    }
                    if info.hosts.is_empty() || info.every_minutes == 0 {
                        problems.push(format!("{id} is fetched but has no hosts or interval"));
                    }
                }
                ConnectorWay::Imported => {
                    if info.import.as_ref().is_none_or(|f| f.accept.is_empty() || f.max_bytes == 0)
                    {
                        problems.push(format!("{id} is imported but has no import form"));
                    }
                }
                ConnectorWay::Native => {
                    if !info.id.is_native() {
                        problems.push(format!("{id} is native but core does not know it"));
                    }
                }
            }
        }
        problems
    }
}

/// The sources this build carries, by `source-*` feature.
fn sources() -> Vec<(SourceInfo, Way)> {
    #[allow(unused_mut)]
    let mut sources: Vec<(SourceInfo, Way)> = Vec::new();
    #[cfg(feature = "source-libre")]
    {
        use jatayu_source_libre::{libreview, linkup};
        sources.push((linkup::info(), Way::Fetch(Arc::new(linkup::Libre::new()))));
        sources.push((libreview::info(), Way::Import(Arc::new(libreview::LibreView))));
    }
    sources
}

/// The process's registry: [`Registry::built_in`], made once.
pub fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(Registry::built_in)
}

/// The application's own ways in, described as any connector is, so the
/// interface draws every card from one list.
fn native_infos() -> Vec<ConnectorInfo> {
    let native = |id: Connector, name: &str, describe: &str, icon: &str| ConnectorInfo {
        id,
        name: name.into(),
        describe: describe.into(),
        icon: icon.into(),
        way: ConnectorWay::Native,
        every_minutes: 0,
        hosts: Vec::new(),
        quiet_words: String::new(),
        quiet_hint: String::new(),
        sign_in: None,
        import: None,
        writes: Default::default(),
    };
    vec![
        native(Connector::APPLE_EXPORT, "Apple Health export", "Apple Health export", "archive"),
        native(
            Connector::HEALTH_AUTO_EXPORT,
            "Health Auto Export",
            "Retired — use the Jatayu iPhone app; delete this source and its automations",
            "globe",
        ),
        native(Connector::MANUAL, "Typed in here", "Typed in here", "pencil"),
        native(
            Connector::APPLE_HEALTH,
            "Apple Health",
            "Apple Health (this app on an iPhone)",
            "smartphone",
        ),
        native(
            Connector::HEALTH_CONNECT,
            "Health Connect",
            "Health Connect (this app on Android)",
            "smartphone",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_sources::testing::conformance;

    #[test]
    fn the_built_in_registry_is_sound() {
        let registry = Registry::built_in();
        assert_eq!(registry.problems(), Vec::<String>::new());
        for native in [
            Connector::APPLE_EXPORT,
            Connector::HEALTH_AUTO_EXPORT,
            Connector::MANUAL,
            Connector::APPLE_HEALTH,
            Connector::HEALTH_CONNECT,
        ] {
            assert!(matches!(registry.get(&native).map(|e| &e.way), Some(Way::Native)));
        }
    }

    #[cfg(feature = "source-libre")]
    #[test]
    fn this_build_carries_freestyle_libre() {
        let registry = Registry::built_in();
        let libre = Connector::new(jatayu_source_libre::linkup::ID).unwrap();
        let libreview = Connector::new(jatayu_source_libre::libreview::ID).unwrap();
        assert!(registry.fetcher(&libre).is_some());
        assert!(registry.importer(&libreview).is_some());
        assert!(registry.fetcher(&libreview).is_none());
    }

    /// Every source this build carries passes the contract's conformance
    /// checks: the host runs them, whatever the source's own tests do.
    #[tokio::test]
    async fn every_source_this_build_carries_passes_conformance() {
        let mut problems = Vec::new();
        for (info, way) in sources() {
            problems.extend(conformance::description(&info));
            match way {
                Way::Fetch(f) => problems.extend(conformance::fetch(&*f, &info).await),
                Way::Import(i) => problems.extend(conformance::import(&*i, &info)),
                Way::Native => problems.push(format!("{} is a source but native", info.id)),
            }
        }
        assert_eq!(problems, Vec::<String>::new());
    }

    #[test]
    fn a_source_cannot_take_an_id_that_is_not_one_or_is_the_applications_own() {
        let mut info = jatayu_sources::SourceInfo {
            id: "appleExport".into(),
            name: "Mine".into(),
            describe: "Mine".into(),
            icon: "x".into(),
            way: jatayu_sources::SourceWay::Imported,
            every_minutes: 0,
            hosts: Vec::new(),
            writes: Default::default(),
            quiet_words: String::new(),
            quiet_hint: String::new(),
            sign_in: None,
            import: None,
        };
        let way = || Way::Native;
        assert!(Entry::source(&info, way()).is_err(), "the application's own");
        info.id = "has space".into();
        assert!(Entry::source(&info, way()).is_err());
        info.id = "mine".into();
        assert!(Entry::source(&info, way()).is_ok());
    }

    #[test]
    fn a_form_never_prints_a_value() {
        let form = Form::new(BTreeMap::from([
            ("email".to_string(), "sam@example.com".to_string()),
            ("password".to_string(), "hunter2".to_string()),
        ]));
        let shown = format!("{form:?}");
        assert!(shown.contains("password") && !shown.contains("hunter2"));
        assert!(!shown.contains("sam@example.com"));
        assert_eq!(form.get("password"), "hunter2");
        assert_eq!(form.get("nothing"), "");
    }

    #[cfg(feature = "source-libre")]
    #[test]
    fn a_form_is_checked_against_what_the_source_declares() {
        use jatayu_source_libre::{libreview, linkup};
        let info = ConnectorInfo::from_source(&linkup::info()).unwrap();
        let fields = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
        };
        let form =
            check_form(&info, fields(&[("email", "  sam@example.com "), ("password", " pw ")]))
                .unwrap();
        assert_eq!(form.get("email"), "sam@example.com", "an email is trimmed");
        assert_eq!(form.get("password"), " pw ", "a password is kept exactly");

        let refused = |pairs: &[(&str, &str)]| check_form(&info, fields(pairs)).unwrap_err();
        assert_eq!(refused(&[("email", "a@b.c")]).code, codes::INVALID, "a field missing");
        assert_eq!(refused(&[("email", " "), ("password", "pw")]).code, codes::INVALID);
        let long = "x".repeat(linkup::MAX_FIELD as usize + 1);
        let too_long = refused(&[("email", "a@b.c"), ("password", &long)]);
        assert!(!too_long.message.contains(&long), "the value is never repeated");
        let stray = refused(&[("email", "a@b.c"), ("password", "pw"), ("token", "x")]);
        assert!(stray.message.contains("token"));
        let import = ConnectorInfo::from_source(&libreview::info()).unwrap();
        assert!(check_form(&import, BTreeMap::new()).is_err(), "not signed in to");
    }

    #[test]
    fn errors_become_the_codes_the_interface_knows() {
        let code = |kind| CommandError::from(ConnectorError::new(kind, "x")).code;
        assert_eq!(code(ErrorKind::NeedsPerson), codes::INVALID);
        assert_eq!(code(ErrorKind::Refused), codes::INVALID);
        assert_eq!(code(ErrorKind::Limited { at_least: Duration::ZERO }), codes::RATE_LIMITED);
        assert_eq!(code(ErrorKind::Unreachable), codes::UNREACHABLE);
        assert_eq!(code(ErrorKind::Failed), codes::NETWORK);
        let wait = Duration::from_secs(600);
        assert_eq!(ConnectorError::new(ErrorKind::Unavailable { at_least: wait }, "").wait(), wait);
    }

    fn meter() -> ConnectorInfo {
        native_infos().remove(0)
    }

    #[tokio::test]
    async fn the_guard_answers_a_panic_or_a_hang_as_the_source_s_own_error() {
        let info = meter();
        let fine = guarded(&info, Duration::from_secs(5), || async { Ok::<_, ConnectorError>(7) });
        assert_eq!(fine.await, Ok(Ok(7)));
        let refused = guarded(&info, Duration::from_secs(5), || async {
            Err::<u8, _>(ConnectorError::refused("no"))
        });
        assert_eq!(refused.await, Ok(Err(ConnectorError::refused("no"))));

        let fell_over = guarded(&info, Duration::from_secs(5), || async {
            if info.id == Connector::APPLE_EXPORT {
                panic!("a source fell over");
            }
            Ok::<u8, ConnectorError>(0)
        });
        let Tripped(e) = fell_over.await.unwrap_err();
        assert_eq!(e.words, "Apple Health export stopped working. Jatayu will try again later.");
        // A panic in the call itself, before there is a future.
        let eager = guarded(
            &info,
            Duration::from_secs(5),
            || -> std::future::Ready<Result<u8, ConnectorError>> {
                panic!("fell over before answering")
            },
        );
        let Tripped(e) = eager.await.unwrap_err();
        assert_eq!(e.words, "Apple Health export stopped working. Jatayu will try again later.");

        let hangs = guarded(&info, Duration::from_millis(20), || async {
            std::future::pending::<Result<u8, ConnectorError>>().await
        });
        let Tripped(e) = hangs.await.unwrap_err();
        assert_eq!(e.words, "Apple Health export took too long to answer.");
    }

    struct Falls;

    impl Import for Falls {
        fn read(&self, content: &str, _zone: &TimeZone) -> Result<Batch, ConnectorError> {
            if content.is_empty() {
                panic!("a reader fell over");
            }
            Ok(Batch::default())
        }
    }

    #[tokio::test]
    async fn a_reader_that_panics_is_an_error_not_the_application_s() {
        let info = meter();
        let read = |content: &str| {
            read_guarded(&info, Arc::new(Falls), content.to_string(), TimeZone::UTC)
        };
        assert_eq!(read("x").await, Ok(Batch::default()));
        let e = read("").await.unwrap_err();
        assert_eq!(e.words, "Apple Health export could not read that file.");
    }
}
