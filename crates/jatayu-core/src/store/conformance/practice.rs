//! The Practice half of the conformance suite: topics, and the cards, cases,
//! rounds of questions and chapters in them.

use super::*;
use crate::id::{FileId, PracticeItemId, PracticeTopicId};
use crate::practice::{
    CaseMode, ImportMakes, PracticeBody, PracticeCard, PracticeCase, PracticeContent, PracticeGaps,
    PracticeImport, PracticeItem, PracticeKind, PracticeOrigin, PracticeQuestion, PracticeSet,
    PracticeTopic, PracticeWork, Rung, SetFrom,
};
use crate::store::practice::{PracticeQuery, PracticeStore};

/// Everything a backend must do with Practice.
pub fn run_practice_suite(store: &dyn PracticeStore) {
    eprintln!("--- practice conformance suite ---");

    practice_starts_empty(store);
    topics_and_every_kind_of_item_round_trip(store);
    missing_practice_records_are_not_found(store);
    practice_put_is_idempotent(store);
    many_items_are_saved_and_deleted_at_once(store);
    items_are_queried_by_topic_unsorted_kind_and_work(store);
    practice_lists_are_oldest_first(store);
    deleting_a_topic_takes_its_items_and_no_others(store);

    practice_cleanup(store);
    eprintln!("--- practice suite passed ---");
}

fn practice_cleanup(store: &dyn PracticeStore) {
    for item in store.list_practice_items(&PracticeQuery::default()).expect("list_practice_items") {
        store.delete_practice_item(item.id).expect("delete_practice_item");
    }
    for topic in store.list_practice_topics().expect("list_practice_topics") {
        store.delete_practice_topic(topic.id).expect("delete_practice_topic");
    }
    practice_starts_empty(store);
}

fn practice_starts_empty(store: &dyn PracticeStore) {
    assert!(store.list_practice_topics().unwrap().is_empty());
    assert!(store.list_practice_items(&PracticeQuery::default()).unwrap().is_empty());
}

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_700_000_000 + second).unwrap()
}

fn topic(store: &dyn PracticeStore, name: &str, second: i64) -> PracticeTopic {
    let topic = PracticeTopic::new(name, at(second));
    store.put_practice_topic(&topic).expect("put_practice_topic");
    topic
}

fn item(
    store: &dyn PracticeStore,
    topic_id: Option<PracticeTopicId>,
    body: PracticeBody,
    second: i64,
) -> PracticeItem {
    let item = PracticeItem::new(topic_id, PracticeOrigin::Written, body, at(second));
    store.put_practice_item(&item).expect("put_practice_item");
    item
}

fn card() -> PracticeBody {
    PracticeBody::Card(PracticeCard::new("Ownership moves"))
}

fn case() -> PracticeBody {
    PracticeBody::Case(PracticeCase::new(CaseMode::Decide, "pricing"))
}

fn ids(items: &[PracticeItem]) -> Vec<PracticeItemId> {
    items.iter().map(|i| i.id).collect()
}

fn topics_and_every_kind_of_item_round_trip(store: &dyn PracticeStore) {
    let mut kept = PracticeTopic::new("Rust async", at(0));
    kept.aim = "Say why a future has to be pinned.".into();
    kept.skills = vec!["Names the trade-off".into()];
    kept.notes = "- mixes up Send and Sync".into();
    kept.paused = true;
    store.put_practice_topic(&kept).expect("put_practice_topic");
    assert_eq!(store.get_practice_topic(kept.id).unwrap(), kept);

    let mut asked = PracticeCard::new("Ownership moves");
    asked.questions = vec![PracticeQuestion {
        rung: Rung::Recall,
        ask: PracticeContent::text("What happens on assignment?"),
        answer: PracticeContent::text("The value moves."),
        mistakes: vec!["It is copied.".into()],
    }];
    let bodies = [
        PracticeBody::Card(asked),
        case(),
        PracticeBody::Gaps(PracticeGaps::new("lifetimes")),
        PracticeBody::Import(PracticeImport {
            file_id: FileId::new(),
            section: Some(3),
            label: "A book, chapter 4".into(),
            make: ImportMakes::Cards,
        }),
        PracticeBody::Set(PracticeSet::new("poker", SetFrom::Web)),
    ];
    for body in bodies {
        let mut one = item(store, Some(kept.id), body, 1);
        assert_eq!(store.get_practice_item(one.id).unwrap(), one);

        one.work = Some(PracticeWork::Prepare);
        one.failure = Some("The model could not be reached.".into());
        one.unseen = true;
        one.updated_at = at(2);
        store.put_practice_item(&one).expect("put_practice_item");
        assert_eq!(store.get_practice_item(one.id).unwrap(), one, "a change must round trip");
    }

    practice_cleanup(store);
}

fn missing_practice_records_are_not_found(store: &dyn PracticeStore) {
    super::assert_not_found(store.get_practice_topic(PracticeTopicId::new()));
    super::assert_not_found(store.get_practice_item(PracticeItemId::new()));
    store
        .delete_practice_topic(PracticeTopicId::new())
        .expect("deleting a missing topic is a no-op");
    store.delete_practice_item(PracticeItemId::new()).expect("deleting a missing item is a no-op");
}

