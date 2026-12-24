//! A library item's files, over a real SQLite backend: which items refer to
//! which files, kept up by every save and delete, rebuilt when the table
//! drifts, the one kind of file a shelf is never allowed to hold, and what
//! the assistant is told about them and may say.
//!
//! The files are sealed, which needs no files folder, so nothing here touches
//! the disk beyond the vault's own directory.

mod support;

use support::vault;

use jatayu_core::files::{FileOrigin, ImportOptions, RefKind, RefOwner};
use jatayu_core::{FileId, Item, Kind, Vault};

fn sealed(vault: &Vault, name: &str, origin: FileOrigin) -> FileId {
    let opts = ImportOptions { encrypted: Some(true), ..ImportOptions::new(origin) };
    vault.import_bytes(name.as_bytes(), name, &opts).unwrap().id
}

fn book_shelf(vault: &Vault) -> Kind {
    vault.seed_library().unwrap();
    vault.kinds().unwrap().into_iter().find(|k| k.slug == "book").unwrap()
}

fn owner(item: &Item) -> RefOwner {
    RefOwner::new(RefKind::Item, item.id)
}

#[test]
fn saving_an_item_records_its_files_and_the_files_app_names_the_item() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let books = book_shelf(&vault);
    let epub = sealed(&vault, "dune.epub", FileOrigin::Files);
    let other = sealed(&vault, "dune-notes.pdf", FileOrigin::Files);

    let mut dune = Item::new(books.id, "Dune");
    dune.files = vec![epub];
    vault.save_item(&dune).unwrap();

    let uses = vault.file_uses(epub).unwrap();
    assert_eq!(uses.len(), 1);
    assert_eq!(uses[0].owner, owner(&dune));
    assert_eq!(uses[0].title, "Dune");
    assert_eq!(uses[0].when, Some(dune.created_at));
    assert_eq!(
        uses[0].parent.as_deref(),
        Some(books.id.to_string().as_str()),
        "the shelf, for opening it"
    );
    assert!(vault.file_uses(other).unwrap().is_empty());

    // Another file in its place moves the reference; renaming the item is
    // seen in the name the Files app gives it.
    dune.files = vec![other];
    dune.title = "Dune (1965)".into();
    vault.save_item(&dune).unwrap();
    assert!(vault.file_uses(epub).unwrap().is_empty());
    assert_eq!(vault.file_uses(other).unwrap()[0].title, "Dune (1965)");

    // Two items may hold one file -- a collection and the book in it -- and
    // deleting one leaves the other's reference.
    let mut again = Item::new(books.id, "Dune, again");
    again.files = vec![other];
    vault.save_item(&again).unwrap();
    assert_eq!(vault.file_uses(other).unwrap().len(), 2);
    vault.delete_item(dune.id).unwrap();
    let left = vault.file_uses(other).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].owner, owner(&again));
    vault.delete_item(again.id).unwrap();
    assert!(vault.file_uses(other).unwrap().is_empty());
}

#[test]
fn saving_many_items_records_each_ones_files() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let books = book_shelf(&vault);
    let (a, b) =
        (sealed(&vault, "a.epub", FileOrigin::Files), sealed(&vault, "b.epub", FileOrigin::Files));
    let mut first = Item::new(books.id, "A");
    first.files = vec![a];
    let mut second = Item::new(books.id, "B");
    second.files = vec![b, a];
    vault.save_items(&[first, second]).unwrap();

    assert_eq!(vault.file_uses(a).unwrap().len(), 2);
    assert_eq!(vault.file_uses(b).unwrap().len(), 1);
}

#[test]
fn a_file_the_catalog_does_not_hold_stays_on_the_item_and_is_not_referenced() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let books = book_shelf(&vault);
    let held = sealed(&vault, "held.epub", FileOrigin::Files);
    let gone = FileId::new();

    let mut item = Item::new(books.id, "Dune");
    item.files = vec![gone, held];
    vault.save_item(&item).unwrap();

    assert_eq!(vault.item(item.id).unwrap().files, vec![gone, held], "left as it was written");
    assert_eq!(vault.file_uses(held).unwrap().len(), 1);
    assert!(vault.file_uses(gone).unwrap().is_empty());
}

