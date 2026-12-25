//! What a brief is about: what kind of day it is, the few things that need them, the
//! one or two worth doing, and the shape of the day.
//!
//! All of it is decided here, in code, and the model words it. A small model asked to
//! pick from forty lines picks what is loudest; and a rule that is written down can be
//! seen to be fair, and changed when it is not. See `docs/plans/whole-life-briefs.md`.

use super::holds::{Kept, own_holds};
use super::list::{Found, Life, day_words, from_mail, from_tasks, time_words};
use super::occasions::{Coming, coming, people};
use super::upkeep::upkeep;
use super::{Extras, words};
use jatayu_core::Vault;
use jatayu_core::brief::{
    Brief, BriefDigest, BriefEntry, BriefEvent, BriefKind, BriefLength, BriefSection, BriefShape,
    BriefSpec, DayKind, EntryKind,
};
use jatayu_core::routine::Weekday;
use jatayu_core::text::one_line_ellipsized;
use jiff::civil::{Date, Time, time};
use jiff::{Span, Timestamp, Zoned};
use std::collections::HashMap;

/// The most that needs them in one brief.
const NEEDS: usize = 5;
/// The most things that belong with one said beside it.
const BESIDE: usize = 2;
/// How many days on end off are looked for, and how many days of the past a
/// suggestion is remembered for.
const LONGEST_OFF: i64 = 16;
const REMEMBERED_DAYS: i64 = 45;
/// A suggestion made this many times rests for a month.
const MADE: usize = 2;
const RESTS_DAYS: i64 = 30;
/// And between the two, some days.
const AGAIN_DAYS: i64 = 5;

fn after(day: Date, days: i64) -> Date {
    day.checked_add(Span::new().days(days)).unwrap_or(day)
}

/// Fill in what `d`, already holding the day's events, is about.
pub(super) fn choose(
    vault: &Vault,
    spec: &BriefSpec,
    now: &Zoned,
    extras: &Extras,
    d: &mut BriefDigest,
) {
    let today = now.date();
    let ahead = d.ahead.unwrap_or(today);
    let zone = now.time_zone().clone();
    let own = super::own_addresses(vault);
    let on = |app: &str| !vault.app_off(app);
    let far = after(today, jatayu_core::mail::availability::DAYS_AHEAD.into());
    let notes = vault.supports_notes() && on("notes");
    let holds = if notes { own_holds(vault, today, far, &zone) } else { Vec::new() };
    let calendar = vault.supports_calendars() && on("calendar");
    let kept = calendar
        .then(|| Kept::on_the_calendar(vault, now.timestamp(), today, &zone, &own, &holds))
        .flatten();
    let mut life = Life {
        vault,
        kind: spec.brief,
        now: now.timestamp(),
        today,
        ahead,
        horizon: after(ahead, 3),
        zone,
        book: vault.brief_book().unwrap_or_default(),
        cards: if on("library") { vault.contacts().unwrap_or_default() } else { Vec::new() },
        own,
        holds,
        kept,
        calendar,
        feeds: super::list::kept_by_others(vault, today),
        days: Default::default(),
    };
    d.day_kind = life.day(ahead).kind;
    // The evening before days off is about all of them.
    let starts_off = spec.brief == BriefKind::Evening
        && d.day_kind == DayKind::Off
        && life.day(today).kind == DayKind::Working;
    d.off_until = starts_off.then(|| {
        (1..LONGEST_OFF)
            .map(|n| after(ahead, n))
            .take_while(|day| life.day(*day).kind != DayKind::Working)
            .last()
            .unwrap_or(ahead)
    });
    // The first day they work again: what is due by then cannot wait for it.
    let back = (0..LONGEST_OFF)
        .map(|n| after(d.off_until.unwrap_or(ahead), n))
        .find(|day| life.day(*day).kind == DayKind::Working)
        .unwrap_or(ahead);
    life.horizon = match spec.brief {
        BriefKind::Weekly => after(today, 7),
        _ if d.day_kind == DayKind::Working => after(ahead, 3),
        _ => after(back, 2),
    };

    let mut list = Vec::new();
    if spec.covers(BriefSection::Tasks) && vault.supports_tasks() && on("todo") {
        list.extend(from_tasks(&life));
    }
    if spec.covers(BriefSection::Mail) && !extras.mail_accounts.is_empty() {
        list.extend(from_mail(&life, extras));
    }
    let list = one_an_issue(rank(&life, list));
    let before = Before::read(&life);

    // Whoever they are about to see is waiting only if nothing has answered them since.
    if spec.covers(BriefSection::Mail) {
        for person in &mut d.people {
            person.waiting_on_you &= list
                .iter()
                .any(|(_, f)| f.entry.kind == EntryKind::Reply && f.entry.who == person.name);
        }
    }
    // What is worth doing is what the evening before days off is for, whether or not
    // their other evenings have it.
    let suggests = spec.covers(BriefSection::Occasions) || starts_off;
    let coming = if suggests { coming(&life, &list) } else { Vec::new() };
    let most = if spec.length == BriefLength::Short { 3 } else { NEEDS };
    let (needs, rest) = needs(&life, d, list, back, most);
    d.left_out = rest.iter().filter(|f| f.entry.kind != EntryKind::News).count() as u32;
    d.shape = if spec.covers(BriefSection::Schedule) || spec.covers(BriefSection::Week) {
        shape(&life, d)
    } else {
        Vec::new()
    };
    if suggests && d.day_kind != DayKind::Quiet {
        d.worth = worth(&life, d, spec, &needs, coming, &rest, &before);
    }
    d.needs = needs.into_iter().map(|f| f.entry).collect();
    for (tag, entries) in [("n", &mut d.needs), ("w", &mut d.worth)] {
        for (i, entry) in entries.iter_mut().enumerate() {
            entry.id = format!("{tag}{}", i + 1);
        }
    }
    if spec.covers(BriefSection::Occasions) {
        d.upkeep = upkeep(&life, &before);
    }
    d.extras = extra_sections(d, spec, before.last.as_deref());
}

