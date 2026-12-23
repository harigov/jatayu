//! Practice over a real SQLite vault: topics and items are added, changed and
//! deleted, Recently deleted puts them back as they were, and the files an
//! item shows are referred to for as long as it can come back.

mod support;
use support::vault;

use jatayu_core::files::{FileOrigin, FileQuery, ImportOptions, RefKind, RefOwner};
use jatayu_core::practice::{
    CaseMode, PracticeBody, PracticeCard, PracticeCase, PracticeContent, PracticeItem,
    PracticeMedia, PracticeMediaKind, PracticeOrigin, PracticeQuestion, PracticeTopic, Rung,
};
use jatayu_core::store::practice::PracticeQuery;
use jatayu_core::trash::{TrashKind, TrashSummary};
use jatayu_core::{Error, FileId, PracticeTopicId, Vault};
use jiff::Timestamp;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_700_000_000 + second).unwrap()
}

/// The one entry in Recently deleted, of the kind asked for.
fn only_trashed(vault: &Vault, kind: TrashKind) -> TrashSummary {
    let list = vault.trashed().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].kind, kind);
    list[0].clone()
}

fn a_topic(vault: &Vault, name: &str) -> PracticeTopic {
    let topic = PracticeTopic::new(name, at(0));
    vault.save_practice_topic(&topic).unwrap();
    topic
}

fn new_item(topic_id: Option<PracticeTopicId>, body: PracticeBody) -> PracticeItem {
    PracticeItem::new(topic_id, PracticeOrigin::Written, body, at(1))
}

fn card(statement: &str) -> PracticeBody {
    PracticeBody::Card(PracticeCard::new(statement))
}

/// A card whose question shows `file`.
fn pictured(file: FileId) -> PracticeBody {
    let mut card = PracticeCard::new("A future is pinned before it is polled");
    let mut ask = PracticeContent::text("What does this show?");
    ask.media = vec![PracticeMedia {
        file_id: file,
        kind: PracticeMediaKind::Picture,
        alt: "A diagram of a state machine".into(),
        from: None,
        to: None,
    }];
    card.questions = vec![PracticeQuestion {
        rung: Rung::Recall,
        ask,
        answer: PracticeContent::text("A pinned future."),
        mistakes: Vec::new(),
    }];
    PracticeBody::Card(card)
}

fn picture(vault: &Vault) -> FileId {
    let opts = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Notes) };
    vault.import_bytes(b"a diagram", "diagram.png", &opts).unwrap().id
}

/// Whether a clean-up would find nothing referring to `file`.
fn unused(vault: &Vault, file: FileId) -> bool {
    let query = FileQuery { unused: true, ..Default::default() };
    vault.files(&query).unwrap().files.iter().any(|f| f.id == file)
}

fn everything(vault: &Vault) -> Vec<PracticeItem> {
    vault.practice_items(&PracticeQuery::default()).unwrap()
}

#[test]
fn a_topic_and_an_item_are_added_changed_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    assert!(vault.supports_practice());

    let topic = a_topic(&vault, "Rust async");
    assert_eq!(vault.practice_topic(topic.id).unwrap(), topic);

    let changed =
        vault.update_practice_topic(topic.id, at(5), |t| t.aim = "Explain pinning".into()).unwrap();
    assert_eq!(changed.updated_at, at(5));
    assert_eq!(vault.practice_topics().unwrap(), [changed]);

    let item = new_item(Some(topic.id), card("Ownership moves"));
    vault.add_practice_item(&item).unwrap();
    assert_eq!(vault.practice_item(item.id).unwrap(), item);

    let (changed, ()) = vault
        .update_practice_item(item.id, at(6), |i| {
            i.unseen = true;
            Ok(())
        })
        .unwrap();
    assert_eq!(changed.updated_at, at(6));
    assert_eq!(vault.practice_item(item.id).unwrap(), changed);

    vault.delete_practice_item(item.id).unwrap();
    assert!(everything(&vault).is_empty());
    vault.delete_practice_topic(topic.id).unwrap();
    assert!(vault.practice_topics().unwrap().is_empty());
}

#[test]
fn an_item_cannot_be_added_to_a_topic_that_is_not_there() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let item = new_item(Some(PracticeTopicId::new()), card("Ownership moves"));
    assert!(matches!(vault.add_practice_item(&item), Err(Error::NotFound { .. })));
    assert!(everything(&vault).is_empty());
}

#[test]
fn a_change_that_fails_or_changes_nothing_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let item = new_item(None, card("Ownership moves"));
    vault.add_practice_item(&item).unwrap();

    let failed = vault.update_practice_item(item.id, at(9), |i| -> jatayu_core::Result<()> {
        i.unseen = true;
        Err(Error::Invalid("no".into()))
    });
    assert!(failed.is_err());
    assert_eq!(vault.practice_item(item.id).unwrap(), item);

    let (same, ()) = vault.update_practice_item(item.id, at(9), |_| Ok(())).unwrap();
    assert_eq!(same, item, "nothing changed, so it is not stamped");
    assert_eq!(vault.practice_item(item.id).unwrap(), item);
}

