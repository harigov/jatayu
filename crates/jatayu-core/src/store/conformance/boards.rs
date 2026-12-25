//! The pages-of-cards half of the conformance suite: the vault's one sealed
//! record of every arranged page round-trips, and a page put back to its
//! default is absent again. And the custom cards, a record each.

use super::*;
use crate::board::custom::CustomCard;
use crate::board::{BoardCard, BoardId, BoardPage, Boards, CardSize};
use crate::websearch::video_book::{KnownVideo, VideoBook};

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

/// Custom cards round-trip whole, oldest first; saving one again replaces it,
/// and deleting one leaves the others.
pub fn custom_cards_round_trip(store: &dyn JournalStore) {
    eprintln!("--- custom cards conformance suite ---");
    assert!(store.custom_cards().unwrap().is_empty());

    let at = |seconds: i64| Timestamp::from_second(1_790_000_000 + seconds).unwrap();
    let mut quote = CustomCard::new("A line for the day", at(0));
    quote.html =
        "<style>p { margin: 0 }</style><div data-show=\"daily\"><p>«Être»</p></div>".into();
    let mut art = CustomCard::new("Mondrian", at(1));
    art.heading = true;
    store.put_custom_card(&art).unwrap();
    store.put_custom_card(&quote).unwrap();
    assert_eq!(store.custom_cards().unwrap(), vec![quote.clone(), art.clone()], "oldest first");

    quote.html = "<p>Another</p>".into();
    quote.updated_at = at(60);
    store.put_custom_card(&quote).unwrap();
    assert_eq!(store.custom_cards().unwrap(), vec![quote.clone(), art.clone()], "replaced");

    store.delete_custom_card(quote.id).unwrap();
    assert_eq!(store.custom_cards().unwrap(), vec![art.clone()]);
    store.delete_custom_card(art.id).unwrap();
    eprintln!("--- custom cards conformance suite passed ---");
}

/// The video book round-trips whole, and the sweep of blobs nothing refers to
/// leaves the pictures in it.
pub fn video_book_round_trips(store: &dyn JournalStore) {
    eprintln!("--- video book conformance suite ---");
    assert_eq!(store.video_book().unwrap(), VideoBook::default(), "empty until one is kept");

    let picture = store.put_blob(b"a video's picture").unwrap();
    let mut book = VideoBook::default();
    book.keep(KnownVideo {
        id: "Q9NqGd7464U".into(),
        title: "How to Tie a Bowline".into(),
        by: "NightHawkInLight".into(),
        seconds: Some(78),
        plays: true,
        picture: Some(picture),
    });
    store.put_video_book(&book).unwrap();
    assert_eq!(store.video_book().unwrap(), book);
    store.collect_garbage(std::time::Duration::ZERO).unwrap();
    assert!(store.get_blob(picture).is_ok(), "a picture the book holds is not swept up");

    store.put_video_book(&VideoBook::default()).unwrap();
    store.collect_garbage(std::time::Duration::ZERO).unwrap();
    assert!(store.get_blob(picture).is_err(), "and one it let go of is");
    eprintln!("--- video book conformance suite passed ---");
}
