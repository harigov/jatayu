//! Decks made by Anki's own library, in the layouts it writes, each card held
//! against what Anki itself renders of it (`decks/gold.json`).

use jatayu_service_docs::decks::{
    self, Deck, DeckCard, DeckKind, Due, LeftOutKind, Limits, Media, Schedule, Side,
};
use serde_json::Value;

fn file(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/decks/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn read(name: &str) -> Deck {
    decks::read(&file(name), None, Limits::COMPUTER).unwrap()
}

fn gold() -> Vec<Value> {
    serde_json::from_slice(&file("gold.json")).unwrap()
}

/// Take out of `text` each piece from `open` to the next `close`.
fn without(text: &str, open: &str, close: &str) -> String {
    let mut text = text.to_string();
    while let Some(start) = text.find(open) {
        let Some(end) = text[start..].find(close) else { break };
        text.replace_range(start..start + end + close.len(), "");
    }
    text
}

/// One side as Anki renders it, less what is not on ours: its styles, scripts,
/// the hint's link, and for a back the front.
fn anki_side(card: &Value, back: bool) -> String {
    let html = card[if back { "a" } else { "q" }].as_str().unwrap();
    let html = html.split_once("<hr id=answer>").map_or(html, |(_, after)| after);
    let mut html = without(html, "<style>", "</style>");
    html = without(&html, "<script>", "</script>");
    html = without(&html, "<a class=hint", "</a>");
    // With LaTeX not set up, Anki shows a broken picture; ours keeps what was
    // typed.
    if let Some(start) = html.find("<img class=latex") {
        html.replace_range(start.., "[latex]x_1[/latex]");
    }
    html.replace("[[type:Back]]", if back { "comer" } else { "" })
}

/// The words of HTML, with no space at all, so that where lines break does not
/// count.
fn html_words(html: &str) -> String {
    let html = html.replace("<rt>", "(").replace("</rt>", ")");
    let mut text = String::new();
    let mut tag = false;
    for ch in html.chars() {
        match ch {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => text.push(ch),
            _ => {}
        }
    }
    for n in 0..2 {
        text = text.replace(&format!("[anki:play:q:{n}]"), "");
        text = text.replace(&format!("[anki:play:a:{n}]"), "");
    }
    text.replace("&uacute;", "ú")
        .replace("&amp;", "&")
        .replace("...", "…")
        .split_whitespace()
        .collect()
}

/// The words of our Markdown, the same way.
fn markdown_words(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let chars: Vec<char> = line.strip_prefix("- ").unwrap_or(line).chars().collect();
        let (mut at, mut code) = (0, false);
        while at < chars.len() {
            let ch = chars[at];
            let inside = at > 0
                && chars[at - 1].is_alphanumeric()
                && chars.get(at + 1).is_some_and(|c| c.is_alphanumeric());
            match ch {
                '`' => code = !code,
                '\\' if !code && chars.get(at + 1).is_some_and(char::is_ascii_punctuation) => {
                    at += 1;
                    out.push(chars[at]);
                }
                '*' if !code => {}
                '_' if !code && !inside => {}
                _ => out.push(ch),
            }
            at += 1;
        }
    }
    out.split_whitespace().collect()
}

/// The media Anki's rendering of a side names that can come.
fn anki_media(html: &str) -> Vec<String> {
    let mut names: Vec<String> = html
        .split("<img src=\"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"'))
        .map(|(name, _)| name.to_string())
        .filter(|name| {
            !name.starts_with("https:") && !name.ends_with(".svg") && name != "missing.png"
        })
        .collect();
    if html.contains("[anki:play:") {
        names.push("gato.wav".into());
    }
    names
}

fn names(side: &Side) -> Vec<String> {
    side.media.iter().map(|medium| medium.name.clone()).collect()
}

fn card<'a>(deck: &'a Deck, gold: &Value) -> &'a DeckCard {
    let ord = gold["ord"].as_u64().unwrap() as u32;
    deck.cards
        .iter()
        .find(|c| c.note == gold["guid"].as_str().unwrap() && c.ord == ord)
        .unwrap_or_else(|| panic!("no card for {} {ord}", gold["guid"]))
}

