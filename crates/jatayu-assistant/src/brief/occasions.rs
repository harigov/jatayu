//! What is coming that has to be started in time: birthdays, anniversaries, the
//! festivals they keep, trips, school dates, renewals.
//!
//! Each is found where it is already written: on a contact's card, on a calendar
//! they subscribe to or keep, or on their own list. It has its day, one day to begin
//! to raise it from, and what shows that it is already seen to. What is in hand is
//! never raised.

use super::list::{Found, Life, by_words, day_words, one_task};
use super::words;
use jatayu_core::brief::{BriefEntry, EntryKind};
use jatayu_core::keepintouch::{self, celebrates, key_dates, next_on};
use jatayu_core::library::Item;
use jatayu_core::mail::{MailboxRole, times};
use jatayu_core::store::calendars::EventQuery;
use jatayu_core::store::mail::ThreadFilter;
use jatayu_core::store::tasks::{TaskQuery, TaskSort};
use jatayu_core::task::{Assignee, Task, TaskStatus};
use jatayu_core::text::{one_line_ellipsized, stems};
use jatayu_core::{Event, EventStatus};
use jiff::Span;
use jiff::civil::Date;
use std::collections::HashSet;

/// What a task for an occasion is said by, among its facts.
pub(super) const ON_THEIR_LIST: &str = "On their list, not done: ";

/// How far ahead is looked: eight weeks.
const AHEAD_DAYS: i64 = 56;
/// How far back something done may have seen to it.
const DONE_DAYS: i64 = 90;
/// How many sent conversations are looked through for a sign that it is seen to.
const SENT: u32 = 100;
/// The most that belongs with one that is said beside it.
const BESIDE: usize = 3;

/// Something coming, and whether it is seen to.
pub(super) struct Coming {
    pub found: Found,
    pub date: Date,
    /// The first day it is worth raising.
    pub from: Date,
    pub in_hand: bool,
}

/// How long before a day it is worth raising, by what it is and how near they are.
#[derive(Clone, Copy)]
enum Lead {
    /// Their own anniversary: a table, and something to give.
    Ours,
    /// A present to choose, and perhaps to post.
    Present,
    /// A call or a message on the day.
    Wishes,
    Festival,
    School,
    /// A break with no school in it, which wants cover.
    Break,
    Trip,
    Party,
    Renewal,
}

impl Lead {
    fn days(self) -> i64 {
        match self {
            Lead::Ours | Lead::Break => 24,
            Lead::Present => 20,
            Lead::Wishes => 3,
            Lead::Festival => 12,
            Lead::School => 10,
            Lead::Trip => AHEAD_DAYS,
            Lead::Party => 14,
            Lead::Renewal => 16,
        }
    }
}

/// How long before a festival the journey to it is made.
const JOURNEY_DAYS: i64 = 4;

/// Everything coming in the next weeks that they have a part in, the nearest first.
/// `list` is what is already on the list, for what belongs with each.
pub(super) fn coming(life: &Life, list: &[(u8, Found)]) -> Vec<Coming> {
    let last = after(life.today, AHEAD_DAYS);
    // Nothing of a calendar that is switched off, and nothing called off or turned down.
    let query = EventQuery { visible_only: true, ..EventQuery::between(life.today, last) };
    let mut events =
        if life.calendar { life.vault.events(&query).unwrap_or_default() } else { Vec::new() };
    events.retain(|e| e.status != EventStatus::Cancelled && !super::build::declined(e, &life.own));
    let signs = Signs::read(life);
    let mut out = Vec::new();
    from_cards(life, &mut out);
    festivals(life, &events, &mut out);
    from_calendars(life, &events, &mut out);
    for one in &mut out {
        let beside = signs.belonging(one, list);
        // What still stands on their list for it says that there is more to do.
        one.in_hand &= !beside.iter().any(|b| b.starts_with(ON_THEIR_LIST));
        one.in_hand |= life.book.is_in_hand(&one.found.entry.key) || signs.seen_to(one, &beside);
        for task in &beside {
            one.found.entry.facts.push(task.clone());
        }
        if beside.is_empty() {
            one.found.entry.facts.push("Whether anything was done for it is not known.".into());
        }
    }
    from_tasks(life, &signs, &mut out);
    out.retain(|c| c.date >= life.ahead);
    out.sort_by_key(|c| (c.date, c.found.entry.key.clone()));
    let mut seen = HashSet::new();
    out.retain(|c| seen.insert(c.found.entry.key.clone()));
    out
}

