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
    fn task_said(&self, t: &BriefTask) -> String;
    fn over(&self, end: Timestamp) -> &'static str;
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
        // Every other day is said beside its name, counted from this one.
        if let Some(today) = self.day {
            out.push_str(&format!("Today is {}.\n", today.strftime("%A %-d %B")));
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
                // The goals section has already listed them.
                BriefSection::Tidbit if self.sections.contains(&BriefSection::Goals) => {}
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
    /// A task as the digest lists it: with its own day, said from today, and
    /// what its notes say. A heading's date is not enough -- under "due
    /// Sunday" a model says everything listed is due on Sunday.
    fn task_said(&self, t: &BriefTask) -> String {
        let mut line = task_line(t);
        if let (Some(due), Some(today)) = (t.due, self.day) {
            line.push_str(&format!(" -- {}", due_words(due, today)));
        }
        if self.unplanned.contains(&t.id) {
            line.push_str("; no time set aside for it yet");
        }
        if let Some(note) = self.task_notes.get(&t.id) {
            line.push_str(&format!("\n  Note: {note}"));
        }
        line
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
                "- {}{}:",
                day.date.map(|d| d.strftime("%A %-d %B").to_string()).unwrap_or_default(),
                match (day.date, self.day) {
                    (Some(date), Some(today)) => format!(" ({})", how_far(date, today)),
                    _ => String::new(),
                }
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
                        " {} booked, {}",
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
                            if day.date.is_some_and(|d| e.start.to_zoned(zone.clone()).date() < d) {
                                return format!(
                                    "until {} still {} from the day before (the same one)",
                                    clock(e.end, zone),
                                    e.title
                                );
                            }
                            let mut s = format!("{} {}", clock(e.start, zone), e.title);
                            if runs_past_midnight(e.start, e.end, zone) {
                                s.push_str(&format!(" (to {} next morning)", clock(e.end, zone)));
                            }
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
                    line.push_str(&format!("; due that day: {}", day.due.join(", ")));
                }
            }
            out.push_str(&line);
            out.push('\n');
        }
        if !self.week_clashes.is_empty() {
            out.push_str("CLASHES in the week:\n");
            lines(out, self.week_clashes.iter().cloned());
        }
        out.push('\n');
    }

    fn schedule_md(&self, out: &mut String, zone: &TimeZone, ahead: Option<Date>) {
        if let Some(today) = self.day.filter(|_| !self.tonight.is_empty()) {
            heading(out, &format!("Still to come today, {}", today.strftime("%A %-d %B")));
            lines(
                out,
                self.tonight.iter().map(|e| {
                    format!(
                        "{}\u{2013}{}{} {}",
                        clock(e.start, zone),
                        clock(e.end, zone),
                        if runs_past_midnight(e.start, e.end, zone) {
                            " tomorrow morning"
                        } else {
                            ""
                        },
                        e.title
                    )
                }),
            );
            out.push('\n');
        }
        let named = match (ahead, self.day) {
            (Some(ahead), Some(today)) => {
                format!("{} ({})", long_day(ahead), how_far(ahead, today))
            }
            (Some(ahead), None) => long_day(ahead),
            _ => "the day".into(),
        };
        heading(out, &format!("Calendar for {named}"));
        if self.events.is_empty() {
            out.push_str("Nothing on the calendar.\n");
        }
        for e in &self.events {
            let began = e.start.to_zoned(zone.clone()).date();
            let mut line = if e.all_day {
                format!("- All day: {}", e.title)
            } else if ahead.is_some_and(|d| began < d) {
                let when = self.day.map_or_else(|| long_day(began), |t| day_said(began, t));
                format!(
                    "- Until {}: the end of {}, which began {when} at {} (the same one, not a \
                     second)",
                    clock(e.end, zone),
                    e.title,
                    clock(e.start, zone)
                )
            } else {
                let next = if runs_past_midnight(e.start, e.end, zone) { " next day" } else { "" };
                format!(
                    "- {}\u{2013}{}{next} {}",
                    clock(e.start, zone),
                    clock(e.end, zone),
                    e.title
                )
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
            if !e.all_day {
                line.push_str(self.over(e.end));
            }
            out.push_str(&line);
            out.push('\n');
        }
        let clashes = overlaps(&self.events, zone);
        if !clashes.is_empty() {
            out.push_str("CLASHES that day:\n");
            lines(out, clashes.into_iter());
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
                    line.push_str(self.over(b.end));
                    line
                }),
            );
        }
        let (meetings, minutes) = self.meeting_load();
        if meetings > 0 {
            let with_others = self
                .events
                .iter()
                .filter(|e| !e.all_day && e.busy && !e.guests.is_empty())
                .filter(|e| ahead.is_none_or(|d| e.start.to_zoned(zone.clone()).date() >= d))
                .count();
            out.push_str(&format!(
                "Booked: {meetings} timed, {} in all, {with_others} of them with other people.\n",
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
        if let Some(until) = ahead
            .and_then(|d| rested_from_the_night(&self.events, d, zone).map(|(_, end)| end).max())
        {
            out.push_str(&format!(
                "They are up through the night before: the hours until {} are for sleep and are \
                 not counted as free.\n",
                clock(until, zone)
            ));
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
                known.push("it is the person's turn to reply to them".into());
            }
            if known.is_empty() && p.last_note.is_none() {
                line.push_str(". Nothing else on record.");
            } else if !known.is_empty() {
                line.push_str(&format!(". {}.", capitalise(&known.join("; "))));
            }
            out.push_str(&line);
            out.push('\n');
            if let Some(note) = &p.last_note {
                // A note says "tonight" and "Friday" as of its own day.
                let when = self.day.map_or_else(|| long_day(note.day), |t| day_said(note.day, t));
                out.push_str(&format!(
                    "  Last meeting note with them: \"{}\" (written {when}): {}\n",
                    note.title,
                    note.excerpt.trim()
                ));
            }
        }
        out.push('\n');
    }

    fn tasks_md(&self, out: &mut String, ahead: Option<Date>) {
        if !self.time_sensitive.is_empty() {
            heading(out, "Time-sensitive, due within the week or overdue");
            lines(out, self.time_sensitive.iter().cloned());
            out.push('\n');
        }
        let weekly = self.kind == BriefKind::Weekly;
        let named = match (self.until, ahead, self.day) {
            (Some(until), _, _) if weekly => {
                format!("from today to {}, each on its own day", until.strftime("%A %-d %B"))
            }
            (_, Some(ahead), Some(today)) => day_said(ahead, today),
            (_, Some(ahead), None) => long_day(ahead),
            _ => "today".into(),
        };
        heading(out, &format!("Tasks due {named}"));
        // Time-sensitive ones are listed under their own heading above, once.
        let due: Vec<&BriefTask> = self.due.iter().filter(|t| !t.time_sensitive).collect();
        if due.is_empty() {
            out.push_str("Nothing due.\n");
        } else {
            lines(out, due.into_iter().map(|t| self.task_said(t)));
        }
        if self.due_more > 0 {
            out.push_str(&format!("- and {} more\n", self.due_more));
        }
        let coming: Vec<&BriefTask> = self.coming.iter().filter(|t| !t.time_sensitive).collect();
        if !coming.is_empty() {
            out.push_str("Due in the few days after:\n");
            lines(out, coming.into_iter().map(|t| self.task_said(t)));
        }
        let mut overdue: Vec<&BriefTask> =
            self.overdue.iter().filter(|t| !t.time_sensitive).collect();
        let mut overdue_count =
            (self.overdue_count as usize).saturating_sub(self.overdue.len() - overdue.len());
        // The weekly review has already listed what slipped in its seven days.
        if weekly && self.sections.contains(&BriefSection::Review) && !self.slipped.is_empty() {
            let week_ago = self.day.and_then(|d| d.checked_sub(jiff::Span::new().days(7)).ok());
            let listed = overdue.len();
            overdue.retain(|t| t.due.zip(week_ago).is_none_or(|(due, from)| due < from));
            overdue_count = overdue_count.saturating_sub(listed - overdue.len());
            if overdue.is_empty() {
                overdue_count = 0;
            }
        }
        if overdue_count > 0 {
            let today = overdue.iter().filter(|t| t.due.is_some() && t.due == self.day).count();
            if self.kind == BriefKind::Evening && today > 0 {
                out.push_str(&format!(
                    "Still open: {today} due today and {} overdue, oldest first:\n",
                    overdue_count.saturating_sub(today)
                ));
            } else {
                out.push_str(&format!("Overdue: {overdue_count} in all, oldest first:\n"));
            }
            lines(out, overdue.into_iter().map(|t| self.task_said(t)));
        }
        out.push('\n');
    }

    /// What to say after something that ended before the digest was made: "gym is
    /// at 4:30" was in a brief written at eight in the evening.
    fn over(&self, end: Timestamp) -> &'static str {
        if self.made_at.is_some_and(|now| end <= now) { " -- over" } else { "" }
    }

    fn mail_md(&self, out: &mut String) {
        heading(out, "Mail");
        if self.mail.is_empty() {
            out.push_str("Nothing waiting.\n");
        }
        let facts = |t: &BriefThread| self.mail_facts.get(&t.thread_id);
        let when = |at: Timestamp| {
            let zone = zone_of(&self.zone);
            let day = at.to_zoned(zone).date();
            self.day.map_or_else(|| long_day(day), |today| day_said(day, today))
        };
        let quoted = |t: &BriefThread| match facts(t) {
            Some(f) if !f.said.is_empty() => format!(": \"{}\"", f.said),
            _ => String::new(),
        };
        let yours: Vec<_> = self.mail.iter().filter(|t| t.waiting == MailWaiting::OnYou).collect();
        if !yours.is_empty() {
            out.push_str("Replies you owe (each wrote last and is waiting for you):\n");
            lines(
                out,
                yours.into_iter().map(|t| {
                    let mut line = format!(
                        "You owe {} a reply, who wrote {}, in \"{}\"{}",
                        t.with,
                        when(t.since),
                        t.subject,
                        quoted(t)
                    );
                    for time in facts(t).into_iter().flat_map(|f| &f.times) {
                        line.push_str(&format!("\n  On your calendar, {time}"));
                    }
                    if let Some(later) = facts(t).and_then(|f| f.later.as_ref()) {
                        line.push_str(&format!(
                            "\n  But you have written to {} since, {}, in \"{}\": \"{}\" -- \
                             this may have answered it",
                            t.with,
                            when(later.at),
                            later.subject,
                            later.said
                        ));
                    }
                    line
                }),
            );
        }
        if self.mail_more > 0 {
            out.push_str(&format!("- and {} more waiting on the person\n", self.mail_more));
        }
        let (settled, open): (Vec<_>, Vec<_>) = self
            .mail
            .iter()
            .filter(|t| t.waiting == MailWaiting::OnThem)
            .partition(|t| facts(t).is_some_and(|f| f.later.is_some()));
        if !open.is_empty() {
            out.push_str("Replies owed to you (you wrote last; nothing for you to answer):\n");
            lines(
                out,
                open.into_iter().map(|t| {
                    format!(
                        "{} owes you a reply: you wrote {}, in \"{}\", no answer yet{}",
                        t.with,
                        when(t.since),
                        t.subject,
                        quoted(t)
                    )
                }),
            );
        }
        if !settled.is_empty() {
            out.push_str("Probably settled, under another subject (nothing to reply to):\n");
            lines(
                out,
                settled.into_iter().filter_map(|t| {
                    let later = facts(t)?.later.as_ref()?;
                    Some(format!(
                        "\"{}\": {} has written to you since, {}, in \"{}\": \"{}\"",
                        t.subject,
                        t.with,
                        when(later.at),
                        later.subject,
                        later.said
                    ))
                }),
            );
        }
        let unread: Vec<_> =
            self.mail.iter().filter(|t| t.waiting == MailWaiting::Unread).collect();
        if !unread.is_empty() {
            out.push_str("Unread, filed important (not judged to want a reply):\n");
            lines(
                out,
                unread.into_iter().map(|t| {
                    format!("\"{}\" from {}, {}{}", t.subject, t.with, when(t.since), quoted(t))
                }),
            );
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

/// How far `day` is from `today`, in words.
fn how_far(day: Date, today: Date) -> String {
    let days = (day - today).get_days();
    match days {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        n if n > 0 => format!("in {n} days"),
        n => format!("{} days ago", -n),
    }
}

/// "tomorrow, Monday 16 November", "Friday 20 November, in 4 days": a day so
/// that nobody has to work out its name or how far off it is.
pub(super) fn day_said(day: Date, today: Date) -> String {
    let named = day.strftime("%A %-d %B");
    let far = how_far(day, today);
    match (day - today).get_days().abs() {
        0 | 1 => format!("{far}, {named}"),
        _ => format!("{named}, {far}"),
    }
}

/// When a task is due, read on `today`.
fn due_words(due: Date, today: Date) -> String {
    let late = (today - due).get_days();
    if late > 0 {
        format!("overdue since {}, {late} day(s) late", due.strftime("%A %-d %B"))
    } else if late == 0 {
        "due today".into()
    } else {
        format!("due {}", day_said(due, today))
    }
}

fn runs_past_midnight(start: Timestamp, end: Timestamp, zone: &TimeZone) -> bool {
    let (start, end) = (start.to_zoned(zone.clone()), end.to_zoned(zone.clone()));
    // Ending at midnight itself is ending that day.
    end.date() > start.date() && (end.hour(), end.minute()) != (0, 0)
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
pub(super) fn overlaps(events: &[BriefEvent], zone: &TimeZone) -> Vec<String> {
    let mut out = Vec::new();
    for (i, a) in events.iter().enumerate().filter(|(_, e)| e.clash) {
        for b in events.iter().skip(i + 1).filter(|e| e.clash) {
            if a.start < b.end && b.start < a.end {
                out.push(format!(
                    "\"{}\" and \"{}\" overlap {}\u{2013}{}",
                    a.title,
                    b.title,
                    clock(a.start.max(b.start), zone),
                    clock(a.end.min(b.end), zone)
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
