//! The contract a Jatayu source is written to.
//!
//! A source brings data in from somewhere else: a service it fetches from on
//! a timer, or a file the person chooses. It is a crate of its own that
//! depends on this one and on nothing of the application's, and everything
//! that crosses between it and the host is here:
//!
//! - [`SourceInfo`], what it says of itself, as data: its forms, the hosts
//!   it may reach, what it [`Writes`].
//! - [`Fetch`] or [`Import`], what it does.
//! - [`Net`], the only way it reaches anything; the host's goes only to the
//!   hosts it declared.
//! - [`Batch`], what it sends in, checked against what it declared.
//! - [`ConnectorError`], what went wrong, in kinds the host acts on.
//!
//! Every type that crosses is plain data that serialises, so the same
//! contract can later be the boundary of a plugin loaded at run time. Until
//! then it is **unstable**: in-tree only, at [`CONTRACT_VERSION`] 0. A change
//! to any of it shows up in `contract.json` and has to be accepted on
//! purpose (`UPDATE_CONTRACT=1 cargo test -p jatayu-sources`).
//!
//! What the host guarantees about every source, and checks:
//!
//! 1. It reaches nothing but [`Net`]: its crate depends only on this one and
//!    a short list of plain libraries, forbids `unsafe`, and does not touch
//!    the file system, sockets, processes or the environment.
//! 2. It writes only what it declared.
//! 3. A panic or a hang in it is an error on that source alone.
//! 4. It is handed only its own sealed state and what was typed into its
//!    own form.
//! 5. It passes [`testing::conformance`].
//!
//! See `docs/plans/health-connectors.md`.

mod batch;
mod describe;
mod net;
mod source;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use batch::{Batch, Reading};
pub use describe::{
    ConnectChoice, FieldKind, FormField, ImportForm, MAX_ID, SignInForm, SourceInfo, SourceWay,
    Writes,
};
pub use net::{
    MAX_ANSWER_BYTES, Method, Net, NetError, NetErrorKind, NetRequest, NetResponse, REFUSED_HEADERS,
};
pub use source::{BoxFuture, ConnectorError, ErrorKind, Fetch, Form, Import, SignedIn};

/// The contract's version. 0 while it is in-tree only and may change in any
/// commit; it becomes 1 when something outside this repository is built
/// against it.
pub const CONTRACT_VERSION: u32 = 0;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Every type that crosses the boundary, as a JSON Schema, with the
    /// version: what `contract.json` holds.
    fn contract() -> Value {
        let schema = |s: schemars::Schema| serde_json::to_value(s).unwrap();
        json!({
            "version": CONTRACT_VERSION,
            "types": {
                "SourceInfo": schema(schemars::schema_for!(SourceInfo)),
                "Batch": schema(schemars::schema_for!(Batch)),
                "Form": schema(schemars::schema_for!(Form)),
                "SignedIn": schema(schemars::schema_for!(SignedIn)),
                "ConnectorError": schema(schemars::schema_for!(ConnectorError)),
                "NetRequest": schema(schemars::schema_for!(NetRequest)),
                "NetResponse": schema(schemars::schema_for!(NetResponse)),
                "NetError": schema(schemars::schema_for!(NetError)),
            },
            "calls": {
                "Fetch.sign_in": "(net, form: Form, choice: string?, previous: state?) -> SignedIn | ConnectorError",
                "Fetch.fetch": "(net, state: &mut any, now: Timestamp) -> Batch | ConnectorError",
                "Import.read": "(content: string, zone: TimeZone) -> Batch | ConnectorError",
                "Net.send": "(NetRequest) -> NetResponse | NetError",
            },
        })
    }

    #[test]
    fn the_contract_changes_only_on_purpose() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("contract.json");
        let current = serde_json::to_string_pretty(&contract()).unwrap() + "\n";
        if std::env::var("UPDATE_CONTRACT").is_ok() {
            std::fs::write(&path, &current).unwrap();
            return;
        }
        let recorded = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            recorded == current,
            "the source contract has changed.\n\n\
             Every source is built against it, and a plugin will be. If the change \
             breaks a source built before it, and anything outside this repository \
             is built against it, raise CONTRACT_VERSION.\n\n\
             Then: UPDATE_CONTRACT=1 cargo test -p jatayu-sources"
        );
    }

    #[test]
    fn what_crosses_round_trips_as_json() {
        let error = ConnectorError::new(
            ErrorKind::Limited { at_least: std::time::Duration::from_secs(90) },
            "Too many requests.",
        );
        let back: ConnectorError =
            serde_json::from_value(serde_json::to_value(&error).unwrap()).unwrap();
        assert_eq!(back, error);
        let signed = SignedIn::Done { state: json!({ "token": "t" }), name: "Ada".into() };
        let back: SignedIn =
            serde_json::from_value(serde_json::to_value(&signed).unwrap()).unwrap();
        assert_eq!(back, signed);
    }

    #[test]
    fn a_form_and_a_signed_in_state_never_print_a_value() {
        let form = Form::new([("password".to_string(), "hunter2".to_string())].into());
        assert!(!format!("{form:?}").contains("hunter2"));
        let signed = SignedIn::Done { state: json!({ "token": "sekret" }), name: "Ada".into() };
        assert!(!format!("{signed:?}").contains("sekret"));
    }
}
