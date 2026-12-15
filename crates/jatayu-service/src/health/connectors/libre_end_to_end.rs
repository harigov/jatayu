//! FreeStyle Libre, the real source, through the shared fetcher into a real
//! vault, against LibreLinkUp played in memory: what a person sees when they
//! connect, sync, choose whom to follow and sign in again.

use super::fetcher::{self, Connect};
use super::{Entry, Form, Registry, Way};
use crate::error::{CommandResult, codes};
use crate::service::Service;
use jatayu_core::Vault;
use jatayu_core::health::{Connector, HealthConnect, HealthIngestReport, HealthSource};
use jatayu_core::id::HealthSourceId;
use jatayu_source_libre::linkup::{self, Libre};
use jatayu_sources::testing::{Answer, FakeNet, Seen, json, status};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

const FAR: i64 = 4_000_000_000;
const PATIENT: &str = "aaaa-1111";
const GRAPH: &str = "/llu/connections/aaaa-1111/graph";
const PASSWORD: &str = "pw-never-in-errors";
const TOKEN: &str = "token-0123456789abcdef";

fn login_ok() -> Answer {
    json(json!({
        "status": 0,
        "data": {
            "user": { "id": "11111111-2222-3333-4444-555555555555" },
            "authTicket": { "token": TOKEN, "expires": FAR, "duration": 15552000 }
        }
    }))
}

fn connections(people: &[(&str, &str, &str)]) -> Answer {
    let people: Vec<Value> = people
        .iter()
        .map(|(id, first, last)| json!({ "patientId": id, "firstName": first, "lastName": last }))
        .collect();
    json(json!({ "status": 0, "data": people }))
}

/// Three graph points and the live reading, each its own minute.
fn graph() -> Answer {
    let item = |utc: &str, local: &str, value: u32| json!({ "FactoryTimestamp": utc, "Timestamp": local, "ValueInMgPerDl": value });
    json(json!({ "status": 0, "data": {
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
    }}))
}

/// LibreLinkUp following `people`, on the hosts Libre declares.
fn librelinkup(people: &'static [(&'static str, &'static str, &'static str)]) -> FakeNet {
    FakeNet::serve(&linkup::HOSTS, move |req: &Seen, _| match req.path.as_str() {
        "/llu/auth/login" => login_ok(),
        "/llu/connections" => connections(people),
        _ => graph(),
    })
}

const ADA: &[(&str, &str, &str)] = &[(PATIENT, "Ada", "Lovelace")];

fn registry(net: &FakeNet) -> Registry {
    let entry = Entry::source(&linkup::info(), Way::Fetch(Arc::new(Libre::new()))).unwrap();
    Registry::for_tests(vec![entry], net.clone())
}

fn connecting(source_id: Option<HealthSourceId>, choice: Option<&str>) -> Connect {
    Connect {
        connector: Connector::new(linkup::ID).unwrap(),
        form: Form::new(BTreeMap::from([
            ("email".to_string(), "ada@example.com".to_string()),
            ("password".to_string(), PASSWORD.to_string()),
        ])),
        choice: choice.map(str::to_string),
        source_id,
        name: String::new(),
    }
}

async fn connect(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    net: &FakeNet,
    args: Connect,
) -> CommandResult<HealthConnect> {
    fetcher::connect(svc, vault.clone(), &registry(net), args).await
}

async fn sync(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    net: &FakeNet,
    id: HealthSourceId,
) -> CommandResult<HealthIngestReport> {
    fetcher::sync_now(svc, vault.clone(), &registry(net), id).await
}

#[tokio::test]
async fn connecting_files_the_readings_names_the_source_and_seals_the_state() {
    let (svc, vault, _dir) = crate::money::plaid::fake::test_vault();
    let net = librelinkup(ADA);
    let answer = connect(&svc, &vault, &net, connecting(None, None)).await.unwrap();
    assert!(answer.choices.is_empty());
    let source = answer.source.expect("connected");
    assert_eq!(source.name, "Ada Lovelace", "named for the person followed");
    assert_eq!(source.connector.as_str(), linkup::ID);
    assert!(source.fetched && source.arrives_unasked());
    assert_eq!(source.status.samples_total, 4);
    assert_eq!(source.status.devices, vec![jatayu_source_libre::DEVICE.to_string()]);
    assert!(source.status.last_error.is_empty());

    let sealed = vault.connector_state(source.id).unwrap();
    assert_eq!(sealed["patientId"], PATIENT);
    assert_eq!(sealed["token"], TOKEN);

    // Fetched again: the same hours are duplicates, and the session is
    // reused rather than signing in again.
    let report = sync(&svc, &vault, &net, source.id).await.unwrap();
    assert_eq!((report.samples_added, report.samples_duplicate), (0, 4));
    assert_eq!(net.hits("/llu/auth/login"), 1);
    assert_eq!(net.hits(GRAPH), 2);
    assert!(net.refused().is_empty(), "nothing went anywhere undeclared");

    let day = jiff::civil::date(2026, 12, 14);
    let glucose = vault.health_glucose(day, day, "America/Los_Angeles").unwrap();
    assert_eq!(glucose.readings, 4);
}

