//! What a build that ships must never have.
//!
//! The `test-http` feature of this crate lets a test point the clients that
//! carry a person's keys at its own server (`http::Origin::Fake`, and plain
//! http in `http::keyed_client`). Cargo turns a feature on for a whole build
//! when anything in it asks, so the one thing that keeps it out of the app,
//! the server and the CLI is that only tests ask: every mention of it in a
//! manifest is a `[dev-dependencies]` entry, or this crate declaring it.

use std::path::{Path, PathBuf};

const FEATURE: &str = "test-http";

fn manifests(workspace: &Path) -> Vec<PathBuf> {
    let crates = std::fs::read_dir(workspace.join("crates")).expect("the crates folder");
    let mut found: Vec<PathBuf> = crates
        .map(|entry| entry.expect("a crate's folder").path().join("Cargo.toml"))
        .filter(|manifest| manifest.is_file())
        .collect();
    found.push(workspace.join("Cargo.toml"));
    found
}

#[test]
fn only_dev_dependencies_turn_on_the_fake_origin() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = here.ancestors().nth(2).expect("crates/jatayu-service-base");
    let own = here.join("Cargo.toml");
    let mut by_tests = 0;
    for manifest in manifests(workspace) {
        let text = std::fs::read_to_string(&manifest).expect("a manifest");
        let mut section = "";
        for line in text.lines().map(str::trim).filter(|line| !line.starts_with('#')) {
            if line.starts_with('[') && line.ends_with(']') {
                section = line;
                continue;
            }
            if !line.contains(FEATURE) {
                continue;
            }
            if section.contains("dev-dependencies") {
                by_tests += 1;
                continue;
            }
            // Its declaration, and not another feature (`default`) naming it.
            let declared =
                manifest == own && section == "[features]" && line.starts_with("test-http =");
            assert!(declared, "{}: {section} {line}", manifest.display());
        }
    }
    // Or the search above has stopped finding what it looks for.
    assert!(by_tests > 0, "no dev-dependency turns {FEATURE} on");
}