#[test]
fn deleting_a_shelf_forgets_what_its_items_referred_to() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let books = book_shelf(&vault);
    let epub = sealed(&vault, "dune.epub", FileOrigin::Files);
    let mut dune = Item::new(books.id, "Dune");
    dune.files = vec![epub];
    vault.save_item(&dune).unwrap();
    assert_eq!(vault.file_uses(epub).unwrap().len(), 1);

    vault.delete_kind(books.id).unwrap();
    assert!(vault.file_uses(epub).unwrap().is_empty());
}

#[test]
fn rebuilding_the_references_finds_every_items_files() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let books = book_shelf(&vault);
    let epub = sealed(&vault, "dune.epub", FileOrigin::Files);
    let pdf = sealed(&vault, "paper.pdf", FileOrigin::Files);
    let mut dune = Item::new(books.id, "Dune");
    dune.files = vec![epub, pdf];
    vault.save_item(&dune).unwrap();
    // A file the catalog never had is not a reference, here as at a save.
    let mut ghost = Item::new(books.id, "Ghost");
    ghost.files = vec![FileId::new()];
    vault.save_item(&ghost).unwrap();

    // The table drifts: somebody's sync, an older build, a crash between.
    vault.set_file_refs(&owner(&dune), &[]).unwrap();
    assert!(vault.file_uses(epub).unwrap().is_empty());

    assert_eq!(vault.rebuild_file_refs().unwrap(), 2);
    assert_eq!(vault.file_uses(epub).unwrap()[0].owner, owner(&dune));
    assert_eq!(vault.file_uses(pdf).unwrap()[0].owner, owner(&dune));
}

#[test]
fn an_item_may_not_hold_one_of_healths_files() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let books = book_shelf(&vault);
    let report = sealed(&vault, "labs.pdf", FileOrigin::Health);
    let fine = sealed(&vault, "fine.pdf", FileOrigin::Files);

    let mut item = Item::new(books.id, "My bloods");
    item.files = vec![fine, report];
    let err = vault.save_item(&item).unwrap_err();
    assert_eq!(err.code(), "invalid");
    assert!(err.to_string().contains("labs.pdf"), "{err}");
    assert!(err.to_string().contains("Health"), "{err}");
    assert!(vault.item(item.id).is_err(), "nothing was saved");
    assert!(vault.file_uses(report).unwrap().is_empty());
    assert!(vault.file_uses(fine).unwrap().is_empty());

    // Nor in a batch, which would otherwise be the way round.
    let err = vault.save_items(std::slice::from_ref(&item)).unwrap_err();
    assert_eq!(err.code(), "invalid");

    item.files = vec![fine];
    vault.save_item(&item).unwrap();
    assert_eq!(vault.file_uses(fine).unwrap().len(), 1);
}

#[test]
fn an_audiobook_seeded_on_its_shelf_is_heard_in_up_next_and_a_book_is_read() {
    use jatayu_core::news::{ConsumeMode, ContentRef};

    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    vault.seed_library().unwrap();
    let shelf = vault.kinds().unwrap().into_iter().find(|k| k.slug == "audiobook").unwrap();
    assert_eq!(shelf.name, "Audiobooks");
    assert!(shelf.builtin);

    let part = sealed(&vault, "carol.m4b", FileOrigin::Files);
    let mut carol = Item::new(shelf.id, "A Christmas Carol");
    carol.files = vec![part];
    vault.save_item(&carol).unwrap();

    let facts = vault.describe_content(ContentRef::Item(carol.id)).unwrap();
    assert_eq!(facts.mode, ConsumeMode::Listen);
    assert_eq!(facts.media_file, Some(part));
    assert_eq!(facts.source, "Audiobooks");

    // A book whose file is a document is read, as before.
    let books = book_shelf(&vault);
    let epub = sealed(&vault, "dune.epub", FileOrigin::Files);
    let mut dune = Item::new(books.id, "Dune");
    dune.files = vec![epub];
    vault.save_item(&dune).unwrap();
    let facts = vault.describe_content(ContentRef::Item(dune.id)).unwrap();
    assert_eq!((facts.mode, facts.media_file), (ConsumeMode::Read, None));

    // Gone from the folder, the audiobook is something to read again, not a
    // recording that will not play.
    vault.trash_files(&[part]).unwrap();
    let facts = vault.describe_content(ContentRef::Item(carol.id)).unwrap();
    assert_eq!((facts.mode, facts.media_file), (ConsumeMode::Read, None));
}
