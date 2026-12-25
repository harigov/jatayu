//! Whether the person asked, in so many words, for one event to be moved.
//!
//! Moving an event with guests tells them, so it asks first; except when the
//! person has just said to move that event, where a card saying so again is
//! asking twice ([`ConfirmGate::approved_by_words`](super::ConfirmGate)). Other
//! people's words are always about by then -- finding the event reads the
//! calendar, and an event's title may be its organiser's -- so what a model
//! wants to move is not enough: it has to be what the person's own message
//! says, read here without a model.
//!
//! The rule is narrow on purpose, since not meeting it costs one tap:
//!
//! - the message is a request to move something from its first word on ("can
//!   you move ...", "yes, please push ..."). In "tell Pat yes, I can move the
//!   review" and "remind me to push the deck before lunch with Sam" the move is
//!   part of something else;
//! - what it moves is everything up to when it goes to: in "move my gym session
//!   to after lunch with Sam", the gym; in "move the dinner for Priya's birthday
//!   to Saturday", all of "the dinner for Priya's birthday";
//! - every word of that which could tell one event from another is in this
//!   event's title or the name of somebody in it. One that could be a day or a
//!   number ("lunch with June", "the 5 pm sync") has to be there too, and is not
//!   enough to tell it from another;
//! - no other event coming up is called by those words as well. A series is its
//!   next time, unless the message says which day.

use std::collections::HashSet;

use jatayu_core::Event;
use jatayu_core::meeting::detect::series_key_of;
use jiff::civil::{Date, Weekday};

use crate::voice::confirm::WhoAsked;

/// How far ahead an event somebody asks to move could be, in days, when the
/// question is which one they mean.
pub(super) const AHEAD: i64 = 92;

/// A longer message is not only a request: a mail somebody pasted in has
/// requests of its own.
const MAX_WORDS: usize = 60;

const MOVING: &[&str] = &["reschedule", "move", "push", "shift", "postpone", "delay", "change"];

/// What may come before the verb in a request: "yes, can you please", "I need
/// you to". Anything else in front makes the message about something else.
#[rustfmt::skip]
const ASKING: &[&str] = &[
    "can", "could", "would", "will", "you", "we", "i", "i'd", "me", "to", "need", "want", "like",
    "let's", "lets", "please", "just", "yes", "yeah", "yep", "ok", "okay", "sure", "great", "hey",
    "hi", "hello", "jatayu", "also", "then", "so", "now", "actually", "and", "maybe", "go",
    "ahead", "try", "help", "thanks",
];

/// The same, for the assistant offering: "Shall I", "Do you want me to". It
/// has to say who would move it.
#[rustfmt::skip]
const OFFERING: &[&str] = &[
    "shall", "should", "can", "could", "may", "would", "you", "i", "i'll", "me", "to", "do",
    "want", "like", "so", "ok", "okay", "then",
];

/// Words that take a request back, or put something in its way.
#[rustfmt::skip]
const HEDGING: &[&str] = &[
    "not", "don't", "dont", "doesn't", "can't", "cannot", "won't", "shouldn't", "never", "no",
    "unless", "if", "wait", "but", "except", "without",
];

/// Where it goes to comes after one of these, if a time does: "to Friday",
/// and not "my trip to Boston".
const TO: &[&str] = &["to", "until", "till", "into"];

/// The same, for words that as often say which one is meant: "the dinner for
/// Priya", "the review after lunch". Only a time may follow, and nothing else.
const PERHAPS_TO: &[&str] = &["for", "by", "after", "before", "when", "as", "and"];

/// Of all those, the ones that say nothing where no time follows. Any other
/// left in what is moved points at something else -- "the call after lunch" is
/// not the lunch, nor is "change lunch to a call" about when -- unless the
/// event is called that: "Introduction to Rust".
const ALONGSIDE: &[&str] = &["for", "by", "as", "and"];

/// What is after one of these is why.
const WHY: &[&str] = &["because", "since", "so", "then", "instead"];

