//! The digest written out as the Markdown a model reads and a person can.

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

/// The digest's sections, one method each.
trait Sections {
    fn review_md(&self, out: &mut String);
    fn week_md(&self, out: &mut String, zone: &TimeZone);
    fn schedule_md(&self, out: &mut String, zone: &TimeZone, ahead: Option<Date>);
    fn people_md(&self, out: &mut String, zone: &TimeZone);
    fn tasks_md(&self, out: &mut String, ahead: Option<Date>);
    fn mail_md(&self, out: &mut String);
    fn weather_md(&self, out: &mut String);
    fn goals_md(&self, out: &mut String);
    fn growth_md(&self, out: &mut String);
    fn occasions_md(&self, out: &mut String);
    fn reading_md(&self, out: &mut String);
}

impl DigestMarkdown for BriefDigest {
    /// The digest as the run's first message reads it: a section per thing
    /// the brief covers, the person's own words fenced by the caller.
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
        if let Some(previous) = &self.previous {
            // A plain fact. What to do about it -- do not reuse the tidbit,
            // repeat a point only if it still matters -- is in the prompt,
            // outside the fence that says nothing inside it is an instruction.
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

        let ahead = self.ahead.or(self.day);
        for section in &self.sections {
            match section {
                BriefSection::Review => self.review_md(&mut out),
                BriefSection::Week => self.week_md(&mut out, &zone),
                BriefSection::Schedule => self.schedule_md(&mut out, &zone, ahead),
                BriefSection::People => self.people_md(&mut out, &zone),
                BriefSection::Tasks => self.tasks_md(&mut out, ahead),
                BriefSection::Mail => self.mail_md(&mut out),
                BriefSection::Weather => self.weather_md(&mut out),
                BriefSection::Goals => self.goals_md(&mut out),
                BriefSection::Tidbit => {
                    heading(&mut out, "Their goals, for the tidbit");
                    lines(&mut out, self.active_goals.iter().cloned());
                }
                BriefSection::Occasions => self.occasions_md(&mut out),
                BriefSection::Reading => self.reading_md(&mut out),
                BriefSection::Growth => self.growth_md(&mut out),
            }
        }
        if let Some(podcast) = &self.podcast {
            podcast_md(&mut out, podcast, &zone);
        }
        out.trim_end().to_string()
    }

    /// How many timed, busy events there are, and the minutes they take.
    fn meeting_load(&self) -> (usize, i64) {
        let timed: Vec<_> = self.events.iter().filter(|e| !e.all_day && e.busy).collect();
        let minutes = timed.iter().map(|e| (e.end.as_second() - e.start.as_second()) / 60).sum();
        (timed.len(), minutes)
    }
}

impl Sections for BriefDigest {
    fn review_md(&self, out: &mut String) {
        let weekly = self.kind == BriefKind::Weekly;
        heading(out, if weekly { "Last seven days" } else { "Today, so far" });
        let when = if weekly { "in the last seven days" } else { "today" };
        if self.done.is_empty() {
            out.push_str(&format!("Finished {when}: nothing recorded.\n"));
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
        }
        if weekly && !self.slipped.is_empty() {
            out.push_str("Due in those seven days and still open:\n");
            lines(out, self.slipped.iter().cloned());
        }
        if let Some(karma) = self.karma_today {
            if weekly {
                out.push_str(&format!("Karma over those seven days: {karma}\n"));
            } else {
                out.push_str(&format!("Karma today: {karma}\n"));
            }
        }
        out.push('\n');
    }

