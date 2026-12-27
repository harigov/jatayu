//! Times that are taken: what is on the calendar, and what the person wrote down
//! for themselves.
//!
//! A note that says "Results on Wednesday. Leave by 3" is as much a part of
//! Wednesday as a meeting is, and a calendar with nothing on it that afternoon
//! offered a client half past two. So the days and times in the person's own notes
//! are read here, by the reader that reads them in mail, and stand beside the
//! calendar in a brief and in a suggested reply.

use super::words;
use jatayu_core::Vault;
use jatayu_core::mail::availability::{self, Schedule};
use jatayu_core::mail::clocks::OnClock;
use jatayu_core::mail::times;
use jatayu_core::note::NoteOrigin;
use jatayu_core::store::calendars::EventQuery;
use jatayu_core::store::notes::NoteQuery;
use jatayu_core::text::{one_line_ellipsized, stems};
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp};
use std::collections::HashSet;

/// How long ago a note may have been written and still say what a coming day holds.
const NOTE_DAYS: i64 = 60;
/// How many of the newest notes are opened.
const NOTES_READ: usize = 60;
/// How much of what the note says is kept.
const LINE_CHARS: usize = 160;
/// How long something with no end is taken to last, and somewhere they have to leave
/// for.
const LASTS: SignedDuration = SignedDuration::from_hours(1);
const AWAY: SignedDuration = SignedDuration::from_hours(2);

/// A time the person's own notes keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnHold {
    pub day: Date,
    pub start: Timestamp,
    pub end: Timestamp,
    /// The sentence that says so.
    pub line: String,
    /// It is when to set off, and not when something begins.
    pub leave: bool,
    /// What it is about is hard, and is not to be said.
    pub quiet: bool,
}

/// The times from `today` to `last` that the person's own notes keep.
///
/// Only what they wrote themselves, and only a time on a day: a note that lists
/// somebody's offers ("Tuesday at 2 or Thursday") keeps none of them, and neither
/// does a deadline ("send it by 5").
pub fn own_holds(vault: &Vault, today: Date, last: Date, zone: &TimeZone) -> Vec<OwnHold> {
    let Ok(oldest) = today.checked_sub(Span::new().days(NOTE_DAYS)) else { return Vec::new() };
    let day_of = |at: Timestamp| at.to_zoned(zone.clone()).date();
    let mut notes: Vec<_> = vault
        .notes(&NoteQuery::default())
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n.origin() == NoteOrigin::Own && day_of(n.updated_at) >= oldest)
        .collect();
    notes.sort_by_key(|n| std::cmp::Reverse(n.updated_at));
    let mut out: Vec<OwnHold> = Vec::new();
    for listed in notes.into_iter().take(NOTES_READ) {
        let Ok(note) = vault.note(listed.id) else { continue };
        let (begun, written) = (day_of(note.created_at), day_of(note.updated_at));
        let text = format!("{}\n\n{}", note.title, note.body.plain_text());
        // "Thursday" in a note of last month, opened again today, may be either week's:
        // only a day that is the same whichever it was written on is kept.
        let sure = (begun != written).then(|| in_text(&text, begun, zone));
        for hold in in_text(&text, written, zone) {
            if sure.as_ref().is_some_and(|s| !s.iter().any(|h| h.start == hold.start)) {
                continue;
            }
            let known = |h: &OwnHold| h.day == hold.day && h.start == hold.start;
            if hold.day >= today && hold.day <= last && !out.iter().any(known) {
                out.push(hold);
            }
        }
    }
    out.sort_by_key(|h| h.start);
    out
}

/// The lines of `text` that are about one thing, together. Each is its own, but for
/// those under a line that is only a day, and one that goes on about the line above it:
/// when to leave for that, and when they are back.
fn together(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (mut open, mut under_a_day) = (false, false);
    for line in text.lines().map(str::trim) {
        let lower = line.to_lowercase();
        let goes_on = words::is_leaving(&lower) || says_back(&lower);
        match out.last_mut() {
            _ if line.is_empty() => open = false,
            Some(above) if open && !names_a_day(&lower) && (under_a_day || goes_on) => {
                above.push('\n');
                above.push_str(line);
            }
            _ => {
                (open, under_a_day) = (true, is_only_a_day(&lower));
                out.push(line.to_string());
            }
        }
    }
    out
}