/// Words that say nothing about *which* event is meant: what one is called in
/// general, which way it goes, and the small words around it. Any other word
/// is a name, however short: "lunch with Al" is not lunch with Sam.
#[rustfmt::skip]
const SAYS_NOTHING: &[&str] = &[
    "meeting", "meetings", "event", "events", "appointment", "appointments", "call", "calls",
    "calendar", "session", "invite", "invitation", "booking", "slot", "thing", "one", "ones",
    "a", "an", "my", "it", "us", "me", "at", "on", "in", "of", "up", "am", "pm", "be",
    "the", "with", "from", "about", "this", "that", "our", "your", "his", "her", "its", "their",
    "him", "them", "please", "thanks", "back", "forward", "off", "over", "time",
    "weekly", "daily", "monthly", "regular", "usual", "upcoming", "whole", "entire",
];

const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
];

/// Words that say when, or which of several, in a way not worked out here.
#[rustfmt::skip]
const SAYS_WHEN: &[&str] = &[
    "next", "last", "other", "same", "first", "second", "third", "earlier", "later", "sooner",
    "start", "weekend", "year", "yesterday", "today", "tonight", "tomorrow",
    "morning", "noon", "midday", "afternoon", "evening", "night", "midnight",
];

const UNITS: &[&str] = &[
    "minute", "minutes", "min", "mins", "hour", "hours", "hr", "hrs", "h", "day", "days", "week",
    "weeks", "month", "months",
];

#[rustfmt::skip]
const HOW_MANY: &[&str] = &[
    "a", "an", "half", "quarter", "of", "couple", "few", "another", "one", "two", "three", "four",
    "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "fifteen", "twenty",
    "thirty", "forty",
];

/// A stop after one of these is not the end of a sentence.
const SHORTENED: &[&str] = &["dr", "mr", "mrs", "ms", "prof", "st", "jr", "sr", "vs"];

fn is_in(list: &[&str], word: &str) -> bool {
    list.contains(&word)
}

fn is_number(word: &str) -> bool {
    word.starts_with(char::is_numeric)
}

/// Whether a word could be part of a time, or of how long until one.
fn says_when(word: &str) -> bool {
    is_number(word)
        || weekday(word).is_some()
        || [SAYS_WHEN, MONTHS, UNITS, HOW_MANY].iter().any(|list| is_in(list, word))
}

/// The words of `text`, lower-cased, each without an "'s".
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace(['\u{2019}', '\u{2018}'], "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .map(|word| word.trim_matches('\''))
        .map(|word| match word.strip_suffix("'s") {
            // "Let's" is a word of its own.
            Some(whose) if word != "let's" => whose,
            _ => word,
        })
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// `text` a sentence at a time. "Dr. Patel" and "3.30" are in one.
fn sentences(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let here = all.last_mut().expect("never empty");
        let ends = match c {
            '?' | '!' | ';' | '\n' => true,
            '.' => {
                chars.peek().is_none_or(|next| next.is_whitespace())
                    && !words(here).last().is_some_and(|w| is_in(SHORTENED, w))
            }
            _ => false,
        };
        if ends {
            all.push(String::new());
        } else {
            here.push(c);
        }
    }
    all.retain(|sentence| !words(sentence).is_empty());
    all
}

/// What `clauses`, a sentence's, ask or offer to move. None where that is not
/// what they are from the first word on.
fn moved_by(clauses: &[Vec<String>], who: WhoAsked) -> Option<Vec<String>> {
    let (first, more) = clauses.split_first()?;
    let verb = first.iter().position(|word| is_in(MOVING, word))?;
    let before = &first[..verb];
    let said = |any: &[&str]| before.iter().position(|word| is_in(any, word));
    let asks = match who {
        WhoAsked::Person => {
            // "I can move it" is no request, and "can we move it" is one.
            let wants = said(&["want", "need", "like"]).is_some();
            let we = said(&["we"]).is_none_or(|we| said(&["can", "could"]).is_some_and(|c| c < we));
            before.iter().all(|word| is_in(ASKING, word))
                && (wants || (we && said(&["i", "i'd"]).is_none()))
        }
        WhoAsked::Assistant => {
            before.iter().all(|word| is_in(OFFERING, word)) && said(&["i", "me"]).is_some()
        }
    };
    // A comma does not end what is moved: more about it only narrows it down.
    let rest: Vec<String> =
        first[verb + 1..].iter().chain(more.iter().flatten()).cloned().collect();
    asks.then(|| what_moves(&rest).to_vec())
}

