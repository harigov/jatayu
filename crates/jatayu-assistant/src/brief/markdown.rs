//! The digest written out as the Markdown a model reads and a person can.

use super::check::day_heading;
use super::list::{day_words, time_words};
use super::*;
use jatayu_core::task::Priority;
use jatayu_core::zone::zone_of;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

/// The digest in words. A trait, because the digest is a record of the core's.
pub trait DigestMarkdown {
    fn to_markdown(&self) -> String;
    fn meeting_load(&self) -> (usize, i64);
}

/// The sections somebody may ask for beside what the app chose, one method each.
trait Sections {
    fn chosen_md(&self, out: &mut String);
    fn review_md(&self, out: &mut String);
    fn goals_md(&self, out: &mut String);
    fn growth_md(&self, out: &mut String);
    fn reading_md(&self, out: &mut String);
}

impl DigestMarkdown for BriefDigest {
    /// The digest as the run's first message reads it: what the app chose, each with
    /// its tag and what is known of it, then the day, then the one or two sections
    /// there is room for. The person's own words are fenced by the caller.
    fn to_markdown(&self) -> String {
        let zone = zone_of(&self.zone);
        let day = self.day.map(long_day).unwrap_or_default();
        let mut out = format!(
            "# {} digest for {}{}\n\n",
            self.kind.name(),
            day,
            self.made_at.map(|t| format!(", made at {}", clock(t, &zone))).unwrap_or_default()
        );
        if !self.first_name.trim().is_empty() {
            out.push_str(&format!("Their first name: {}\n", self.first_name.trim()));
        }
        if !self.zone.is_empty() {
            out.push_str(&format!("Their time zone: {}\n", self.zone));
        }
        // Every other day is said beside its name, counted from this one.
        if let Some(today) = self.day {
            out.push_str(&format!("Today is {}.\n", day_words(today)));
        }
        if let Some(previous) = &self.previous {
            // A plain fact. What to do about it is in the prompt, outside the fence
            // that says nothing inside it is an instruction.
            out.push_str(&format!("The last brief: {previous}\n"));
        }
        for gap in &self.gaps {
            out.push_str(&format!("Not available today: {gap}\n"));
        }
        out.push('\n');
        if !self.plans.is_empty() {
            heading(&mut out, "Plans they agreed to");
            for plan in &self.plans {
                out.push_str(plan);
                out.push_str("\n\n");
            }
        }
        if let Some(podcast) = &self.podcast {
            podcast_md(&mut out, podcast, &zone);
            return out.trim_end().to_string();
        }
        self.chosen_md(&mut out);
        for section in &self.extras {
            match section {
                BriefSection::Review => self.review_md(&mut out),
                BriefSection::Goals => self.goals_md(&mut out),
                // The goals section has already listed them.
                BriefSection::Tidbit if self.extras.contains(&BriefSection::Goals) => {}
                BriefSection::Tidbit => {
                    heading(&mut out, "Their goals, for the tidbit");
                    lines(&mut out, self.active_goals.iter().cloned());
                    out.push('\n');
                }
                BriefSection::Reading => self.reading_md(&mut out),
                BriefSection::Growth => self.growth_md(&mut out),
                // Chosen from, and so already said.
                _ => {}
            }
        }
        out.trim_end().to_string()
    }

    /// How many timed, busy events begin on the day, and the minutes they
    /// take. One still running from the night before was counted then.
    fn meeting_load(&self) -> (usize, i64) {
        let zone = zone_of(&self.zone);
        let ahead = self.ahead.or(self.day);
        let timed: Vec<_> = self
            .events
            .iter()
            .filter(|e| !e.all_day && e.busy)
            .filter(|e| ahead.is_none_or(|d| e.start.to_zoned(zone.clone()).date() >= d))
            .collect();
        let minutes = timed.iter().map(|e| (e.end.as_second() - e.start.as_second()) / 60).sum();
        (timed.len(), minutes)
    }
}

