//! Recently deleted, for the assistant's own records (memories, skills,
//! routines, conversations) and the library (shelves, items, logs, albums):
//! each delete keeps what it removes, and putting it back reads the vault
//! back as it was before the delete.

mod support;
use support::vault;

use jatayu_core::agent::{Conversation, Memory, Message, Skill};
use jatayu_core::files::{FileOrigin, ImportOptions};
use jatayu_core::trash::TrashKind;
use jatayu_core::{
    Album, AlbumId, FileId, Item, ItemQuery, Kind, LogEntry, LogEvent, LogQuery, Routine, Trigger,
    Vault,
};

/// The id of the one entry of `kind` in Recently deleted.
fn trashed_id(vault: &Vault, kind: TrashKind) -> jatayu_core::TrashId {
    let mut found: Vec<_> =
        vault.trashed().unwrap().into_iter().filter(|s| s.kind == kind).collect();
    assert_eq!(found.len(), 1, "one {kind:?} in Recently deleted");
    found.remove(0).id
}

fn sealed(vault: &Vault, name: &str) -> FileId {
    let opts = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Files) };
    vault.import_bytes(name.as_bytes(), name, &opts).unwrap().id
}

#[test]
fn a_memory_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let memory = Memory::new("Prefers tea to coffee");
    vault.save_memory(&memory).unwrap();
    let before = vault.memories().unwrap();

    vault.delete_memory(memory.id).unwrap();
    assert!(vault.memories().unwrap().is_empty());
    let id = trashed_id(&vault, TrashKind::Memory);
    assert_eq!(vault.trashed().unwrap()[0].title, "Prefers tea to coffee");

    vault.restore_trashed(id).unwrap();
    assert_eq!(vault.memories().unwrap(), before);
    assert!(vault.trashed().unwrap().is_empty());
}

#[test]
fn a_skill_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut skill = Skill::new("Plan a trip");
    skill.description = "Use when asked to plan a trip.".into();
    skill.instructions = "Check the calendar first.".into();
    vault.save_skill(&skill).unwrap();
    let before = vault.skills().unwrap();

    vault.delete_skill(skill.id).unwrap();
    assert!(vault.saved_skills().unwrap().is_empty());
    vault.restore_trashed(trashed_id(&vault, TrashKind::Skill)).unwrap();
    assert_eq!(vault.skills().unwrap(), before);
}

#[test]
fn a_ready_made_skill_is_switched_off_rather_than_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let ready = vault.skills().unwrap();
    assert!(!ready.is_empty() && ready.iter().all(|s| s.enabled), "on from the start");
    assert!(vault.saved_skills().unwrap().is_empty(), "with nothing written to the vault");

    // As it comes, and once edited: refused, and still there.
    let mut mine = ready[0].clone();
    assert!(vault.delete_skill(mine.id).is_err());
    mine.instructions = "My own way.".into();
    vault.save_skill(&mine).unwrap();
    assert!(vault.delete_skill(mine.id).is_err());
    assert!(vault.trashed().unwrap().is_empty());
    assert_eq!(vault.skills().unwrap()[0].instructions, "My own way.");

    let off = Skill { enabled: false, ..ready[1].clone() };
    vault.save_skill(&off).unwrap();
    let now = vault.skills().unwrap();
    assert_eq!(now.len(), ready.len());
    assert_eq!((now[1].id, now[1].enabled), (off.id, false));
}