/// Every card but the one that hides parts of a picture, held against Anki's.
/// `scheduled` is false for a deck exported without its history.
fn matches_anki(name: &str, scheduled: bool) {
    let deck = read(name);
    let gold = gold();
    let wanted: Vec<&Value> = gold.iter().filter(|c| c["nt"] != "Image Occlusion").collect();
    assert_eq!(deck.kind, DeckKind::Anki, "{name}");
    assert_eq!(deck.cards.len(), wanted.len(), "{name}");
    assert_eq!(deck.table, None);

    for gold in wanted {
        let card = card(&deck, gold);
        let about = format!("{name}: {} {}", gold["guid"], card.ord);
        for (back, side) in [(false, &card.front), (true, &card.back)] {
            let anki = anki_side(gold, back);
            assert_eq!(markdown_words(&side.text), html_words(&anki), "{about}, back {back}");
            assert_eq!(names(side), anki_media(&anki), "{about}, back {back}");
        }
        let tags: Vec<&str> =
            gold["tags"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
        assert_eq!(card.tags, tags, "{about}");

        let mut deck_name = gold["deck"].as_str().unwrap();
        // Without its history, the card in a filtered deck is left there.
        let filtered = gold["due"].as_i64() == Some(-100_000);
        if filtered && !scheduled {
            deck_name = "Cram";
        }
        assert_eq!(deck.decks[card.deck as usize].name, deck_name, "{about}");

        if !scheduled {
            assert_eq!(card.schedule, Schedule::New, "{about}");
            assert!(!card.suspended, "{about}");
            assert_eq!(card.answers, 0, "{about}");
            continue;
        }
        assert_eq!(card.suspended, gold["queue"] == -1, "{about}");
        let kind = gold["type"].as_i64().unwrap();
        assert_eq!(card.answers, if kind == 0 { 0 } else { 5 }, "{about}");
        // The filtered card's own day is 7 days from the day it was made on.
        let due = if filtered { 407 } else { gold["due"].as_i64().unwrap() };
        match (kind, &card.schedule) {
            (0, Schedule::New) => {}
            (1, Schedule::Learning { due: at }) => assert_eq!(*at, Due::At(due), "{about}"),
            (2, Schedule::Review { due: day, interval, .. }) => {
                assert_eq!(*day, Due::Day(due), "{about}");
                assert_eq!(i64::from(*interval), gold["ivl"].as_i64().unwrap(), "{about}");
            }
            (_, other) => panic!("{about}: {other:?}"),
        }
    }

    for what in [
        LeftOutKind::Occlusion,
        LeftOutKind::MissingMedia,
        LeftOutKind::OtherMedia,
        LeftOutKind::RemoteMedia,
    ] {
        let count = deck.left_out.iter().find(|left| left.what == what).map(|left| left.count);
        assert_eq!(count, Some(1), "{name}: {what:?}");
    }
    assert_eq!(deck.left_out.len(), 4, "{name}");
    assert_eq!(deck.name, "", "{name}");
    assert_eq!(deck.decks.iter().map(|d| d.cards as usize).sum::<usize>(), deck.cards.len());
    let new = deck.cards.iter().take_while(|c| c.schedule == Schedule::New).count();
    assert!(deck.cards[new..].iter().all(|c| c.schedule != Schedule::New), "{name}");
}

#[test]
fn the_old_layout() {
    matches_anki("legacy.apkg", true);
}

#[test]
fn the_newest_layout_and_not_the_card_that_says_to_update() {
    matches_anki("latest.apkg", true);
}

#[test]
fn a_whole_collection() {
    matches_anki("all.colpkg", true);
}

#[test]
fn a_deck_shared_without_its_history() {
    matches_anki("shared.apkg", false);
}

#[test]
fn one_deck_is_called_what_it_is() {
    let deck = read("one.apkg");
    assert_eq!(deck.name, "Japanese");
    assert_eq!(deck.cards.len(), 4);
    assert_eq!(deck.decks.len(), 1);
    assert!(deck.left_out.is_empty());
    let gold = gold();
    for gold in gold.iter().filter(|c| c["deck"] == "Japanese") {
        let card = card(&deck, gold);
        assert_eq!(markdown_words(&card.front.text), html_words(&anki_side(gold, false)));
        assert_eq!(markdown_words(&card.back.text), html_words(&anki_side(gold, true)));
    }
}

/// Our cards that Anki made from the note type `nt`, as its `ord`th.
fn of_type<'a>(deck: &'a Deck, nt: &str, ord: u64) -> Vec<&'a DeckCard> {
    let gold = gold();
    let made = gold.iter().filter(|c| c["nt"] == nt && c["ord"] == ord);
    made.map(|gold| card(deck, gold)).collect()
}

#[test]
fn memory_titles_and_formulas() {
    let deck = read("latest.apkg");
    let titles: Vec<&str> = deck.cards.iter().map(|c| c.title.as_str()).collect();
    for title in ["Yo hablo y tú hablas.", "Nested: a b c", "mapa ñ.png", "a tone", "to eat"] {
        assert!(titles.contains(&title), "{title} is not in {titles:?}");
    }
    let reversed = of_type(&deck, "Basic (and reversed card)", 0)[0];
    let Schedule::Review { ease, fsrs, last, .. } = reversed.schedule else {
        panic!("{:?}", reversed.schedule)
    };
    assert_eq!((ease, fsrs, last), (1.3, Some((14.5, 7.25)), Some(1_797_522_598)));
    // Answered 18 days before the deck was made, 400 days after its first.
    let gato = of_type(&deck, "Basic", 0).into_iter().find(|c| c.front.text == "el gato").unwrap();
    let Schedule::Review { fsrs: None, last: Some(last), .. } = gato.schedule else {
        panic!("{:?}", gato.schedule)
    };
    assert_eq!((last - deck.made) / 86_400, 382);
    assert!(deck.cards.iter().any(|c| c.front.text == r"Solve `\(a_i^2 = b_i\)`"));
}

#[test]
fn media_come_out_one_at_a_time() {
    for name in ["legacy.apkg", "latest.apkg", "all.colpkg"] {
        let bytes = file(name);
        let mut media = Media::open(&bytes, Limits::COMPUTER).unwrap();
        let picture = media.read("mapa ñ.png").unwrap();
        assert!(picture.starts_with(b"\x89PNG"), "{name}");
        assert_eq!(media.size("mapa ñ.png"), Some(picture.len() as u64), "{name}");
        assert!(media.read("gato.wav").unwrap().starts_with(b"RIFF"), "{name}");
        assert!(media.read("gato.png").unwrap().starts_with(b"\x89PNG"), "{name}");
        assert_eq!(media.size("missing.png"), None);
        assert_eq!(media.read("collection.anki2"), None);
    }
}
