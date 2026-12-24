//! A library item's files, over a real SQLite backend: which items refer to
//! which files, kept up by every save and delete, rebuilt when the table
//! drifts, the one kind of file a shelf is never allowed to hold, and what
//! the assistant is told about them and may say.
//!
//! The files are sealed, which needs no files folder, so nothing here touches
//! the disk beyond the vault's own directory.
//!
//! These are the tests of `jatayu-vault/tests/library_files.rs` that need the assistant.

mod support;

use support::{call, call_err, vault};

use jatayu_core::files::{FileOrigin, ImportOptions};
use jatayu_core::{FileId, Item, Kind, Vault};

fn sealed(vault: &Vault, name: &str, origin: FileOrigin) -> FileId {
    let opts = ImportOptions { encrypted: Some(true), ..ImportOptions::new(origin) };
    vault.import_bytes(name.as_bytes(), name, &opts).unwrap().id
}

fn book_shelf(vault: &Vault) -> Kind {
    vault.seed_library().unwrap();
    vault.kinds().unwrap().into_iter().find(|k| k.slug == "book").unwrap()
}

// ---- the assistant's tools ---------------------------------------------------

fn shelf_id(vault: &Vault) -> String {
    book_shelf(vault).id.to_string()
}

#[test]
fn the_assistant_keeps_files_with_an_item_and_reads_back_what_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let shelf = shelf_id(&vault);
    let epub = sealed(&vault, "dune.epub", FileOrigin::Files);
    let pdf = sealed(&vault, "dune-study-guide.pdf", FileOrigin::Files);
    let picture = sealed(&vault, "cover.png", FileOrigin::Files);

    let made = call(
        &vault,
        "create_item",
        serde_json::json!({
            "shelf_id": shelf,
            "title": "Dune",
            "files": [epub.to_string(), epub.to_string(), pdf.to_string(), picture.to_string()],
        }),
    );
    let id = made["id"].as_str().unwrap();
    let stored = vault.item(id.parse().unwrap()).unwrap();
    assert_eq!(stored.files, vec![epub, pdf, picture], "in order, and a file named twice once");
    assert_eq!(vault.file_uses(epub).unwrap().len(), 1, "saved through the vault's own path");

    let item = call(&vault, "get_item", serde_json::json!({ "item_id": id }));
    let files = item["files"].as_array().unwrap();
    assert_eq!(files.len(), 3);
    assert_eq!(files[0]["id"], epub.to_string());
    assert_eq!(files[0]["name"], "dune.epub");
    assert_eq!(files[0]["format"], "epub");
    assert_eq!(files[1]["format"], "pdf");
    // A picture reads too, as its description.
    assert_eq!(files[2]["format"], "image");
    assert!(item.get("has_files").is_none());
    assert!(item.get("filled_from").is_none(), "typed in, not filled in");

    // A listing says there is a file, and no more.
    let listed = call(&vault, "list_items", serde_json::json!({}));
    assert_eq!(listed["items"][0]["has_files"], true);
    assert!(listed["items"][0].get("files").is_none());

    // The tools that read them are named where the model will see it.
    let describe = |name: &str| jatayu_assistant::tools::find(name).unwrap().description;
    for word in ["document_outline", "search_document", "read_document"] {
        assert!(describe("get_item").contains(word), "get_item does not name {word}");
    }
}

#[test]
fn updating_an_item_replaces_its_files_only_when_they_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let shelf = shelf_id(&vault);
    let (a, b) =
        (sealed(&vault, "a.epub", FileOrigin::Files), sealed(&vault, "b.pdf", FileOrigin::Files));
    let id = call(
        &vault,
        "create_item",
        serde_json::json!({ "shelf_id": shelf, "title": "Dune", "files": [a.to_string()] }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let item_id: jatayu_core::ItemId = id.parse().unwrap();

    // Naming something else leaves the files as they were.
    call(&vault, "update_item", serde_json::json!({ "item_id": id, "notes": "Loved it" }));
    assert_eq!(vault.item(item_id).unwrap().files, vec![a]);

    // Naming them replaces the list, and the references move with it.
    call(&vault, "update_item", serde_json::json!({ "item_id": id, "files": [b.to_string()] }));
    assert_eq!(vault.item(item_id).unwrap().files, vec![b]);
    assert!(vault.file_uses(a).unwrap().is_empty());
    assert_eq!(vault.file_uses(b).unwrap().len(), 1);

    // An empty list keeps none; and the rest of the item is untouched.
    call(&vault, "update_item", serde_json::json!({ "item_id": id, "files": [] }));
    let after = vault.item(item_id).unwrap();
    assert!(after.files.is_empty());
    assert_eq!(after.notes, "Loved it");
    assert!(vault.file_uses(b).unwrap().is_empty());
}

#[test]
fn an_id_that_is_not_a_file_this_shelf_may_hold_is_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let shelf = shelf_id(&vault);
    let report = sealed(&vault, "labs.pdf", FileOrigin::Health);
    let old = sealed(&vault, "old.epub", FileOrigin::Files);
    vault.trash_files(&[old]).unwrap();

    let refused = |files: serde_json::Value| {
        call_err(
            &vault,
            "create_item",
            serde_json::json!({ "shelf_id": shelf, "title": "X", "files": files }),
        )
    };
    let err = refused(serde_json::json!(["dune.epub"]));
    assert!(err.contains("not a file id") && err.contains("find_files"), "{err}");
    let err = refused(serde_json::json!([FileId::new().to_string()]));
    assert!(err.contains("no file with id") && err.contains("find_files"), "{err}");
    let err = refused(serde_json::json!([report.to_string()]));
    assert!(err.contains("Health"), "{err}");
    let err = refused(serde_json::json!([old.to_string()]));
    assert!(err.contains("Recently deleted"), "{err}");
    let many: Vec<String> = (0..21)
        .map(|n| sealed(&vault, &format!("f{n}.epub"), FileOrigin::Files).to_string())
        .collect();
    let err = refused(serde_json::json!(many));
    assert!(err.contains("21 files") && err.contains("at most 20"), "{err}");

    // Nothing was saved by any of them.
    assert_eq!(call(&vault, "list_items", serde_json::json!({}))["count"], 0);
}

#[test]
fn a_file_that_is_gone_or_healths_is_not_shown_on_an_item_that_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let books = book_shelf(&vault);
    let kept = sealed(&vault, "kept.epub", FileOrigin::Files);
    let binned = sealed(&vault, "binned.epub", FileOrigin::Files);

    let mut item = Item::new(books.id, "Dune");
    item.files = vec![FileId::new(), binned, kept];
    item.source = jatayu_core::library::FILE_SOURCE.to_string();
    vault.save_item(&item).unwrap();
    vault.trash_files(&[binned]).unwrap();

    let shown = call(&vault, "get_item", serde_json::json!({ "item_id": item.id.to_string() }));
    let files = shown["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{shown}");
    assert_eq!(files[0]["name"], "kept.epub");
    assert_eq!(shown["filled_from"], "the file it was made from");

    // With nothing left to show, there is no `files` at all.
    item.files = vec![binned];
    vault.save_item(&item).unwrap();
    let shown = call(&vault, "get_item", serde_json::json!({ "item_id": item.id.to_string() }));
    assert!(shown.get("files").is_none() && shown.get("has_files").is_none(), "{shown}");
}
