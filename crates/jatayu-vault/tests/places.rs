//! The names of places, as the vault keeps them.

use jatayu_core::crypto::KdfParams;
use jatayu_core::going::named::{PlaceName, PlaceNames};
use jatayu_core::{Vault, VaultConfig};
use jiff::Timestamp;

const PASSWORD: &str = "a password for places";

#[test]
fn a_place_name_is_read_back_and_an_empty_vault_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let config = VaultConfig {
        password: Some(PASSWORD.into()),
        kdf: KdfParams::insecure_fast(),
        ..VaultConfig::default()
    };
    let vault: Vault = jatayu_vault::create(dir.path(), config).unwrap();
    assert_eq!(vault.place_names().unwrap(), PlaceNames::default());

    let (written, ()) = vault
        .update_place_names(|names| {
            names.call(PlaceName {
                says: "browser".into(),
                app: Some("Paseo".into()),
                stands_for: "browser workspace".into(),
                since: Timestamp::from_second(1_790_000_000).unwrap(),
            })
        })
        .unwrap();
    assert_eq!(written.names.len(), 1);
    drop(vault);

    let vault = jatayu_vault::open(dir.path()).unwrap();
    vault.unlock(Some(PASSWORD)).unwrap();
    assert_eq!(vault.place_names().unwrap(), written);
}