// ---- what needs them --------------------------------------------------------

/// Which comes first: what cannot be undone if it is missed, then somebody close or
/// something pressing, then the rest by its day.
fn tier(life: &Life, f: &Found) -> u8 {
    let days = f.on().map(|on| (on - life.ahead).get_days());
    let within = |n: i32| days.is_some_and(|d| d <= n);
    let late = f.entry.by.is_some_and(|by| by < life.today);
    match f.entry.kind {
        // Theirs to send, not hers: it matters by the day it holds something up.
        EntryKind::Nudge if within(2) => 1,
        EntryKind::Nudge if within(7) || f.close => 2,
        EntryKind::News if f.weighty && within(3) => 1,
        EntryKind::News if within(2) => 2,
        EntryKind::Nudge | EntryKind::News => 3,
        // A week's brief is where what slipped in the last one is picked up again.
        _ if late
            && life.kind == BriefKind::Weekly
            && f.entry.by >= Some(after(life.today, -7)) =>
        {
            2
        }
        _ if late && !(f.firm || f.urgent || f.weighty) => 3,
        _ if within(0) && !late => 0,
        _ if f.weighty && within(3) => 0,
        _ if (f.firm || f.urgent) && within(1) => 0,
        _ if f.weighty && within(7) => 1,
        _ if f.close && f.asked => 1,
        _ if f.urgent && within(3) => 1,
        _ if within(3) && f.firm => 1,
        _ if within(7) => 2,
        EntryKind::Reply if f.asked => 2,
        _ => 3,
    }
}

fn rank(life: &Life, mut list: Vec<Found>) -> Vec<(u8, Found)> {
    list.sort_by_key(|f| {
        let on = f.on().unwrap_or(Date::MAX);
        (tier(life, f), on.max(life.today), !f.close, !f.weighty, !f.urgent, f.since)
    });
    list.into_iter().map(|f| (tier(life, &f), f)).collect()
}

