//! FreeStyle Libre, fetched from LibreLinkUp: a [`Fetch`] connector.
//!
//! Abbott offers no API to the person wearing the sensor. What it offers is
//! LibreLinkUp: the Libre app shares its readings with "followers", and the
//! LibreLinkUp app reads them from Abbott's servers. This connects as such a
//! follower -- the person invites a LibreLinkUp account of their own from
//! the Libre app, then signs in to it here -- and the fetcher asks for the
//! last twelve hours of readings every five minutes while the vault is
//! unlocked. See `docs/plans/libre.md`.
//!
//! What a fetch reads is turned into readings by the pure reader in
//! `read`, which is tested on fixtures; this module only signs in
//! and fetches, through the [`Net`] it is handed, to the hosts [`info`] names
//! and nowhere else.
//!
//! # What may leave the vault, and to where
//!
//! The LibreLinkUp email and password go to a LibreLinkUp API host and
//! nowhere else: the hosts are constants keyed by the region LibreLinkUp's
//! own sign-in names, not a setting, and `Net` refuses any other. The session
//! token goes with every request after sign-in, to the same host. Nothing
//! here logs a request, an answer or a header.

mod api;

use self::api::{Client, Kind, LibreError, Session, valid_patient_id};
use crate::read;
use jatayu_sources::{
    Batch, BoxFuture, ConnectChoice, ConnectorError, Fetch, FieldKind, Form, FormField, Net,
    SignInForm, SignedIn, SourceInfo, SourceWay, Writes,
};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const ID: &str = "libre";

/// How often a Libre source is fetched.
pub const EVERY_MINUTES: u32 = 5;

/// Longest email or password taken. Abbott's own limits are far shorter.
pub const MAX_FIELD: u32 = 200;

/// Every host LibreLinkUp runs, by the regions its sign-in names: the
/// default, `api-<region>.libreview.io` for each region Abbott runs there,
/// and Russia's and China's own.
pub const HOSTS: [&str; 14] = [
    "api.libreview.io",
    "api-ae.libreview.io",
    "api-ap.libreview.io",
    "api-au.libreview.io",
    "api-ca.libreview.io",
    "api-de.libreview.io",
    "api-eu.libreview.io",
    "api-eu2.libreview.io",
    "api-fr.libreview.io",
    "api-jp.libreview.io",
    "api-la.libreview.io",
    "api-us.libreview.io",
    "api.libreview.ru",
    "api-cn.myfreestyle.cn",
];

/// What FreeStyle Libre says of itself.
pub fn info() -> SourceInfo {
    SourceInfo {
        id: ID.into(),
        name: "FreeStyle Libre".into(),
        describe: "FreeStyle Libre, through LibreLinkUp".into(),
        icon: "heart-pulse".into(),
        way: SourceWay::Fetched,
        every_minutes: EVERY_MINUTES,
        hosts: HOSTS.iter().map(|h| h.to_string()).collect(),
        writes: Writes { readings: vec![read::METRIC.into()] },
        quiet_words: "glucose".into(),
        quiet_hint: "LibreLinkUp has had no new readings to give. The sensor may have ended, \
                     the phone may be away from it, or sharing to LibreLinkUp may have been \
                     turned off in the Libre app."
            .into(),
        sign_in: Some(SignInForm {
            lead: "Sign in with the LibreLinkUp account that follows your sensor. Jatayu then \
                   fetches your glucose every five minutes."
                .into(),
            steps_title: "How to set up LibreLinkUp".into(),
            steps: vec![
                "In the Libre app on your phone, open **Connected Apps**, then **LibreLinkUp**, \
                 then **Add connection**, and invite an email address. Your own email works. \
                 Menu names vary with the app’s version."
                    .into(),
                "Install **LibreLinkUp** once, sign in with that email, and accept the \
                 invitation and Abbott’s terms."
                    .into(),
                "Come back here and enter the same email and password.".into(),
            ],
            fields: vec![
                FormField {
                    key: "email".into(),
                    label: "LibreLinkUp email".into(),
                    kind: FieldKind::Email,
                    max_len: MAX_FIELD,
                },
                FormField {
                    key: "password".into(),
                    label: "LibreLinkUp password".into(),
                    kind: FieldKind::Password,
                    max_len: MAX_FIELD,
                },
            ],
            choose: "This account follows more than one person. Whose glucose is this?".into(),
            note: "LibreLinkUp is Abbott’s service for followers; Jatayu signs in the way the \
                   LibreLinkUp app does. If Abbott changes it, fetching stops and this page says \
                   so."
            .into(),
        }),
        import: None,
    }
}