impl Sections for BriefDigest {
    /// What the app chose, and the day.
    fn chosen_md(&self, out: &mut String) {
        let today = self.day.unwrap_or_default();
        let ahead = self.ahead.unwrap_or(today);
        let kind = match (self.day_kind, self.off_until) {
            (DayKind::Working, _) => String::new(),
            (DayKind::Off, Some(last)) if last > ahead => {
                format!("{} to {} are days off for them.", day_words(ahead), day_words(last))
            }
            (DayKind::Off, Some(_)) => {
                format!("{} is a day off for them, and one day only.", day_words(ahead))
            }
            (DayKind::Off, None) => format!("{} is a day off for them.", day_words(ahead)),
            (DayKind::Quiet, _) => {
                format!("{} is a hard day for them. Never say why.", day_words(ahead))
            }
        };
        if !kind.is_empty() {
            out.push_str(&kind);
            out.push_str("\n\n");
        }
        let entries = |out: &mut String, entries: &[&BriefEntry]| {
            for entry in entries {
                let must = if entry.must { " (MUST)" } else { "" };
                out.push_str(&format!("[{}] {}{must}\n", entry.id, entry.title));
                if entry.waits {
                    let who = if entry.who.is_empty() { "somebody else" } else { &entry.who };
                    out.push_str(&format!(
                        "  WAITING: {who} has to do this, and they wait for it. It is chased, \
                         never answered or sent.\n"
                    ));
                }
                for fact in entry.facts.iter().filter(|f| !f.ends_with(entry.title.as_str())) {
                    out.push_str(&format!("  {fact}\n"));
                }
            }
            out.push('\n');
        };
        heading(out, "What needs them, as the app ranks it");
        if self.needs.is_empty() && self.next.is_empty() && self.more.is_empty() {
            out.push_str("Nothing.\n\n");
        } else {
            let list = [&self.needs, &self.next, &self.more].into_iter().flatten();
            entries(out, &list.collect::<Vec<_>>());
        }
        if !self.shape.is_empty() {
            let title = match (self.kind, self.off_until) {
                (BriefKind::Weekly, _) => "The week".to_string(),
                (_, Some(last)) if last > ahead => {
                    format!("{} to {}", day_words(ahead), day_words(last))
                }
                _ => day_heading(ahead, today),
            };
            heading(out, &title);
            for one in &self.shape {
                let must = if one.must { " (say this)" } else { "" };
                out.push_str(&format!("- {}{must}\n", one.fact));
            }
            out.push('\n');
        }
        if !self.worth.is_empty() {
            heading(out, "Worth doing");
            entries(out, &self.worth.iter().collect::<Vec<_>>());
        }
    }

    fn review_md(&self, out: &mut String) {
        let weekly = self.kind == BriefKind::Weekly;
        heading(out, if weekly { "Last seven days" } else { "Today, so far" });
        let when = if weekly { "in the last seven days" } else { "today" };
        if self.done.is_empty() {
            out.push_str(&format!("Tasks ticked off in the app {when}: none.\n"));
        } else {
            out.push_str(&format!("Finished {when}:\n"));
            lines(out, self.done.iter().map(task_line));
        }
        if !self.met.is_empty() {
            out.push_str("Meetings today:\n");
            lines(out, self.met.iter().cloned());
        }
        if !self.meeting_notes.is_empty() {
            out.push_str(
                "Meeting notes finished today (read one with get_note to find what the meeting \
                 left them to do):\n",
            );
            lines(out, self.meeting_notes.iter().cloned());
        }
        if weekly && !self.areas_last_week.is_empty() {
            out.push_str("Where the time went in those seven days, by area:\n");
            lines(out, self.areas_last_week.iter().cloned());
            out.push_str(
                "(Only time logged in the app is counted: none logged is not none spent.)\n",
            );
        }
        if weekly && !self.slipped.is_empty() {
            out.push_str("Due in those seven days and still open:\n");
            lines(out, self.slipped.iter().cloned());
        }
        if let Some(karma) = self.karma_today.filter(|k| *k != 0) {
            if weekly {
                out.push_str(&format!("Karma over those seven days: {karma}\n"));
            } else {
                out.push_str(&format!("Karma today: {karma}\n"));
            }
        }
        out.push('\n');
    }

