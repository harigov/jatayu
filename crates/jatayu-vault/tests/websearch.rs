//! Which engine a vault searches the web with, and the keys it keeps for it,
//! through a real vault: sealed, read back after it is closed, and never
//! shown.

use jatayu_core::websearch::engine::{Engine, WebSearchChange, WebSearchSetup};
use jatayu_core::{Vault, VaultConfig};
use std::path::Path;

const KEY: &str = "brave-key-0123456789-wxyz";

fn vault(dir: &Path) -> Vault {
    jatayu_vault::create(dir, VaultConfig { password: Some("pw".into()), ..Default::default() })
        .unwrap()
}

fn brave() -> WebSearchChange {
    WebSearchChange {
        engine: Some(Engine::Brave),
        brave_key: Some(format!(" {KEY} ")),
        ..Default::default()
    }
}

#[test]
fn the_engine_and_its_key_are_there_when_the_vault_is_opened_again() {
    let dir = tempfile::tempdir().unwrap();
    let open = vault(dir.path());
    assert_eq!(open.web_search_setup().unwrap(), WebSearchSetup::default(), "nothing chosen");

    let info = open.change_web_search(&brave()).unwrap();
    assert_eq!((info.engine, info.brave_key_set), (Engine::Brave, true));
    assert_eq!(info.brave_key_hint, "wxyz");
    open.lock();
    assert_eq!(open.web_search_info().unwrap_err().code(), "locked");
    drop(open);

    let again = jatayu_vault::open(dir.path()).unwrap();
    again.unlock(Some("pw")).unwrap();
    let setup = again.web_search_setup().unwrap();
    assert_eq!((setup.engine, setup.key(Engine::Brave)), (Engine::Brave, Some(KEY)));

    // Nowhere on disk as it was typed.
    for file in std::fs::read_dir(dir.path()).unwrap().flatten().filter(|f| f.path().is_file()) {
        let bytes = std::fs::read(file.path()).unwrap();
        let found = bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes());
        assert!(!found, "{} holds the key", file.path().display());
    }
}

#[test]
fn a_refused_change_leaves_what_was_there() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    vault.change_web_search(&brave()).unwrap();
    let before = vault.web_search_setup().unwrap();

    // Two things asked for at once, and one of them cannot be.
    let exa_without_a_key = WebSearchChange {
        engine: Some(Engine::Exa),
        brave_key: Some("another-key-4321".into()),
        ..Default::default()
    };
    assert_eq!(vault.change_web_search(&exa_without_a_key).unwrap_err().code(), "invalid");
    assert_eq!(vault.web_search_setup().unwrap(), before);
}

#[test]
fn forgetting_the_key_in_use_goes_back_to_the_engine_that_wants_none() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    vault.change_web_search(&brave()).unwrap();

    let forget = WebSearchChange { brave_key: Some(String::new()), ..Default::default() };
    let info = vault.change_web_search(&forget).unwrap();
    assert_eq!((info.engine, info.brave_key_set), (Engine::DuckDuckGo, false));
    assert_eq!(vault.web_search_setup().unwrap(), WebSearchSetup::default());
}