fn after(day: Date, days: i64) -> Date {
    day.checked_add(Span::new().days(days)).unwrap_or(day)
}

fn one(life: &Life, key: String, title: String, date: Date, lead: Lead) -> Coming {
    let mut entry = BriefEntry::new(EntryKind::Occasion, key, title.clone());
    entry.facts.push(format!("Coming: {title}"));
    let found = Found {
        work: Some(false),
        close: true,
        weighty: false,
        firm: true,
        urgent: false,
        asked: false,
        optional: false,
        about: Some(date),
        since: None,
        words: stems(&title).into_iter().collect(),
        entry,
    };
    let from = date.checked_sub(Span::new().days(lead.days())).unwrap_or(life.today);
    Coming { found, date, from, in_hand: false }
}

/// Birthdays and the other dates on their contacts' cards: of the people they keep in
/// touch with, and those who come first.
fn from_cards(life: &Life, out: &mut Vec<Coming>) {
    for card in &life.cards {
        let fact = |key: &str| card.facts.get(key).map_or("", String::as_str).trim();
        let close = life.is_close(&card.title, Some(card));
        let on_their_list = !fact(keepintouch::FACT_CIRCLE).is_empty();
        if !close && !on_their_list {
            continue;
        }
        let relationship = fact("relationship");
        let mut add = |label: &str, title: String, date: Date, lead: Lead| {
            let key = format!("occasion:{}:{}:{}", card.id, label.to_lowercase(), date.year());
            let mut c = one(life, key, title, date, lead);
            c.found.entry.item_id = Some(card.id);
            c.found.entry.who = card.title.clone();
            c.found.close = close;
            if !relationship.is_empty() {
                c.found.entry.facts.push(format!("{} is: {relationship}.", card.title));
            }
            c.found.words.extend(stems(&format!("{} {label}", card.title)));
            out.push(c);
        };
        if let Some(date) = fact(keepintouch::FACT_BIRTHDAY)
            .parse::<Date>()
            .ok()
            .and_then(|born| next_on(born, life.today, AHEAD_DAYS))
        {
            let title = format!("{}\u{2019}s birthday, {}", card.title, day_words(date));
            add("Birthday", title, date, if close { Lead::Present } else { Lead::Wishes });
        }
        for (label, day) in key_dates(card) {
            let Some(date) = next_on(day, life.today, AHEAD_DAYS) else { continue };
            // On the card of whoever they share a life with, it is theirs as well.
            let ours = words::is_spouse(relationship);
            let title = if ours {
                format!("{label} with {}, {}", card.title, day_words(date))
            } else {
                format!("{}\u{2019}s {}, {}", card.title, lower_first(&label), day_words(date))
            };
            add(&label, title, date, if ours { Lead::Ours } else { Lead::Wishes });
        }
    }
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

/// The festivals they keep, and those the people closest to them do.
fn festivals(life: &Life, events: &[Event], out: &mut Vec<Coming>) {
    let feeds = &life.feeds;
    for festival in &life.book.rules.festivals {
        let folded = keepintouch::fold(festival);
        let named = |e: &&Event| {
            format!(" {} ", keepintouch::fold(&e.title)).contains(&format!(" {folded} "))
        };
        let on_a_feed = |e: &&Event| feeds.contains_key(&e.calendar_id);
        // Their own calendar knows when they keep it, and where. A feed knows the day.
        let theirs = events
            .iter()
            .filter(named)
            .filter(|e| !on_a_feed(e))
            .min_by_key(|e| (e.location.trim().is_empty() && e.all_day, e.local_date));
        let on_feed = events.iter().filter(named).filter(on_a_feed).map(|e| e.local_date).min();
        let fixed = words::fixed_festival(festival).and_then(|(_, month, day)| {
            next_on(Date::new(2000, month, day).ok()?, life.today, AHEAD_DAYS)
        });
        let Some(date) = theirs.map(|e| e.local_date).or(on_feed).or(fixed) else { continue };
        let lead = if words::is_giving(festival) { Lead::Break } else { Lead::Festival };
        let key = format!("festival:{folded}:{}", date.year());
        let mut c = one(life, key, format!("{festival}, {}", day_words(date)), date, lead);
        if let Some(e) = theirs {
            c.found.entry.event_id = Some(e.id);
            c.found.entry.facts.push(format!("On their calendar: {}", event_words(life, e)));
            // Going somewhere, at a time that is set, is arranged.
            c.in_hand = !e.all_day && !e.location.trim().is_empty();
        }
        // The way there is booked.
        let leaves = after(date, -JOURNEY_DAYS);
        c.in_hand |= events.iter().any(|e| {
            !on_a_feed(&e) && words::is_trip(&e.title) && (leaves..=date).contains(&e.local_date)
        });
        out.push(c);
    }
    // Somebody close keeps one they do not: wishes, on the day.
    for card in life.cards.iter().filter(|c| life.is_close(&c.title, Some(c))) {
        for e in events.iter().filter(|e| feeds.contains_key(&e.calendar_id) && e.all_day) {
            let kept = out.iter().any(|c| c.date == e.local_date);
            if kept || !celebrates(card, &e.title) {
                continue;
            }
            let title =
                format!("{} for {}, {}", e.title.trim(), card.title, day_words(e.local_date));
            let key = format!("festival:{}:{}", keepintouch::fold(&e.title), e.local_date.year());
            let mut c = one(life, key, title, e.local_date, Lead::Wishes);
            c.found.entry.who = card.title.clone();
            c.found.entry.item_id = Some(card.id);
            out.push(c);
        }
    }
}

fn event_words(life: &Life, e: &Event) -> String {
    let mut line = one_line_ellipsized(&jatayu_core::hidden::strip_hidden(&e.title), 90);
    if e.all_day {
        line.push_str(&format!(", {}", day_words(e.local_date)));
    } else {
        let at = e.start.to_zoned(life.zone.clone());
        let when = by_words(at.date(), Some(at.time()), life.vault.hour24());
        line.push_str(&format!(", {when}"));
    }
    if !e.location.trim().is_empty() {
        line.push_str(&format!(", at {}", one_line_ellipsized(&e.location, 60)));
    }
    line
}

/// What a calendar holds that wants something done before its day: a party, a trip, a
/// school date from a calendar somebody else keeps.
fn from_calendars(life: &Life, events: &[Event], out: &mut Vec<Coming>) {
    let mut seen: HashSet<String> = HashSet::new();
    for e in events.iter().filter(|e| e.series.is_none() && e.local_date > life.today) {
        let feed = life.feeds.get(&e.calendar_id);
        let title = jatayu_core::hidden::strip_hidden(&e.title);
        let folded = keepintouch::fold(&title);
        let lead = match feed {
            // Holidays are the festivals' business.
            Some(name) if words::is_holidays(name) => continue,
            Some(_) if words::is_a_break(&title) => Lead::Break,
            Some(_) => Lead::School,
            None if words::is_trip(&title) => Lead::Trip,
            None if words::is_party(&title) => Lead::Party,
            None if words::is_school(&title) => Lead::School,
            None => continue,
        };
        // Its own invitation from work is not theirs to prepare.
        if words::is_work(&title) || !seen.insert(folded.clone()) {
            continue;
        }
        let known = out.iter().any(|c| {
            c.date == e.local_date
                && c.found.words.intersection(&stems(&title).into_iter().collect()).count() > 0
        });
        if known {
            continue;
        }
        let key = format!("event:{folded}:{}", e.local_date);
        let title = format!("{}, {}", title.trim(), day_words(e.local_date));
        let mut c = one(life, key, title, e.local_date, lead);
        c.found.entry.event_id = Some(e.id);
        c.found.entry.facts.push(match feed {
            Some(name) => {
                format!("From the calendar \u{201c}{name}\u{201d}: {}", event_words(life, e))
            }
            None => format!("On their calendar: {}", event_words(life, e)),
        });
        // Already on their own calendar, it is arranged unless something on their list
        // says there is more to do.
        c.in_hand = feed.is_none();
        out.push(c);
    }
}

/// What on their own list gets something started, and is not part of anything above.
fn from_tasks(life: &Life, signs: &Signs, out: &mut Vec<Coming>) {
    for t in signs.open.iter().filter(|t| words::starts_something(&t.title)) {
        let said = out.iter().any(|c| c.found.entry.facts.iter().any(|f| f.contains(&t.title)));
        let Some(due) = t.due_date.filter(|d| *d >= life.today && !said) else { continue };
        let trip = words::is_trip(&t.title);
        let mut found = one_task(life, t, false);
        found.entry.kind = EntryKind::Occasion;
        if found.work == Some(true) {
            continue;
        }
        let lead = if trip { Lead::Trip } else { Lead::Renewal };
        let from = due.checked_sub(Span::new().days(lead.days())).unwrap_or(life.today);
        let in_hand = life.book.is_in_hand(&found.entry.key);
        out.push(Coming { found, date: due, from, in_hand });
    }
}

/// What shows that something has been begun, or is seen to.
struct Signs {
    /// Their open tasks, and those done lately.
    open: Vec<Task>,
    done: Vec<String>,
    /// The subjects and first words of what they sent lately.
    sent: Vec<String>,
    hour24: bool,
}

impl Signs {
    fn read(life: &Life) -> Signs {
        let tasks = |statuses: Vec<TaskStatus>, sort| {
            if life.vault.app_off("todo") {
                return Vec::new();
            }
            life.vault
                .tasks(&TaskQuery { statuses, sort, limit: Some(500), ..Default::default() })
                .unwrap_or_default()
                .into_iter()
                .filter(|t| t.assignee == Assignee::Owner && !t.is_session())
                .collect::<Vec<_>>()
        };
        let open = TaskStatus::ALL.into_iter().filter(|s| s.is_open()).collect();
        let since = life.today.checked_sub(Span::new().days(DONE_DAYS)).unwrap_or(life.today);
        let done = tasks(vec![TaskStatus::Done], TaskSort::UpdatedDesc)
            .into_iter()
            .filter(|t| t.completed_at.is_some_and(|at| life.day_of(at) >= since))
            .map(|t| t.title)
            .collect();
        let mut sent = Vec::new();
        let mail = !life.vault.app_off("mail");
        for account in life.vault.accounts().unwrap_or_default().into_iter().filter(|_| mail) {
            let boxes = life.vault.mailboxes(account.id).unwrap_or_default();
            let Some(mailbox) = boxes.into_iter().find(|m| m.role == MailboxRole::Sent) else {
                continue;
            };
            let page = life.vault.list_threads(mailbox.id, &ThreadFilter::default(), None, SENT);
            for t in page.map(|p| p.threads).unwrap_or_default() {
                if life.day_of(t.last_date) >= since {
                    sent.push(format!("{} {}", t.subject, t.snippet));
                }
            }
        }
        let hour24 = life.vault.hour24();
        Signs { open: tasks(open, TaskSort::DueAsc), done, sent, hour24 }
    }

    /// Whether `text`, written about something coming, is about `one`: it has the
    /// name of who it is for and a word of it or one that starts such things, or two of
    /// its words, or its date.
    fn is_about(one: &Coming, text: &str, today: Date) -> bool {
        let words: HashSet<String> = stems(text).into_iter().collect();
        let starts = words::starts_something(text);
        let who = &one.found.entry.who;
        let Some(first) = who.split_whitespace().next().map(str::to_lowercase) else {
            return Self::shares(one, &words)
                || (starts && times::named(text, today).iter().any(|n| n.day == one.date));
        };
        // Somebody's birthday is about them, by the name they go by: a cake for Dev Shah
        // does nothing for Priya Shah's.
        let named = text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == first);
        let theirs = stems(who);
        named
            && (starts
                || one
                    .found
                    .words
                    .intersection(&words)
                    .any(|w| !theirs.contains(w) && !words::is_of_the_calendar(w)))
    }

    /// Whether `words` has two of what is coming, and more than what any day or any
    /// birthday has.
    fn shares(one: &Coming, words: &HashSet<String>) -> bool {
        let shared: Vec<&String> =
            one.found.words.intersection(words).filter(|w| !words::is_of_the_calendar(w)).collect();
        shared.len() >= 2 && shared.iter().any(|w| !words::is_of_every_birthday(w))
    }

    /// What on their list and in their mail belongs with it, each said once.
    fn belonging(&self, one: &Coming, list: &[(u8, Found)]) -> Vec<String> {
        let today = one.date;
        let mut out: Vec<String> = Vec::new();
        for t in &self.open {
            let late = t.due_date.is_some_and(|d| d > after(one.date, 1));
            if !late && Self::is_about(one, &format!("{} {}", t.title, t.notes), today) {
                let due = t
                    .due_date
                    .map(|d| format!(", due {}", by_words(d, t.due_time, self.hour24)))
                    .unwrap_or_default();
                out.push(format!("{ON_THEIR_LIST}{}{due}", t.title));
            }
        }
        for (_, f) in
            list.iter().filter(|(_, f)| f.entry.thread_id.is_some() && f.work != Some(true))
        {
            if Self::shares(one, &f.words) {
                out.push(format!("{}: \u{201c}{}\u{201d}", f.entry.title, f.entry.quote));
            }
        }
        out.truncate(BESIDE);
        out
    }

    /// Whether something done or sent shows that it is seen to, with nothing still
    /// open that belongs to it.
    fn seen_to(&self, one: &Coming, beside: &[String]) -> bool {
        if !beside.is_empty() {
            return false;
        }
        let done = self.done.iter().any(|t| Self::is_about(one, t, one.date));
        done || self.sent.iter().any(|t| words::is_settled(t) && Self::is_about(one, t, one.date))
    }
}