#[test]
fn a_copy_deleted_before_that_was_refused_does_not_come_back_as_a_second() {
    use jatayu_core::trash::{TrashEntry, TrashSummary, Trashed, agent::TrashedSkill};
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let ready = vault.skills().unwrap();
    // Two copies made by an earlier release, each with an id of its own.
    let old = |of: &Skill| Skill { id: Skill::new("").id, ..of.clone() };
    let (unopposed, opposed) = (old(&ready[0]), old(&ready[1]));
    for skill in [&unopposed, &opposed] {
        let entry = TrashEntry {
            summary: TrashSummary {
                id: jatayu_core::TrashId::new(),
                kind: TrashKind::Skill,
                record_id: skill.id.to_string(),
                title: skill.name.clone(),
                detail: None,
                deleted_at: jiff::Timestamp::now(),
                purge_at: None,
            },
            payload: Trashed::Skill(TrashedSkill { skill: skill.clone() }),
        };
        vault.with_store_writing(|s| s.put_trashed(&entry)).unwrap();
    }
    vault.save_skill(&Skill { enabled: false, ..ready[1].clone() }).unwrap();
    for entry in vault.trashed().unwrap() {
        vault.restore_trashed(entry.id).unwrap();
    }

    let now = vault.skills().unwrap();
    assert_eq!(now.len(), ready.len() + 1);
    // The person has another of this one, so it is theirs, under its own name.
    assert_eq!((now[0].id, &now[0].from_library), (opposed.id, &None));
    assert_eq!(now[0].name, format!("{} (restored)", ready[1].name));
    // Nothing was in this one's way, so it is the ready-made skill again.
    assert_eq!((now[1].id, &now[1].name), (ready[0].id, &ready[0].name));
}

#[test]
fn a_routine_comes_back_without_its_runs() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let routine = Routine::new("Water the plants", "Remind me.", Trigger::Manual);
    vault.save_routine(&routine).unwrap();
    let before = vault.routine(routine.id).unwrap();

    vault.delete_routine(routine.id).unwrap();
    assert!(vault.routine(routine.id).is_err());
    vault.restore_trashed(trashed_id(&vault, TrashKind::Routine)).unwrap();
    assert_eq!(vault.routine(routine.id).unwrap(), before);
}

#[test]
fn a_conversation_comes_back_with_its_messages() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let conversation = Conversation::new();
    vault.save_conversation(&conversation).unwrap();
    let hello = Message::user(conversation.id, "Hello there");
    let reply = Message::assistant(conversation.id, "Hello.");
    vault.save_messages(&[hello, reply]).unwrap();
    let thread = vault.conversation(conversation.id).unwrap();
    let messages = vault.messages(conversation.id).unwrap();
    assert_eq!(messages.len(), 2);

    vault.delete_conversation(conversation.id).unwrap();
    assert!(vault.conversation(conversation.id).is_err());
    let entry =
        vault.trashed().unwrap().into_iter().find(|s| s.kind == TrashKind::Conversation).unwrap();
    assert_eq!(entry.title, "Hello there");
    assert_eq!(entry.detail.as_deref(), Some("with 2 messages"));

    vault.restore_trashed(entry.id).unwrap();
    assert_eq!(vault.conversation(conversation.id).unwrap(), thread);
    assert_eq!(vault.messages(conversation.id).unwrap(), messages);
}

#[test]
fn several_chats_go_at_once_and_each_comes_back_by_itself() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let chats: Vec<_> = ["Beans", "Trains", "Taxes"]
        .into_iter()
        .map(|said| {
            let chat = Conversation::new();
            vault.save_conversation(&chat).unwrap();
            vault.save_message(&Message::user(chat.id, said)).unwrap();
            chat.id
        })
        .collect();
    let never = Conversation::new().id;

    // One asked for twice goes once, and one that is not there is not in the way.
    let gone = vault.delete_conversations(&[chats[0], never, chats[2], chats[0]]).unwrap();
    assert_eq!(gone, vec![chats[0], never, chats[2]]);
    assert!(vault.conversation(chats[0]).is_err());
    assert!(vault.conversation(chats[2]).is_err());
    assert_eq!(vault.message_count(chats[1]).unwrap(), 1, "the one not asked for is untouched");

    let kept = vault.trashed().unwrap();
    assert_eq!(kept.len(), 2);
    let taxes = kept.iter().find(|t| t.title == "Taxes").unwrap();
    vault.restore_trashed(taxes.id).unwrap();
    assert_eq!(vault.message_count(chats[2]).unwrap(), 1);
    assert!(vault.conversation(chats[0]).is_err());

    assert_eq!(vault.delete_conversations(&[]).unwrap(), vec![]);
}

