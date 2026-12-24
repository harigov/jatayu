//! A clean-up of unreferenced attachments while something is in Recently
//! deleted: putting it back must find its pictures where it left them.

mod support;
use support::vault;

use jatayu_core::agent::{Conversation, Message};
use jatayu_core::model::{Attachment, MediaKind};
use jatayu_core::richtext::{MEDIA_NODE, RichDoc};
use jatayu_core::{BlobId, Item, Kind, Note, Vault};
use serde_json::json;

fn attached(blob: BlobId) -> Attachment {
    Attachment {
        blob,
        kind: MediaKind::Image,
        mime: "image/jpeg".into(),
        filename: "picture.jpg".into(),
        byte_len: 1,
        width: None,
        height: None,
        duration_ms: None,
        caption: String::new(),
    }
}

/// Collect with no grace, then put back the one thing in Recently deleted.
fn clean_up_and_restore(vault: &Vault) {
    vault.collect_garbage(std::time::Duration::ZERO).unwrap();
    let kept = vault.trashed().unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");
    vault.restore_trashed(kept[0].id).unwrap();
}

#[test]
fn a_clean_up_leaves_a_deleted_note_its_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let inline = vault.put_blob(b"a photograph in the text").unwrap();
    let beside = vault.put_blob(b"a photograph beside it").unwrap();

    let mut note = Note::new("Illustrated");
    note.body = RichDoc(json!({
        "type": "doc",
        "content": [{"type": MEDIA_NODE, "attrs": {"blob": inline.to_hex(), "kind": "image"}}]
    }));
    note.attachments = vec![attached(beside)];
    vault.save_note(&note, None).unwrap();
    vault.delete_note(note.id).unwrap();

    clean_up_and_restore(&vault);

    assert_eq!(vault.note(note.id).unwrap().attachments, vec![attached(beside)]);
    assert_eq!(vault.blob(inline).unwrap(), b"a photograph in the text");
    assert_eq!(vault.blob(beside).unwrap(), b"a photograph beside it");
}

#[test]
fn a_clean_up_leaves_a_deleted_library_item_its_cover() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let cover = vault.put_blob(b"a book jacket").unwrap();

    let shelf = Kind::new("gc", "Books", "Book");
    vault.save_kind(&shelf).unwrap();
    let mut item = Item::new(shelf.id, "Dune");
    item.cover = Some(cover);
    vault.save_item(&item).unwrap();
    vault.delete_item(item.id).unwrap();

    clean_up_and_restore(&vault);

    assert_eq!(vault.item(item.id).unwrap().cover, Some(cover));
    assert_eq!(vault.blob(cover).unwrap(), b"a book jacket");
}

#[test]
fn a_clean_up_leaves_a_deleted_conversation_its_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let picture = vault.put_blob(b"a photo of a receipt").unwrap();

    let chat = Conversation::new();
    vault.save_conversation(&chat).unwrap();
    let sent =
        Message::user(chat.id, "what did I spend?").with_attachments(vec![attached(picture)]);
    vault.save_messages(&[sent]).unwrap();
    vault.delete_conversation(chat.id).unwrap();

    clean_up_and_restore(&vault);

    assert_eq!(vault.messages(chat.id).unwrap()[0].attachments, vec![attached(picture)]);
    assert_eq!(vault.blob(picture).unwrap(), b"a photo of a receipt");
}
