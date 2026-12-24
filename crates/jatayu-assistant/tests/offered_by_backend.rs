//! What the assistant is offered over a backend that holds journals and nothing
//! else: the core's in-memory one.

use jatayu_assistant::tools::{self, ToolContext};
use jatayu_core::crypto::KdfParams;
use jatayu_core::store::BackendSettings;
use jatayu_core::testing::registry;
use jatayu_core::vault::{Vault, VaultConfig};

fn cfg(password: Option<&str>) -> VaultConfig {
    VaultConfig {
        name: "Test".into(),
        backend: "memory".into(),
        settings: BackendSettings::default(),
        password: password.map(str::to_string),
        kdf: KdfParams::insecure_fast(),
        auto_lock_seconds: 0,
        forget_key_seconds: 0,
    }
}

#[test]
fn the_assistant_is_offered_only_the_tools_the_backend_can_serve() {
    // The backend decides the catalogue, so a model is never told about
    // a tool whose storage does not exist and cannot then claim to have
    // used one.
    //
    // This lives here, against the in-memory store, because it is the
    // only backend left that holds journals and nothing else. Every one
    // the application ships carries all six domains -- which is exactly
    // why the rule needs a test that does not depend on one of them
    // being poorer than the others, or it goes unexercised until the
    // first backend that is.
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::create(dir.path(), cfg(Some("pw")), registry()).unwrap();
    assert!(!v.supports_tasks(), "the premise of this test");

    let offered: Vec<&str> = tools::available(&v).iter().map(|t| t.name).collect();
    assert!(offered.contains(&"create_entry"), "journals work on every backend: {offered:?}");
    assert!(!offered.contains(&"create_task"), "this backend stores no tasks: {offered:?}");
    assert!(!offered.contains(&"list_shelves"), "nor a library: {offered:?}");

    // And asking anyway is refused where the model can act on it, rather
    // than failing somewhere deeper with a message about storage.
    let ctx = ToolContext {
        vault: &v,
        today: jiff::civil::Date::constant(2026, 9, 8),
        tz: "UTC",
        conversation: None,
        unattended: false,
        follow_up: false,
        caller: None,
        withheld: &[],
        mail_search: None,
        documents: None,
        assistant_provider: None,
        mail_rate_limit: None,
        after_mail_write: None,
        mail_sorting: None,
        mail_screener: None,
        invite_responder: None,
        calendar_writer: None,
        drafting: None,
    };
    let err = tools::dispatch(&ctx, "create_task", &serde_json::json!({ "title": "x" }))
        .expect_err("a tool the backend cannot serve must be refused");
    assert!(err.to_string().contains("does not store"), "got {err}");
}
