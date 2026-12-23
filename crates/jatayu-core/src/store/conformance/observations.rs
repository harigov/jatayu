//! The observations half of the conformance suite.
//!
//! What a transcript does to its observation is checked with the transcripts,
//! in `meetings.rs`. That the two are written or neither cannot be checked
//! from here, since nothing a caller can hand a conforming store makes it
//! fail half way: the SQLite driver's own tests do that.

use std::collections::BTreeMap;

use super::*;
use crate::measure::{Circumstance, Observation, ObservationQuery, ObservedValue, Origin, context};
use crate::store::observations::ObservationStore;

/// Run the suite. Called by [`run_all`] when the backend has an
/// [`ObservationStore`]; public so a backend under construction can run it
/// alone.
///
/// The store must hold no observations on entry; it is left with none.
pub fn run_observation_suite(store: &dyn JournalStore) {
    eprintln!("--- observation conformance suite ---");
    let observations =
        store.observations().expect("run_observation_suite needs an observation store");

    one_that_is_not_there(observations);
    an_observation_round_trips_and_is_replaced_and_deleted(observations);
    a_key_with_a_colon_in_it(observations);
    listing_is_by_day_and_app_in_order_of_time(observations);
    eprintln!("--- observation suite passed ---");
}

fn observation(id: &str, measure: &str, day: Date, at: &str) -> Observation {
    let at: Timestamp = at.parse().expect("a time");
    Observation {
        origin: Origin { kind: "transcript".into(), id: id.into() },
        at,
        until: None,
        tz: "UTC".into(),
        local_date: day,
        values: BTreeMap::from([(
            measure.to_string(),
            ObservedValue { value: 142.0, method: "voiced.1".into() },
        )]),
        context: BTreeMap::new(),
        projector: 1,
        origin_updated_at: at,
    }
}

fn one_that_is_not_there(store: &dyn ObservationStore) {
    let origin = Origin { kind: "transcript".into(), id: "nobody".into() };
    assert_eq!(store.get_observation(&origin).expect("get_observation"), None);
    store.delete_observation(&origin).expect("deleting a missing observation is a no-op");
    assert!(store.list_observations(&ObservationQuery::default()).unwrap().is_empty());
}

fn an_observation_round_trips_and_is_replaced_and_deleted(store: &dyn ObservationStore) {
    let mut o = observation("one", "meetings.pace", date(2026, 3, 2), "2026-03-02T10:00:00Z");
    o.until = Some("2026-03-02T10:30:00.000001Z".parse().unwrap());
    o.tz = "Asia/Kolkata".into();
    o.values.insert(
        "meetings.pauses".into(),
        ObservedValue { value: 18.25, method: "outline.1".into() },
    );
    o.context = BTreeMap::from([
        (context::MIC.to_string(), Circumstance::Text("Caf\u{e9}; 2=\u{4f1a}".into())),
        (context::PLACE.to_string(), Circumstance::Mixed),
        ("flagged".to_string(), Circumstance::Flag(false)),
    ]);
    o.projector = 7;
    store.put_observation(&o).expect("put_observation");
    assert_eq!(
        store.get_observation(&o.origin).unwrap().as_ref(),
        Some(&o),
        "every field must survive"
    );

    // Replaced whole, and filed under its new day and app.
    let mut again =
        observation("one", "workouts.minutes", date(2026, 3, 9), "2026-03-09T08:00:00Z");
    again.projector = 8;
    store.put_observation(&again).expect("put_observation again");
    assert_eq!(store.get_observation(&o.origin).unwrap().as_ref(), Some(&again));
    assert_eq!(
        store.list_observations(&ObservationQuery::default()).unwrap(),
        vec![again.clone()],
        "one row an origin"
    );
    let old = ObservationQuery::between(o.local_date, o.local_date);
    assert!(store.list_observations(&old).unwrap().is_empty());
    let old_app = ObservationQuery { app: Some("meetings".into()), ..Default::default() };
    assert!(store.list_observations(&old_app).unwrap().is_empty());

    store.delete_observation(&o.origin).expect("delete_observation");
    assert_eq!(store.get_observation(&o.origin).unwrap(), None);
    assert!(store.list_observations(&ObservationQuery::default()).unwrap().is_empty());
}

fn a_key_with_a_colon_in_it(store: &dyn ObservationStore) {
    let day = date(2026, 3, 2);
    let whole = observation("a:b", "meetings.pace", day, "2026-03-02T10:00:00Z");
    let short = observation("a", "meetings.pace", day, "2026-03-02T11:00:00Z");
    store.put_observation(&whole).expect("put_observation");
    store.put_observation(&short).expect("put_observation");

    assert_eq!(store.get_observation(&whole.origin).unwrap().as_ref(), Some(&whole));
    assert_eq!(store.get_observation(&short.origin).unwrap().as_ref(), Some(&short));
    store.delete_observation(&whole.origin).expect("delete_observation");
    assert_eq!(store.get_observation(&whole.origin).unwrap(), None);
    assert_eq!(store.get_observation(&short.origin).unwrap().as_ref(), Some(&short));
    store.delete_observation(&short.origin).expect("cleanup");
}

fn listing_is_by_day_and_app_in_order_of_time(store: &dyn ObservationStore) {
    // `d` happened before `c` and on a later day, as happens between two
    // zones a long way apart, so order by day is not order by time.
    let a = observation("z-a", "meetings.pace", date(2026, 3, 1), "2026-03-01T10:00:00Z");
    let b = observation("y-b", "workouts.minutes", date(2026, 3, 2), "2026-03-02T09:00:00Z");
    let d = observation("x-d", "meetings.pace", date(2026, 3, 4), "2026-03-03T20:00:00Z");
    let c = observation("w-c", "meetings.share", date(2026, 3, 3), "2026-03-04T01:00:00Z");
    for o in [&c, &a, &d, &b] {
        store.put_observation(o).expect("put_observation");
    }

    let list = |from: Option<i8>, to: Option<i8>, app: Option<&str>| {
        let query = ObservationQuery {
            from: from.map(|d| date(2026, 3, d)),
            to: to.map(|d| date(2026, 3, d)),
            app: app.map(str::to_string),
        };
        let found = store.list_observations(&query).expect("list_observations");
        found.into_iter().map(|o| o.origin.id).collect::<Vec<_>>()
    };
    assert_eq!(list(None, None, None), ["z-a", "y-b", "x-d", "w-c"], "in order of time");
    assert_eq!(list(Some(2), Some(3), None), ["y-b", "w-c"], "both days are included");
    assert_eq!(list(Some(3), None, None), ["x-d", "w-c"]);
    assert_eq!(list(None, Some(2), None), ["z-a", "y-b"]);
    assert_eq!(list(None, None, Some("meetings")), ["z-a", "x-d", "w-c"]);
    assert_eq!(list(Some(2), Some(3), Some("meetings")), ["w-c"]);
    assert!(list(None, None, Some("meet")).is_empty(), "an app is matched whole");
    assert!(list(Some(5), None, None).is_empty());

    for o in [&a, &b, &c, &d] {
        store.delete_observation(&o.origin).expect("cleanup");
    }
    assert!(list(None, None, None).is_empty());
}