#[tokio::test]
async fn several_people_followed_is_a_choice_and_nothing_is_stored_until_one_is_chosen() {
    let (svc, vault, _dir) = crate::money::plaid::fake::test_vault();
    let net = librelinkup(&[(PATIENT, "Ada", "Lovelace"), ("bbbb-2222", "Alan", "Turing")]);
    let answer = connect(&svc, &vault, &net, connecting(None, None)).await.unwrap();
    assert!(answer.source.is_none());
    assert_eq!(answer.choices.len(), 2);
    assert!(vault.health_sources().unwrap().is_empty());

    let chosen = connect(&svc, &vault, &net, connecting(None, Some(PATIENT))).await.unwrap();
    assert_eq!(chosen.source.unwrap().name, "Ada Lovelace");
    let nobody = connect(&svc, &vault, &net, connecting(None, Some("cccc-3333"))).await;
    assert_eq!(nobody.unwrap_err().code, codes::INVALID);
    assert_eq!(vault.health_sources().unwrap().len(), 1);
}

#[tokio::test]
async fn an_account_following_nobody_is_told_how_to_be_invited() {
    let (svc, vault, _dir) = crate::money::plaid::fake::test_vault();
    let net = librelinkup(&[]);
    let e = connect(&svc, &vault, &net, connecting(None, None)).await.unwrap_err();
    assert_eq!(e.code, codes::INVALID);
    assert!(e.message.contains("Connected Apps"), "{}", e.message);
    assert!(vault.health_sources().unwrap().is_empty());
}

#[tokio::test]
async fn a_refused_password_waits_for_the_person_and_signing_in_again_clears_it() {
    let (svc, vault, _dir) = crate::money::plaid::fake::test_vault();
    let net = librelinkup(ADA);
    let source = connect(&svc, &vault, &net, connecting(None, None)).await.unwrap().source.unwrap();

    // The session ends and the password has been changed since.
    let refusing = FakeNet::serve(&linkup::HOSTS, |req: &Seen, _| match req.path.as_str() {
        "/llu/auth/login" => json(json!({ "status": 2 })),
        _ => status(401, json!({})),
    });
    let e = sync(&svc, &vault, &refusing, source.id).await.unwrap_err();
    assert_eq!(e.code, codes::INVALID);
    assert!(!e.message.contains(PASSWORD));
    let held = vault.health_source(source.id).unwrap();
    assert!(held.status.needs_sign_in);
    assert!(!held.status.last_error.is_empty() && !held.status.last_error.contains(PASSWORD));

    // "Sync now" does not ask again with it.
    let again = sync(&svc, &vault, &refusing, source.id).await;
    assert_eq!(again.unwrap_err().code, codes::INVALID);
    assert_eq!(refusing.hits("/llu/auth/login"), 1, "the refused password was used once");

    // Signing in again with one that works clears it and fetches.
    let answer = connect(&svc, &vault, &net, connecting(Some(source.id), None)).await.unwrap();
    let held = answer.source.unwrap();
    assert_eq!(held.id, source.id, "the same source, not a new one");
    assert!(!held.status.needs_sign_in && held.status.last_error.is_empty());
    assert_eq!(vault.health_sources().unwrap().len(), 1);
}

#[tokio::test]
async fn only_a_fetched_source_of_this_connector_signs_in_again_or_syncs() {
    let (svc, vault, _dir) = crate::money::plaid::fake::test_vault();
    let net = librelinkup(ADA);
    let now = Timestamp::now();
    let other = vault
        .save_health_source(&HealthSource {
            id: HealthSourceId::new(),
            connector: Connector::HEALTH_AUTO_EXPORT,
            name: "iPhone".into(),
            paused: false,
            status: Default::default(),
            token_id: String::new(),
            fetched: false,
            created_at: now,
            updated_at: now,
        })
        .unwrap();
    assert_eq!(sync(&svc, &vault, &net, other.id).await.unwrap_err().code, codes::INVALID);
    let e = connect(&svc, &vault, &net, connecting(Some(other.id), None)).await.unwrap_err();
    assert_eq!(e.code, codes::INVALID);
    assert!(net.seen().is_empty(), "nothing was asked of LibreLinkUp");
}