/// Whether `line`, in lower case, says a day of the week or a month, or "tomorrow".
fn names_a_day(line: &str) -> bool {
    line.split(|c: char| !c.is_alphabetic())
        .any(|w| words::is_of_the_calendar(w) || matches!(w, "today" | "tomorrow" | "tonight"))
}

/// Whether `line`, in lower case, is a day and nothing else, as a heading is.
fn is_only_a_day(line: &str) -> bool {
    let other = |w: &str| {
        !words::is_of_the_calendar(w)
            && !matches!(w, "today" | "tomorrow" | "the" | "of" | "st" | "nd" | "rd" | "th")
    };
    names_a_day(line)
        && !line.split(|c: char| !c.is_alphabetic()).any(|w| !w.is_empty() && other(w))
}

/// The times `text`, written on `written`, keeps. A day that is named is the day of
/// every time after it in what belongs together, and of none in the next.
fn in_text(text: &str, written: Date, zone: &TimeZone) -> Vec<OwnHold> {
    let mut out = Vec::new();
    for group in together(text) {
        let named = times::with_limits(&group, written);
        // What is hard is so of its own line, and of when to leave for it.
        let hard = |sentence: &str| {
            let line = group.lines().find(|l| l.contains(sentence.trim())).unwrap_or(&group);
            let lower = line.to_lowercase();
            let goes_on = words::is_leaving(&lower) || says_back(&lower);
            words::is_hard(if goes_on { &group } else { line })
        };
        let at = |day: Date, time: Time| {
            Some(day.to_datetime(time).to_zoned(zone.clone()).ok()?.timestamp())
        };
        for n in &named {
            let Some(from) = n.from.filter(|_| n.clock == OnClock::Unsaid) else { continue };
            let sentence = n.sentence.to_lowercase();
            // "Mass at 9:30, leave the house at 9:00": one of the two is when to go.
            let here = clause(n).to_lowercase();
            let leaves = |o: &&times::Named| {
                o.sentence == n.sentence
                    && o.from != n.from
                    && clause(o) != clause(n)
                    && words::is_leaving(&clause(o).to_lowercase())
            };
            let elsewhere = !words::is_leaving(&here) && named.iter().any(|o| leaves(&o));
            // When they are back is the end of having left, and nothing of its own.
            if elsewhere && says_back(&here) {
                continue;
            }
            let leave = words::is_leaving(&sentence) && !elsewhere;
            if turned_down(n) || words::is_open(&sentence) || (!leave && is_deadline(n)) {
                continue;
            }
            // "Leave by 7", with nothing to say which: people note when to set off for
            // their mornings.
            let from = n.or_else.filter(|_| leave).map_or(from, |early| early.time());
            let Some(start) = at(n.day, from) else { continue };
            // Until the last thing that is said of that day: the appointment they are
            // leaving for, or when they are back.
            let later = named
                .iter()
                .filter(|o| o.day == n.day && o.sentence != n.sentence || o.from > n.from)
                .filter(|o| o.day == n.day)
                .filter_map(|o| at(o.day, o.until.or(o.from)?))
                .filter(|t| *t > start && t.duration_since(start) < SignedDuration::from_hours(6))
                .max();
            let end = match n.until.and_then(|until| at(n.day, until)).filter(|t| *t > start) {
                Some(end) => end,
                None if leave => {
                    let back = named
                        .iter()
                        .filter(|o| o.sentence == n.sentence && o.day == n.day)
                        .filter(|o| says_back(&clause(o).to_lowercase()))
                        .find_map(|o| at(o.day, o.from?).filter(|t| *t > start));
                    back.unwrap_or_else(|| later.map_or(start + AWAY, |t| t.max(start + AWAY)))
                }
                None => start + LASTS,
            };
            out.push(OwnHold {
                day: n.day,
                start,
                end,
                line: one_line_ellipsized(&n.sentence, LINE_CHARS),
                leave,
                quiet: hard(&n.sentence),
            });
        }
    }
    out
}

