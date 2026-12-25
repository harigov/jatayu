//! Custom cards over a real SQLite vault: the pictures one shows are in use for
//! as long as it is there or can come back, and only a picture a webview draws
//! is one a card can show.

mod support;
use support::vault;

use jatayu_core::board::custom::CustomCard;
use jatayu_core::files::{FileOrigin, FileQuery, ImportOptions, RefKind, RefOwner};
use jatayu_core::{FileId, Vault};
use jiff::Timestamp;

fn file(vault: &Vault, name: &str) -> FileId {
    let opts = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Notes) };
    vault.import_bytes(name.as_bytes(), name, &opts).unwrap().id
}

/// Whether a clean-up would find nothing referring to `file`.
fn unused(vault: &Vault, file: FileId) -> bool {
    let query = FileQuery { unused: true, ..Default::default() };
    vault.files(&query).unwrap().files.iter().any(|f| f.id == file)
}

fn showing(file: FileId) -> CustomCard {
    let mut card = CustomCard::new("Hills", Timestamp::from_second(1_790_000_000).unwrap());
    card.html = format!("<img src=\"files:{file}\" alt=\"Hills\">");
    card
}

#[test]
fn a_cards_picture_is_in_use_until_the_card_cannot_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let hills = file(&vault, "hills.png");
    let mut card = showing(hills);
    vault.save_custom_card(&card).unwrap();

    let owner = RefOwner::new(RefKind::CustomCard, card.id);
    let uses = vault.file_uses(hills).unwrap();
    assert_eq!(uses.len(), 1);
    assert_eq!((&uses[0].owner, uses[0].title.as_str()), (&owner, "Hills"));

    vault.set_file_refs(&owner, &[]).unwrap();
    assert_eq!(vault.rebuild_file_refs().unwrap(), 1);
    assert!(!unused(&vault, hills));

    vault.delete_custom_card(card.id).unwrap();
    assert!(!unused(&vault, hills), "it can still be put back");
    let kept = vault.trashed().unwrap().remove(0);
    vault.restore_trashed(kept.id).unwrap();
    assert_eq!(vault.file_uses(hills).unwrap().len(), 1);

    // Another picture in its place lets go of the first.
    let sea = file(&vault, "sea.png");
    card.html = showing(sea).html;
    vault.save_custom_card(&card).unwrap();
    assert!(unused(&vault, hills) && !unused(&vault, sea));

    vault.delete_custom_card(card.id).unwrap();
    let kept = vault.trashed().unwrap().remove(0);
    vault.delete_trashed(kept.id).unwrap();
    assert!(unused(&vault, sea));
}

#[test]
fn a_card_shows_a_picture_that_is_there_and_that_a_webview_draws() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let hills = file(&vault, "hills.png");
    assert!(vault.shows_in_a_card(hills));
    assert!(!vault.shows_in_a_card(file(&vault, "hills.heic")), "a picture, and not drawn");
    assert!(!vault.shows_in_a_card(file(&vault, "hills.txt")));
    assert!(!vault.shows_in_a_card(FileId::new()));

    vault.trash_files(&[hills]).unwrap();
    assert!(!vault.shows_in_a_card(hills), "in the trash");
}
