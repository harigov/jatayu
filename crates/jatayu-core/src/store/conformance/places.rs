//! The names-of-places half of the conformance suite: the vault's one sealed
//! record of what somebody calls the places they go to round-trips.

use super::*;
use crate::going::named::{PlaceName, PlaceNames};

/// `None` before a place is named, then the names as they went in, and again
/// with one fewer.
pub fn place_names_round_trip(store: &dyn JournalStore) {
    eprintln!("--- place names conformance suite ---");
    assert!(store.place_names().unwrap().is_none(), "nothing saved before a place is named");

    let named = |says: &str, app: Option<&str>, stands_for: &str| PlaceName {
        says: says.into(),
        app: app.map(str::to_string),
        stands_for: stands_for.into(),
        since: Timestamp::from_second(1_790_000_000).unwrap(),
    };
    let mut names = PlaceNames::default();
    names.call(named("browser", Some("Paseo"), "browser workspace")).unwrap();
    names.call(named("GitHub PRs", None, "https://github.com/pulls")).unwrap();
    store.put_place_names(&names).unwrap();
    assert_eq!(store.place_names().unwrap(), Some(names.clone()), "they come back as they went in");

    assert!(names.forget("browser", Some("Paseo")));
    store.put_place_names(&names).unwrap();
    assert_eq!(store.place_names().unwrap(), Some(names), "a forgotten one stays forgotten");

    store.put_place_names(&PlaceNames::default()).unwrap();
    eprintln!("--- place names conformance suite passed ---");
}