/// "by 5", "before Friday at noon": when something is to be done, not when they are
/// taken.
fn is_deadline(named: &times::Named) -> bool {
    let by = |w: &str| matches!(w, "by" | "before" | "until" | "till" | "due" | "deadline");
    let words = named.words.to_lowercase();
    let first = words.split(" \u{2026} ").next().unwrap_or_default();
    let sentence = named.sentence.to_lowercase();
    let before = sentence.split(first).next().unwrap_or_default();
    // "Expires Wed 18 Nov 17:00": it lapses then, and nobody has to be anywhere.
    named.limit
        || words::lapses(&clause(named))
        || by(first.split_whitespace().next().unwrap_or_default())
        || before.split_whitespace().last().is_some_and(by)
}

/// Whether the words right around the time turn it down. "Pick up Zuri at 2:50, Emeka
/// is away" does not: it is why they go.
fn turned_down(named: &times::Named) -> bool {
    times::Named { sentence: clause(named), ..named.clone() }.turned_down()
}

/// "Wednesday afternoon", with no hour given.
fn is_part_of_a_day(named: &times::Named) -> bool {
    let sentence = named.sentence.to_lowercase();
    sentence.split(&named.words.to_lowercase()).skip(1).any(|after| {
        let next = after.split(|c: char| !c.is_alphabetic()).find(|w| !w.is_empty());
        matches!(next, Some("morning" | "afternoon" | "evening" | "night"))
    })
}

/// Whether a part of a sentence, in lower case, is about being back.
fn says_back(part: &str) -> bool {
    part.split(|c: char| !c.is_alphabetic()).any(|w| w == "back")
}

/// The part of the sentence that has the time in it.
fn clause(named: &times::Named) -> String {
    let time = named.words.split_whitespace().last().unwrap_or_default();
    named
        .sentence
        .split([',', ';', '(', ')', '\u{2013}', '\u{2014}'])
        .find(|part| part.contains(time))
        .unwrap_or(&named.sentence)
        .trim()
        .to_string()
}

/// What is on the person's calendar and in their notes for the weeks a mail is
/// likely to ask about, for saying whether a time it names suits.
pub(super) struct Kept {
    schedule: Schedule,
    today: Date,
    zone: TimeZone,
    hour24: bool,
}

impl Kept {
    /// `None` where nothing says how their time is spent, or what does is not up to
    /// date: an hour nothing is known about is not a free one.
    pub(super) fn on_the_calendar(
        vault: &Vault,
        now: Timestamp,
        today: Date,
        zone: &TimeZone,
        own: &HashSet<String>,
        holds: &[OwnHold],
    ) -> Option<Kept> {
        let last = today.checked_add(Span::new().days(availability::DAYS_AHEAD)).ok()?;
        let shown: Vec<_> = vault.calendars().ok()?.into_iter().filter(|c| c.visible).collect();
        if shown.iter().any(|c| !availability::is_current(c, now)) {
            return None;
        }
        let feeds: HashSet<_> =
            shown.iter().filter(|c| c.origin.is_followed()).map(|c| c.id).collect();
        let query = EventQuery { visible_only: true, ..EventQuery::between(today, last) };
        let events = vault.events(&query).ok()?;
        // A feed of holidays and nothing else says nothing about their time.
        if feeds.len() == shown.len() && events.iter().all(|e| e.all_day) {
            return None;
        }
        let mut schedule = Schedule::through(last);
        for event in &events {
            schedule.add_event(event, feeds.contains(&event.calendar_id), false, own);
        }
        for hold in holds {
            // They leave for what is next on the calendar, which is what they are asked
            // about, and not in its way.
            let next = events
                .iter()
                .filter(|e| hold.leave && !e.all_day && e.start > hold.start)
                .map(|e| e.start)
                .min();
            let end = next.map_or(hold.end, |next| next.min(hold.end));
            schedule.add_own((!hold.quiet).then_some(hold.line.as_str()), hold.start, end);
        }
        Some(Kept { schedule, today, zone: zone.clone(), hour24: vault.hour24() })
    }