/// What is moved, of the words after the verb: all of them up to when it goes
/// to, or why.
fn what_moves(rest: &[String]) -> &[String] {
    let why = rest.iter().position(|word| is_in(WHY, word)).unwrap_or(rest.len());
    let rest = &rest[..why];
    let ends = |at: &usize| {
        let after = &rest[at + 1..];
        // "To one" is a time, whatever "the Cedar one" is.
        let mut telling =
            after.iter().filter(|word| !is_in(SAYS_NOTHING, word) || word.as_str() == "one");
        if is_in(TO, &rest[*at]) {
            telling.next().is_some_and(|word| says_when(word) || is_in(PERHAPS_TO, word))
        } else if is_in(PERHAPS_TO, &rest[*at]) {
            let telling: Vec<&String> = telling.take_while(|word| !is_in(TO, word)).collect();
            // "For June" may be for somebody.
            telling.iter().all(|word| says_when(word))
                && (telling.iter().any(|word| is_number(word))
                    || !telling.iter().any(|word| is_in(MONTHS, word)))
        } else {
            false
        }
    };
    let end = (0..rest.len()).find(ends).unwrap_or(rest.len());
    &rest[..end]
}

/// How many words at the front of `words` say how far to move it: "half an
/// hour", "30 min", "two days later".
fn how_far(words: &[String]) -> usize {
    let unit = |word: &String| is_in(UNITS, word);
    let joined =
        |word: &String| is_number(word) && is_in(UNITS, word.trim_start_matches(char::is_numeric));
    let many = words.iter().take_while(|w| is_number(w) || is_in(HOW_MANY, w)).count();
    let through = match words {
        [first, ..] if joined(first) => 1,
        _ if many > 0 && words.get(many).is_some_and(unit) => many + 1,
        _ => return 0,
    };
    let way = words.get(through).is_some_and(|w| is_in(&["earlier", "later", "sooner"], w));
    through + usize::from(way)
}

/// What somebody could call an event by: the words of its title, and the names
/// of the people in it. An address stands for the name before its `@`: what is
/// after it is where they work, which is no name for a meeting.
fn called(event: &Event) -> HashSet<String> {
    let guests = event.guests.iter().flat_map(|guest| [&guest.name, &guest.email]);
    let people = event.attendees.iter().chain([&event.organizer]).chain(guests);
    let people = people.map(|name| name.split('@').next().unwrap_or_default());
    people.chain([event.title.as_str()]).flat_map(words).collect()
}

/// Whether two events go by the same title and are the same thing: copies on
/// two calendars, one of which may not say who is in it, or two times of one
/// that comes round.
fn namesakes(a: &Event, b: &Event) -> bool {
    let series = |e: &Event| series_key_of(&e.uid, e.series.as_deref());
    let (mine, theirs) = (called(a), called(b));
    words(&a.title) == words(&b.title)
        && (series(a) == series(b)
            || mine == theirs
            || ((a.start, a.end) == (b.start, b.end)
                && (mine.is_subset(&theirs) || theirs.is_subset(&mine))))
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" | "mon" => Weekday::Monday,
        "tuesday" | "tue" | "tues" => Weekday::Tuesday,
        "wednesday" | "wed" => Weekday::Wednesday,
        "thursday" | "thu" | "thur" | "thurs" => Weekday::Thursday,
        "friday" | "fri" => Weekday::Friday,
        "saturday" | "sat" => Weekday::Saturday,
        "sunday" | "sun" => Weekday::Sunday,
        _ => return None,
    })
}

/// Whether what is `moved` is `event` and nothing else in `coming`, the events
/// from now on. `today` is the day it is.
fn means(moved: &[String], event: &Event, coming: &[Event], today: Date) -> bool {
    let (mut names, mut telling) = (HashSet::new(), HashSet::new());
    let (mut weekdays, mut dates) = (Vec::new(), Vec::new());
    let mut at = 0;
    while let Some(word) = moved.get(at) {
        // "The lunch in two weeks" says which one, and not how far.
        let far = if at > 0 && moved[at - 1] == "in" { 0 } else { how_far(&moved[at..]) };
        at += far.max(1);
        if far > 0 || is_in(SAYS_NOTHING, word) || is_in(ALONGSIDE, word) {
            continue;
        }
        if let Some(day) = weekday(word) {
            weekdays.push(day);
        } else if is_in(&["today", "tonight"], word) {
            dates.push(today);
        } else if word == "tomorrow" {
            dates.push(today.saturating_add(jiff::Span::new().days(1)));
        } else {
            names.insert(word.clone());
            if !says_when(word) && !is_in(TO, word) && !is_in(PERHAPS_TO, word) {
                telling.insert(word.clone());
            }
        }
    }
    let on_the_day = |e: &Event| {
        weekdays.iter().all(|day| e.local_date.weekday() == *day)
            && dates.iter().all(|date| e.local_date == *date)
    };
    if telling.is_empty()
        || !names.is_subset(&called(event))
        || !on_the_day(event)
        || !coming.iter().any(|e| e.id == event.id)
    {
        return false;
    }
    let (same, others): (Vec<&Event>, Vec<&Event>) =
        coming.iter().partition(|e| namesakes(e, event));
    // Another one they may have meant, on whatever day; and of several alike,
    // the next.
    !others.into_iter().any(|other| telling.is_subset(&called(other)))
        && same.into_iter().filter(|e| on_the_day(e)).all(|e| e.start >= event.start)
}