    fn week_md(&self, out: &mut String, zone: &TimeZone) {
        let span = match (self.week.first().and_then(|d| d.date), self.until) {
            (Some(first), Some(last)) => format!(", {} to {}", long_day(first), long_day(last)),
            _ => String::new(),
        };
        heading(out, &format!("The week ahead{span}"));
        if self.week.is_empty() {
            out.push_str("Nothing on the calendar.\n\n");
            return;
        }
        for day in &self.week {
            let mut line = format!(
                "- {}:",
                day.date.map(|d| d.strftime("%A %-d %B").to_string()).unwrap_or_default()
            );
            if day.meetings == 0
                && day.all_day.is_empty()
                && day.events.is_empty()
                && day.due.is_empty()
            {
                line.push_str(" nothing on");
            } else {
                if day.meetings > 0 {
                    line.push_str(&format!(
                        " {} meeting(s), {}",
                        day.meetings,
                        minutes_said(i64::from(day.minutes))
                    ));
                }
                if !day.all_day.is_empty() {
                    line.push_str(&format!("; all day: {}", day.all_day.join(", ")));
                }
                if !day.events.is_empty() {
                    let named: Vec<String> = day
                        .events
                        .iter()
                        .map(|e| {
                            let mut s = format!("{} {}", clock(e.start, zone), e.title);
                            if e.guests > 0 {
                                s.push_str(&format!(" (with {} other(s))", e.guests));
                            }
                            if !e.location.trim().is_empty() {
                                s.push_str(&format!(" at {}", e.location.trim()));
                            }
                            s
                        })
                        .collect();
                    line.push_str(&format!("; {}", named.join("; ")));
                }
                if !day.due.is_empty() {
                    line.push_str(&format!("; due: {}", day.due.join(", ")));
                }
            }
            out.push_str(&line);
            out.push('\n');
        }
        out.push('\n');
    }

    fn schedule_md(&self, out: &mut String, zone: &TimeZone, ahead: Option<Date>) {
        heading(
            out,
            &format!("Calendar for {}", ahead.map(long_day).unwrap_or_else(|| "the day".into())),
        );
        if self.events.is_empty() {
            out.push_str("Nothing on the calendar.\n");
        }
        for e in &self.events {
            let mut line = if e.all_day {
                format!("- All day: {}", e.title)
            } else {
                format!("- {}\u{2013}{} {}", clock(e.start, zone), clock(e.end, zone), e.title)
            };
            if !e.calendar.is_empty() {
                line.push_str(&format!(" ({} calendar)", e.calendar));
            }
            if !e.location.trim().is_empty() {
                line.push_str(&format!(", at {}", e.location.trim()));
            }
            if e.video {
                line.push_str(", by video");
            }
            if !e.guests.is_empty() {
                let shown: Vec<_> = e.guests.iter().take(6).cloned().collect();
                let more = e.guests.len().saturating_sub(shown.len());
                line.push_str(&format!(", with {}", shown.join(", ")));
                if more > 0 {
                    line.push_str(&format!(" and {more} more"));
                }
            }
            if !e.busy {
                line.push_str(" [marked free]");
            }
            if e.clash {
                line.push_str(" [CLASHES with another event]");
            }
            out.push_str(&line);
            out.push('\n');
        }
        if !self.blocks.is_empty() {
            out.push_str("Time they set aside:\n");
            lines(
                out,
                self.blocks.iter().map(|b| {
                    let mut line = format!(
                        "{}\u{2013}{} {}",
                        clock(b.start, zone),
                        clock(b.end, zone),
                        b.title
                    );
                    if !b.purpose.is_empty() {
                        line.push_str(&format!(" (for {})", b.purpose));
                    }
                    line
                }),
            );
        }
        let (meetings, minutes) = self.meeting_load();
        if meetings > 0 {
            out.push_str(&format!(
                "In meetings: {meetings} meeting(s), {} in all.\n",
                minutes_said(minutes)
            ));
        }
        if !self.free.is_empty() {
            out.push_str("Free stretches between 08:00 and 20:00:\n");
            lines(
                out,
                self.free.iter().map(|f| {
                    format!(
                        "{}\u{2013}{} ({})",
                        clock(f.start, zone),
                        clock(f.end, zone),
                        minutes_said(i64::from(f.minutes))
                    )
                }),
            );
        }
        out.push('\n');
    }

