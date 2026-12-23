//! The Recently deleted half of the conformance suite: keeping an entry,
//! reading it back, listing newest first, forgetting it, and finding what is
//! older than a cutoff for the hourly sweep.

use super::*;
use crate::error::Error;
use crate::id::TrashId;
use crate::trash::{TrashEntry, TrashKind, TrashSummary, Trashed};

/// Everything a backend that keeps Recently deleted must do with it.
///
/// A backend that keeps none (`keeps_trash` false) answers `Unsupported` to a
/// put, which is what the vault reads as "delete as before"; that is all that
/// is asked of it.
pub fn run_trash_suite(store: &dyn JournalStore) {
    eprintln!("--- trash conformance suite ---");

    if !store.keeps_trash() {
        assert!(
            matches!(store.put_trashed(&entry(1_000, "Plan")), Err(Error::Unsupported(_))),
            "a backend that keeps no trash says so when asked to keep some"
        );
        assert!(store.list_trashed().unwrap().is_empty());
        eprintln!("--- trash suite passed (backend keeps none) ---");
        return;
    }

    trash_starts_empty(store);
    an_entry_round_trips(store);
    keeping_an_entry_twice_leaves_one(store);
    a_missing_entry_is_not_found_and_forgetting_it_is_fine(store);
    entries_list_newest_first_without_their_payloads(store);
    the_sweep_finds_what_is_at_or_before_the_cutoff(store);
    garbage_collection_keeps_what_recently_deleted_holds(store);

    trash_cleanup(store);
    eprintln!("--- trash suite passed ---");
}

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

/// A memory's entry, deleted at `second`. A memory is the smallest payload;
/// what a store does with a payload does not depend on its kind.
fn entry(second: i64, title: &str) -> TrashEntry {
    let memory = Memory::new(format!("{title}, as it was"));
    TrashEntry {
        summary: TrashSummary {
            id: TrashId::new(),
            kind: TrashKind::Memory,
            record_id: memory.id.to_string(),
            title: title.to_string(),
            detail: Some("with a note".to_string()),
            deleted_at: at(second),
            purge_at: None,
        },
        payload: Trashed::Memory(crate::trash::agent::TrashedMemory { memory }),
    }
}

fn trash_cleanup(store: &dyn JournalStore) {
    for s in store.list_trashed().expect("list") {
        store.delete_trashed(s.id).expect("delete_trashed");
    }
    assert!(store.list_trashed().unwrap().is_empty(), "cleanup left entries behind");
}

fn trash_starts_empty(store: &dyn JournalStore) {
    assert!(store.list_trashed().unwrap().is_empty());
    assert!(store.trashed_before(at(i64::from(i32::MAX))).unwrap().is_empty());
}

fn an_entry_round_trips(store: &dyn JournalStore) {
    let e = entry(1_000, "Plan");
    store.put_trashed(&e).expect("put_trashed");
    let back = store.get_trashed(e.summary.id).expect("get_trashed");
    assert_eq!(back.summary, e.summary);
    assert_eq!(back.payload.kind(), TrashKind::Memory);
    match (&back.payload, &e.payload) {
        (Trashed::Memory(a), Trashed::Memory(b)) => assert_eq!(a.memory.id, b.memory.id),
        _ => panic!("the payload came back as another kind"),
    }
    store.delete_trashed(e.summary.id).unwrap();
}

fn keeping_an_entry_twice_leaves_one(store: &dyn JournalStore) {
    let mut e = entry(2_000, "Twice");
    store.put_trashed(&e).unwrap();
    e.summary.title = "Twice, renamed".into();
    store.put_trashed(&e).unwrap();
    let list = store.list_trashed().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "Twice, renamed");
    store.delete_trashed(e.summary.id).unwrap();
}

fn a_missing_entry_is_not_found_and_forgetting_it_is_fine(store: &dyn JournalStore) {
    let id = TrashId::new();
    assert!(matches!(store.get_trashed(id), Err(Error::NotFound { .. })));
    store.delete_trashed(id).expect("forgetting what is not there is not an error");
}

fn entries_list_newest_first_without_their_payloads(store: &dyn JournalStore) {
    let old = entry(3_000, "Old");
    let mid = entry(4_000, "Middle");
    let new = entry(5_000, "New");
    // Kept out of order, so the order is the store's and not insertion's.
    for e in [&mid, &new, &old] {
        store.put_trashed(e).unwrap();
    }
    let list = store.list_trashed().unwrap();
    let titles: Vec<&str> = list.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["New", "Middle", "Old"]);
    assert_eq!(list[0], new.summary, "a listed summary is the one that was kept");

    store.delete_trashed(mid.summary.id).unwrap();
    let titles: Vec<String> = store.list_trashed().unwrap().into_iter().map(|s| s.title).collect();
    assert_eq!(titles, ["New", "Old"]);
    for e in [&new, &old] {
        store.delete_trashed(e.summary.id).unwrap();
    }
}

fn the_sweep_finds_what_is_at_or_before_the_cutoff(store: &dyn JournalStore) {
    let first = entry(6_000, "First");
    let second = entry(7_000, "Second");
    let third = entry(8_000, "Third");
    for e in [&third, &first, &second] {
        store.put_trashed(e).unwrap();
    }
    assert!(store.trashed_before(at(5_999)).unwrap().is_empty());
    assert_eq!(store.trashed_before(at(6_000)).unwrap(), [first.summary.id], "the cutoff counts");
    assert_eq!(
        store.trashed_before(at(7_500)).unwrap(),
        [first.summary.id, second.summary.id],
        "oldest first"
    );
    assert_eq!(store.trashed_before(at(9_000)).unwrap().len(), 3);
    for e in [&first, &second, &third] {
        store.delete_trashed(e.summary.id).unwrap();
    }
}