    /// The times `text`, written at `at`, names that are still to come, each
    /// with what is on the calendar then.
    pub(super) fn named_in(&self, text: &str, at: Timestamp) -> Vec<String> {
        const MOST: usize = 4;
        times::named(text, at.to_zoned(self.zone.clone()).date())
            .iter()
            .filter(|n| n.day >= self.today && (n.from.is_some() || is_part_of_a_day(n)))
            .filter_map(|n| self.schedule.look_up(n, &self.zone))
            .take(MOST)
            .collect()
    }

    /// The first time `text` asks for that is not free, and what is on then. What the
    /// two have a word in common for is what was asked about, and clashes with nothing.
    pub(super) fn clash(&self, text: &str, at: Timestamp) -> Option<String> {
        let about = stems(text);
        times::named(text, at.to_zoned(self.zone.clone()).date())
            .iter()
            .filter(|n| n.day >= self.today && !n.limit && n.or_else.is_none())
            .filter(|n| !n.turned_down())
            .find_map(|n| {
                let on = self.schedule.taken(n, &self.zone)?;
                let itself = stems(on).iter().any(|word| about.contains(word));
                (!itself).then(|| {
                    let when = super::list::by_words(n.day, n.from, self.hour24);
                    format!("{when} is taken: {on}.")
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn read(text: &str) -> Vec<(i8, String, String, bool, bool)> {
        let clock = |t: Timestamp| t.to_zoned(TimeZone::UTC).strftime("%H:%M").to_string();
        in_text(text, date(2026, 11, 13), &TimeZone::UTC)
            .into_iter()
            .map(|h| (h.day.day(), clock(h.start), clock(h.end), h.leave, h.quiet))
            .collect()
    }

    #[test]
    fn a_time_to_leave_by_keeps_the_time_after_it_and_says_nothing_of_why() {
        let holds = read("Wednesday 18: biopsy results at 3:30. Leave by 3.");
        assert_eq!(
            holds,
            [
                (18, "15:30".into(), "16:30".into(), false, true),
                (18, "15:00".into(), "17:00".into(), true, true)
            ]
        );
    }

    #[test]
    fn only_the_time_beside_the_leaving_is_one_to_leave_at() {
        assert_eq!(
            read("Sunday 22: Mass at 9:30 at St. Isabel's, leave the house at 9:00."),
            [
                (22, "09:30".into(), "10:30".into(), false, false),
                (22, "09:00".into(), "11:00".into(), true, false)
            ]
        );
        assert_eq!(
            read("Saturday: leave the school at 7:15, back about 4:30."),
            [(14, "07:15".into(), "16:30".into(), true, false)]
        );
    }

    #[test]
    fn a_school_run_is_kept_and_an_offer_or_a_deadline_is_not() {
        assert_eq!(
            read("Pick up Zuri on Tuesday at 2:50, Emeka is away"),
            [(17, "14:50".into(), "15:50".into(), false, false)]
        );
        assert_eq!(read("Could do Tuesday at 2 or Thursday at 4"), []);
        assert_eq!(read("Send Peg the paper by Wednesday at 12:00"), []);
        assert_eq!(read("Order 30 units on Friday, by 3"), []);
        assert_eq!(read("Lunch with Jo on Friday at noon, canceled"), []);
        assert_eq!(read("Offer: expires Wed 18 Nov 17:00"), []);
        // The next line is about something else, whether or not one is left empty.
        assert_eq!(read("Friday is the party.\n\nCall the plumber at 4:00"), []);
        assert_eq!(read("Friday is the party.\nCall the plumber at 4:00"), []);
    }

    #[test]
    fn a_line_that_is_only_a_day_is_the_day_of_the_lines_under_it() {
        assert_eq!(
            read("Wednesday 18\nBiopsy results at 3:30\nTeam lunch at 12:30\n\nRing Jo at 5:00"),
            [
                (18, "15:30".into(), "16:30".into(), false, true),
                (18, "12:30".into(), "13:30".into(), false, false)
            ]
        );
        // When to leave is for the line above, and as private as it.
        assert_eq!(
            read("Biopsy results Wednesday at 3:30\nLeave by 3\nOil the gate"),
            [
                (18, "15:30".into(), "16:30".into(), false, true),
                (18, "15:00".into(), "17:00".into(), true, true)
            ]
        );
    }
}
