//! Whether the person asked, in so many words, for one event to be moved.
//!
//! Moving an event with guests tells them, so it asks first; except when the
//! person has just said to move that event, where a card saying so again is
//! asking twice ([`ConfirmGate::approved_by_words`](super::ConfirmGate)). Other
//! people's words are always about by then -- finding the event reads the
//! calendar, and an event's title may be its organiser's -- so what a model
//! wants to move is not enough: it has to be what the person's own sentence
//! says, read here without a model.
//!
//! The rule is narrow on purpose, since not meeting it costs one tap:
//!
//! - the sentence is a request to move something, from its first word on
//!   ("can you move ...", "please push ..."): "remind me to push the deck
//!   before lunch with Sam" is not;
//! - what it moves is what comes before the first "to", "before", "until" or
//!   the like: in "move my gym session to after lunch with Sam", the gym;
//! - every word of that which could tell one event from another is in this
//!   event's title or the name of somebody in it, and there is at least one;
//! - no other event coming up is called by all of them as well. A series is
//!   its next occurrence, unless the sentence says which day.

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
/// you to". Anything else in front makes the sentence about something else.
#[rustfmt::skip]
const ASKING: &[&str] = &[
    "can", "could", "would", "will", "you", "we", "i", "i'd", "me", "to", "need", "want", "like",
    "let's", "lets", "please", "just", "yes", "yeah", "yep", "ok", "okay", "sure", "great", "hey",
    "hi", "hello", "jatayu", "also", "then", "so", "now", "actually", "and", "or", "maybe", "go",
    "ahead", "try", "help",
];

/// The same, for the assistant offering: "Shall I", "Do you want me to". It
/// has to say who would move it.
#[rustfmt::skip]
const OFFERING: &[&str] = &[
    "shall", "should", "can", "could", "may", "would", "you", "i", "i'll", "me", "to", "do",
    "want", "like", "so", "ok", "okay", "then",
];

/// Where what is moved ends, and where to, or why, begins.
#[rustfmt::skip]
const THEN: &[&str] = &[
    "to", "until", "till", "after", "before", "into", "by", "because", "since", "so", "if", "when",
    "as", "and", "but", "then", "instead", "unless", "for",
];

/// Words that say nothing about *which* event is meant: what one is called in
/// general, when it is, which way it goes, and the small words around it. Any
/// other word is a name, however short: "lunch with Al" is not lunch with Sam.
/// One that is also a month -- May, June -- is only a month here.
#[rustfmt::skip]
const SAYS_NOTHING: &[&str] = &[
    "meeting", "meetings", "event", "events", "appointment", "appointments", "call", "calls",
    "calendar", "session", "invite", "invitation", "booking", "slot", "thing", "one", "ones",
    "a", "an", "my", "it", "us", "me", "at", "on", "in", "of", "up", "am", "pm",
    "the", "with", "from", "about", "this", "that", "our", "your", "his", "her", "its", "their",
    "him", "them", "please", "thanks", "back", "forward", "ahead", "out", "off", "over", "earlier",
    "later", "hour", "hours", "half", "minute", "minutes", "min", "mins", "time",
    "weekly", "daily", "monthly", "regular", "usual", "upcoming", "whole", "entire",
];

/// Words that say which of several, or when, in a way not worked out here:
/// where an event has namesakes, one of these leaves it open.
#[rustfmt::skip]
const SAYS_WHEN: &[&str] = &[
    "next", "last", "other", "another", "first", "second", "third", "week", "weekend", "month", "year",
    "yesterday", "morning", "noon", "afternoon", "evening", "night", "two",
    "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december",
    "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
];

/// A stop after one of these is not the end of a sentence.
const SHORTENED: &[&str] = &["dr", "mr", "mrs", "ms", "prof", "st", "jr", "sr", "vs"];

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
                    && !words(here).last().is_some_and(|w| SHORTENED.contains(&w.as_str()))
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