/// The list with one entry an issue: the same conversation, and what plainly belongs
/// with it, are facts of the first one of them.
fn one_an_issue(ranked: Vec<(u8, Found)>) -> Vec<(u8, Found)> {
    let mut held: HashMap<String, usize> = HashMap::new();
    for (_, f) in &ranked {
        for word in &f.words {
            *held.entry(word.clone()).or_default() += 1;
        }
    }
    // A word that is on half the list says nothing about any of it.
    let telling = |word: &&String| held.get(*word).is_some_and(|n| *n <= 4);
    let mut out: Vec<(u8, Found, usize)> = Vec::new();
    for (tier, f) in ranked {
        let same = |o: &Found| {
            let thread = f.entry.thread_id.is_some() && f.entry.thread_id == o.entry.thread_id;
            let shared = f.words.intersection(&o.words).filter(telling).count();
            let who = !f.entry.who.is_empty() && f.entry.who == o.entry.who;
            thread || shared >= 3 || (shared >= 2 && who)
        };
        match out.iter_mut().find(|(_, o, beside)| *beside < BESIDE && same(o)) {
            Some((_, o, beside)) => {
                *beside += 1;
                let thread = f.entry.thread_id == o.entry.thread_id && f.entry.thread_id.is_some();
                o.entry.facts.push(format!("The same matter: {}", f.entry.title));
                // What is already said of the conversation is not said again.
                o.entry.facts.extend(
                    f.entry
                        .facts
                        .iter()
                        .filter(|line| !(thread && line.starts_with("Part of")))
                        .cloned(),
                );
                if f.entry.by < o.entry.by && f.entry.by.is_some() || o.entry.by.is_none() {
                    o.entry.by = f.entry.by;
                    o.entry.by_time = f.entry.by_time;
                }
                o.entry.thread_id = o.entry.thread_id.or(f.entry.thread_id);
                o.entry.task_id = o.entry.task_id.or(f.entry.task_id);
                if o.entry.quote.is_empty() {
                    o.entry.quote = f.entry.quote.clone();
                }
                o.words.extend(f.words);
            }
            None => out.push((tier, f, 0)),
        }
    }
    out.into_iter().map(|(tier, f, _)| (tier, f)).collect()
}

/// The few that need them, and the rest. Work that can wait has no place on a day off,
/// and a quiet day has only what cannot be left.
fn needs(
    life: &Life,
    d: &BriefDigest,
    list: Vec<(u8, Found)>,
    back: Date,
    most: usize,
) -> (Vec<Found>, Vec<Found>) {
    let mut rest = Vec::new();
    let mut out = Vec::new();
    for (tier, f) in list {
        let due_by = |day: Date| f.entry.by.is_some_and(|by| by <= day);
        let fits = match d.day_kind {
            // The week is seen from its first day, whatever that day is.
            _ if life.kind == BriefKind::Weekly => tier <= 2,
            DayKind::Working => tier <= 2,
            DayKind::Off if f.work == Some(true) => tier == 0 || (tier == 1 && due_by(back)),
            DayKind::Off => tier <= 1 || (tier == 2 && due_by(after(back, 2))),
            DayKind::Quiet => due_by(life.ahead) && tier == 0,
        };
        if fits && out.len() < most { out.push(f) } else { rest.push(f) }
    }
    (out, rest)
}

// ---- what is worth doing ----------------------------------------------------

/// What earlier briefs have suggested, by the key of each, and when.
pub(super) struct Before {
    made: HashMap<String, Vec<Date>>,
    last: Option<Box<Brief>>,
}

impl Before {
    fn read(life: &Life) -> Before {
        let oldest = after(life.today, -REMEMBERED_DAYS);
        let mut made: HashMap<String, Vec<Date>> = HashMap::new();
        let mut last = None;
        for run in life.vault.briefs(None, 3 * REMEMBERED_DAYS as u32).unwrap_or_default() {
            let Some(brief) = run.brief.filter(|b| b.kind != BriefKind::Podcast) else { continue };
            if brief.day < oldest {
                continue;
            }
            for entry in brief.digest.worth.iter().chain(&brief.digest.upkeep) {
                let days = made.entry(entry.key.clone()).or_default();
                if !days.contains(&brief.day) {
                    days.push(brief.day);
                }
            }
            if last.is_none() && brief.kind == life.kind {
                last = Some(brief);
            }
        }
        Before { made, last }
    }

