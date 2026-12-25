//! Whose clock a time is on.
//!
//! "Saturday at 6" from a mother in Amman is ten in the morning in Toronto, and
//! "I land at 3:05" is wrong for whoever is waiting two hours west. A small model
//! passes over both. So the clock a time was said to be on is read with the time
//! ([`super::times`]), the other person's zone is worked out here from what is
//! known of them, and the adding up is done before the model is asked.
//!
//! Where somebody is comes from two places. Their mail's `Date` header carries the
//! offset of the machine it was sent from: always there, right for somebody
//! travelling, and good until one of the clocks concerned next changes. Their
//! contact card may say ("Lives in Lisbon", "Pacific time"), and a zone from there
//! knows about summer time. Neither is guessed at: with nothing to go by, a
//! message is written as it was before there was this.

use std::collections::HashMap;
use std::sync::LazyLock;

use jiff::civil::Time;
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp};

use super::times::Named;

/// Whose clock a time was said to be on, as far as the words beside it tell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum OnClock {
    /// Nothing says: "Saturday at 6".
    #[default]
    Unsaid,
    /// The writer's own: "6 my time", "at 3 here".
    Writers,
    /// The reader's: "6 your time".
    Readers,
    /// One that was named: "3pm ET", "10:00 Lisbon time". The zone's IANA name.
    In(String),
}

/// The zones people write by their letters or by the part of a country. Only those
/// that mean one thing: IST is three countries' and is left alone.
const LETTERS: &[(&str, &str)] = &[
    ("ET", "America/New_York"),
    ("EST", "America/New_York"),
    ("EDT", "America/New_York"),
    ("CT", "America/Chicago"),
    ("CST", "America/Chicago"),
    ("CDT", "America/Chicago"),
    ("MT", "America/Denver"),
    ("MST", "America/Denver"),
    ("MDT", "America/Denver"),
    ("PT", "America/Los_Angeles"),
    ("PST", "America/Los_Angeles"),
    ("PDT", "America/Los_Angeles"),
    ("GMT", "UTC"),
    ("UTC", "UTC"),
    ("BST", "Europe/London"),
    ("CET", "Europe/Paris"),
    ("CEST", "Europe/Paris"),
    ("JST", "Asia/Tokyo"),
    ("SGT", "Asia/Singapore"),
    ("AEST", "Australia/Sydney"),
    ("AEDT", "Australia/Sydney"),
];
const PARTS: &[(&str, &str)] = &[
    ("eastern", "America/New_York"),
    ("central", "America/Chicago"),
    ("mountain", "America/Denver"),
    ("pacific", "America/Los_Angeles"),
];

/// Every city the time zone database is named after, lowercased, with its zone.
static CITIES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    const PLACES: &[&str] = &[
        "Africa",
        "America",
        "Antarctica",
        "Asia",
        "Atlantic",
        "Australia",
        "Europe",
        "Indian",
        "Pacific",
    ];
    jiff::tz::db()
        .available()
        .filter_map(|name| {
            let name = name.to_string();
            let (place, city) = name.split_once('/')?;
            (PLACES.contains(&place) && !city.contains('/'))
                .then(|| (city.replace('_', " ").to_lowercase(), name.clone()))
        })
        .collect()
});

/// The city `words` start with, and how many of them it takes: "New York time".
fn city(words: &[&str]) -> Option<(&'static str, usize)> {
    (1..=words.len().min(3)).rev().find_map(|n| {
        let zone = CITIES.get(&words[..n].join(" ").to_lowercase())?;
        Some((zone.as_str(), n))
    })
}

/// The zone `words` start by naming, with how many of them it takes: "ET",
/// "Pacific", "Pacific time", "Lisbon time". A city alone is a place, not a clock.
fn zone_named(words: &[&str]) -> Option<(&'static str, usize)> {
    let first = *words.first()?;
    // By their capitals: "et" is French for "and", and "est" for "is".
    if let Some((_, zone)) = LETTERS.iter().find(|(letters, _)| *letters == first) {
        return Some((zone, 1));
    }
    let time = |i: usize| words.get(i).is_some_and(|w| w.eq_ignore_ascii_case("time"));
    let lower = first.to_lowercase();
    if let Some((_, zone)) = PARTS.iter().find(|(part, _)| *part == lower) {
        return Some((zone, 1 + usize::from(time(1))));
    }
    city(words).filter(|(_, n)| time(*n)).map(|(zone, n)| (zone, n + 1))
}