#[test]
fn a_deleted_item_comes_back_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let topic = a_topic(&vault, "Decisions");
    let item = new_item(
        Some(topic.id),
        PracticeBody::Case(PracticeCase::new(CaseMode::Decide, "pricing")),
    );
    vault.add_practice_item(&item).unwrap();

    vault.delete_practice_item(item.id).unwrap();
    assert!(vault.practice_item(item.id).is_err());

    let kept = only_trashed(&vault, TrashKind::PracticeItem);
    assert_eq!(kept.title, item.title());
    assert_eq!(kept.record_id, item.id.to_string());
    vault.restore_trashed(kept.id).unwrap();

    assert_eq!(vault.practice_item(item.id).unwrap(), item);
    assert!(vault.trashed().unwrap().is_empty(), "putting back forgets the entry");
}

#[test]
fn a_deleted_topic_comes_back_with_its_items() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let topic = a_topic(&vault, "Rust async");
    let other = a_topic(&vault, "Vocabulary");
    for statement in ["Ownership moves", "Borrows end"] {
        vault.add_practice_item(&new_item(Some(topic.id), card(statement))).unwrap();
    }
    let elsewhere = new_item(Some(other.id), card("Laconic"));
    vault.add_practice_item(&elsewhere).unwrap();
    let before = vault.practice_items(&PracticeQuery::topic(topic.id)).unwrap();

    vault.delete_practice_topic(topic.id).unwrap();
    assert!(vault.practice_topic(topic.id).is_err());
    assert_eq!(everything(&vault), [elsewhere]);

    let kept = only_trashed(&vault, TrashKind::PracticeTopic);
    assert_eq!(kept.title, "Rust async");
    assert_eq!(kept.detail.as_deref(), Some("with 2 cards and cases"));
    vault.restore_trashed(kept.id).unwrap();

    assert_eq!(vault.practice_topic(topic.id).unwrap(), topic);
    assert_eq!(vault.practice_items(&PracticeQuery::topic(topic.id)).unwrap(), before);
    assert_eq!(everything(&vault).len(), 3);
}

#[test]
fn an_item_whose_topic_is_gone_comes_back_unsorted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let topic = a_topic(&vault, "Rust async");
    let item = new_item(Some(topic.id), card("Ownership moves"));
    vault.add_practice_item(&item).unwrap();

    vault.delete_practice_item(item.id).unwrap();
    let kept = only_trashed(&vault, TrashKind::PracticeItem);
    vault.delete_practice_topic(topic.id).unwrap();
    vault.restore_trashed(kept.id).unwrap();

    let back = vault.practice_item(item.id).unwrap();
    assert_eq!(back, PracticeItem { topic_id: None, ..item });
}

#[test]
fn a_discarded_item_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let file = picture(&vault);
    let item = new_item(None, pictured(file));
    vault.add_practice_item(&item).unwrap();

    vault.discard_practice_item(item.id).unwrap();
    assert!(everything(&vault).is_empty());
    assert!(vault.trashed().unwrap().is_empty());
    assert!(unused(&vault, file));
}

#[test]
fn an_items_files_are_referred_to_until_it_is_gone_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let topic = a_topic(&vault, "Rust async");
    let file = picture(&vault);
    let item = new_item(Some(topic.id), pictured(file));
    vault.add_practice_item(&item).unwrap();
    let owner = RefOwner::new(RefKind::PracticeItem, item.id);

    let uses = vault.file_uses(file).unwrap();
    assert_eq!(uses.len(), 1);
    assert_eq!(uses[0].owner, owner);
    assert_eq!(uses[0].title, item.title());
    assert_eq!(uses[0].when, Some(item.created_at));
    assert_eq!(uses[0].parent, Some(topic.id.to_string()));

    vault.set_file_refs(&owner, &[]).unwrap();
    assert_eq!(vault.rebuild_file_refs().unwrap(), 1);
    assert_eq!(vault.file_uses(file).unwrap()[0].owner, owner);

    // While it can still be put back, the file is still in use.
    vault.delete_practice_item(item.id).unwrap();
    let kept = only_trashed(&vault, TrashKind::PracticeItem);
    assert!(!unused(&vault, file));
    vault.delete_trashed(kept.id).unwrap();
    assert!(unused(&vault, file));
}

#[test]
fn a_deleted_topics_files_are_let_go_of_when_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let topic = a_topic(&vault, "Rust async");
    let file = picture(&vault);
    vault.add_practice_item(&new_item(Some(topic.id), pictured(file))).unwrap();

    vault.delete_practice_topic(topic.id).unwrap();
    let kept = only_trashed(&vault, TrashKind::PracticeTopic);
    assert!(!unused(&vault, file));
    vault.delete_trashed(kept.id).unwrap();
    assert!(unused(&vault, file));
}
