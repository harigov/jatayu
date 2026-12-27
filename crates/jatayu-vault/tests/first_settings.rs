//! What a vault made for a person starts with, and that a vault from before
//! keeps what it had.

use jatayu_core::VaultConfig;
use jatayu_core::files::FileOrigin;

fn vault(password: Option<&str>) -> (tempfile::TempDir, jatayu_core::Vault) {
    let dir = tempfile::tempdir().unwrap();
    let config = VaultConfig {
        password: password.map(str::to_string),
        kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
        ..Default::default()
    };
    let vault = jatayu_vault::create(&dir.path().join("vault"), config).unwrap();
    (dir, vault)
}

#[test]
fn a_new_vault_seals_what_is_put_in_a_journal_or_a_note_and_sends_nothing() {
    let (_dir, vault) = vault(Some("correct horse"));
    vault.save_first_settings().unwrap();
    let files = vault.files_settings().unwrap();
    assert_eq!(files.encrypted, [FileOrigin::Journal, FileOrigin::Notes]);
    assert!(!files.describe_pictures && !files.transcribe_recordings && !files.reading_asked);
    assert!(!vault.remote_image_settings().unwrap().automatic);
}

#[test]
fn a_new_vault_without_a_password_has_nothing_to_seal_with() {
    let (_dir, vault) = vault(None);
    vault.save_first_settings().unwrap();
    assert!(vault.files_settings().unwrap().encrypted.is_empty());
}

#[test]
fn a_vault_that_never_saved_its_settings_is_left_as_it_was() {
    let (_dir, vault) = vault(Some("correct horse"));
    let files = vault.files_settings().unwrap();
    assert!(files.encrypted.is_empty());
    assert!(files.describe_pictures && files.transcribe_recordings && files.reading_asked);
    assert!(vault.remote_image_settings().unwrap().automatic);
}