/// Whose clock the words right after a time put it on: "my time", "yours", "ET".
pub(super) fn said_after(words: &[&str]) -> OnClock {
    const MINE: &[&str] = &[
        "my time",
        "our time",
        "my end",
        "here",
        "mine",
        "for me",
        "min tid",
        "meine zeit",
        "meiner zeit",
        "mon heure",
        "mi hora",
        "minha hora",
    ];
    const YOURS: &[&str] = &[
        "your time",
        "your end",
        "yours",
        "for you",
        "din tid",
        "deine zeit",
        "deiner zeit",
        "ihrer zeit",
        "ton heure",
        "votre heure",
        "tu hora",
        "su hora",
        "tua hora",
        "sua hora",
    ];
    let start = |n: usize| words[..words.len().min(n)].join(" ").to_lowercase();
    let says = |phrases: &[&str]| phrases.contains(&&*start(1)) || phrases.contains(&&*start(2));
    if says(MINE) {
        OnClock::Writers
    } else if says(YOURS) {
        OnClock::Readers
    } else {
        // "2 Pacific" is a clock. "2, Central Library" is a place, and so is "2, central".
        let capital = |w: &&str| w.starts_with(char::is_uppercase);
        let a_place = |n: usize| {
            n == 1
                && PARTS.iter().any(|(part, _)| words[0].eq_ignore_ascii_case(part))
                && words.get(1).is_some_and(|next| capital(next) || !capital(&words[0]))
        };
        match zone_named(words).filter(|(_, n)| !a_place(*n)) {
            Some((zone, _)) => OnClock::In(zone.into()),
            None => OnClock::Unsaid,
        }
    }
}

/// Where a contact card puts somebody: `relationship` ("Mum, in Amman"), `notes` when
/// they name a clock or say where the person lives, and `address` when a city on it
/// is one a zone is named after.
pub fn on_card(relationship: &str, notes: &str, address: &str) -> Option<TimeZone> {
    const LIVES: &[&[&str]] =
        &[&["lives", "in"], &["living", "in"], &["based", "in"], &["moved", "to"], &["is", "in"]];
    let split = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (relationship, notes, address) = (split(relationship), split(notes), split(address));
    // Before the notes begin, "in" is enough: nobody is "Sister, met in Paris".
    let short = relationship.len();
    let words: Vec<&str> = relationship.iter().chain(&notes).map(String::as_str).collect();
    let named = (0..words.len()).find_map(|i| {
        let rest = &words[i..];
        if i < short
            && rest[0].eq_ignore_ascii_case("in")
            && let Some((zone, _)) = city(&rest[1..])
        {
            return Some(zone);
        }
        // "Pacific" alone is a company's name as often as a clock.
        if let Some((zone, _)) = zone_named(rest).filter(|(_, n)| *n > 1 || rest[0].len() < 5) {
            return Some(zone);
        }
        let lives = LIVES.iter().find(|said| {
            rest.len() > said.len() && said.iter().zip(rest).all(|(a, b)| b.eq_ignore_ascii_case(a))
        })?;
        city(&rest[lives.len()..]).map(|(zone, _)| zone)
    });
    let words: Vec<&str> = address.iter().map(String::as_str).collect();
    // The last one: a street may be named after a city, and the town comes after it.
    let zone =
        named.or_else(|| (0..words.len()).rev().find_map(|i| city(&words[i..]).map(|(z, _)| z)))?;
    TimeZone::get(zone).ok()
}

/// Somebody on another clock than the person's own.
#[derive(Debug, Clone)]
pub struct Elsewhere {
    zone: TimeZone,
    /// Known only as an offset, which holds until a clock next changes.
    until: Option<Timestamp>,
}

impl Elsewhere {
    /// Where somebody is by `now`, from the offset in seconds their last mail was
    /// sent with and from their card. `None` when neither says, or when it is the
    /// same time there as it is in `own`.
    ///
    /// An offset of nothing says nothing: it is what a server writes for everybody.
    pub fn of(
        own: &TimeZone,
        now: Timestamp,
        sent: Option<(i32, Timestamp)>,
        card: Option<TimeZone>,
    ) -> Option<Elsewhere> {
        let sent = sent.filter(|(offset, _)| *offset != 0);
        let agrees = |zone: &TimeZone| {
            sent.is_none_or(|(offset, at)| zone.to_offset(at).seconds() == offset)
        };
        let there = match card.filter(agrees) {
            Some(zone) => Elsewhere { zone, until: None },
            None => {
                let (offset, at) = sent?;
                let zone = Offset::from_seconds(offset).ok()?.to_time_zone();
                Elsewhere { zone, until: Some(next_change(own, at)) }
            }
        };
        (there.covers(now) && there.ahead_of(own, now) != SignedDuration::ZERO).then_some(there)
    }

    fn covers(&self, at: Timestamp) -> bool {
        self.until.is_none_or(|until| at < until)
    }

    /// Their zone, for what is on `day`: `None` past the day it is known for.
    pub fn zone_on(&self, day: jiff::civil::Date) -> Option<&TimeZone> {
        let noon = day.at(12, 0, 0, 0).to_zoned(self.zone.clone()).ok()?.timestamp();
        self.covers(noon).then_some(&self.zone)
    }