/// What a sign-in with nobody to follow says.
const NOT_FOLLOWING_ANYONE: &str = "This LibreLinkUp account doesn't follow anyone yet. In the \
     Libre app, add it under Connected Apps → LibreLinkUp, then accept the invitation in the \
     LibreLinkUp app.";

/// A session ending within this is not reused.
const SESSION_MARGIN: SignedDuration = SignedDuration::from_mins(5);

/// What Libre keeps, sealed by the host beside the source: the sign-in, the
/// person followed and the session the last request left. Its `Debug` is
/// written by hand so the email, password and token never reach a log.
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    /// The LibreLinkUp account's email.
    email: String,
    password: String,
    /// The region LibreLinkUp's sign-in sent the account to; empty for the
    /// default host. Re-checked against the region table before any use.
    #[serde(default)]
    region: String,
    /// The person followed: LibreLinkUp's `patientId`.
    #[serde(default)]
    patient_id: String,
    /// The session the last sign-in gave, reused until it nearly ends.
    #[serde(default)]
    token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token_expires: Option<Timestamp>,
    /// What every request after sign-in carries as `Account-Id`.
    #[serde(default)]
    account_id: String,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("email", &"[redacted]")
            .field("password", &"[redacted]")
            .field("region", &self.region)
            .field("patient_id", &self.patient_id)
            .field("token", &if self.token.is_empty() { "none" } else { "[redacted]" })
            .field("token_expires", &self.token_expires)
            .finish()
    }
}

impl State {
    fn of(value: &Value) -> Option<State> {
        serde_json::from_value(value.clone()).ok()
    }

    fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// The session held, when it is still good for [`SESSION_MARGIN`].
    fn usable_session(&self, now: Timestamp) -> Option<Session> {
        let expires = self.token_expires?;
        let margin = now.checked_add(SESSION_MARGIN).unwrap_or(Timestamp::MAX);
        if self.token.is_empty() || self.account_id.is_empty() || expires <= margin {
            return None;
        }
        Some(Session {
            token: self.token.clone(),
            expires,
            account_id: self.account_id.clone(),
            region: self.region.clone(),
        })
    }

    /// Take a new session in.
    fn adopt(&mut self, session: &Session) {
        self.token = session.token.clone();
        self.token_expires = Some(session.expires);
        self.account_id = session.account_id.clone();
        self.region = session.region.clone();
    }
}

/// The graph's body: with the session held, or a new one from signing in,
/// and signing in once more on a 401. `state` takes every session obtained,
/// so the caller can keep it whatever the answer was.
async fn graph_body(
    client: &Client<'_>,
    state: &mut State,
    now: Timestamp,
) -> Result<Value, LibreError> {
    if !valid_patient_id(&state.patient_id) {
        return Err(LibreError::not_following("This connection has no valid person to follow."));
    }
    let mut session = match state.usable_session(now) {
        Some(session) => session,
        None => {
            let session = client.login(&state.email, &state.password, &state.region).await?;
            state.adopt(&session);
            session
        }
    };
    match client.graph(&session, &state.patient_id).await {
        Err(e) if e.kind == Kind::SessionEnded => {
            session = client.login(&state.email, &state.password, &state.region).await?;
            state.adopt(&session);
            client.graph(&session, &state.patient_id).await
        }
        other => other,
    }
}