/// A picture that only something in Recently deleted still points at must
/// survive the garbage collector.
///
/// Every record that can hold a blob is deleted here the way the vault
/// deletes it: kept as a trash entry and nowhere else. A walk that reads
/// only live records takes the blob a day later, and putting the record
/// back then finds the picture gone.
fn garbage_collection_keeps_what_recently_deleted_holds(store: &dyn JournalStore) {
    if !store.capabilities().blobs {
        eprintln!("  (no blobs; skipping what Recently deleted holds)");
        return;
    }
    // Whatever an earlier suite left unreferenced goes first, so the counts
    // below are this test's alone.
    store.collect_garbage(std::time::Duration::ZERO).unwrap();

    let blob = |what: &str| store.put_blob(what.as_bytes()).expect("put_blob");
    let picture_in = |id: BlobId| {
        RichDoc(json!({
            "type": "doc",
            "content": [{"type": MEDIA_NODE, "attrs": {"blob": id.to_hex(), "kind": "image"}}]
        }))
    };
    let attached = |id: BlobId| Attachment {
        blob: id,
        kind: MediaKind::Image,
        mime: "image/jpeg".into(),
        filename: "picture.jpg".into(),
        byte_len: 1,
        width: None,
        height: None,
        duration_ms: None,
        caption: String::new(),
    };
    let covered = |id: BlobId| {
        let mut item = Item::new(KindId::new(), "Dune");
        item.cover = Some(id);
        item
    };

    let held: Vec<BlobId> = [
        "in a note",
        "beside a note",
        "in an entry",
        "beside an entry",
        "in a journal's entry",
        "beside a journal's entry",
        "sent to the assistant",
        "an item's cover",
        "a shelved item's cover",
        "a workout's route",
    ]
    .iter()
    .map(|what| blob(what))
    .collect();

    let mut note = Note::new("Illustrated");
    note.body = picture_in(held[0]);
    note.attachments = vec![attached(held[1])];

    let journal = Journal::new("Trips");
    let illustrated = |body: BlobId, beside: BlobId| {
        let mut entry = Entry::new(journal.id, "UTC");
        entry.body = picture_in(body);
        entry.attachments = vec![attached(beside)];
        entry
    };

    let conversation = Conversation::new();
    let sent =
        Message::user(conversation.id, "what is this?").with_attachments(vec![attached(held[6])]);

    let workout = crate::health::Workout {
        id: crate::id::WorkoutId::new(),
        activity: crate::health::Activity::Walking,
        name: String::new(),
        start: at(0),
        end: at(600),
        offset_min: 0,
        active_energy_kcal: None,
        total_energy_kcal: None,
        distance_m: None,
        elevation_up_m: None,
        avg_hr: None,
        max_hr: None,
        effort: None,
        indoor: None,
        source: String::new(),
        source_id: None,
        external_id: String::new(),
        route: Some(held[9]),
        note: String::new(),
        exercises: Vec::new(),
        key: "trashed".into(),
        hidden: false,
        created_at: at(0),
        updated_at: at(0),
    };

    let payloads = [
        Trashed::Note(crate::trash::notes::TrashedNote {
            note,
            transcript: None,
            recordings: Vec::new(),
        }),
        Trashed::Entry(crate::trash::notes::TrashedEntry {
            entry: illustrated(held[2], held[3]),
            readings: Vec::new(),
        }),
        Trashed::Journal(crate::trash::notes::TrashedJournal {
            entries: vec![illustrated(held[4], held[5])],
            journal,
            readings: Vec::new(),
        }),
        Trashed::Conversation(crate::trash::agent::TrashedConversation {
            conversation,
            messages: vec![sent],
        }),
        Trashed::Item(crate::trash::library::TrashedItem {
            item: covered(held[7]),
            logs: Vec::new(),
        }),
        Trashed::Shelf(crate::trash::library::TrashedShelf {
            shelf: Kind::new("gc-trash", "Books", "Book"),
            items: vec![covered(held[8])],
            logs: Vec::new(),
        }),
        Trashed::Workout(crate::trash::health::TrashedWorkout { workout }),
    ];
    let ids: Vec<TrashId> = payloads
        .into_iter()
        .map(|payload| {
            let mut e = entry(9_000, "Deleted");
            e.summary.kind = payload.kind();
            e.payload = payload;
            store.put_trashed(&e).expect("put_trashed");
            e.summary.id
        })
        .collect();

    let orphan = blob("nobody's picture");
    let removed = store.collect_garbage(std::time::Duration::ZERO).expect("collect_garbage");
    for (i, id) in held.iter().enumerate() {
        assert!(store.has_blob(*id).unwrap(), "blob {i} is only deleted, not gone");
    }
    assert!(!store.has_blob(orphan).unwrap());
    assert_eq!(removed, 1, "exactly the unreferenced blob should be collected");

    // ...and each stops being held when its entry is deleted for good.
    for id in ids {
        store.delete_trashed(id).unwrap();
    }
    assert_eq!(
        store.collect_garbage(std::time::Duration::ZERO).unwrap(),
        held.len() as u64,
        "what nothing holds is collectable"
    );
}
