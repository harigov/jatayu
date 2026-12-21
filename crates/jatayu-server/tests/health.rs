//! The retired Health Auto Export route, `POST /v1/health/hae/{source}`:
//! answers 410 with a sentence pointing at the iPhone app, whether or not the
//! caller has a token.

use jatayu_service::Service;
use serde_json::Value;
use std::sync::Arc;

struct Sharing {
    _dir: tempfile::TempDir,
    _config_dir: tempfile::TempDir,
    _running: jatayu_server::Running,
    base: String,
    http: reqwest::Client,
}

impl Sharing {
    async fn start() -> Sharing {
        jatayu_server::install_crypto_provider();
        let dir = tempfile::tempdir().unwrap();
        let config_dir = tempfile::tempdir().unwrap();
        let vault = jatayu_vault::create(
            dir.path(),
            jatayu_core::VaultConfig {
                name: "Test".into(),
                backend: "sqlite".into(),
                settings: Default::default(),
                password: None,
                kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
                auto_lock_seconds: 900,
                forget_key_seconds: 0,
            },
        )
        .unwrap();
        vault.save_journal(&jatayu_core::Journal::new("Journal")).unwrap();
        let service = Arc::new(Service::new());
        service.set(vault);
        let config = jatayu_server::Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            enabled: true,
            allow_remote_unlock: true,
            no_tls: false,
        };
        let parts = jatayu_server::prepare(config_dir.path(), &config).unwrap();
        service.set_events(parts.broadcaster.clone());
        let cert_pem = parts.identity.as_ref().unwrap().cert_pem.clone();
        let running = jatayu_server::start(service, parts, &config, "Test".into()).await.unwrap();
        let http = jatayu_server::client::pinned_client(&cert_pem).unwrap();
        let base = format!("https://localhost:{}", running.address.port());
        Sharing { _dir: dir, _config_dir: config_dir, _running: running, base, http }
    }
}

#[tokio::test]
async fn the_old_push_route_answers_gone() {
    let sharing = Sharing::start().await;
    let response = sharing
        .http
        .post(format!("{}/v1/health/hae/not-a-source", sharing.base))
        .json(&serde_json::json!({ "data": {} }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 410);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["code"], "gone");
    assert!(body["message"].as_str().unwrap_or_default().contains("iPhone app"));
}