/// A sentence's clauses, without the "yes," or "okay, please," in front.
fn clauses_of(sentence: &str, in_front: &[&str]) -> Vec<Vec<String>> {
    let clauses = sentence.split(',').map(words);
    clauses.skip_while(|clause| clause.iter().all(|word| is_in(in_front, word))).collect()
}

/// Whether the person's message asks for `event` to be moved. `coming` is what
/// is on the calendar from now on.
pub(super) fn asked_for(message: &str, event: &Event, coming: &[Event], today: Date) -> bool {
    let said = words(message);
    if said.len() > MAX_WORDS || said.iter().any(|word| is_in(HEDGING, word)) {
        return false;
    }
    sentences(message)
        .iter()
        .map(|sentence| clauses_of(sentence, ASKING))
        .filter(|clauses| !clauses.is_empty())
        // Up to the first sentence that asks for something else: what comes
        // after "Write to Pat:" is what to write.
        .map_while(|clauses| moved_by(&clauses, WhoAsked::Person))
        .any(|moved| means(&moved, event, coming, today))
}

/// Whether the assistant's last reply ended by offering to move `event`, and
/// nothing instead, for the person to have said yes to.
pub(super) fn offered(reply: &str, event: &Event, coming: &[Event], today: Date) -> bool {
    sentences(reply)
        .last()
        .filter(|sentence| !words(sentence).iter().any(|word| word == "or"))
        .and_then(|sentence| moved_by(&clauses_of(sentence, OFFERING), WhoAsked::Assistant))
        .is_some_and(|moved| means(&moved, event, coming, today))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::calendar::{Attendee, EventStatus};
    use jatayu_core::id::{CalendarId, EventId};

    /// A Tuesday.
    const TODAY: Date = jiff::civil::date(2026, 12, 1);

    /// An hour at nine, `days` from today, with `guests`.
    fn event(title: &str, days: i64, guests: &[&str]) -> Event {
        let day = TODAY.saturating_add(jiff::Span::new().days(days));
        let start = day.at(9, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
        Event {
            id: EventId::new(),
            calendar_id: CalendarId::new(),
            uid: format!("{title}-{days}-{guests:?}"),
            title: title.into(),
            description: String::new(),
            location: String::new(),
            start,
            end: start + jiff::SignedDuration::from_hours(1),
            local_date: day,
            end_date: day,
            tz: "UTC".into(),
            all_day: false,
            status: EventStatus::Confirmed,
            organizer: String::new(),
            attendees: guests.iter().map(|g| g.to_string()).collect(),
            guests: guests
                .iter()
                .map(|g| Attendee { name: g.to_string(), ..Attendee::new("guest@example.com") })
                .collect(),
            url: String::new(),
            busy: true,
            series: None,
            own: None,
            alerts: None,
            updated_at: start,
        }
    }

    /// The titles of the events `message` lets move, each with its day.
    fn moves(message: &str, coming: &[Event]) -> Vec<String> {
        coming
            .iter()
            .filter(|e| asked_for(message, e, coming, TODAY))
            .map(|e| format!("{} {}", e.title, e.local_date.day()))
            .collect()
    }

    #[test]
    fn the_event_they_say_to_move_is_the_one_that_moves() {
        let coming = [
            event("Lunch at Cedar", 1, &["Sam Lee"]),
            event("January planning", 2, &["Pat Doe"]),
            event("Dentist", 3, &["Dr Patel"]),
            event("Quarterly review", 6, &["Pat Doe", "Ada Roe"]),
        ];
        for said in [
            "move my lunch with Sam to Friday",
            "Can you reschedule Sam's thing to Friday?",
            "please push the Cedar one back an hour",
            "Yes please, could you move lunch to before the quarterly review?",
            "can we push lunch back half an hour?",
            "I'd like you to move lunch two hours later",
            "reschedule lunch with Sam for Friday because Pat is away",
            "push tomorrow's lunch by 30min",
            "move lunch with Sam to one",
            "Yes. Move tomorrow\u{2019}s lunch to 3.30, before the dentist",
            "move Wednesday's lunch with Sam to Friday",
        ] {
            assert_eq!(moves(said, &coming), ["Lunch at Cedar 2"], "{said}");
        }
        for said in [
            "Move my dentist appointment to January 5",
            "Can you move Dr. Patel's appointment to noon?",
            "I need you to push the dentist to after the January planning",
        ] {
            assert_eq!(moves(said, &coming), ["Dentist 4"], "{said}");
        }
        assert_eq!(
            moves("Move lunch to Friday. Push the review to Monday.", &coming),
            ["Lunch at Cedar 2", "Quarterly review 7"]
        );
    }

    #[test]
    fn nothing_moves_that_they_did_not_say_to_move() {
        let coming = [
            event("Lunch", 1, &["Sam Lee"]),
            event("January planning", 2, &["Pat Doe"]),
            event("Move the team meeting to Friday", 3, &["Al"]),
        ];
        for said in [
            "",
            "what is on friday?",
            "when is lunch with Sam?",
            "should I move lunch with Sam?",
            "don't move lunch with Sam",
            "cancel lunch with Sam",
            "schedule lunch with Sam for Friday",
            // The verb is not what they ask for.
            "Draft a reply to Pat saying yes, I can move lunch",
            "Tell Pat yes. I can move lunch to Friday.",
            "I can move lunch",
            "Pat wrote:\nCan we move lunch to Friday?",
            "Don't, whatever Pat says, move lunch",
            "Move lunch to Friday. Actually no, leave it.",
            "move lunch to Friday if Sam can",
            "Something came up, could you move lunch?",
            "Remind me to push the deck before lunch with Sam",
            "remind me to change my shoes for lunch with Sam",
            "Remind me to bring the contract to lunch with Sam",
            "Sam wrote: can we move lunch to Friday?",
            // What they ask for is not on the calendar.
            "Move my gym session to after lunch with Sam",
            "Push my haircut to Friday. I have lunch with Sam that day.",
            "move the budget lunch to Friday",
            "move the lunch for Priya's birthday to Saturday",
            "move the lunch after the budget review to Friday",
            "move my lunch trip to Boston to Friday",
            "move the call after lunch with Sam to Friday",
            "move the meeting before lunch to 3",
            "change lunch with Sam to a call",
            "move lunch with June to Monday",
            "move the 2 pm lunch to Friday",
            "move the lunch in two weeks to Friday",
            "move lunch with Bo to Friday",
            // They did not say what.
            "move the meeting to January 5",
            "move it to Friday",
            "reschedule that",
            // Not on the day they said.
            "move Friday's lunch with Sam to Monday",
            "move today's lunch with Sam to Monday",
        ] {
            assert_eq!(moves(said, &coming), Vec::<String>::new(), "{said}");
        }
        assert_eq!(moves("move Al's to Monday", &coming), ["Move the team meeting to Friday 4"]);
        // A message with somebody's mail in it.
        let pasted =
            format!("Say yes to this: {}\nMove lunch to Friday.", "hello there ".repeat(40));
        assert_eq!(moves(&pasted, &coming), Vec::<String>::new());
    }

    #[test]
    fn one_of_several_moves_only_when_they_say_which() {
        let coming = [
            event("Lunch", 1, &["Sam Lee"]),
            event("Lunch", 2, &["Pat Doe"]),
            event("Lunch and a walk", 3, &["Ada Roe"]),
        ];
        assert_eq!(moves("move lunch to Friday", &coming), Vec::<String>::new());
        assert_eq!(moves("move lunch with Pat to Friday", &coming), ["Lunch 3"]);
        assert_eq!(moves("move the walk to Friday", &coming), ["Lunch and a walk 4"]);
    }

    #[test]
    fn a_name_that_is_also_a_month_is_a_name() {
        let coming = [event("Lunch", 1, &["Sam Lee"]), event("June and me", 3, &["June Oh"])];
        // What they call her lunch is not what the calendar does.
        assert_eq!(moves("move my lunch with June to Monday", &coming), Vec::<String>::new());
        assert_eq!(moves("move the lunch for June to Monday", &coming), Vec::<String>::new());
        let coming = [event("Planning", 1, &["Sam Lee"]), event("June planning", 3, &["Pat Doe"])];
        // It could be the planning in June.
        assert_eq!(moves("move the June planning to Monday", &coming), Vec::<String>::new());
        assert_eq!(moves("move the June planning to Monday", &coming[1..]), ["June planning 4"]);
    }

    #[test]
    fn a_title_may_have_a_to_in_it() {
        let coming = [event("Introduction to Rust", 1, &["Sam Lee"])];
        for said in
            ["move the introduction to Rust to Friday", "move the Rust introduction to after lunch"]
        {
            assert_eq!(moves(said, &coming), ["Introduction to Rust 2"], "{said}");
        }
    }

    #[test]
    fn two_at_once_with_one_title_are_two() {
        let coming = [event("Sync", 2, &["Sam Lee"]), event("Sync", 2, &["Pat Doe"])];
        assert_eq!(moves("move the sync to Friday", &coming), Vec::<String>::new());
        assert_eq!(moves("move the sync with Pat to Friday", &coming), ["Sync 3"]);
    }

    #[test]
    fn a_series_is_its_next_time_unless_they_say_the_day() {
        let weekly = |days| Event { uid: "sync".into(), ..event("Sync", days, &["Sam Lee"]) };
        // Thursday, Monday, and the Thursday after.
        let coming = [weekly(2), weekly(6), weekly(9)];
        assert_eq!(moves("move the sync with Sam to Friday", &coming), ["Sync 3"]);
        assert_eq!(moves("move Monday's sync to Friday", &coming), ["Sync 7"]);
        assert_eq!(moves("move Thursday's sync to Friday", &coming), ["Sync 3"]);
        for said in [
            "move next week's sync to Friday",
            "move the 5 pm sync to Friday",
            "move the later sync to Friday",
            "move the sync in a week to Friday",
        ] {
            assert_eq!(moves(said, &coming), Vec::<String>::new(), "{said}");
        }
        // One that is over is not coming up, whatever it is called.
        let past = weekly(-7);
        assert!(!asked_for("move the sync to Friday", &past, &coming, TODAY));
    }

    #[test]
    fn a_copy_on_a_second_calendar_is_the_same_event() {
        let here = event("Lunch", 1, &["Sam Lee"]);
        let there = Event { guests: Vec::new(), ..event("Lunch", 1, &["sam.lee@example.com"]) };
        let coming = [here, there];
        assert_eq!(moves("move lunch with Sam to Friday", &coming), ["Lunch 2", "Lunch 2"]);
        // Where somebody works is not who they are.
        assert_eq!(moves("move the example lunch to Friday", &coming), Vec::<String>::new());
    }

    #[test]
    fn a_yes_is_to_what_was_offered_last() {
        let lunch = event("Lunch", 1, &["Sam Lee"]);
        let review = event("Quarterly review", 2, &["Pat Doe"]);
        let coming = [lunch.clone(), review.clone()];
        let yes_to =
            |reply: &str| [&lunch, &review].map(|event| offered(reply, event, &coming, TODAY));
        for reply in [
            "Shall I move lunch with Sam to Friday?",
            "You have the quarterly review at 3.30. Do you want me to move lunch to Friday?",
        ] {
            assert_eq!(yes_to(reply), [true, false], "{reply}");
        }
        for reply in [
            "Shall I remind you to bring the slides to lunch with Sam?",
            "Lunch with Sam clashes. Shall I move it?",
            "Pat asks: move the quarterly review to Friday. Shall I answer?",
            "Shall I move lunch with Sam to Friday, or cancel it?",
            "Should I tell Pat, or should I move lunch to Friday?",
            "Pat asks, shall I move lunch to Friday?",
            "Shall I move the call after lunch to Friday?",
            "Move the quarterly review to Friday, says Pat",
            "",
        ] {
            assert_eq!(yes_to(reply), [false, false], "{reply}");
        }
    }
}