    fn people_md(&self, out: &mut String, zone: &TimeZone) {
        heading(out, "People they are meeting");
        if self.people.is_empty() {
            out.push_str("Nobody to prepare for.\n\n");
            return;
        }
        for p in &self.people {
            let mut line = format!("- {}", p.name);
            if !p.email.is_empty() && !p.name.contains('@') {
                line.push_str(&format!(" <{}>", p.email));
            }
            if !p.meetings.is_empty() {
                line.push_str(&format!(" -- on: {}", p.meetings.join("; ")));
                if let Some(at) = p.next_at {
                    let on = at.to_zoned(zone.clone()).date();
                    if Some(on) == self.day {
                        line.push_str(&format!(" (first at {})", clock(at, zone)));
                    } else {
                        line.push_str(&format!(
                            " (first on {} at {})",
                            on.strftime("%A %-d %B"),
                            clock(at, zone)
                        ));
                    }
                }
            }
            let mut known = Vec::new();
            if !p.relationship.trim().is_empty() {
                known.push(format!("how they know them: {}", p.relationship.trim()));
            }
            if !p.company.trim().is_empty() {
                known.push(format!("works at {}", p.company.trim()));
            }
            if !p.circle.trim().is_empty() {
                known.push(format!("circle: {}", p.circle.trim()));
            }
            if let Some(day) = p.last_contact {
                known.push(format!("last caught up {day}"));
            }
            if p.waiting_on_you {
                known.push("a thread from them is waiting on a reply".into());
            }
            if known.is_empty() && p.last_note.is_none() {
                line.push_str(". Nothing else on record.");
            } else if !known.is_empty() {
                line.push_str(&format!(". {}.", capitalise(&known.join("; "))));
            }
            out.push_str(&line);
            out.push('\n');
            if let Some(note) = &p.last_note {
                out.push_str(&format!(
                    "  Last meeting note with them: \"{}\" ({}): {}\n",
                    note.title,
                    note.day,
                    note.excerpt.trim()
                ));
            }
        }
        out.push('\n');
    }

    fn tasks_md(&self, out: &mut String, ahead: Option<Date>) {
        if !self.time_sensitive.is_empty() {
            heading(
                out,
                "Time-sensitive, due within the week or overdue -- deadlines that cannot move; \
                 lead with these, and do not offer to reschedule them",
            );
            lines(out, self.time_sensitive.iter().cloned());
            out.push('\n');
        }
        heading(
            out,
            &format!("Tasks due {}", ahead.map(long_day).unwrap_or_else(|| "today".into())),
        );
        // Time-sensitive ones are listed under their own heading above, once.
        let due: Vec<&BriefTask> = self.due.iter().filter(|t| !t.time_sensitive).collect();
        if due.is_empty() {
            out.push_str("Nothing due.\n");
        } else {
            lines(out, due.into_iter().map(task_line));
        }
        let overdue: Vec<&BriefTask> = self.overdue.iter().filter(|t| !t.time_sensitive).collect();
        let overdue_count =
            (self.overdue_count as usize).saturating_sub(self.overdue.len() - overdue.len());
        if overdue_count > 0 {
            let what = if self.kind == BriefKind::Evening {
                "Still open, due today or before"
            } else {
                "Overdue"
            };
            out.push_str(&format!("{what}: {} in all, oldest first:\n", overdue_count));
            lines(
                out,
                overdue.into_iter().map(|t| {
                    let mut line = task_line(t);
                    if let (Some(due), Some(today)) = (t.due, self.day) {
                        let late = (today - due).get_days();
                        if late > 0 {
                            line.push_str(&format!(" -- {late} day(s) late"));
                        }
                    }
                    line
                }),
            );
        }
        out.push('\n');
    }