    /// Whether `key` may be suggested again: twice at most, some days apart, and then
    /// not for a month.
    pub(super) fn rested(&self, key: &str, today: Date) -> bool {
        let Some(days) = self.made.get(key) else { return true };
        let Some(newest) = days.iter().max() else { return true };
        let since = i64::from((today - *newest).get_days());
        if days.len() >= MADE { since >= RESTS_DAYS } else { since >= AGAIN_DAYS }
    }
}

/// One thing on a working day and up to three on days off: an occasion to start on, or
/// somebody to call and the time for it. A week has room for more, being all there is
/// of it until the next.
fn worth(
    life: &Life,
    d: &BriefDigest,
    spec: &BriefSpec,
    needs: &[Found],
    coming: Vec<Coming>,
    rest: &[Found],
    before: &Before,
) -> Vec<BriefEntry> {
    let off = d.day_kind == DayKind::Off;
    let (occasions, calls, errands) = match (spec.brief, off, spec.length) {
        (BriefKind::Weekly, _, BriefLength::Short) => (2, 1, 0),
        (BriefKind::Weekly, _, _) => (3, 2, 0),
        (_, true, BriefLength::Short) => (1, 1, 0),
        (_, true, _) => (2, 1, 1),
        (_, false, BriefLength::Long) => (1, 1, 0),
        (_, false, _) => (1, 1, 0),
    };
    let most = match (spec.brief, off, spec.length) {
        (BriefKind::Weekly, _, BriefLength::Short) => 3,
        (BriefKind::Weekly, _, _) => 5,
        (_, true, _) => 3,
        (_, false, BriefLength::Long) => 2,
        _ => 1,
    };
    let already = |key: &str, title: &str| {
        needs.iter().any(|n| n.entry.key == key || n.entry.facts.iter().any(|f| f.contains(title)))
    };
    let mut out: Vec<BriefEntry> = coming
        .into_iter()
        .filter(|c| !c.in_hand && c.from <= life.today)
        .filter(|c| !already(&c.found.entry.key, &c.found.entry.title))
        .filter(|c| {
            // On the day before it there is no waiting for a rest.
            (c.date - life.today).get_days() <= 1 || before.rested(&c.found.entry.key, life.today)
        })
        .take(occasions)
        .map(|c| c.found.entry)
        .collect();
    let opening = opening(life, d);
    if let Some(opening) = &opening {
        let named = |who: &str| {
            !who.is_empty()
                && (needs.iter().any(|n| n.entry.who == who) || out.iter().any(|e| e.who == who))
        };
        let calls: Vec<BriefEntry> = people(life, Some(opening))
            .into_iter()
            .filter(|f| !named(&f.entry.who) && before.rested(&f.entry.key, life.today))
            .take(calls)
            .map(|f| f.entry)
            .collect();
        out.extend(calls);
    }
    out.truncate(most);
    if errands > 0 && out.len() < most {
        out.extend(small_things(rest));
    }
    out
}

/// Two small things of their own that are late or soon due, to do in one go.
fn small_things(rest: &[Found]) -> Option<BriefEntry> {
    const SMALL_CHARS: usize = 60;
    let small: Vec<&Found> = rest
        .iter()
        .filter(|f| f.entry.kind == EntryKind::Task && f.work == Some(false))
        .filter(|f| f.entry.title.chars().count() <= SMALL_CHARS)
        .take(2)
        .collect();
    let [first, others @ ..] = small.as_slice() else { return None };
    let mut titles = vec![first.entry.title.clone()];
    titles.extend(others.iter().map(|f| f.entry.title.clone()));
    let mut entry = BriefEntry::new(
        EntryKind::Errands,
        first.entry.key.clone(),
        format!("Small, in one go: {}", titles.join("; ")),
    );
    entry.task_id = first.entry.task_id;
    entry.facts = small.iter().flat_map(|f| f.entry.facts.iter().cloned()).collect();
    Some(entry)
}

