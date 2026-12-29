use jiff::Timestamp;

use crate::activity::{
    Activity, ActivityBook, ActivityCursor, ActivityKind, ActivityOutcome, ActivityPart,
};
use crate::store::JournalStore;

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_798_000_000 + seconds).expect("a representable time")
}

/// Rows come back newest first and whole, by kind, only what failed, and from
/// where the last page ended; and go by age, sparing one kind.
pub fn activity_round_trips(store: &dyn JournalStore) {
    eprintln!("--- activity conformance suite ---");
    assert!(store.activities(&[], false, None, 10).unwrap().is_empty());
    let mut work = Activity::new(ActivityKind::Work, at(0), "Nightly review: 1 change");
    work.add(ActivityPart::new(at(1), "Moved “Draft the plan” to Thursday"));
    let mut notice = Activity::new(ActivityKind::Notice, at(60), "Dexcom stopped updating");
    notice.outcome = ActivityOutcome::Failed;
    let lock = Activity::new(ActivityKind::Security, at(60), "Unlocked with the password");
    for row in [&work, &notice, &lock] {
        store.put_activity(row).unwrap();
    }
    let cursor = |row: &Activity| Some(ActivityCursor { at: row.at, id: row.id });

    let all = store.activities(&[], false, None, 10).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[2], work, "the oldest is last, and whole");
    let paged = store.activities(&[], false, cursor(&all[0]), 1).unwrap();
    assert_eq!(paged, all[1..2], "two at one moment are each met once");
    let kinds = [ActivityKind::Work, ActivityKind::Notice];
    assert_eq!(store.activities(&kinds, false, None, 10).unwrap(), [notice.clone(), work.clone()]);
    assert_eq!(store.activities(&[], true, None, 10).unwrap(), [notice.clone()]);

    notice.answer = "Later".into();
    store.put_activity(&notice).unwrap();
    assert_eq!(store.activity(notice.id).unwrap(), Some(notice), "replaced, not added");
    assert_eq!(store.activity(crate::id::ActivityId::new()).unwrap(), None);

    assert_eq!(store.purge_activity(Some(at(60)), None).unwrap(), 1, "only what is older");
    assert_eq!(store.purge_activity(None, Some(ActivityKind::Security)).unwrap(), 1);
    assert_eq!(store.activities(&[], false, None, 10).unwrap(), [lock]);
    assert_eq!(store.purge_activity(None, None).unwrap(), 1);

    assert_eq!(store.activity_book().unwrap(), ActivityBook::default());
    let book = ActivityBook { keep_days: Some(90), begun_at: Some(at(0)), cleared_at: Some(at(1)) };
    store.put_activity_book(&book).unwrap();
    assert_eq!(store.activity_book().unwrap(), book);
    store.put_activity_book(&ActivityBook::default()).unwrap();
}