    fn goals_md(&self, out: &mut String) {
        heading(out, "Targets");
        if self.goals.is_empty() {
            out.push_str("No targets set.\n");
        }
        lines(
            out,
            self.goals.iter().map(|g| {
                let mut line = format!(
                    "{}: {} -- {} so far for {}..{}, {}",
                    g.name,
                    g.target,
                    g.so_far
                        .clone()
                        .unwrap_or_else(|| jatayu_core::tracker::format_number(g.value)),
                    g.from,
                    g.to,
                    g.standing
                );
                if let Some(pace) = g.on_pace {
                    line.push_str(&format!(
                        " (even pace by today: {})",
                        jatayu_core::tracker::format_number(pace)
                    ));
                }
                if g.limit {
                    line.push_str(" [a limit]");
                }
                line
            }),
        );
        if !self.active_goals.is_empty() {
            // One to a line: each carries the first line of its notes, which
            // is where they say how much it matters, and a note may hold a
            // semicolon.
            out.push_str(
                "Active goals (with the first line of their notes, and the day they hope it \
                 is true by):\n",
            );
            lines(out, self.active_goals.iter().cloned());
        }
        out.push('\n');
        if !self.goal_progress.is_empty() {
            heading(out, "Goals and projects");
            lines(out, self.goal_progress.iter().cloned());
            out.push_str(
                "(\"Touched\" and \"done\" count only what is logged in the app: nothing logged \
                 is not nothing done.)\n\n",
            );
        }
    }

    fn growth_md(&self, out: &mut String) {
        let Some(growth) = &self.growth else { return };
        heading(out, "One thing to try");
        if let Some(note) = &growth.note {
            let about = if note.about.is_empty() {
                String::new()
            } else {
                format!(" (about {})", note.about)
            };
            out.push_str(&format!(
                "Today's feedback, theme \"{}\"{about}:\n- What was noticed: {}\n- The one thing to try: {}\n",
                note.theme, note.observation, note.suggestion
            ));
        } else if let Some(back) = &growth.look_back {
            let since = back.since.map(|d| format!(" since {}", long_day(d))).unwrap_or_default();
            let about = if back.about.is_empty() {
                String::new()
            } else {
                format!(" (about {})", back.about)
            };
            out.push_str(&format!(
                "A look back is due on something they said they would try{since}{about}: {}\n",
                back.suggestion
            ));
        }
        if let Some(theme) = &growth.week_theme {
            out.push_str(&format!("The week's theme: {theme}\n"));
        }
        out.push('\n');
    }

    fn reading_md(&self, out: &mut String) {
        heading(out, "Unread in their Feed");
        if self.stories.is_empty() {
            out.push_str("Nothing unread.\n\n");
            return;
        }
        lines(
            out,
            self.stories.iter().map(|s| {
                let mut line = format!("\"{}\" -- {}", s.title, s.source);
                if !s.summary.trim().is_empty() {
                    line.push_str(&format!(": {}", s.summary.trim()));
                }
                line
            }),
        );
        out.push('\n');
    }
}

/// How long after a night through is taken as sleep.
const REST_HOURS: i64 = 7;

/// The sleep owed on `day` for each event that ran through the night into it:
/// six hours or more, over midnight, and over before noon.
pub(super) fn rested_from_the_night<'a>(
    events: &'a [BriefEvent],
    day: Date,
    zone: &TimeZone,
) -> impl Iterator<Item = (Timestamp, Timestamp)> + use<'a> {
    let at = |h: i8| day.at(h, 0, 0, 0).to_zoned(zone.clone()).ok().map(|z| z.timestamp());
    let (midnight, noon) = (at(0), at(12));
    events.iter().filter_map(move |e| {
        let (midnight, noon) = (midnight?, noon?);
        let long = e.end.as_second() - e.start.as_second() >= 6 * 3_600;
        let through =
            !e.all_day && e.busy && long && e.start < midnight && e.end > midnight && e.end <= noon;
        through.then(|| {
            let rested = Timestamp::from_second(e.end.as_second() + REST_HOURS * 3_600);
            (e.end, rested.unwrap_or(e.end))
        })
    })
}

/// The pairs of clashing events, with when they overlap, worked out here so
/// that nobody reading the list has to.
pub(super) fn overlaps(events: &[BriefEvent], zone: &TimeZone, hour24: bool) -> Vec<String> {
    let at = |t: Timestamp| time_words(t.to_zoned(zone.clone()).time(), hour24);
    let mut out = Vec::new();
    for (i, a) in events.iter().enumerate().filter(|(_, e)| e.clash) {
        for b in events.iter().skip(i + 1).filter(|e| e.clash) {
            if a.start < b.end && b.start < a.end {
                out.push(format!(
                    "\u{201c}{}\u{201d} and \u{201c}{}\u{201d} overlap, {} to {}",
                    a.title,
                    b.title,
                    at(a.start.max(b.start)),
                    at(a.end.min(b.end))
                ));
            }
        }
    }
    out.truncate(6);
    out
}