/// The first stretch of free time worth calling somebody in: an evening, or half of a
/// day off. The evenings they keep are not offered.
fn opening(life: &Life, d: &BriefDigest) -> Option<String> {
    let last = d.off_until.unwrap_or(match life.kind {
        BriefKind::Weekly => after(life.today, 6),
        _ => life.ahead,
    });
    let mut day = life.ahead;
    while day <= last {
        let halves: &[(&str, Time, Time)] = match life.day(day).kind {
            DayKind::Quiet => &[],
            DayKind::Off => &[
                ("morning", time(9, 30, 0, 0), time(12, 0, 0, 0)),
                ("afternoon", time(13, 0, 0, 0), time(17, 0, 0, 0)),
                ("evening", time(18, 0, 0, 0), time(20, 30, 0, 0)),
            ],
            DayKind::Working => &[("evening", time(18, 30, 0, 0), time(20, 30, 0, 0))],
        };
        let events = &life.day(day).events;
        for (name, from, until) in halves {
            let kept = *name == "evening" && life.book.rules.evenings.contains(&Weekday::of(day));
            let at =
                |t: Time| Some(day.to_datetime(t).to_zoned(life.zone.clone()).ok()?.timestamp());
            let (Some(start), Some(end)) = (at(*from), at(*until)) else { continue };
            let taken = |a: Timestamp, b: Timestamp| a < end && b > start;
            let free = start > life.now
                && !events.iter().any(|e| !e.all_day && e.busy && taken(e.start, e.end))
                && !life.holds.iter().any(|h| taken(h.start, h.end));
            if free && !kept {
                return Some(format!("{} {name}", day.strftime("%A")));
            }
        }
        day = after(day, 1);
    }
    None
}

// ---- the shape of the day ---------------------------------------------------

/// The most events of a day that are named one by one.
const NAMED: usize = 6;

/// The day, or each of the days, that the brief is about: what is fixed, what is
/// theirs to leave by, what clashes, and how open the rest is.
fn shape(life: &Life, d: &BriefDigest) -> Vec<BriefShape> {
    let mut out = Vec::new();
    if life.kind == BriefKind::Evening {
        let tonight = life.day(life.today);
        let left = tonight.events.iter().filter(|e| !e.all_day && e.busy && e.end > life.now);
        for e in left.take(2) {
            let said = event_said(life, e);
            out.push(BriefShape {
                day: Some(life.today),
                fact: format!("Tonight: {said}"),
                plain: format!("Tonight: {said}."),
                must: false,
            });
        }
    }
    let last = match life.kind {
        BriefKind::Weekly => after(life.today, 7),
        _ => d.off_until.unwrap_or(life.ahead),
    };
    let many = last > life.ahead;
    let mut day = life.ahead;
    while day <= last {
        out.extend(one_day(life, d, day, many));
        day = after(day, 1);
    }
    if !many && d.day_kind == DayKind::Working {
        out.extend(last_time(d));
    }
    out
}

fn event_said(life: &Life, e: &BriefEvent) -> String {
    let clock = |t: Timestamp| time_words(t.to_zoned(life.zone.clone()).time());
    let mut line = format!("{} to {}, {}", clock(e.start), clock(e.end), e.title.trim());
    if !e.location.trim().is_empty() && !e.location.contains("://") {
        line.push_str(&format!(", at {}", one_line_ellipsized(&e.location, 60)));
    }
    if let [one] = e.guests.as_slice()
        && !e.title.contains(one.split(' ').next().unwrap_or_default())
    {
        line.push_str(&format!(", with {one}"));
    }
    line
}

/// What was said last time with whoever they are about to see: what makes a meeting
/// worth preparing for. Told to the model, and not a line of its own.
fn last_time(d: &BriefDigest) -> Vec<BriefShape> {
    const MOST: usize = 2;
    d.people
        .iter()
        .filter_map(|p| Some((p, p.last_note.as_ref().filter(|n| !n.excerpt.trim().is_empty())?)))
        .take(MOST)
        .map(|(p, note)| BriefShape {
            day: d.ahead,
            fact: format!(
                "The last meeting with {}, on {}: {}",
                p.name,
                day_words(note.day),
                one_line_ellipsized(&note.excerpt, 200)
            ),
            plain: String::new(),
            must: false,
        })
        .collect()
}