/// Whoever is due a catch-up, with what is known of them: only people on their own
/// list of those to keep in touch with, and never how long it has been.
pub(super) fn people(life: &Life, opening: Option<&str>) -> Vec<Found> {
    if life.vault.app_off("library") {
        return Vec::new();
    }
    let tz = life.vault.person_tz();
    let mut due = life.vault.people_due(life.today, &tz).unwrap_or_default();
    // Those closest to them first, and then whoever is longest due.
    due.sort_by_key(|p| !life.is_close(&p.name, life.cards.iter().find(|c| c.id == p.item_id)));
    let mut out = Vec::new();
    for p in due.into_iter().filter(|p| p.days_over > 0) {
        if life.book.not_them.contains(&p.item_id) {
            continue;
        }
        let p = p.without_journal();
        let card: Option<&Item> = life.cards.iter().find(|c| c.id == p.item_id);
        let mut entry = BriefEntry::new(
            EntryKind::Person,
            format!("person:{}", p.item_id),
            format!("A good time to call {}", p.name),
        );
        entry.item_id = Some(p.item_id);
        entry.who = p.name.clone();
        entry.facts.push(format!("Somebody they keep in touch with: {}", p.name));
        if let Some(r) = card.and_then(|c| c.facts.get("relationship")).filter(|r| !r.is_empty()) {
            entry.facts.push(format!("{} is: {}.", p.name, r.trim()));
        }
        if !p.last_note.is_empty() {
            entry.facts.push(format!("Last time: {}", one_line_ellipsized(&p.last_note, 160)));
        }
        if let Some(opening) = opening {
            entry.facts.push(format!("When: {opening} is open."));
        }
        out.push(Found {
            work: Some(false),
            close: life.is_close(&p.name, card),
            weighty: false,
            firm: false,
            urgent: false,
            asked: false,
            optional: false,
            about: None,
            since: None,
            words: stems(&p.name).into_iter().collect(),
            entry,
        });
    }
    out
}