#[test]
fn a_routines_transcript_is_not_kept_when_the_routine_goes() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let routine = Routine::new("Brief", "Say what is due.", Trigger::Manual);
    vault.save_routine(&routine).unwrap();
    vault.delete_routine(routine.id).unwrap();
    let kinds: Vec<_> = vault.trashed().unwrap().into_iter().map(|s| s.kind).collect();
    assert_eq!(kinds, vec![TrashKind::Routine]);
}

#[test]
fn a_shelf_comes_back_with_its_items_and_logs() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let shelf = Kind::new("zine", "Zines", "Zine");
    vault.save_kind(&shelf).unwrap();
    let mut items = Vec::new();
    for title in ["First", "Second"] {
        let item = Item::new(shelf.id, title);
        vault.save_item(&item).unwrap();
        items.push(item);
    }
    let log = LogEntry::new(items[0].id, LogEvent::Finished, jiff::civil::date(2026, 9, 8), "UTC");
    vault.save_log(&log).unwrap();
    let shelf_before = vault.kind(shelf.id).unwrap();
    let items_before = vault.items(&ItemQuery::on_shelf(shelf.id)).unwrap();
    let logs_before = vault.logs(&LogQuery::for_item(items[0].id)).unwrap();
    assert_eq!((items_before.len(), logs_before.len()), (2, 1));

    vault.delete_kind(shelf.id).unwrap();
    assert!(vault.kind(shelf.id).is_err());
    assert!(vault.logs(&LogQuery::for_item(items[0].id)).unwrap().is_empty());

    vault.restore_trashed(trashed_id(&vault, TrashKind::Shelf)).unwrap();
    assert_eq!(vault.kind(shelf.id).unwrap(), shelf_before);
    assert_eq!(vault.items(&ItemQuery::on_shelf(shelf.id)).unwrap(), items_before);
    assert_eq!(vault.logs(&LogQuery::for_item(items[0].id)).unwrap(), logs_before);
}

#[test]
fn an_item_and_a_log_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let shelf = Kind::new("zine", "Zines", "Zine");
    vault.save_kind(&shelf).unwrap();
    let item = Item::new(shelf.id, "Dune");
    vault.save_item(&item).unwrap();
    let log = LogEntry::new(item.id, LogEvent::Started, jiff::civil::date(2026, 9, 1), "UTC");
    vault.save_log(&log).unwrap();
    let item_before = vault.item(item.id).unwrap();
    let log_before = vault.log(log.id).unwrap();

    // The log alone first, then the item with whatever log it has left.
    vault.delete_log(log.id).unwrap();
    assert!(vault.log(log.id).is_err());
    vault.restore_trashed(trashed_id(&vault, TrashKind::Log)).unwrap();
    assert_eq!(vault.log(log.id).unwrap(), log_before);

    vault.delete_item(item.id).unwrap();
    assert!(vault.item(item.id).is_err());
    assert!(vault.log(log.id).is_err());
    vault.restore_trashed(trashed_id(&vault, TrashKind::Item)).unwrap();
    assert_eq!(vault.item(item.id).unwrap(), item_before);
    assert_eq!(vault.log(log.id).unwrap(), log_before);
}

#[test]
fn an_album_comes_back_with_its_files_and_the_files_were_never_touched() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let a = sealed(&vault, "a.txt");
    let b = sealed(&vault, "b.txt");
    let now = jiff::Timestamp::now();
    let album = Album {
        id: AlbumId::new(),
        name: "Holiday".into(),
        description: String::new(),
        cover: None,
        created_at: now,
        updated_at: now,
    };
    let album = vault.save_album(&album).unwrap();
    vault.add_to_album(album.id, &[a, b]).unwrap();
    let before = vault.albums().unwrap();
    assert_eq!(before[0].count, 2);

    vault.delete_album(album.id).unwrap();
    assert!(vault.albums().unwrap().is_empty());
    assert!(vault.file(a).is_ok() && vault.file(b).is_ok());

    vault.restore_trashed(trashed_id(&vault, TrashKind::Album)).unwrap();
    let after = vault.albums().unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].album, before[0].album);
    assert_eq!(after[0].count, 2);
}