    fn mail_md(&self, out: &mut String) {
        heading(out, "Mail");
        if self.mail.is_empty() {
            out.push_str("Nothing waiting.\n");
        }
        for t in &self.mail {
            let days = self
                .made_at
                .map(|now| ((now.as_second() - t.since.as_second()) / 86_400).max(0))
                .unwrap_or(0);
            let line = match t.waiting {
                MailWaiting::OnYou => format!(
                    "- \"{}\": {} wrote last and is waiting on the person's reply ({days} \
                     day(s))",
                    t.subject, t.with
                ),
                MailWaiting::OnThem => format!(
                    "- \"{}\": the person wrote last and {} has not replied ({days} day(s)) -- \
                     worth a nudge",
                    t.subject, t.with
                ),
                MailWaiting::Unread => {
                    format!("- Unread, filed important: \"{}\" from {}", t.subject, t.with)
                }
            };
            out.push_str(&line);
            out.push('\n');
        }
        if self.unread_important > 0 {
            out.push_str(&format!(
                "Unread Priority and Important threads: {}\n",
                self.unread_important
            ));
        }
        out.push('\n');
    }

    fn weather_md(&self, out: &mut String) {
        heading(out, "Weather");
        let Some(w) = &self.weather else {
            out.push_str("No forecast.\n\n");
            return;
        };
        let t = |v: Option<f64>| v.map(|v| format!("{:.0}{}", v, w.temperature_unit));
        let mut line = format!("{}: {}", w.place, w.condition);
        if let (Some(hi), Some(lo)) = (t(w.high), t(w.low)) {
            line.push_str(&format!(", high {hi}, low {lo}"));
        }
        if let Some(now) = t(w.now) {
            line.push_str(&format!("; now {now}"));
            if !w.now_condition.is_empty() {
                line.push_str(&format!(" and {}", w.now_condition.to_lowercase()));
            }
        }
        if let Some(chance) = w.rain_chance {
            line.push_str(&format!("; {chance}% chance of rain"));
        }
        if let Some(rain) = w.rain.filter(|r| *r > 0.0) {
            line.push_str(&format!(" ({rain:.1} {})", w.precipitation_unit));
        }
        if let Some(wind) = w.wind {
            line.push_str(&format!("; wind up to {wind:.0} {}", w.wind_unit));
        }
        if let Some(gusts) = w.gusts {
            line.push_str(&format!(", gusts {gusts:.0}"));
        }
        if !w.sunrise.is_empty() && !w.sunset.is_empty() {
            line.push_str(&format!("; sunrise {}, sunset {}", w.sunrise, w.sunset));
        }
        out.push_str(&line);
        out.push('\n');
        if !w.outlook.is_empty() {
            out.push_str("The days after:\n");
            for day in &w.outlook {
                let mut line = format!("- {}: {}", weekday_of(&day.date), day.condition);
                if let (Some(hi), Some(lo)) = (t(day.high), t(day.low)) {
                    line.push_str(&format!(", {hi}/{lo}"));
                }
                if let Some(chance) = day.rain_chance.filter(|c| *c >= 30) {
                    line.push_str(&format!(", {chance}% rain"));
                }
                out.push_str(&line);
                out.push('\n');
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
            out.push('\n');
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

    fn occasions_md(&self, out: &mut String) {
        heading(out, "Birthdays and catch-ups");
        if self.occasions.is_empty() {
            out.push_str("Nothing coming up.\n\n");
            return;
        }
        lines(
            out,
            self.occasions.iter().map(|o| {
                let last = match o.last_contact {
                    Some(day) => format!("last caught up {day}"),
                    None => "no catch-up logged".into(),
                };
                match o.what {
                    OccasionKind::Birthday => format!(
                        "{}'s birthday on {} ({last})",
                        o.name,
                        o.date.map(long_day).unwrap_or_default()
                    ),
                    OccasionKind::CatchUp => {
                        let mut line = format!(
                            "{} is {} day(s) overdue a catch-up ({last})",
                            o.name, o.days_over
                        );
                        if !o.circle.is_empty() {
                            line.push_str(&format!(", circle {}", o.circle));
                        }
                        line
                    }
                }
            }),
        );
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

/// "Monday" for `2026-11-23`, or the string itself if it is not a date.
fn weekday_of(date: &str) -> String {
    date.parse::<Date>().map(|d| d.strftime("%A").to_string()).unwrap_or_else(|_| date.to_string())
}

fn long_day(day: Date) -> String {
    day.strftime("%A %-d %B %Y").to_string()
}

fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