/// What `sentence` asks, or offers, to move: the words between the verb and
/// where to. A clause of it may be the request ("something came up, can you
/// move ..."), which it has to be from its first word.
fn moved_by(sentence: &str, who: WhoAsked) -> Option<Vec<String>> {
    let clauses: Vec<Vec<String>> = sentence.split(',').map(words).collect();
    clauses.iter().enumerate().find_map(|(at, clause)| {
        let verb = clause.iter().position(|word| MOVING.contains(&word.as_str()))?;
        let before = &clause[..verb];
        let may = |list: &[&str]| before.iter().all(|word| list.contains(&word.as_str()));
        let asks = match who {
            WhoAsked::Person => may(ASKING),
            WhoAsked::Assistant => {
                may(OFFERING) && before.iter().any(|word| matches!(word.as_str(), "i" | "me"))
            }
        };
        asks.then(|| {
            // A comma does not end it: more about it can only narrow it down.
            let rest = clause[verb + 1..].iter().chain(clauses[at + 1..].iter().flatten());
            rest.take_while(|word| !THEN.contains(&word.as_str())).cloned().collect()
        })
    })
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

/// Whether two events go by the same title and are the same thing: on two
/// calendars, on two days, or with the same people.
fn namesakes(a: &Event, b: &Event) -> bool {
    let series = |e: &Event| series_key_of(&e.uid, e.series.as_deref());
    words(&a.title) == words(&b.title)
        && (a.start == b.start || series(a) == series(b) || called(a) == called(b))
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
/// from `today` on.
fn means(moved: &[String], event: &Event, coming: &[Event], today: Date) -> bool {
    let mut names = HashSet::new();
    let (mut weekdays, mut dates) = (Vec::new(), Vec::new());
    let mut open = false;
    for word in moved {
        if let Some(day) = weekday(word) {
            weekdays.push(day);
        } else if matches!(word.as_str(), "today" | "tonight") {
            dates.push(today);
        } else if word == "tomorrow" {
            dates.push(today.saturating_add(jiff::Span::new().days(1)));
        } else if SAYS_WHEN.contains(&word.as_str()) || word.starts_with(char::is_numeric) {
            open = true;
        } else if !SAYS_NOTHING.contains(&word.as_str()) {
            names.insert(word.clone());
        }
    }
    let on_the_day = |e: &Event| {
        weekdays.iter().all(|day| e.local_date.weekday() == *day)
            && dates.iter().all(|date| e.local_date == *date)
    };
    if names.is_empty()
        || !names.is_subset(&called(event))
        || !on_the_day(event)
        || !coming.iter().any(|e| e.id == event.id)
    {
        return false;
    }
    let (same, others): (Vec<&Event>, Vec<&Event>) =
        coming.iter().partition(|e| namesakes(e, event));
    if others.into_iter().any(|other| names.is_subset(&called(other))) {
        return false;
    }
    // Of several alike, the next one, and none where the words say it might be
    // another.
    let mut alike = same.into_iter().filter(|e| on_the_day(e) && e.start != event.start).peekable();
    alike.peek().is_none() || (!open && alike.all(|e| e.start > event.start))
}

/// Whether the person's message asks for `event` to be moved.
pub(super) fn asked_for(message: &str, event: &Event, coming: &[Event], today: Date) -> bool {
    words(message).len() <= MAX_WORDS
        && sentences(message)
            .iter()
            .filter_map(|sentence| moved_by(sentence, WhoAsked::Person))
            .any(|moved| means(&moved, event, coming, today))
}

/// Whether the assistant's last reply ended by offering to move `event`, for
/// the person to have said yes to.
pub(super) fn offered(reply: &str, event: &Event, coming: &[Event], today: Date) -> bool {
    sentences(reply)
        .last()
        .and_then(|sentence| moved_by(sentence, WhoAsked::Assistant))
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
            "Something came up, could you move lunch to before the quarterly review?",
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
            "Remind me to push the deck before lunch with Sam",
            "remind me to change my shoes for lunch with Sam",
            "Remind me to bring the contract to lunch with Sam",
            "Sam wrote: can we move lunch to Friday?",
            // What they ask for is not on the calendar.
            "Move my gym session to after lunch with Sam",
            "Push my haircut to Friday. I have lunch with Sam that day.",
            "move the budget lunch to Friday",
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
    fn a_series_is_its_next_time_unless_they_say_the_day() {
        let weekly = |days| Event { uid: "sync".into(), ..event("Sync", days, &["Sam Lee"]) };
        // Thursday, Monday, and the Thursday after.
        let coming = [weekly(2), weekly(6), weekly(9)];
        assert_eq!(moves("move the sync with Sam to Friday", &coming), ["Sync 3"]);
        assert_eq!(moves("move Monday's sync to Friday", &coming), ["Sync 7"]);
        assert_eq!(moves("move Thursday's sync to Friday", &coming), ["Sync 3"]);
        for said in ["move next week's sync to Friday", "move the 5 pm sync to Friday"] {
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
            "Move the quarterly review to Friday, says Pat",
            "",
        ] {
            assert_eq!(yes_to(reply), [false, false], "{reply}");
        }
    }
}
