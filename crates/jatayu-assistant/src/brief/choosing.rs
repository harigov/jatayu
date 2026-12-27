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
use jiff::{SignedDuration, Span, Timestamp, Zoned};
use std::collections::{HashMap, HashSet};

/// The most that needs them in one brief.
const NEEDS: usize = 5;
/// The most work among them on a day off.
const WORK_WHEN_OFF: usize = 2;
/// The most things that belong with one said beside it.
const BESIDE: usize = 2;
/// How late something of their own may be before it is let go.
const LET_GO_DAYS: i64 = 7;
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
    let cards = if on("library") { vault.contacts().unwrap_or_default() } else { Vec::new() };
    let mut life = Life {
        vault,
        kind: spec.brief,
        now: now.timestamp(),
        today,
        ahead,
        horizon: after(ahead, 3),
        zone,
        book: vault.brief_book().unwrap_or_default(),
        workplaces: super::list::workplaces(&own, &cards),
        cards,
        first_name: d.first_name.clone(),
        mine: super::list::their_own(vault, &own, &d.first_name),
        own,
        written: vault.mail_contacts().ok().filter(|book| book.backfilled),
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
    // Ranked again once joined: a small task and the mail it is about weigh more together.
    // The conversations somebody waits in, before one is joined to the task it is about.
    let waited_in: HashSet<_> = list
        .iter()
        .filter(|f| f.entry.kind == EntryKind::Reply)
        .filter_map(|f| f.entry.thread_id)
        .collect();
    let list = rank(&life, one_an_issue(rank(&life, list)));
    let before = Before::read(&life);

    // Whoever they are about to see is waiting only if nothing has answered them since.
    if spec.covers(BriefSection::Mail) {
        for person in &mut d.people {
            person.waiting_on_you &= extras
                .follow_ups
                .iter()
                .any(|t| waited_in.contains(&t.thread_id) && super::build::is_with(t, person));
        }
    }
    // What is worth doing is what the evening before days off is for, whether or not
    // their other evenings have it.
    let suggests = spec.covers(BriefSection::Occasions) || starts_off;
    let coming = if suggests { coming(&life, &list) } else { Vec::new() };
    let most = if spec.length == BriefLength::Short { 3 } else { NEEDS };
    let (needs, rest) = needs(&life, d, list, back, most);
    d.shape = if spec.covers(BriefSection::Schedule) || spec.covers(BriefSection::Week) {
        shape(&life, d)
    } else {
        Vec::new()
    };
    if suggests && d.day_kind != DayKind::Quiet {
        d.worth = worth(&life, d, spec, &needs, coming, &rest, &before);
    }
    (d.next, d.more) = after_those(&life, d, spec.length, &rest, back);
    let named = |f: &Found| d.next.iter().any(|e| e.key == f.entry.key) || said_in(&d.worth, f);
    let left = rest.iter().filter(|(_, f)| f.entry.kind != EntryKind::News && !named(f));
    d.left_out = left.count() as u32;
    d.needs = needs.into_iter().map(|f| f.entry).collect();
    let list = d.needs.iter_mut().chain(&mut d.next).chain(&mut d.more);
    for (tag, entries) in [("n", list.collect::<Vec<_>>()), ("w", d.worth.iter_mut().collect())] {
        for (i, entry) in entries.into_iter().enumerate() {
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
    let late = is_late(life, f);
    let let_go = f.entry.by.is_some_and(|by| by < after(life.today, -LET_GO_DAYS));
    // Somebody waits for it, or it cannot be undone. A stretch to do and a book to take
    // back are due today as well, and come after.
    let matters_most = f.weighty || f.firm || f.urgent;
    let matters = matters_most || f.close || f.asked;
    match f.entry.kind {
        _ if f.optional && !matters_most => 3,
        // Theirs to send, not hers: it matters by the day it holds something up.
        EntryKind::Nudge if within(2) => 1,
        EntryKind::Nudge if within(7) || f.close => 2,
        EntryKind::News if f.weighty && within(3) => 1,
        EntryKind::News if within(2) || f.close || f.weighty => 2,
        EntryKind::Nudge | EntryKind::News => 3,
        // A week's brief is where what slipped in the last one is picked up again.
        _ if let_go && !(f.firm && f.weighty) => 3,
        _ if late && life.kind == BriefKind::Weekly => 2 - u8::from(f.weighty),
        _ if late && !(f.firm || f.urgent || f.weighty) => 3,
        _ if within(0) && !late && matters => 0,
        _ if f.weighty && within(3) => 0,
        _ if (f.firm || f.urgent) && within(1) => 0,
        _ if within(0) && !late => 1,
        _ if f.weighty && within(7) => 1,
        // A child's teacher, the clinic: with no day to it, it is still first.
        _ if f.asked && (f.close || f.weighty) => 1,
        _ if f.urgent && within(3) => 1,
        _ if within(3) && f.firm => 1,
        _ if within(7) => 2,
        EntryKind::Reply if f.asked => 2,
        _ => 3,
    }
}

/// Whether its time has gone by: its day, or the hour of today it was wanted at.
fn is_late(life: &Life, f: &Found) -> bool {
    let gone = |by: Date| {
        by == life.today
            && f.entry.by_time.is_some_and(|t| {
                by.to_datetime(t)
                    .to_zoned(life.zone.clone())
                    .is_ok_and(|at| at.timestamp() < life.now)
            })
    };
    f.entry.by.is_some_and(|by| by < life.today || gone(by))
}

fn rank(life: &Life, mut list: Vec<Found>) -> Vec<(u8, Found)> {
    // Somebody who waits with no day given is waiting now.
    let soon = after(life.ahead, 2);
    let weekly = life.kind == BriefKind::Weekly;
    list.sort_by_key(|f| {
        let on = match (f.entry.by, f.about) {
            (Some(by), _) => by,
            (None, about) if f.asked => about.map_or(soon, |day| day.min(soon)),
            (None, about) => about.unwrap_or(Date::MAX),
        };
        // A week is told by what weighs most in it, and a day by what comes first.
        let light = weekly && !f.weighty;
        // What can still be on time comes before what is late already.
        let day = (on.max(life.today), is_late(life, f));
        (tier(life, f), light, day, !f.close, !f.weighty, !f.urgent, f.since)
    });
    list.into_iter().map(|f| (tier(life, &f), f)).collect()
}

/// The list with one entry an issue: the same conversation, and what plainly belongs
/// with it, are facts of the first one of them.
fn one_an_issue(ranked: Vec<(u8, Found)>) -> Vec<Found> {
    let mut held: HashMap<String, usize> = HashMap::new();
    for (_, f) in &ranked {
        for word in &f.words {
            *held.entry(word.clone()).or_default() += 1;
        }
    }
    // A word that is on half the list says nothing about any of it.
    let telling = |word: &&String| held.get(*word).is_some_and(|n| *n <= 4);
    let mut out: Vec<(Found, usize)> = Vec::new();
    for (_, f) in ranked {
        let same = |o: &Found| {
            let thread = f.entry.thread_id.is_some() && f.entry.thread_id == o.entry.thread_id;
            let shared = f.words.intersection(&o.words).filter(telling).count();
            let who = !f.entry.who.is_empty() && f.entry.who == o.entry.who;
            // Two people who each wrote are two things to answer, whatever words they share.
            if !thread && !who && f.entry.kind != EntryKind::Task && o.entry.kind != EntryKind::Task
            {
                return false;
            }
            thread
                || shared >= 3
                || (who && shared >= 2)
                || answers(&f.entry, &o.entry)
                || answers(&o.entry, &f.entry)
        };
        match out.iter_mut().find(|(o, beside)| *beside < BESIDE && same(o)) {
            Some((o, beside)) => {
                *beside += 1;
                let thread = f.entry.thread_id == o.entry.thread_id && f.entry.thread_id.is_some();
                o.entry.facts.push(format!("The same matter: {}", f.entry.title));
                // A task to get what somebody was written to for is theirs to send.
                if f.entry.kind == EntryKind::Nudge
                    && !words::is_theirs_to_do(&o.entry.title)
                    && (o.entry.who.is_empty() || o.entry.who == f.entry.who)
                {
                    o.entry.waits = true;
                    o.entry.who = f.entry.who.clone();
                }
                // What is already said of the conversation is not said again.
                o.entry.facts.extend(
                    f.entry
                        .facts
                        .iter()
                        .filter(|line| !(thread && line.starts_with("Part of")))
                        .cloned(),
                );
                // A day of its own is not the day of a thing it only has words in common
                // with.
                let theirs = thread || f.entry.kind == o.entry.kind || {
                    answers(&f.entry, &o.entry) || answers(&o.entry, &f.entry)
                };
                let sooner = f.entry.by.is_some_and(|by| o.entry.by.is_none_or(|on| by < on));
                if sooner && theirs {
                    o.entry.by = f.entry.by;
                    o.entry.by_time = f.entry.by_time;
                }
                o.entry.thread_id = o.entry.thread_id.or(f.entry.thread_id);
                o.entry.task_id = o.entry.task_id.or(f.entry.task_id);
                if o.entry.quote.is_empty() {
                    o.entry.quote = f.entry.quote.clone();
                }
                // Its words stay its own: what belongs with what belongs with it may have
                // nothing to do with it.
                o.weighty |= f.weighty;
                o.close |= f.close;
                o.firm |= f.firm;
                o.asked |= f.asked;
                // What is on their own list as well is no longer up to somebody else.
                let own = [f.entry.kind, o.entry.kind].contains(&EntryKind::Task);
                o.optional = !own && (o.optional || f.optional);
                o.work = o.work.or(f.work);
            }
            None => out.push((f, 0)),
        }
    }
    out.into_iter().map(|(f, _)| f).collect()
}

/// Whether `task` is to give `reply` its answer: "Answer Ms Odum" on their list, and the
/// mail from her that waits.
fn answers(task: &BriefEntry, reply: &BriefEntry) -> bool {
    if (task.kind, reply.kind) != (EntryKind::Task, EntryKind::Reply)
        || !words::is_an_answer(&task.title)
    {
        return false;
    }
    let title: Vec<&str> = task.title.split(|c: char| !c.is_alphanumeric()).collect();
    let named = |name: &str| name.chars().count() >= 3 && title.contains(&name);
    !reply.who.is_empty() && (task.who == reply.who || reply.who.split_whitespace().any(named))
}

/// The few that need them, and the rest. Work that can wait has no place on a day off,
/// where what is their own comes first, and a quiet day has only what cannot be left.
fn needs(
    life: &Life,
    d: &BriefDigest,
    mut list: Vec<(u8, Found)>,
    back: Date,
    most: usize,
) -> (Vec<Found>, Vec<(u8, Found)>) {
    let off = d.day_kind == DayKind::Off && life.kind != BriefKind::Weekly;
    if off {
        list.sort_by_key(|(_, f)| (f.work == Some(true), f.work == Some(true) && !f.weighty));
    }
    let mut rest = Vec::new();
    let mut out: Vec<Found> = Vec::new();
    for (tier, mut f) in list {
        let due_by = |day: Date| f.entry.by.is_some_and(|by| by <= day);
        let work = |f: &Found| f.work == Some(true);
        let room = !off || !work(&f) || out.iter().filter(|o| work(o)).count() < WORK_WHEN_OFF;
        let fits = match d.day_kind {
            // The week is seen from its first day, whatever that day is.
            _ if life.kind == BriefKind::Weekly => tier <= 2,
            DayKind::Working => tier <= 2,
            // Nobody is reminded of work on a day off.
            DayKind::Off if work(&f) && f.entry.waits => false,
            // Work that was to be done by now is not done on a day off.
            DayKind::Off if work(&f) => {
                (f.weighty || !is_late(life, &f)) && (tier == 0 || (tier == 1 && due_by(back)))
            }
            DayKind::Off => tier <= 1 || (tier == 2 && due_by(after(back, 2))),
            // What was let go by already can go by one day more.
            DayKind::Quiet => {
                due_by(life.ahead) && tier == 0 && (!is_late(life, &f) || f.firm && f.weighty)
            }
        };
        if fits && room && out.len() < most {
            f.entry.must = tier == 0;
            out.push(f);
        } else {
            rest.push((tier, f));
        }
    }
    rest.sort_by_key(|(tier, _)| *tier);
    (out, rest)
}

/// The most of their list a model picks from. A longer one is not weighed, only read.
const TO_PICK_FROM: usize = 20;

/// What comes right after those, which is named in one line: five things are read and ten
/// are not, but the sixth is no secret. And what is left after that, for the model to pick
/// from as well.
fn after_those(
    life: &Life,
    d: &BriefDigest,
    length: BriefLength,
    rest: &[(u8, Found)],
    back: Date,
) -> (Vec<BriefEntry>, Vec<BriefEntry>) {
    let most = match (d.day_kind, length) {
        (DayKind::Quiet, _) => 0,
        (_, BriefLength::Short) => 2,
        (_, BriefLength::Standard) => 4,
        (_, BriefLength::Long) => 6,
    };
    let off = d.day_kind == DayKind::Off && life.kind != BriefKind::Weekly;
    // Of their work, on a day off, only what is wanted as soon as they are back.
    let waits = |tier: u8, f: &Found| {
        let pressing = tier == 0 && !f.entry.waits && f.entry.by.is_some_and(|by| by <= back);
        off && f.work == Some(true) && !pressing
    };
    if most == 0 {
        return (Vec::new(), Vec::new());
    }
    let (next, more): (Vec<_>, Vec<_>) = rest
        .iter()
        .filter(|(tier, f)| !waits(*tier, f) && !f.optional && !said_in(&d.worth, f))
        .partition(|(tier, _)| *tier <= 2);
    let mut next: Vec<BriefEntry> = next.into_iter().map(|(_, f)| f.entry.clone()).collect();
    let mut more_of_it = next.split_off(most.min(next.len()));
    more_of_it.extend(more.into_iter().map(|(_, f)| f.entry.clone()));
    more_of_it.truncate(TO_PICK_FROM.saturating_sub(next.len() + NEEDS));
    (next, more_of_it)
}

/// Whether one of `entries` already says `f`.
fn said_in(entries: &[BriefEntry], f: &Found) -> bool {
    entries.iter().any(|e| {
        e.key == f.entry.key
            || e.task_id.is_some() && e.task_id == f.entry.task_id
            || e.title.contains(&f.entry.title)
            || e.facts.iter().any(|fact| fact.contains(&f.entry.title))
    })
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
            // One made again says what the one it takes the place of said.
            let again = brief.day == life.today && brief.kind == life.kind;
            for entry in brief.digest.worth.iter().chain(&brief.digest.upkeep) {
                let days = made.entry(entry.key.clone()).or_default();
                if !again && !days.contains(&brief.day) {
                    days.push(brief.day);
                }
            }
            if last.is_none() && brief.kind == life.kind && !again {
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
    rest: &[(u8, Found)],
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
        out.extend(small_things(rest, &out));
    }
    out
}

/// Two small things of their own that are late or soon due, to do in one go.
fn small_things(rest: &[(u8, Found)], said: &[BriefEntry]) -> Option<BriefEntry> {
    const SMALL_CHARS: usize = 60;
    let small: Vec<&Found> = rest
        .iter()
        .map(|(_, f)| f)
        .filter(|f| !said_in(said, f))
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

/// The least time to offer for a call: nobody rings with an eye on the clock.
const A_CALL: SignedDuration = SignedDuration::from_mins(75);

/// How long somebody sleeps after a night on.
const SLEEP: SignedDuration = SignedDuration::from_hours(7);

/// When a night's work was over, if it ran into `day`.
fn after_a_night(life: &Life, day: Date) -> Option<Timestamp> {
    let clock = |t: Timestamp| t.to_zoned(life.zone.clone());
    life.day(day)
        .events
        .iter()
        .filter(|e| !e.all_day && e.busy && clock(e.start).date() < day)
        .filter(|e| clock(e.end).date() == day && (4..=12).contains(&clock(e.end).hour()))
        .map(|e| e.end)
        .max()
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
        let on_it = life.day(day);
        let events = || on_it.events.iter().filter(|e| !e.all_day && e.busy);
        // Whoever was on all night sleeps first.
        let up = after_a_night(life, day).map(|over| over + SLEEP);
        for (name, from, until) in halves {
            let kept = *name == "evening" && life.book.rules.evenings.contains(&Weekday::of(day));
            let at =
                |t: Time| Some(day.to_datetime(t).to_zoned(life.zone.clone()).ok()?.timestamp());
            let (Some(start), Some(end)) = (at(*from), at(*until)) else { continue };
            if kept || start <= life.now || up.is_some_and(|up| start < up) {
                continue;
            }
            let taken: Vec<(Timestamp, Timestamp)> = events()
                .map(|e| (e.start, e.end))
                .chain(on_it.blocks.iter().map(|b| (b.start, b.end)))
                .chain(life.holds.iter().map(|h| (h.start, h.end)))
                .filter(|(a, b)| *a < end && *b > start)
                .collect();
            let day_name = day.strftime("%A");
            let clock = |t: Timestamp| {
                time_words(t.to_zoned(life.zone.clone()).time(), life.vault.hour24())
            };
            let long_enough = |a: Timestamp, b: Timestamp| b.duration_since(a) >= A_CALL;
            // All of it, or what is left of it before the first thing or after the last.
            match (taken.iter().map(|t| t.0).min(), taken.iter().map(|t| t.1).max()) {
                (Some(first), _) if long_enough(start, first) => {
                    return Some(format!("{day_name} {name}, until {},", clock(first)));
                }
                (_, Some(last)) if long_enough(last, end) => {
                    return Some(format!("{day_name} {name}, from {},", clock(last)));
                }
                (None, None) => return Some(format!("{day_name} {name}")),
                _ => {}
            }
        }
        day = after(day, 1);
    }
    None
}

// ---- the shape of the day ---------------------------------------------------

/// The most events of a day that are named one by one, and of a day of the week ahead.
const NAMED: usize = 6;
const NAMED_IN_A_WEEK: usize = 4;
/// How long before something people leave for it, at the most.
const LEAD: SignedDuration = SignedDuration::from_hours(3);
/// The most stretches they set aside that are named in a day.
const BLOCKS_NAMED: usize = 2;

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
    let clock =
        |t: Timestamp| time_words(t.to_zoned(life.zone.clone()).time(), life.vault.hour24());
    let mut line = format!("{} to {}, {}", clock(e.start), clock(e.end), e.title.trim());
    if !e.location.trim().is_empty() && !e.location.contains("://") {
        line.push_str(&format!(", at {}", one_line_ellipsized(&e.location, 60)));
    }
    if let [one] = e.guests.as_slice()
        && !e.title.contains(one.split(' ').next().unwrap_or_default())
        && !e.title.contains(" with ")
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
    let clock =
        |t: Timestamp| time_words(t.to_zoned(life.zone.clone()).time(), life.vault.hour24());
    let begins = day.to_zoned(life.zone.clone()).map(|z| z.timestamp()).unwrap_or_default();
    // What ran into it from the night before was said the day before, except to whoever
    // is still at it; and what is over is over.
    let told = |e: &BriefEvent| {
        let over = day == life.today && e.end <= life.now;
        let from_before = e.start < begins && !(life.kind == BriefKind::Morning && !many);
        e.all_day || !(over || from_before)
    };
    let (all_day, timed): (Vec<BriefEvent>, Vec<BriefEvent>) =
        read.events.iter().filter(|e| told(e)).cloned().partition(|e| e.all_day);
    let quiet = |e: &BriefEvent| kind == DayKind::Quiet && words::is_hard(&e.title);

    // What their own notes say of the day, and when to leave.
    for h in life.holds.iter().filter(|h| h.day == day && h.start > life.now) {
        let at = time_words(h.start.to_zoned(life.zone.clone()).time(), life.vault.hour24());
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
    let weekly = many && life.kind == BriefKind::Weekly;
    let (mut own, more) = most_telling(own, if weekly { NAMED_IN_A_WEEK } else { NAMED });
    // One or two of the usual are told in their place in the day, and more are counted. A
    // week is told by what is out of the ordinary in it.
    let quietly = weekly && kind == DayKind::Working;
    let few = usual.len() <= 2 && !quietly;
    if few {
        own.extend(usual.iter().copied());
        own.sort_by_key(|e| (e.start, e.end));
    }
    let mut said: Vec<String> = all_day
        .iter()
        .filter(|e| !words::is_holidays(&e.calendar) || life.keeps(&e.title))
        .take(2)
        .map(|e| if quiet(e) { "an appointment".into() } else { format!("{} (all day)", e.title) })
        .collect();
    if let Some(over) = after_a_night(life, day).filter(|_| many) {
        said.push(format!("a night on ends at {}, and then they sleep", clock(over)));
    }
    // Where their own note says when to leave for it, the note has said what it is.
    let led_to = |e: &BriefEvent| {
        life.holds.iter().any(|h| {
            h.leave && !h.quiet && h.start < e.start && e.start.duration_since(h.start) <= LEAD
        })
    };
    let mut hours: Vec<(Timestamp, String)> = own
        .iter()
        .filter(|e| !(quiet(e) && led_to(e)))
        .map(|e| {
            let line = if quiet(e) {
                format!("{} to {}, an appointment", clock(e.start), clock(e.end))
            } else if e.start < begins {
                format!("until {}, {}", clock(e.end), e.title.trim())
            } else {
                event_said(life, e)
            };
            (e.start, line)
        })
        .collect();
    // What they keep for themselves: the run, the hour for the paperwork.
    if !weekly && kind != DayKind::Quiet {
        let kept = read.blocks.iter().filter(|b| b.start >= begins && b.end > life.now);
        hours.extend(kept.take(BLOCKS_NAMED).map(|b| {
            let line = format!(
                "{} to {} is set aside for {}",
                clock(b.start),
                clock(b.end),
                b.title.trim()
            );
            (b.start, line)
        }));
        hours.sort_by_key(|(start, _)| *start);
    }
    said.extend(hours.into_iter().map(|(_, line)| line));
    if more > 0 {
        said.push(format!("and {more} more"));
    }
    if quietly && said.is_empty() && !usual.is_empty() {
        said.push("only the usual".to_string());
    } else if !few && !quietly {
        said.push(format!("{} usual meetings", usual.len()));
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
    // What is hard is not named here either.
    let told: Vec<BriefEvent> = timed
        .iter()
        .map(|e| match quiet(e) {
            true => BriefEvent { title: "An appointment".into(), ..e.clone() },
            false => e.clone(),
        })
        .collect();
    for clash in super::markdown::overlaps(&told, &life.zone, life.vault.hour24()) {
        let plain = if many { format!("{name}: {clash}.") } else { format!("{clash}.") };
        out.push(BriefShape { day: Some(day), fact: head(&clash), plain, must: true });
    }
    if let Some(weather) = weather_on(life, d, day, kind) {
        let plain = format!("{}.", upper_first(&weather));
        let fact = head(&format!("the weather: {weather}"));
        // In a list of days, beside what is on that day.
        match out.iter_mut().find(|s| many && !s.must) {
            Some(line) => {
                line.plain.push_str(&format!(" {plain}"));
                line.fact.push_str(&format!("; the weather: {weather}"));
            }
            None if many => out.push(BriefShape {
                day: Some(day),
                fact,
                plain: format!("**{name}.** {plain}"),
                must: false,
            }),
            None => out.push(BriefShape { day: Some(day), fact, plain, must: false }),
        }
    }
    out
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Whether an event is one of a series, with nobody new on it: standup, not the board.
fn is_routine(life: &Life, e: &BriefEvent) -> bool {
    let of_a_series = || life.vault.event(e.id).is_ok_and(|event| event.series.is_some());
    (words::is_usual(&e.title) || of_a_series()) && !words::is_weighty(&e.title)
}

/// The `most` events that say most of a day, in their order, and how many more there
/// are: what clashes, what is their own and what cannot be missed before the longest.
fn most_telling(events: Vec<&BriefEvent>, most: usize) -> (Vec<&BriefEvent>, usize) {
    let more = events.len().saturating_sub(most);
    if more == 0 {
        return (events, 0);
    }
    let mut order: Vec<usize> = (0..events.len()).collect();
    order.sort_by_key(|&i| {
        let e = events[i];
        let telling = e.clash || words::is_weighty(&e.title) || words::is_life(&e.title);
        (!telling, std::cmp::Reverse(e.end.as_second() - e.start.as_second()))
    });
    order.truncate(most);
    order.sort_unstable();
    (order.into_iter().map(|i| events[i]).collect(), more)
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
        Goals => !d.goals.is_empty() || !d.goal_progress.is_empty(),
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
