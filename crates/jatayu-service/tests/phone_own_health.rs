//! Health on a phone that keeps its own vault: there is no pairing, so no
//! device token to bind a source to, and the phone's own window is what
//! connects. A binary of its own because it says, for the whole process, that
//! the host is a phone; on a computer the same callers are refused
//! (`phone_health.rs`).

use jatayu_service::ctx::{Caller, Ctx, Scope};
use jatayu_service::host::{Capabilities, set_capabilities};
use serde_json::json;

#[allow(dead_code)]
mod support;

#[tokio::test]
async fn a_phone_with_its_own_vault_connects_its_own_health() {
    set_capabilities(Capabilities::PHONE);
    let (svc, _dir) = support::vault::service(None);
    // As the shell's sync asks (`phone/sync.rs`).
    let shell = || Ctx::window("phone-sync");
    let args = json!({ "connector": "appleHealth", "name": "iPhone" });
    let source = svc.call(shell(), "connect_phone_health", args.clone()).await.unwrap();
    let id = source["id"].as_str().unwrap().to_string();

    // Turned off and on again, it is the same source, resumed.
    let mut paused = source.clone();
    paused["paused"] = json!(true);
    svc.call(shell(), "save_health_source", json!({ "source": paused })).await.unwrap();
    let again = svc.call(shell(), "connect_phone_health", args.clone()).await.unwrap();
    assert_eq!(again["id"], source["id"]);
    assert_eq!(again["paused"], false);

    let batch = json!({
        "platform": "ios",
        "records": [{
            "kind": "HKQuantityTypeIdentifierStepCount",
            "start": "2026-12-23T10:00:00Z",
            "end": "2026-12-23T10:05:00Z",
            "value": 240.0,
            "unit": "count",
            "source": "iPhone",
            "offsetMin": 0,
        }],
        "profile": { "sex": "male", "birthDate": "1984-07-30", "heightCm": 178 },
    });
    let push = json!({ "sourceId": id, "batch": batch });
    let report = svc.call(shell(), "record_phone_health", push).await.unwrap();
    assert_eq!(report["samplesAdded"], 1, "{report}");
    assert_eq!(report["profileFilled"], json!(["sex", "birthDate", "heightCm"]));

    // Still only the phone itself: not a process beside it.
    let socket = Ctx {
        caller: Caller::Socket,
        scopes: vec![Scope::All],
        proved_at: None,
        request_id: None,
        window: None,
        user: None,
        device_name: None,
    };
    let refused = svc.call(socket, "connect_phone_health", args).await.unwrap_err();
    assert_eq!(refused.code, "forbidden");
}