fn practice_put_is_idempotent(store: &dyn PracticeStore) {
    let one = topic(store, "Twice", 0);
    store.put_practice_topic(&one).expect("second put");
    let inside = item(store, Some(one.id), card(), 1);
    store.put_practice_item(&inside).expect("second put");
    assert_eq!(store.list_practice_topics().unwrap().len(), 1, "saving twice leaves one");
    assert_eq!(store.list_practice_items(&PracticeQuery::default()).unwrap().len(), 1);

    store.delete_practice_item(inside.id).expect("delete_practice_item");
    super::assert_not_found(store.get_practice_item(inside.id));
    store.delete_practice_item(inside.id).expect("deleting it again is a no-op");
    practice_cleanup(store);
}

fn many_items_are_saved_and_deleted_at_once(store: &dyn PracticeStore) {
    let one = topic(store, "Many", 0);
    let mut deck: Vec<PracticeItem> = (0..1_200)
        .map(|n| PracticeItem::new(Some(one.id), PracticeOrigin::Written, card(), at(n)))
        .collect();
    store.put_practice_items(&deck).expect("put_practice_items");
    let all = || store.list_practice_items(&PracticeQuery::default()).unwrap();
    assert_eq!(all(), deck);

    // Saving some of them again changes those and adds none.
    deck[3].unseen = true;
    store.put_practice_items(&deck[..5]).expect("second put");
    store.put_practice_items(&[]).expect("none at all is a no-op");
    assert_eq!(all(), deck);

    let mut gone = ids(&deck[1..]);
    gone.push(PracticeItemId::new());
    store.delete_practice_items(&gone).expect("one that is missing is passed over");
    store.delete_practice_items(&[]).expect("none at all is a no-op");
    assert_eq!(all(), deck[..1]);
    practice_cleanup(store);
}

fn items_are_queried_by_topic_unsorted_kind_and_work(store: &dyn PracticeStore) {
    let one = topic(store, "One", 0);
    let two = topic(store, "Two", 1);
    let first = item(store, Some(one.id), card(), 2);
    let second = item(store, Some(two.id), case(), 3);
    let loose = item(store, None, card(), 4);
    let mut waiting = item(store, Some(one.id), case(), 5);
    waiting.work = Some(PracticeWork::Mark);
    store.put_practice_item(&waiting).expect("put_practice_item");

    let list = |query: PracticeQuery| ids(&store.list_practice_items(&query).unwrap());
    assert_eq!(list(PracticeQuery::topic(one.id)), [first.id, waiting.id]);
    assert_eq!(list(PracticeQuery { unsorted: true, ..Default::default() }), [loose.id]);
    assert_eq!(
        list(PracticeQuery { unsorted: true, topic_id: Some(one.id), ..Default::default() }),
        [loose.id],
        "unsorted passes the topic over"
    );
    assert_eq!(
        list(PracticeQuery { kinds: vec![PracticeKind::Case], ..Default::default() }),
        [second.id, waiting.id]
    );
    assert_eq!(
        list(PracticeQuery {
            topic_id: Some(one.id),
            kinds: vec![PracticeKind::Card],
            ..Default::default()
        }),
        [first.id]
    );
    assert_eq!(list(PracticeQuery::working()), [waiting.id]);

    // Work that is done leaves the queue.
    waiting.work = None;
    store.put_practice_item(&waiting).expect("put_practice_item");
    assert!(list(PracticeQuery::working()).is_empty());

    practice_cleanup(store);
}

fn practice_lists_are_oldest_first(store: &dyn PracticeStore) {
    let later = topic(store, "Later", 10);
    let earlier = topic(store, "Earlier", 0);
    let names: Vec<PracticeTopicId> =
        store.list_practice_topics().unwrap().iter().map(|t| t.id).collect();
    assert_eq!(names, [earlier.id, later.id]);

    let newest = item(store, None, card(), 30);
    let oldest = item(store, None, card(), 20);
    let all = store.list_practice_items(&PracticeQuery::default()).unwrap();
    assert_eq!(ids(&all), [oldest.id, newest.id]);

    practice_cleanup(store);
}

fn deleting_a_topic_takes_its_items_and_no_others(store: &dyn PracticeStore) {
    let doomed = topic(store, "Doomed", 0);
    let other = topic(store, "Other", 1);
    item(store, Some(doomed.id), card(), 2);
    item(store, Some(doomed.id), case(), 3);
    let elsewhere = item(store, Some(other.id), card(), 4);
    let loose = item(store, None, card(), 5);

    store.delete_practice_topic(doomed.id).expect("delete_practice_topic");

    super::assert_not_found(store.get_practice_topic(doomed.id));
    assert_eq!(store.get_practice_topic(other.id).unwrap(), other);
    let left = store.list_practice_items(&PracticeQuery::default()).unwrap();
    assert_eq!(ids(&left), [elsewhere.id, loose.id]);

    practice_cleanup(store);
}