/// One day: a line for what has to be known of it, one for what is on it, and one for
/// the weather when that changes something.
fn one_day(life: &Life, d: &BriefDigest, day: Date, many: bool) -> Vec<BriefShape> {
    let read = life.day(day);
    let kind = read.kind;
    let name = day.strftime("%A").to_string();
    let when = if many { day_words(day) } else { String::new() };
    let head = |line: &str| {
        if when.is_empty() { line.to_string() } else { format!("{when}: {line}") }
    };
    let mut out = Vec::new();
    let (all_day, timed): (Vec<BriefEvent>, Vec<BriefEvent>) =
        read.events.iter().cloned().partition(|e| e.all_day);
    let quiet = |e: &BriefEvent| kind == DayKind::Quiet && words::is_hard(&e.title);

    // What their own notes say of the day, and when to leave.
    for h in life.holds.iter().filter(|h| h.day == day) {
        let at = time_words(h.start.to_zoned(life.zone.clone()).time());
        let on_the_calendar = timed.iter().any(|e| e.start == h.start);
        let (fact, plain) = match (h.leave, h.quiet) {
            (true, true) => (
                format!("Leave by {at}, and nothing after. Give no reason for it."),
                format!("Leave by {at}, and nothing after."),
            ),
            (true, false) => (
                format!("Leave by {at}. Their own note: \u{201c}{}\u{201d}", h.line),
                format!("Leave by {at}: {}", h.line),
            ),
            (false, true) => continue,
            (false, false) if on_the_calendar => continue,
            (false, false) => {
                (format!("Their own note: \u{201c}{}\u{201d}", h.line), format!("{at}: {}", h.line))
            }
        };
        let plain = if many { format!("{name}: {plain}") } else { plain };
        out.push(BriefShape { day: Some(day), fact: head(&fact), plain, must: true });
    }

    let routine = |e: &&BriefEvent| is_routine(life, e);
    let (usual, own): (Vec<&BriefEvent>, Vec<&BriefEvent>) =
        timed.iter().filter(|e| e.busy).partition(|e| routine(e) && !e.clash);
    let mut said: Vec<String> = all_day
        .iter()
        .filter(|e| !words::is_holidays(&e.calendar) || life.keeps(&e.title))
        .take(2)
        .map(|e| if quiet(e) { "an appointment".into() } else { format!("{} (all day)", e.title) })
        .collect();
    said.extend(own.iter().take(NAMED).map(|e| {
        if quiet(e) {
            let clock = |t: Timestamp| time_words(t.to_zoned(life.zone.clone()).time());
            format!("{} to {}, an appointment", clock(e.start), clock(e.end))
        } else {
            event_said(life, e)
        }
    }));
    let mut usual_said = match usual.len() {
        0 => String::new(),
        1 | 2 => usual.iter().map(|e| event_said(life, e)).collect::<Vec<_>>().join("; "),
        n => format!("{n} usual meetings"),
    };
    // A week is told by what is out of the ordinary in it.
    if many && life.kind == BriefKind::Weekly {
        usual_said.clear();
    }
    if !usual_said.is_empty() {
        said.push(usual_said);
    }
    let open = timed.iter().all(|e| !e.busy) && !life.holds.iter().any(|h| h.day == day);
    let line = match (said.is_empty(), open, kind) {
        (true, true, DayKind::Off) => "nothing is fixed; the day is open".to_string(),
        (true, true, DayKind::Working) if !many => "nothing is on the calendar".to_string(),
        (true, _, _) => String::new(),
        _ => said.join("; "),
    };
    if !line.is_empty() {
        let plain = if many {
            format!("**{name}.** {}.", upper_first(&line))
        } else {
            format!("{}.", upper_first(&line))
        };
        out.push(BriefShape { day: Some(day), fact: head(&line), plain, must: false });
    }
    for clash in super::markdown::overlaps(&timed, &life.zone) {
        let plain = if many { format!("{name}: {clash}.") } else { format!("{clash}.") };
        out.push(BriefShape { day: Some(day), fact: head(&clash), plain, must: true });
    }
    if let Some(weather) = weather_on(life, d, day, kind) {
        let plain = if many {
            format!("{name}: {weather}.")
        } else {
            format!("{}.", upper_first(&weather))
        };
        out.push(BriefShape {
            day: Some(day),
            fact: head(&format!("the weather: {weather}")),
            plain,
            must: false,
        });
    }
    out
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Whether an event is one of a series, with nobody new on it: standup, not the board.
fn is_routine(life: &Life, e: &BriefEvent) -> bool {
    life.vault.event(e.id).is_ok_and(|event| event.series.is_some()) && !words::is_weighty(&e.title)
}

/// The forecast for `day` in a few words, when it changes something: rain, snow, wind,
/// great heat or cold; and on a day off, whatever it is.
fn weather_on(life: &Life, d: &BriefDigest, day: Date, kind: DayKind) -> Option<String> {
    let w = d.weather.as_ref()?;
    let (condition, high, low, rain) = if day == life.ahead {
        (w.condition.clone(), w.high, w.low, w.rain_chance)
    } else {
        let found = w.outlook.iter().find(|o| o.date == day.to_string())?;
        (found.condition.clone(), found.high, found.low, found.rain_chance)
    };
    let hot = |v: f64| if w.temperature_unit.contains('F') { v >= 92.0 } else { v >= 33.0 };
    let cold = |v: f64| if w.temperature_unit.contains('F') { v <= 25.0 } else { v <= -4.0 };
    let wild = ["snow", "storm", "thunder", "sleet", "freezing", "fog", "hail"];
    let lower = condition.to_lowercase();
    let changes = rain.is_some_and(|r| r >= 55)
        || high.is_some_and(hot)
        || low.is_some_and(cold)
        || wild.iter().any(|x| lower.contains(x));
    if !changes && (kind != DayKind::Off || life.kind == BriefKind::Weekly) {
        return None;
    }
    let degrees = high.map(|h| format!(", up to {h:.0}{}", w.temperature_unit)).unwrap_or_default();
    let chance = rain.filter(|r| *r >= 40).map(|r| format!(", {r}% chance of rain"));
    Some(format!("{}{degrees}{}", lower, chance.unwrap_or_default()))
}

// ---- the rest ---------------------------------------------------------------

/// Which one or two of the other sections somebody asked for this brief has room for,
/// in their order, and not the one the last brief had.
fn extra_sections(d: &BriefDigest, spec: &BriefSpec, last: Option<&Brief>) -> Vec<BriefSection> {
    use BriefSection::*;
    if d.day_kind == DayKind::Quiet && spec.brief != BriefKind::Weekly {
        return Vec::new();
    }
    let has = |s: BriefSection| match s {
        Review if spec.brief == BriefKind::Evening => {
            !d.done.is_empty() || !d.met.is_empty() || !d.meeting_notes.is_empty()
        }
        Review => !d.done.is_empty() || !d.slipped.is_empty(),
        Goals => !d.goals.is_empty() || !d.goal_progress.is_empty() || !d.active_goals.is_empty(),
        Tidbit => !d.active_goals.is_empty(),
        Reading => !d.stories.is_empty(),
        Growth => d.growth.is_some(),
        _ => false,
    };
    let asked: Vec<BriefSection> = spec.sections.iter().copied().filter(|s| has(*s)).collect();
    // Somebody who asked for nothing else gets what they asked for.
    let only = spec
        .sections
        .iter()
        .all(|s| matches!(s, Review | Goals | Tidbit | Reading | Growth | Weather));
    if only {
        return asked;
    }
    // How the day went is the evening's own job.
    let closing = asked.contains(&Review) && spec.brief == BriefKind::Evening;
    let room = match spec.length {
        BriefLength::Short => 0,
        BriefLength::Standard if spec.brief == BriefKind::Evening => 0,
        BriefLength::Standard => 1,
        BriefLength::Long => 3,
    };
    let had =
        |s: &BriefSection| last.is_some_and(|b| b.parts.iter().any(|p| p.section == Some(*s)));
    let mut others: Vec<BriefSection> =
        asked.iter().copied().filter(|s| !(closing && *s == Review)).collect();
    others.sort_by_key(|s| (had(s), spec.sections.iter().position(|o| o == s)));
    others.truncate(room);
    if closing {
        others.push(Review);
    }
    spec.sections.iter().copied().filter(|s| others.contains(s)).collect()
}

/// The first day after their days off, where the brief is about those.
pub(super) fn back_to_work(d: &BriefDigest) -> Option<Date> {
    d.off_until.map(|last| after(last, 1))
}
