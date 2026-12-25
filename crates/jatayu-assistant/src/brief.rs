//! Briefs: the morning brief, the evening one, the week ahead, and the daily
//! podcast.
//!
//! A brief is what a good chief of staff hands somebody before the day: the
//! shape of the day in one sentence, then only what helps them act. It is a
//! routine the application owns -- [`jatayu_core::routine::RoutineKind::Brief`] --
//! and, like a dream, it starts from a *digest* built here from what the vault
//! already answers: the day's events and who is on them, those people's cards
//! and the last meeting note with them, what is due, what mail is waiting,
//! where targets stand, birthdays, catch-ups and unread stories. The service
//! adds the weather and the mail follow-ups (see [`Extras`]), hands the digest
//! to the model with [`instructions`], and keeps what comes back, parsed by
//! [`parse`], on the run as a [`Brief`].
//!
//! What a brief *is* -- its kind, sections, settings and the digest a kept one
//! was written from -- is `jatayu_core::brief`, which the records hold. This is
//! what is done with them.
//!
//! See `docs/plans/briefs.md` for why it is shaped this way.
//!
//! # The daily podcast
//!
//! The fourth brief is not about the day. It is a script for somebody to
//! listen to while they exercise, made from what has arrived in the Feed since
//! the last one -- podcasts, newsletters, feeds -- and it has none of the
//! sections above: [`PodcastBrief`] says what it is made from and how long it
//! runs, and [`podcast_digest`] reads the stories instead of the calendar.
//! The model's answer has the same two halves, with the script after the
//! marker (see [`script`]), and the service renders the script into audio
//! afterwards. See `docs/plans/podcasts.md`.
//!
//! # The model's answer
//!
//! One message, Markdown first, then speech:
//!
//! ```text
//! # A light Saturday: two meetings after lunch and the grant report is due.
//!
//! ## Your day {schedule}
//! ...
//!
//! ## Due today {tasks}
//! ...
//!
//! --- spoken ---
//! Good morning, Sam. ...
//! ```
//!
//! The `{section}` after a heading is what lets the interface draw each
//! section's picture -- the timeline beside "Your day", the weather beside
//! "Weather" -- from the digest rather than from anything the model wrote. It
//! is taken off again before the brief goes anywhere a person reads it.

use jiff::civil::{Time, time};

use jatayu_core::brief::*;

mod build;
mod check;
mod choosing;
mod holds;
mod list;
mod markdown;
mod occasions;
mod parse;
mod prompt;
mod upkeep;
mod words;
use build::blocks_on;
pub(crate) use build::events_on;
pub use build::{
    Extras, digest, free_stretches, newest, own_addresses, podcast_digest, weather_from,
};
pub use check::{Asked, finish};
pub use holds::{OwnHold, own_holds};
pub use markdown::DigestMarkdown;
use markdown::{clock, task_line};
use parse::plain;
pub use parse::{Parsed, parse, podcast_title, script, speakable_from};
pub use prompt::instructions;

// ---- caps -----------------------------------------------------------------

/// Longest any list in a digest gets. A brief is short; a digest twice as long
/// as the brief it becomes is already generous.
pub const MAX_ITEMS: usize = 8;

/// How many people a brief prepares the person for. Past this the day is a
/// conference, and a line per person would be the whole brief.
pub const MAX_PEOPLE: usize = 8;

/// A meeting with more guests than this is not "a meeting with these people"
/// -- an all-hands, a webinar -- and its guests are not listed one by one.
pub const MAX_GUESTS_FOR_PEOPLE: usize = 8;

/// How many all-day events, and how many timed ones, a brief keeps for its
/// day. The free time and the meeting load are worked out before the cut.
pub const MAX_ALL_DAY: usize = 4;
pub const MAX_TIMED: usize = 24;

/// How many of a day's events the weekly brief names, per day of the week.
pub const MAX_DAY_EVENTS: usize = 5;

/// How many unread stories are offered for "Worth reading".
pub const MAX_STORIES: usize = 8;

/// How much of the last meeting note with someone the digest quotes.
pub const NOTE_EXCERPT_CHARS: usize = 360;

/// How much of a story's summary the digest quotes.
pub const STORY_SUMMARY_CHARS: usize = 220;

/// How far back the last meeting note with someone is looked for.
pub const LAST_MET_DAYS: i64 = 120;

/// How much of a goal's notes the digest quotes: the first line, which is
/// where somebody writes how much it matters ("Tier 1 -- ...").
pub const GOAL_NOTE_CHARS: usize = 100;

/// How many goals the weekly brief says how they stand, and how many projects
/// under each. A goal worth a line is one of the few that matter this week.
pub const MAX_GOAL_LINES: usize = 8;
pub const MAX_PROJECTS_PER_GOAL: usize = 3;

/// How long a project may go with nothing finished in it before the weekly
/// brief says nothing is moving.
pub const STALLED_PROJECT_DAYS: i64 = 14;

/// The tag the person puts on work they have handed to somebody else, which
/// the weekly brief says is moving or is not.
pub const DELEGATED_TAG: &str = "delegated";

/// How much of what a story says the podcast's digest quotes: an article, a
/// newsletter issue or show notes; and, longer, an episode's article written
/// from its transcript, which holds an hour of talk.
pub const PODCAST_EXCERPT_CHARS: usize = 1_200;
pub const PODCAST_TRANSCRIPT_CHARS: usize = 2_400;

/// The most characters of excerpts one podcast digest holds, so sixty
/// minutes' worth of long articles cannot outgrow a context window.
pub const PODCAST_TOTAL_CHARS: usize = 60_000;

/// How far back a podcast looks when no earlier one is on record.
pub const PODCAST_FIRST_HOURS: i64 = 24;

/// The furthest back it ever looks: a podcast that was not made for a week
/// does not read out a week and a half.
pub const PODCAST_MAX_DAYS: i64 = 7;

/// How far before the last podcast's digest the next one looks, so a story
/// that arrived just before it was made, and was too late to be in it, is not
/// lost. What the last one already told is left out by name, so nothing is
/// told twice.
pub const PODCAST_OVERLAP_HOURS: i64 = 6;

/// How long before a story arrived it may have been published and still be
/// new to a podcast: a newsletter filed late, a show followed this morning
/// with a week of episodes behind it. Older than that, it is a back catalogue,
/// not news.
pub const PODCAST_LATE_DAYS: i64 = 7;

/// How far ahead a birthday is worth mentioning.
pub const OCCASION_DAYS: i64 = 7;

/// The line between the written brief and the spoken one in the model's
/// answer. See the module doc.
pub const SPOKEN_MARKER: &str = "--- spoken ---";

/// The line before the digest in a brief's first message, so the interface
/// can find it in a transcript without guessing. Nothing else may use it.
pub const DIGEST_MARKER: &str = "--- brief digest ---";

/// The stretch of a day a free gap is looked for in: eight in the morning to
/// eight at night. Free time at four in the morning is not worth a line.
const DAY_STARTS: Time = time(8, 0, 0, 0);
const DAY_ENDS: Time = time(20, 0, 0, 0);

/// A gap shorter than this is not "free time", it is the walk between rooms.
const MIN_FREE_MINUTES: i64 = 45;

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use jiff::civil::Date;
    use jiff::tz::TimeZone;

    pub(super) fn at(day: Date, h: i8, m: i8) -> Timestamp {
        day.at(h, m, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp()
    }
}
