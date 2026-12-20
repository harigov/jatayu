//! The pages-of-cards half of the conformance suite: the vault's one sealed
//! record of every arranged page round-trips, and a page put back to its
//! default is absent again.

use super::*;
use crate::board::{BoardCard, BoardId, BoardPage, Boards, CardSize};

/// The arranged pages round-trip: `None` before anything is saved, one page
/// and then two, and a page removed again leaves only the other.
pub fn boards_round_trip(store: &dyn JournalStore) {
    eprintln!("--- boards conformance suite ---");
    assert!(store.boards().unwrap().is_none(), "nothing saved before a page is arranged");

    let now = Timestamp::from_second(1_790_000_000).unwrap();
    let page = |id: &str, kind: &str| BoardPage {
        cards: vec![BoardCard {
            id: id.to_string(),
            kind: kind.to_string(),
            size: CardSize::Large,
            subject: None,
            days: None,
        }],
        introduced: Vec::new(),
        updated_at: now,
    };

    let overview = page("brief:1", "brief");
    let mut one = Boards::default();
    one.set_page(BoardId::Overview, Some(overview.clone()));
    store.put_boards(&one).unwrap();
    assert_eq!(store.boards().unwrap(), Some(one.clone()), "one page comes back as it went in");

    let health = page("healthGlance:1", "healthGlance");
    let mut two = one.clone();
    two.set_page(BoardId::Health, Some(health.clone()));
    store.put_boards(&two).unwrap();
    assert_eq!(store.boards().unwrap(), Some(two.clone()), "two pages come back whole");

    let mut only_health = Boards::default();
    only_health.set_page(BoardId::Health, Some(health.clone()));
    only_health.set_page(BoardId::Overview, None);
    store.put_boards(&only_health).unwrap();
    let back = store.boards().unwrap().expect("a page is still saved");
    assert_eq!(back.page(BoardId::Overview), None, "the removed page is absent again");
    assert_eq!(back.page(BoardId::Health), Some(&health), "the other page is untouched");

    store.put_boards(&Boards::default()).unwrap();
    eprintln!("--- boards conformance suite passed ---");
}