/// The stories a podcast is made from, numbered so the model can keep its
/// place and never said aloud: what each one says, and how much of it is known.
fn podcast_md(out: &mut String, podcast: &PodcastDigest, zone: &TimeZone) {
    let when = |at: Timestamp| at.to_zoned(zone.clone()).strftime("%A %-d %B, %H:%M").to_string();
    let since = podcast.since.map(|at| format!(", arrived since {}", when(at))).unwrap_or_default();
    heading(out, &format!("Stories to cover ({}), newest first{since}", podcast.stories.len()));
    if podcast.stories.is_empty() {
        out.push_str("Nothing new.\n\n");
        return;
    }
    let (told, bare): (Vec<_>, Vec<_>) =
        podcast.stories.iter().partition(|s| !s.excerpt.trim().is_empty());
    for (n, story) in told.iter().enumerate() {
        let what = match (story.from, story.episode) {
            (ExcerptFrom::Transcript, _) => {
                "a podcast episode; this is the article written from \
                                             its whole transcript"
            }
            (ExcerptFrom::Newsletter, _) => "a newsletter issue; the start of it",
            (ExcerptFrom::Summary, true) => "a podcast episode; only its show notes are known",
            (ExcerptFrom::Summary, false) => "only its short summary is known",
            (_, true) => "a podcast episode; the start of its text",
            (_, false) => "an article; the start of it",
        };
        out.push_str(&format!(
            "{}. \"{}\" -- {}, published {} ({what}):\n{}\n\n",
            n + 1,
            story.title,
            story.source,
            when(story.published_at),
            story.excerpt.trim()
        ));
    }
    if !bare.is_empty() {
        out.push_str("Known by title alone:\n");
        lines(
            out,
            bare.iter().map(|s| {
                format!(
                    "\"{}\" -- {}{}",
                    s.title,
                    s.source,
                    if s.episode { " (a podcast episode)" } else { "" }
                )
            }),
        );
        out.push('\n');
    }
    if podcast.left_out > 0 {
        // A plain fact, with no instruction in it: the digest is fenced as
        // other people's words, and an instruction there is one the model is
        // told to distrust. "Leave the rest out without saying so" is in the
        // prompt, outside the fence.
        out.push_str(&format!(
            "{} more arrived than fit in {} minutes.\n",
            podcast.left_out, podcast.minutes
        ));
    }
    if podcast.heard_already > 0 {
        out.push_str(&format!(
            "Already read or heard by them, and so left out: {}.\n",
            podcast.heard_already
        ));
    }
    out.push('\n');
}

fn heading(out: &mut String, title: &str) {
    out.push_str("## ");
    out.push_str(title);
    out.push('\n');
}

fn lines(out: &mut String, items: impl Iterator<Item = String>) {
    for item in items {
        out.push_str("- ");
        out.push_str(&item);
        out.push('\n');
    }
}

pub(super) fn task_line(t: &BriefTask) -> String {
    let mut line = t.title.clone();
    let mut tags = Vec::new();
    if let Some(at) = t.due_time {
        tags.push(format!("by {:02}:{:02}", at.hour(), at.minute()));
    }
    match t.priority {
        Priority::Urgent => tags.push("urgent".into()),
        Priority::High => tags.push("high priority".into()),
        _ => {}
    }
    if !t.purpose.is_empty() {
        tags.push(format!("for {}", t.purpose));
    }
    if let Some(minutes) = t.estimate_minutes {
        tags.push(format!("about {}", minutes_said(i64::from(minutes))));
    }
    if !tags.is_empty() {
        line.push_str(&format!(" ({})", tags.join(", ")));
    }
    line
}

/// "45 minutes", "2 hours", "1 hour 30 minutes".
fn minutes_said(minutes: i64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m} minutes"),
        (1, 0) => "1 hour".into(),
        (h, 0) => format!("{h} hours"),
        (1, m) => format!("1 hour {m} minutes"),
        (h, m) => format!("{h} hours {m} minutes"),
    }
}

pub(super) fn clock(ts: Timestamp, zone: &TimeZone) -> String {
    ts.to_zoned(zone.clone()).strftime("%H:%M").to_string()
}

fn long_day(day: Date) -> String {
    day.strftime("%A %-d %B %Y").to_string()
}