    /// How far their clock is ahead of `own` at `at`.
    pub fn ahead_of(&self, own: &TimeZone, at: Timestamp) -> SignedDuration {
        let (there, here) = (self.zone.to_offset(at).seconds(), own.to_offset(at).seconds());
        SignedDuration::from_secs(i64::from(there - here))
    }

    /// "7 hours ahead", "2 hours behind", "5 and a half hours ahead".
    pub fn apart(&self, own: &TimeZone, at: Timestamp) -> String {
        let minutes = self.ahead_of(own, at).as_mins();
        let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
        let way = if minutes < 0 { "behind" } else { "ahead" };
        match (hours, rest) {
            (1, 0) => format!("1 hour {way}"),
            (_, 0) => format!("{hours} hours {way}"),
            (_, 30) => format!("{hours} and a half hours {way}"),
            _ => format!("{hours}:{rest:02} hours {way}"),
        }
    }

    /// Hours of this person's day beside what they are there, for a model to read
    /// one from the other: "09:00 here is 16:00 there".
    pub fn side_by_side(&self, own: &TimeZone, now: Timestamp) -> String {
        let day = now.to_zoned(own.clone()).date();
        [9, 12, 15, 18]
            .into_iter()
            .filter_map(|hour| {
                let here = day.at(hour, 0, 0, 0).to_zoned(own.clone()).ok()?;
                let there = here.with_time_zone(self.zone.clone());
                let day = match there.date().cmp(&here.date()) {
                    std::cmp::Ordering::Less => " the day before",
                    std::cmp::Ordering::Greater => " the next day",
                    std::cmp::Ordering::Equal => "",
                };
                Some(format!("{hour:02}:00 here is {}{day} there", there.strftime("%H:%M")))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// When a clock next changes after `at`: `own`, or one of those that most of the
/// world changes with. An offset says nothing about which of them it follows.
fn next_change(own: &TimeZone, at: Timestamp) -> Timestamp {
    const OTHERS: &[&str] = &["America/New_York", "Europe/London", "Australia/Sydney"];
    OTHERS
        .iter()
        .filter_map(|name| TimeZone::get(name).ok())
        .chain([own.clone()])
        .filter_map(|zone| zone.following(at).next().map(|change| change.timestamp()))
        .min()
        .unwrap_or(Timestamp::MAX)
}

impl Named {
    /// The same moment on another clock: "Saturday at 18:00" in Amman is Saturday at
    /// 10:00 in Toronto, and the day may move with it. A day with no time is the
    /// same day anywhere, near enough to be left as it is.
    pub fn moved(&self, from: &TimeZone, to: &TimeZone) -> Named {
        let across = |time: Time| {
            let at = self.day.to_datetime(time).to_zoned(from.clone()).ok()?;
            Some(at.with_time_zone(to.clone()).datetime())
        };
        let Some(start) = self.from.and_then(across) else { return self.clone() };
        let until = self.until.and_then(across).map(|end| {
            if end.date() > start.date() { Time::constant(23, 59, 0, 0) } else { end.time() }
        });
        // Twelve hours apart, the two are often on different days there.
        let or_else = self.or_else.and_then(|other| {
            Some(other.to_zoned(from.clone()).ok()?.with_time_zone(to.clone()).datetime())
        });
        Named { day: start.date(), from: Some(start.time()), until, or_else, ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::super::times::{clocked, named};
    use super::*;
    use jiff::civil::date;

    fn zone(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    /// Tuesday 17 November 2026, 09:00 in Toronto.
    fn now() -> Timestamp {
        date(2026, 11, 17).at(9, 0, 0, 0).to_zoned(zone("America/Toronto")).unwrap().timestamp()
    }

    #[test]
    fn whose_clock_a_time_is_on_is_read_with_it() {
        let read = |text: &str| clocked(text).remove(0).clock;
        assert_eq!(read("Saturday at 6?"), OnClock::Unsaid);
        assert_eq!(read("i land wed at 1:05 your time"), OnClock::Readers);
        assert_eq!(read("Call me at 6 my time, ok?"), OnClock::Writers);
        // Not a time without the words after it.
        assert_eq!(read("6 your time I'm at the fitting"), OnClock::Readers);
        assert_eq!(read("Thursday 3pm (yours)"), OnClock::Readers);
        assert_eq!(read("9:00 AM CST"), OnClock::In("America/Chicago".into()));
        assert_eq!(read("2 to 3pm Pacific"), OnClock::In("America/Los_Angeles".into()));
        assert_eq!(read("at 2 eastern time"), OnClock::In("America/New_York".into()));
        assert_eq!(read("3pm eastern"), OnClock::In("America/New_York".into()));
        // Where to meet, and no clock.
        assert_eq!(read("Thursday at 2, Central Library?"), OnClock::Unsaid);
        assert_eq!(read("Thursday at 2, central for us both"), OnClock::Unsaid);
        assert_eq!(read("10:00 New York time"), OnClock::In("America/New_York".into()));
        assert_eq!(read("Klockan 14:00 din tid"), OnClock::Readers);
        // French for "and", and a city that is only a place.
        assert_eq!(read("Jeudi à 14h et vendredi"), OnClock::Unsaid);
        assert_eq!(read("Dinner at 7 London Bridge"), OnClock::Unsaid);
    }

    #[test]
    fn a_card_says_where_somebody_is_or_nothing() {
        let read = |notes: &str, address: &str| {
            on_card("Friend", notes, address).and_then(|z| z.iana_name().map(str::to_string))
        };
        let aunt = on_card("Aunt (in Nairobi)", "Met in Paris.", "").unwrap();
        assert_eq!(aunt.iana_name(), Some("Africa/Nairobi"));
        let is = |name: &str| Some(name.to_string());
        assert_eq!(read("Lives in San Jose (Pacific time).", ""), is("America/Los_Angeles"));
        assert_eq!(read("Cousin. Moved to Lisbon in 2024.", ""), is("Europe/Lisbon"));
        assert_eq!(read("", "4 Rua do Sol\n1200 Lisbon"), is("Europe/Lisbon"));
        assert_eq!(read("", "12 Paris Street, Toronto"), is("America/Toronto"));
        assert_eq!(read("Met in Paris. Works at Pacific Freight.", ""), None);
        assert_eq!(read("", "14 Mill Road"), None);
    }

    #[test]
    fn where_somebody_is_comes_from_their_mail_and_their_card() {
        let own = zone("America/Toronto");
        let sent = |hours: i32| Some((hours * 3600, now()));
        let of = |sent, card: Option<&str>| Elsewhere::of(&own, now(), sent, card.map(zone));
        assert_eq!(of(sent(3), None).unwrap().apart(&own, now()), "8 hours ahead");
        assert_eq!(of(sent(-8), None).unwrap().apart(&own, now()), "3 hours behind");
        assert_eq!(
            of(None, Some("Asia/Kolkata")).unwrap().apart(&own, now()),
            "10 and a half hours ahead"
        );
        // On the same clock, on a server's, or nowhere that is known.
        assert!(of(sent(-5), None).is_none());
        assert!(of(sent(0), None).is_none());
        assert!(of(None, None).is_none());
        // Away from home: what they sent last wins over the card.
        let away = of(sent(1), Some("America/Los_Angeles")).unwrap();
        assert_eq!(away.apart(&own, now()), "6 hours ahead");
    }

    #[test]
    fn an_offset_is_good_until_a_clock_changes_and_a_zone_for_ever() {
        let own = zone("America/Toronto");
        let offset = Elsewhere::of(&own, now(), Some((3600, now())), None).unwrap();
        assert!(offset.zone_on(date(2027, 1, 20)).is_some());
        // Toronto changes on 14 March, two weeks before Paris does.
        assert!(offset.zone_on(date(2027, 3, 20)).is_none());
        let paris = Elsewhere::of(&own, now(), Some((3600, now())), Some(zone("Europe/Paris")));
        assert!(paris.unwrap().zone_on(date(2027, 3, 20)).is_some());
    }

    #[test]
    fn a_time_is_moved_to_another_clock_with_its_day() {
        let (toronto, amman) = (zone("America/Toronto"), zone("Asia/Amman"));
        let read = |text: &str| named(text, date(2026, 11, 17)).remove(0);
        let moved = read("Saturday at 6pm").moved(&amman, &toronto);
        assert_eq!(
            (moved.day, moved.from),
            (date(2026, 11, 21), Some(Time::constant(10, 0, 0, 0)))
        );
        let night = read("Saturday 9pm to 11pm").moved(&toronto, &amman);
        assert_eq!((night.day, night.from), (date(2026, 11, 22), Some(Time::constant(5, 0, 0, 0))));
        assert_eq!(night.until, Some(Time::constant(7, 0, 0, 0)));
        assert_eq!(read("on Saturday").moved(&toronto, &amman), read("on Saturday"));
    }

    #[test]
    fn hours_are_set_side_by_side() {
        let own = zone("America/Toronto");
        let there = Elsewhere::of(&own, now(), None, Some(zone("Asia/Tokyo"))).unwrap();
        assert_eq!(
            there.side_by_side(&own, now()),
            "09:00 here is 23:00 there, 12:00 here is 02:00 the next day there, 15:00 here is \
             05:00 the next day there, 18:00 here is 08:00 the next day there"
        );
    }
}