/// Who to follow: the one asked for, else (signing in again) the one already
/// followed if still followed, else the only one there is, else nobody yet.
fn choose(
    wanted: Option<&str>,
    previous: Option<&State>,
    people: &[ConnectChoice],
) -> Result<Option<ConnectChoice>, ConnectorError> {
    if let Some(wanted) = wanted {
        return match people.iter().find(|p| p.id == wanted) {
            Some(p) => Ok(Some(p.clone())),
            None => Err(ConnectorError::refused(
                "That person is not followed by this LibreLinkUp account.",
            )),
        };
    }
    if let Some(found) = previous.and_then(|s| people.iter().find(|p| p.id == s.patient_id)) {
        return Ok(Some(found.clone()));
    }
    Ok(match people {
        [only] => Some(only.clone()),
        _ => None,
    })
}

/// See the module's doc. Not `Debug`: what it sends is secret.
pub struct Libre;

impl Libre {
    pub fn new() -> Self {
        Libre
    }
}

impl Default for Libre {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetch for Libre {
    fn sign_in<'a>(
        &'a self,
        net: &'a dyn Net,
        form: &'a Form,
        choice: Option<&'a str>,
        previous: Option<&'a Value>,
    ) -> BoxFuture<'a, Result<SignedIn, ConnectorError>> {
        Box::pin(async move {
            let (email, password) = (form.get("email"), form.get("password"));
            let client = Client::new(net);
            // From the default host: the sign-in's own redirect finds the region.
            let session = client.login(email, password, "").await?;
            let connections = client.connections(&session).await?;
            let people = read::patients(&connections);
            if people.is_empty() {
                return Err(ConnectorError::refused(NOT_FOLLOWING_ANYONE));
            }
            let previous = previous.and_then(State::of);
            let Some(chosen) = choose(choice, previous.as_ref(), &people)? else {
                return Ok(SignedIn::Choose(people));
            };
            let mut state = State {
                email: email.to_string(),
                password: password.to_string(),
                patient_id: chosen.id.clone(),
                ..State::default()
            };
            state.adopt(&session);
            Ok(SignedIn::Done { state: state.to_value(), name: chosen.label })
        })
    }

    fn fetch<'a>(
        &'a self,
        net: &'a dyn Net,
        state: &'a mut Value,
        now: Timestamp,
    ) -> BoxFuture<'a, Result<Batch, ConnectorError>> {
        Box::pin(async move {
            let Some(mut held) = State::of(state).filter(|s| valid_patient_id(&s.patient_id))
            else {
                return Err(ConnectorError::needs_person(
                    "This connection needs you to sign in again.",
                ));
            };
            let before = held.clone();
            let body = graph_body(&Client::new(net), &mut held, now).await;
            if held != before {
                // A session that works is worth keeping whatever came after it.
                *state = held.to_value();
            }
            Ok(read::graph(&body?))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::api::fake::{TOKEN, login_ok};
    use super::api::region;
    use super::*;
    use jatayu_sources::testing::{Answer, FakeNet, Seen, conformance, fails, json, status};
    use jatayu_sources::{ErrorKind, NetErrorKind};
    use serde_json::json;
    use std::collections::BTreeMap;

    const FAR: i64 = 4_000_000_000;
    const NOW: i64 = 1_700_000_000;
    const PATIENT: &str = "aaaa-1111";
    const PASSWORD: &str = "pw-never-in-errors";

    fn ts(seconds: i64) -> Timestamp {
        Timestamp::from_second(seconds).unwrap()
    }

    fn form() -> Form {
        Form::new(BTreeMap::from([
            ("email".to_string(), "a@b.example".to_string()),
            ("password".to_string(), PASSWORD.to_string()),
        ]))
    }

    fn serve(script: impl Fn(&Seen, usize) -> Answer + Send + Sync + 'static) -> FakeNet {
        FakeNet::serve(&HOSTS, script)
    }

    fn held(patient: &str) -> State {
        State {
            email: "a@b.example".into(),
            password: PASSWORD.into(),
            patient_id: patient.into(),
            ..State::default()
        }
    }

    fn connection(id: &str, first: &str, last: &str) -> Value {
        json!({ "patientId": id, "firstName": first, "lastName": last })
    }

    fn connections(people: Vec<Value>) -> Answer {
        json(json!({ "status": 0, "data": people }))
    }

    fn graph_answer() -> Value {
        let item = |utc: &str, local: &str, value: u32| json!({ "FactoryTimestamp": utc, "Timestamp": local, "ValueInMgPerDl": value });
        json!({ "status": 0, "data": {
            "connection": {
                "patientId": PATIENT,
                "glucoseMeasurement": item("12/14/2026 6:20:31 PM", "12/14/2026 10:20:31 AM", 118),
            },
            "activeSensors": [],
            "graphData": [
                item("12/14/2026 6:05:12 PM", "12/14/2026 10:05:12 AM", 110),
                item("12/14/2026 6:10:12 PM", "12/14/2026 10:10:12 AM", 112),
                item("12/14/2026 6:15:12 PM", "12/14/2026 10:15:12 AM", 115),
            ],
        }})
    }

    /// Sign-in, one followed person, and the graph.
    fn serving_one() -> FakeNet {
        serve(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            "/llu/connections" => connections(vec![connection(PATIENT, "Ada", "Lovelace")]),
            _ => json(graph_answer()),
        })
    }

    fn done(signed: SignedIn) -> (Value, String) {
        match signed {
            SignedIn::Done { state, name } => (state, name),
            other => panic!("expected Done, got {other:?}"),
        }
    }

    // ── what the sealed state is ───────────────────────────────────────────

    #[test]
    fn the_state_in_debug_hides_the_email_password_and_token() {
        let mut state = held("p-1");
        state.token = "sekret-token".into();
        let shown = format!("{state:?}");
        for secret in ["a@b.example", PASSWORD, "sekret"] {
            assert!(!shown.contains(secret), "{secret}");
        }
    }

    #[test]
    fn the_state_round_trips_through_the_value_the_host_seals() {
        let mut state = held("p-1");
        state.token = "t".into();
        state.account_id = "h".into();
        state.region = "eu".into();
        state.token_expires = Some(ts(FAR));
        let value = state.to_value();
        assert_eq!(value["patientId"], "p-1");
        assert_eq!(State::of(&value), Some(state));
        assert_eq!(State::of(&json!({ "nonsense": 1 })), None);
    }

    #[test]
    fn a_session_is_reused_until_five_minutes_before_it_ends() {
        let now = ts(4_000_000);
        let mut state = State {
            token: "t".into(),
            account_id: "h".into(),
            region: "eu".into(),
            token_expires: Some(ts(4_000_000 + 301)),
            ..State::default()
        };
        assert_eq!(state.usable_session(now).unwrap().region, "eu");
        state.token_expires = Some(ts(4_000_000 + 300));
        assert!(state.usable_session(now).is_none());
        state.token_expires = None;
        assert!(state.usable_session(now).is_none());
        state.token_expires = Some(ts(5_000_000));
        state.token.clear();
        assert!(state.usable_session(now).is_none());
    }

    #[test]
    fn who_to_follow_is_the_one_asked_for_else_the_one_before_else_the_only_one() {
        let ada = ConnectChoice { id: "a".into(), label: "Ada".into() };
        let bob = ConnectChoice { id: "b".into(), label: "Bob".into() };
        let both = [ada.clone(), bob.clone()];
        assert_eq!(choose(Some("b"), None, &both).unwrap(), Some(bob.clone()));
        let refused = choose(Some("zed"), None, &both).unwrap_err();
        assert_eq!(refused.kind, ErrorKind::Refused);
        assert_eq!(refused.words, "That person is not followed by this LibreLinkUp account.");
        // The one asked for beats the one before.
        assert_eq!(choose(Some("a"), Some(&held("b")), &both).unwrap(), Some(ada.clone()));
        assert_eq!(choose(None, Some(&held("b")), &both).unwrap(), Some(bob));
        assert_eq!(choose(None, Some(&held("gone")), &both).unwrap(), None, "no longer followed");
        assert_eq!(choose(None, None, &both).unwrap(), None);
        assert_eq!(
            choose(None, Some(&held("gone")), std::slice::from_ref(&ada)).unwrap(),
            Some(ada.clone())
        );
    }

    #[test]
    fn what_a_production_base_may_reach_is_exactly_what_the_connector_declares() {
        let info = info();
        let net = FakeNet::serve(&info.hosts, |_, _| status(500, Value::Null));
        let regions =
            ["", "ae", "ap", "au", "ca", "de", "eu", "eu2", "fr", "jp", "la", "us", "ru", "cn"];
        let mut hosts = std::collections::BTreeSet::new();
        for r in regions {
            let url = format!("{}/llu/auth/login", api::production_base(r));
            assert!(net.allows(&url), "{url}");
            hosts.insert(
                url.trim_start_matches("https://").trim_end_matches("/llu/auth/login").to_string(),
            );
        }
        let declared: std::collections::BTreeSet<String> =
            HOSTS.iter().map(|h| h.to_string()).collect();
        assert_eq!(hosts, declared, "HOSTS has nothing else");
        assert_eq!(info.hosts.len(), HOSTS.len());
        assert!(region("us").is_some() && region("evil").is_none());
    }

    // ── signing in ─────────────────────────────────────────────────────────

    #[tokio::test]
    async fn signing_in_to_one_person_is_done_with_the_session_and_their_name() {
        let fake = serving_one();
        let signed = Libre::new().sign_in(&fake, &form(), None, None).await.unwrap();
        let (state, name) = done(signed);
        assert_eq!(name, "Ada Lovelace");
        let held = State::of(&state).unwrap();
        assert_eq!(held.patient_id, PATIENT);
        assert_eq!(held.email, "a@b.example");
        assert_eq!(held.password, PASSWORD);
        assert_eq!(held.token, TOKEN);
        assert_eq!(held.token_expires, Some(ts(FAR)));
        assert_eq!(held.account_id.len(), 64);
        assert_eq!(held.region, "");
        assert_eq!(fake.hits("/llu/auth/login"), 1);
        assert_eq!(fake.hits("/llu/connections"), 1);
    }

    #[tokio::test]
    async fn two_people_followed_is_a_choice_and_nothing_is_stored() {
        let fake = serve(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ => connections(vec![
                connection("p-1", "Ada", "Lovelace"),
                connection("p-2", "Bob", "Byron"),
            ]),
        });
        let signed = Libre::new().sign_in(&fake, &form(), None, None).await.unwrap();
        let SignedIn::Choose(people) = signed else { panic!("expected a choice") };
        let ids: Vec<&str> = people.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["p-1", "p-2"]);
        // And with the choice, the same form comes back Done for that person.
        let signed = Libre::new().sign_in(&fake, &form(), Some("p-2"), None).await.unwrap();
        let (state, name) = done(signed);
        assert_eq!(name, "Bob Byron");
        assert_eq!(State::of(&state).unwrap().patient_id, "p-2");
    }

    #[tokio::test]
    async fn following_nobody_is_refused_in_the_words() {
        let fake = serve(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ => connections(vec![]),
        });
        let e = Libre::new().sign_in(&fake, &form(), None, None).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Refused);
        assert_eq!(e.words, NOT_FOLLOWING_ANYONE);
    }

    #[tokio::test]
    async fn a_refused_password_needs_the_person_and_never_appears_in_the_words() {
        let fake = serve(|_, _| json(json!({ "status": 2 })));
        let e = Libre::new().sign_in(&fake, &form(), None, None).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::NeedsPerson);
        assert!(!e.words.contains(PASSWORD) && !format!("{e:?}").contains(PASSWORD));
        assert_eq!(fake.seen().len(), 1);
    }

    #[tokio::test]
    async fn a_choice_that_is_not_followed_is_refused() {
        let fake = serving_one();
        let e = Libre::new().sign_in(&fake, &form(), Some("someone-else"), None).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Refused);
        assert_eq!(e.words, "That person is not followed by this LibreLinkUp account.");
    }

    #[tokio::test]
    async fn signing_in_again_keeps_the_person_followed_before() {
        let fake = serve(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ => connections(vec![
                connection("p-1", "Ada", "Lovelace"),
                connection("p-2", "Bob", "Byron"),
            ]),
        });
        let previous = held("p-2").to_value();
        let signed = Libre::new().sign_in(&fake, &form(), None, Some(&previous)).await.unwrap();
        let (state, name) = done(signed);
        assert_eq!(name, "Bob Byron");
        assert_eq!(State::of(&state).unwrap().patient_id, "p-2");
        // A person no longer followed is asked about again.
        let previous = held("gone").to_value();
        let signed = Libre::new().sign_in(&fake, &form(), None, Some(&previous)).await.unwrap();
        assert!(matches!(signed, SignedIn::Choose(_)));
    }

    // ── fetching ───────────────────────────────────────────────────────────

    async fn signed_state(fake: &FakeNet) -> Value {
        done(Libre::new().sign_in(fake, &form(), None, None).await.unwrap()).0
    }

    #[tokio::test]
    async fn fetching_twice_signs_in_once_and_reads_the_readings() {
        let fake = serving_one();
        let libre = Libre::new();
        let mut state = signed_state(&fake).await;
        assert_eq!(fake.hits("/llu/auth/login"), 1, "the sign-in");
        for _ in 0..2 {
            let batch = libre.fetch(&fake, &mut state, ts(NOW)).await.unwrap();
            assert_eq!(batch.readings.len(), 4);
        }
        assert_eq!(fake.hits("/llu/auth/login"), 1, "the session was reused");
        assert_eq!(fake.hits(&format!("/llu/connections/{PATIENT}/graph")), 2);
        let sent = fake.seen().into_iter().find(|s| s.path.ends_with("/graph")).unwrap();
        assert_eq!(sent.header("authorization"), Some(format!("Bearer {TOKEN}")));
    }

    #[tokio::test]
    async fn an_expired_session_signs_in_again_and_the_new_token_is_kept() {
        let fake = serve(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ => json(graph_answer()),
        });
        let mut stale = held(PATIENT);
        stale.token = "old-token".into();
        stale.account_id = "old-hash".into();
        stale.token_expires = Some(ts(NOW + 60));
        let mut state = stale.to_value();
        let batch = Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap();
        assert_eq!(batch.readings.len(), 4);
        assert_eq!(fake.hits("/llu/auth/login"), 1);
        let kept = State::of(&state).unwrap();
        assert_eq!(kept.token, TOKEN);
        assert_eq!(kept.token_expires, Some(ts(FAR)));
        assert_eq!(kept.password, PASSWORD, "the rest is kept");
    }

    #[tokio::test]
    async fn a_session_that_works_is_not_rewritten() {
        let fake = serve(|_, _| json(graph_answer()));
        let mut good = held(PATIENT);
        good.token = "stored-token".into();
        good.account_id = "stored-hash".into();
        good.token_expires = Some(ts(FAR));
        let mut state = good.to_value();
        let before = state.clone();
        Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap();
        assert_eq!(state, before);
        assert_eq!(fake.hits("/llu/auth/login"), 0);
        let hit = &fake.seen()[0];
        assert_eq!(hit.header("authorization").as_deref(), Some("Bearer stored-token"));
        assert_eq!(hit.path, format!("/llu/connections/{PATIENT}/graph"));
    }

    #[tokio::test]
    async fn a_401_on_the_graph_signs_in_once_more_and_asks_once_more() {
        let fake = serve(|req, n| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ if n == 0 => status(401, json!({ "status": 401 })),
            _ => json(graph_answer()),
        });
        let mut old = held(PATIENT);
        old.token = "old".into();
        old.account_id = "old-hash".into();
        old.token_expires = Some(ts(FAR));
        let mut state = old.to_value();
        let batch = Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap();
        assert_eq!(batch.readings.len(), 4);
        assert_eq!(fake.hits("/llu/auth/login"), 1, "one sign-in more");
        assert_eq!(fake.hits(&format!("/llu/connections/{PATIENT}/graph")), 2, "one retry");
        assert_eq!(State::of(&state).unwrap().token, TOKEN, "the new session replaced the old");
    }

    #[tokio::test]
    async fn a_second_401_is_not_retried_again_and_the_session_found_is_still_kept() {
        let fake = serve(|req, _| match req.path.as_str() {
            "/llu/auth/login" => login_ok(FAR),
            _ => status(401, json!({})),
        });
        let mut state = held(PATIENT).to_value();
        let e = Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Failed, "a session that ended is not the person's doing");
        assert_eq!(fake.hits("/llu/auth/login"), 2);
        assert_eq!(fake.hits(&format!("/llu/connections/{PATIENT}/graph")), 2);
        assert_eq!(State::of(&state).unwrap().token, TOKEN, "written back before the error");
    }

    #[tokio::test]
    async fn a_refused_password_on_a_fetch_needs_the_person_and_asks_once() {
        let fake = serve(|_, _| json(json!({ "status": 2 })));
        let mut state = held(PATIENT).to_value();
        let e = Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap_err();
        assert!(e.needs_person_now());
        assert_eq!(fake.seen().len(), 1);
    }

    #[tokio::test]
    async fn a_state_that_cannot_be_read_or_has_no_valid_person_needs_the_person() {
        let fake = serve(|_, _| login_ok(FAR));
        for bad in [
            json!({ "nonsense": true }),
            json!(null),
            held("").to_value(),
            held("../../admin").to_value(),
        ] {
            let mut state = bad.clone();
            let e = Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap_err();
            assert_eq!(e.kind, ErrorKind::NeedsPerson, "{bad}");
            assert_eq!(e.words, "This connection needs you to sign in again.");
            assert_eq!(state, bad);
        }
        assert!(fake.seen().is_empty());
    }

    #[tokio::test]
    async fn a_stored_region_not_in_the_table_never_reaches_a_request() {
        let fake = serve(|_, _| login_ok(FAR));
        let mut state = held(PATIENT);
        state.region = "evil.example/".into();
        state.token = "t".into();
        state.account_id = "h".into();
        state.token_expires = Some(ts(FAR));
        let mut value = state.to_value();
        let e = Libre::new().fetch(&fake, &mut value, ts(NOW)).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Failed);
        assert!(fake.seen().is_empty(), "nothing was sent");
    }

    #[tokio::test]
    async fn a_net_that_lets_nothing_out_never_lets_a_fetch_leave() {
        // No hosts declared: refused before anything is sent.
        let fake = FakeNet::refusing();
        let mut state = held(PATIENT).to_value();
        let e = Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Failed);
        assert!(!e.words.contains(PASSWORD) && !e.words.contains("libreview"));
        assert!(fake.seen().is_empty(), "nothing reached a script");
        assert!(!fake.refused().is_empty(), "the attempt was refused");
    }

    #[tokio::test]
    async fn an_unreachable_service_is_unreachable_and_says_nothing_of_the_address() {
        let fake = serve(|_, _| fails(NetErrorKind::Unreachable));
        let e = Libre::new().sign_in(&fake, &form(), None, None).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Unreachable);
        assert!(!e.words.contains("libreview") && !e.words.contains(PASSWORD));
    }

    // ── what the host checks of every source ──────────────────────────────

    #[test]
    fn the_description_is_one_the_host_can_run() {
        assert_eq!(conformance::description(&info()), Vec::<String>::new());
    }

    #[tokio::test]
    async fn it_keeps_the_fetch_rules_every_source_keeps() {
        let problems = conformance::fetch(&Libre::new(), &info()).await;
        assert_eq!(problems, Vec::<String>::new());
    }

    #[tokio::test]
    async fn what_it_fetches_is_what_it_declared() {
        let fake = serving_one();
        let mut state = signed_state(&fake).await;
        let batch = Libre::new().fetch(&fake, &mut state, ts(NOW)).await.unwrap();
        assert_eq!(batch.readings.len(), 4);
        assert_eq!(conformance::writes_only_declared(&info(), &batch), Vec::<String>::new());
    }
}
