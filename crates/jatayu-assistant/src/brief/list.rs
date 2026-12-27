//! The one list of who owes what, for all of life: mail that waits either way, tasks,
//! and news not yet read.
//!
//! Each thing on it is a [`Found`]: an entry with what is known of it, and what the
//! choosing goes by. Nothing here says what matters most; that is [`super::choosing`].

use super::holds::{Kept, OwnHold};
use super::{Extras, MailWaiting, words};
use jatayu_core::Vault;
use jatayu_core::brief::{
    BriefBlock, BriefBook, BriefEntry, BriefEvent, BriefKind, BriefThread, DayKind, EntryKind,
};
use jatayu_core::id::{AccountId, CalendarId, MailMessageId, ThreadId};
use jatayu_core::keepintouch::{self, NameMatch};
use jatayu_core::library::Item;
use jatayu_core::mail::{Address, ContactBook, MailboxRole, times};
use jatayu_core::meeting::brief::{is_public_provider, registrable_domain};
use jatayu_core::purpose::Purpose;
use jatayu_core::store::calendars::EventQuery;
use jatayu_core::store::mail::ThreadFilter;
use jatayu_core::store::tasks::{BlockQuery, TaskQuery, TaskSort};
use jatayu_core::task::{Assignee, Priority, Task, TaskSource, TaskStatus};
use jatayu_core::text::{one_line_ellipsized, stems, time_of_day};
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How much of what somebody wrote is quoted.
const QUOTE_CHARS: usize = 300;
/// How much of a task's notes is.
const NOTE_CHARS: usize = 240;
/// The most conversations read, each way.
const WAITING_ON_YOU: usize = 40;
const WAITING_ON_THEM: usize = 15;
const NEWS: usize = 12;
/// How long ago something sent to many may have come and still be read for a day it
/// gives, and how many of each sort are opened.
const NOTICE_DAYS: i64 = 14;
const NOTICES_READ: usize = 40;
/// How much of such a day's sentence is a title.
const NOTICE_CHARS: usize = 110;
/// Before the fact that a time asked for is taken, which the app's own words say too.
pub(super) const CLASH: &str = "Clash: ";
/// How late a task may be and still be on the list: past this it has been let go.
const LATE_DAYS: i64 = 45;
/// The most threads read per account in looking for a later word.
const LATER_THREADS: usize = 150;
/// The least estimate worth saying that no time is set aside for.
const PLAN_WORTHY_MINUTES: u32 = 30;

/// Everything about somebody's life that the choosing goes by, read once.
pub(super) struct Life<'a> {
    pub vault: &'a Vault,
    pub kind: BriefKind,
    pub now: Timestamp,
    pub today: Date,
    /// The day the brief is about.
    pub ahead: Date,
    /// How far ahead a deadline is on the list.
    pub horizon: Date,
    pub zone: TimeZone,
    pub book: BriefBook,
    pub cards: Vec<Item>,
    pub first_name: String,
    /// The person's own addresses.
    pub own: HashSet<String>,
    /// Whom they have written to, once that has been counted.
    pub written: Option<ContactBook>,
    pub holds: Vec<OwnHold>,
    pub kept: Option<Kept>,
    /// Whether there is a calendar to read, and it is not switched off.
    pub calendar: bool,
    /// The calendars that are somebody else's to keep: holidays, a school's.
    pub feeds: HashMap<CalendarId, String>,
    /// Those that are about them alone, and not a team's or a family's.
    pub mine: HashSet<CalendarId>,
    /// The domains of where they work, from the addresses they have there.
    pub workplaces: Vec<String>,
    /// The days asked about so far.
    pub days: RefCell<HashMap<Date, Rc<OneDay>>>,
}

/// The domain of an address.
fn domain(address: &str) -> String {
    registrable_domain(address.rsplit('@').next().unwrap_or_default())
}

/// The domains of their own addresses that are an organisation's. One where it is
/// mostly their family and friends who have addresses is a provider this app does not
/// know, or the family's own.
pub(super) fn workplaces(own: &HashSet<String>, cards: &[Item]) -> Vec<String> {
    let there = |card: &Item, place: &str| {
        card.facts.get(keepintouch::FACT_EMAIL).is_some_and(|field| {
            field
                .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'))
                .any(|a| a.contains('@') && domain(a) == place)
        })
    };
    let near = |card: &&Item| {
        card.facts.get("relationship").is_some_and(|r| words::is_life(r) && !words::is_work(r))
    };
    let mut places: Vec<String> = own.iter().map(|a| domain(a)).collect();
    places.sort_unstable();
    places.dedup();
    places.retain(|place| {
        let people: Vec<&Item> = cards.iter().filter(|c| there(c, place)).collect();
        let theirs = people.iter().copied().filter(|c| near(c)).count();
        !place.is_empty()
            && !is_public_provider(place)
            && (theirs < 2 || theirs * 2 <= people.len())
    });
    places
}

/// A day: what is on it, and what kind of day that makes it.
pub(super) struct OneDay {
    pub kind: DayKind,
    pub events: Vec<BriefEvent>,
    /// The time they set aside for something of their own.
    pub blocks: Vec<BriefBlock>,
}

/// The calendars somebody else keeps, with their names: a school's, a team's, the
/// holidays. Being subscribed to one does not make it that: many people follow their
/// own work calendar by its address, and there somebody is invited to things.
pub(super) fn kept_by_others(vault: &Vault, today: Date) -> HashMap<CalendarId, String> {
    let until = today.checked_add(jiff::Span::new().weeks(8)).unwrap_or(today);
    let events = vault.events(&EventQuery::between(today, until)).unwrap_or_default();
    let has_guests = |id: CalendarId| {
        events
            .iter()
            .any(|e| e.calendar_id == id && !(e.guests.is_empty() && e.attendees.is_empty()))
    };
    vault
        .calendars()
        .unwrap_or_default()
        .into_iter()
        // The holidays a mail account brings with it are nobody's own either.
        .filter(|c| {
            words::is_holidays(&c.name)
                || c.origin.is_followed() && !words::is_work(&c.name) && !has_guests(c.id)
        })
        .map(|c| (c.id, c.name))
        .collect()
}

/// The calendars that are about this person alone, by what they are called: an account's
/// first one has its address for a name. A team's or a family's is not one.
pub(super) fn their_own(vault: &Vault, own: &HashSet<String>, first: &str) -> HashSet<CalendarId> {
    let first = first.trim().to_lowercase();
    let calendars = vault.calendars().unwrap_or_default().into_iter();
    calendars
        .filter(|c| {
            let name = c.name.trim().to_lowercase();
            c.is_default
                || own.contains(&name)
                || matches!(
                    name.as_str(),
                    "calendar" | "my calendar" | "personal" | "work" | "home"
                )
                || !first.is_empty() && name.split(' ').next() == Some(first.as_str())
        })
        .map(|c| c.id)
        .collect()
}

impl Life<'_> {
    /// Whether `address` is somebody they have to do with: a stranger's question is no
    /// debt of theirs.
    fn knows(&self, address: &str, card: Option<&Item>) -> bool {
        card.is_some()
            || self.workplaces.contains(&domain(address))
            || self.written.as_ref().is_none_or(|book| book.has_sent_to(address))
    }

    /// Whether `address` only looks like their organisation's: "ridge-mail.example" for
    /// "ridge.example", and nobody they have a card for or have ever written to. Nothing
    /// one of those asks for is on a list of things to do. Only a name with a hyphen put
    /// to it counts: "ridgeline.example" is somebody else's own.
    fn is_a_likeness(&self, address: &str) -> bool {
        const TELLING: usize = 5;
        let place = domain(address);
        let name = |place: &str| place.split('.').next().unwrap_or_default().to_string();
        let looks = name(&place);
        !self.workplaces.contains(&place)
            && self.card("", address).is_none()
            && !self.written.as_ref().is_some_and(|book| book.has_sent_to(address))
            && self.workplaces.iter().map(|w| name(w)).any(|w| {
                w.len() >= TELLING
                    && (looks.starts_with(&format!("{w}-")) || looks.ends_with(&format!("-{w}")))
            })
    }

    /// `day`, read once.
    pub fn day(&self, day: Date) -> Rc<OneDay> {
        if let Some(known) = self.days.borrow().get(&day) {
            return known.clone();
        }
        let events = if self.calendar {
            super::events_on(self.vault, day, &self.own, &self.zone)
        } else {
            Vec::new()
        };
        let blocks = if self.calendar { super::blocks_on(self.vault, day) } else { Vec::new() };
        let read = Rc::new(OneDay { kind: self.kind_of(day, &events), events, blocks });
        self.days.borrow_mut().insert(day, read.clone());
        read
    }

    /// What kind of day `day` is: hard before off, and off before working.
    fn kind_of(&self, day: Date, events: &[BriefEvent]) -> DayKind {
        if self.book.quiet.contains(&day) || self.holds.iter().any(|h| h.day == day && h.quiet) {
            return DayKind::Quiet;
        }
        let own = |e: &&BriefEvent| !self.feeds.contains_key(&e.calendar_id);
        if events.iter().filter(own).any(|e| words::is_hard(&e.title)) {
            return DayKind::Quiet;
        }
        let off = self.book.rules.is_day_off(day)
            || events.iter().any(|e| e.all_day && self.keeps(&e.title))
            || events.iter().filter(own).any(|e| e.all_day && self.is_off(e));
        if off { DayKind::Off } else { DayKind::Working }
    }

    /// Whether an all-day event is time off of their own: not "Dana PTO", which is on
    /// many a shared calendar, nor "Gym closed".
    fn is_off(&self, e: &BriefEvent) -> bool {
        let first = self.first_name.trim().to_lowercase();
        let named = |c: &Item| {
            c.title.split_whitespace().next().unwrap_or_default().trim_end_matches(',').to_string()
        };
        let others: Vec<String> = self
            .cards
            .iter()
            .map(|c| named(c).to_lowercase())
            .filter(|n| n.chars().count() >= 3 && *n != first)
            .collect();
        words::is_off(&e.title, &first, &others, self.mine.contains(&e.calendar_id))
    }

    /// Whether `title` names a festival they keep.
    pub fn keeps(&self, title: &str) -> bool {
        let title = format!(" {} ", keepintouch::fold(title));
        let named = |f: &String| title.contains(&format!(" {} ", keepintouch::fold(f)));
        self.book.rules.festivals.iter().any(named)
    }

    /// Whether an area of theirs is work: it is called that, or it has the name of
    /// where they have an address.
    fn is_workplace(&self, area: &str) -> bool {
        const TELLING: usize = 4;
        let name: String =
            keepintouch::fold(area).chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let same = |place: &String| {
            let place = place.split('.').next().unwrap_or_default();
            place.starts_with(&name) || name.starts_with(place)
        };
        words::is_work(area) || (name.len() >= TELLING && self.workplaces.iter().any(same))
    }

    /// What a task is part of, as the digest says it, and whether that is work.
    fn part_of(&self, t: &Task) -> (String, Option<bool>) {
        let project = t.project_id.and_then(|id| self.vault.project(id).ok());
        let purpose = t.purpose.or(project.as_ref().and_then(|p| p.purpose));
        let mut label = super::build::purpose_label(self.vault, purpose);
        let area = match purpose {
            Some(Purpose::Area { id }) => self.vault.area(id).ok(),
            Some(Purpose::Goal { id }) => {
                self.vault.goal(id).and_then(|g| self.vault.area(g.area_id)).ok()
            }
            None => None,
        }
        .map(|a| a.name);
        if let Some(project) = &project {
            label = match &area {
                Some(area) => format!("{} ({area})", project.name.trim()),
                None => project.name.trim().to_string(),
            };
        }
        let said = area.as_ref().unwrap_or(&label);
        let work = if self.is_workplace(said) {
            Some(true)
        } else if words::is_life(said) {
            Some(false)
        } else {
            None
        };
        (label, work)
    }

    pub fn day_of(&self, at: Timestamp) -> Date {
        at.to_zoned(self.zone.clone()).date()
    }

    /// The card of whoever goes by `name` or writes from `address`.
    pub fn card(&self, name: &str, address: &str) -> Option<&Item> {
        self.cards
            .iter()
            .find(|c| !address.is_empty() && keepintouch::has_address(c, address))
            .or_else(|| match keepintouch::match_name(name, &self.cards) {
                NameMatch::One(id) => self.cards.iter().find(|c| c.id == id),
                _ => None,
            })
    }

    /// Whether they are among those who come first: family, the inner circle, whoever
    /// the house rules name, and whoever they work for.
    pub fn is_close(&self, name: &str, card: Option<&Item>) -> bool {
        let first = |n: &str| {
            let n = keepintouch::fold(n);
            self.book.rules.first.iter().any(|f| {
                let f = keepintouch::fold(f);
                n == f || n.split(' ').next() == Some(f.as_str())
            })
        };
        if first(name) || card.is_some_and(|c| first(&c.title)) {
            return true;
        }
        let Some(card) = card else { return false };
        let fact = |key: &str| card.facts.get(key).map_or("", String::as_str);
        fact(keepintouch::FACT_CIRCLE).trim().eq_ignore_ascii_case(keepintouch::CIRCLE_INNER)
            || words::is_family(fact("relationship"))
            || words::is_in_charge(fact("relationship"))
    }
}

/// One thing on the list.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub entry: BriefEntry,
    /// Whether it is about work. `None` where nothing says.
    pub work: Option<bool>,
    pub close: bool,
    /// Missing it cannot be undone.
    pub weighty: bool,
    /// Its day is somebody else's, and does not move.
    pub firm: bool,
    pub urgent: bool,
    /// Somebody asked for something, in so many words.
    pub asked: bool,
    /// Whoever asks says that no answer is needed, or is nobody they have ever written to.
    pub optional: bool,
    /// The day it is about, where it has no deadline.
    pub about: Option<Date>,
    pub since: Option<Timestamp>,
    /// What it is about, for finding what belongs with it.
    pub words: HashSet<String>,
}

impl Found {
    /// The day it is ranked by.
    pub fn on(&self) -> Option<Date> {
        self.entry.by.or(self.about)
    }
}

/// A day as every line of the digest says it.
pub(super) fn day_words(day: Date) -> String {
    day.strftime("%A, %B %-d").to_string()
}

pub(super) fn time_words(time: Time, hour24: bool) -> String {
    if (time.hour(), time.minute()) == (12, 0) {
        return "noon".to_string();
    }
    time_of_day(time, hour24)
}

/// "Wednesday, November 18, noon".
pub(super) fn by_words(day: Date, time: Option<Time>, hour24: bool) -> String {
    match time {
        Some(time) => format!("{}, {}", day_words(day), time_words(time, hour24)),
        None => day_words(day),
    }
}

// ---- mail -------------------------------------------------------------------

/// What a conversation comes to, read from its newest message.
struct Read {
    from: String,
    account: AccountId,
    day: Date,
    quote: String,
    by: Option<(Date, Option<Time>)>,
    /// The sentence that day is in: it may be the day of something else in the mail.
    by_says: String,
    about: Option<Date>,
    asked: bool,
    /// It was sent to somebody else, and names them nowhere.
    copied: bool,
    whole: String,
}

/// The mail on the list: what waits on them, what they wait for, and what they have
/// not seen. What has been answered since, under another subject, is not on it.
pub(super) fn from_mail(life: &Life, extras: &Extras) -> Vec<Found> {
    let waiting = |which: MailWaiting, most: usize| {
        extras.follow_ups.iter().filter(move |t| t.waiting == which).take(most)
    };
    let news = unread(life.vault, &extras.mail_accounts, &extras.follow_ups);
    let mut out = notices(life, extras);
    // One with a day in it is not told again as news.
    let told: HashSet<ThreadId> = out.iter().filter_map(|f| f.entry.thread_id).collect();
    let news: Vec<BriefThread> =
        news.into_iter().filter(|t| !told.contains(&t.thread_id)).collect();
    let threads: Vec<&BriefThread> = waiting(MailWaiting::OnYou, WAITING_ON_YOU)
        .chain(waiting(MailWaiting::OnThem, WAITING_ON_THEM))
        .chain(news.iter())
        .collect();
    let oldest = threads.iter().filter(|t| t.waiting != MailWaiting::Unread).map(|t| t.since).min();
    let recent =
        oldest.map(|at| words_since(life.vault, &extras.mail_accounts, at)).unwrap_or_default();
    let accounts: HashMap<AccountId, String> = life
        .vault
        .accounts()
        .unwrap_or_default()
        .into_iter()
        .map(|a| (a.id, a.address.to_lowercase()))
        .collect();
    for t in threads {
        let Some(read) = read(life, t) else { continue };
        let later = later_word(&recent, t, &read.quote, &read.from, &life.own);
        if later.is_some_and(|word| word.is_about(&t.subject, &read.quote, &t.with))
            || life.is_a_likeness(&read.from)
            || t.waiting != MailWaiting::OnThem
                && read.by.is_none()
                && words::is_taken_back(&read.whole)
        {
            continue;
        }
        let card = life.card(&t.with, &read.from);
        let relationship = card
            .and_then(|c| c.facts.get("relationship"))
            .map(|r| r.trim().to_string())
            .unwrap_or_default();
        let subject = subject_of(&t.subject);
        let who = t.with.trim().to_string();
        // Asked of somebody else, and only shown to them.
        let copied = read.copied;
        // Somebody they know who asks waits for them, whether or not it was read yet.
        let known = life.knows(&read.from, card);
        if !known && words::wants_too_much(&format!("{subject} {}", read.whole)) {
            continue;
        }
        let waits = t.waiting == MailWaiting::OnYou || t.waiting == MailWaiting::Unread && known;
        let (kind, title) = match t.waiting {
            MailWaiting::OnYou | MailWaiting::Unread if waits && read.asked && !copied => {
                (EntryKind::Reply, format!("Answer {who}: {subject}"))
            }
            MailWaiting::OnThem => (EntryKind::Nudge, format!("{who} has not answered: {subject}")),
            _ => (EntryKind::News, format!("{who}: {subject}")),
        };
        let mut entry = BriefEntry::new(kind, format!("thread:{}", t.thread_id), title);
        entry.thread_id = Some(t.thread_id);
        entry.who = who.clone();
        entry.waits = kind == EntryKind::Nudge;
        // The day a form closes, in the sentence before the one that asks, is no day by
        // which to answer.
        let by = read.by.filter(|_| kind != EntryKind::Reply || words::asks(&read.by_says));
        entry.by = by.map(|b| b.0);
        entry.by_time = by.and_then(|b| b.1);
        entry.quote = read.quote.clone();
        entry.facts.push(match kind {
            EntryKind::Reply => format!("{who} waits for an answer from them."),
            EntryKind::Nudge => format!("They wrote to {who} and wait for an answer."),
            _ if copied => format!("{who} wrote to somebody else, and copied them in."),
            _ => format!("{who} wrote. Nothing is asked."),
        });
        if !relationship.is_empty() {
            entry.facts.push(format!("{who} is: {relationship}."));
        }
        entry.facts.push(format!("Subject: {subject}"));
        if let Some(word) = later {
            let (day, about) = (day_words(life.day_of(word.at)), &word.subject);
            let begins = one_line_ellipsized(&word.begins, LATER_CHARS);
            let wrote = match kind {
                EntryKind::Nudge => format!("{who} wrote to them since"),
                _ => format!("They wrote to {who} since"),
            };
            entry.facts.push(format!(
                "{wrote}, on {day}, under \u{201c}{about}\u{201d}: \u{201c}{begins}\u{201d}. It may \
                 be about something else."
            ));
        }
        if let Some((day, time)) = read.by {
            let says = if read.by_says.is_empty() || read.quote.contains(&read.by_says) {
                String::new()
            } else {
                format!(", in \u{201c}{}\u{201d}", read.by_says)
            };
            let by = by_words(day, time, life.vault.hour24());
            entry.facts.push(format!("The day it gives: {by}{says}"));
        }
        let wrote = match kind {
            EntryKind::Nudge => format!("In their own mail to {who}"),
            _ => "It says".into(),
        };
        entry.facts.push(format!(
            "{wrote}, {}: \u{201c}{}\u{201d}",
            day_words(read.day),
            read.quote
        ));
        if kind == EntryKind::Reply
            && let Some(kept) = &life.kept
        {
            entry.facts.extend(
                kept.named_in(&read.whole, t.since)
                    .into_iter()
                    .map(|line| format!("On their calendar: {line}")),
            );
            entry.facts.extend(kept.clash(&read.whole, t.since).map(|c| format!("{CLASH}{c}")));
        }
        let text = format!("{subject} {}", read.quote);
        let no_answer = words::needs_no_answer(&read.whole);
        out.push(Found {
            work: mail_is_work(life, &relationship, &read, accounts.get(&read.account), &text),
            close: !copied && life.is_close(&who, card),
            weighty: words::is_weighty(&text),
            firm: read.by.is_some() && t.waiting != MailWaiting::OnThem && !copied && !no_answer,
            urgent: false,
            asked: read.asked && !copied,
            optional: t.waiting != MailWaiting::OnThem && (!known || no_answer),
            about: read.by.map(|b| b.0).or(read.about),
            since: Some(t.since),
            words: stems(&format!("{who} {text}")).into_iter().collect(),
            entry,
        });
    }
    out
}

/// What was sent to many and still has to be seen to: the school's newsletter with
/// the day the slip is due, the office's with a last day for a form.
///
/// Nothing waits on them there, so it is in no list of mail to answer. Only a sentence
/// that gives a last day for something that cannot be undone, and only from somebody
/// who has written before: a first letter that wants money by Friday is not a reminder.
fn notices(life: &Life, extras: &Extras) -> Vec<Found> {
    use jatayu_core::mail::Category;
    let since = life.today.checked_sub(Span::new().days(NOTICE_DAYS)).unwrap_or(life.today);
    let waiting: HashSet<ThreadId> = extras.follow_ups.iter().map(|t| t.thread_id).collect();
    let mut out = Vec::new();
    for &account in &extras.mail_accounts {
        let threads: Vec<_> = Category::ALL
            .into_iter()
            .filter(|c| *c != Category::Promotion)
            .filter_map(|c| {
                life.vault.threads_in_category(account, c, None, NOTICES_READ as u32).ok()
            })
            .flat_map(|page| page.threads)
            .collect();
        let mut written: HashMap<String, usize> = HashMap::new();
        for t in &threads {
            if let Some(from) = t.participants.iter().find(|a| !life.own.contains(&a.email)) {
                *written.entry(domain(&from.email)).or_default() += 1;
            }
        }
        for t in &threads {
            if waiting.contains(&t.id) || life.day_of(t.last_date) < since {
                continue;
            }
            let Ok((_, messages)) = life.vault.thread(t.id) else { continue };
            let Some(m) = messages.iter().filter(|m| !m.flags.draft).max_by_key(|m| m.date) else {
                continue;
            };
            let from = m.from.email.trim().to_ascii_lowercase();
            let place = domain(&from);
            let known = life.workplaces.contains(&place)
                || written.get(&place).is_some_and(|n| *n > 1)
                || life.card("", &from).is_some();
            if life.own.contains(&from) || !known {
                continue;
            }
            let whole = whole_words(life.vault, m.id, &m.snippet);
            if words::sees_to_itself(&whole) {
                continue;
            }
            let named = times::with_limits(&whole, life.day_of(m.date));
            let Some(last) = named
                .iter()
                .filter(|n| n.day >= life.today && n.day <= life.horizon && !n.turned_down())
                .filter(|n| gives_the_last_day(n) && words::is_grave(&n.sentence))
                .min_by_key(|n| (n.day, n.from))
            else {
                continue;
            };
            let sentence = lower_days(&jatayu_core::hidden::strip_hidden(&last.sentence));
            let who = match m.from.name.trim() {
                "" => from.clone(),
                name => name.to_string(),
            };
            let subject = subject_of(&t.subject);
            let time = last.from.filter(|_| last.or_else.is_none());
            let mut entry = BriefEntry::new(
                EntryKind::Task,
                format!("thread:{}", t.id),
                one_line_ellipsized(sentence.trim().trim_end_matches('.'), NOTICE_CHARS),
            );
            entry.thread_id = Some(t.id);
            entry.who = who.clone();
            entry.by = Some(last.day);
            entry.by_time = time;
            entry.facts = vec![
                format!("From a message {who} sent to many, \u{201c}{subject}\u{201d}."),
                format!("The day it gives: {}", by_words(last.day, time, life.vault.hour24())),
                format!("It says: \u{201c}{}\u{201d}", one_line_ellipsized(&sentence, QUOTE_CHARS)),
            ];
            let text = format!("{who} {sentence}");
            out.push(Found {
                work: if words::is_life(&text) { Some(false) } else { None },
                close: false,
                weighty: true,
                firm: true,
                urgent: false,
                asked: false,
                optional: false,
                about: None,
                since: Some(m.date),
                words: stems(&text).into_iter().collect(),
                entry,
            });
        }
    }
    out
}

/// `text` with its shouted days and months said quietly: "due WEDNESDAY, NOVEMBER 18".
fn lower_days(text: &str) -> String {
    const LOUD: &[&str] = &[
        "MONDAY",
        "TUESDAY",
        "WEDNESDAY",
        "THURSDAY",
        "FRIDAY",
        "SATURDAY",
        "SUNDAY",
        "JANUARY",
        "FEBRUARY",
        "MARCH",
        "APRIL",
        "MAY",
        "JUNE",
        "JULY",
        "AUGUST",
        "SEPTEMBER",
        "OCTOBER",
        "NOVEMBER",
        "DECEMBER",
    ];
    text.split_inclusive(|c: char| !c.is_ascii_alphabetic())
        .map(|piece| {
            let word = piece.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
            if !LOUD.contains(&word) {
                return piece.to_string();
            }
            format!("{}{}", &piece[..1], piece[1..].to_lowercase())
        })
        .collect()
}

/// Whether a mail is about work: by who they are to them, by a domain the two share,
/// and by whose address it came to.
fn mail_is_work(
    life: &Life,
    relationship: &str,
    read: &Read,
    account: Option<&String>,
    text: &str,
) -> Option<bool> {
    if words::is_work(relationship) {
        return Some(true);
    }
    if words::is_life(relationship) {
        return Some(false);
    }
    let own = account.map(|a| domain(a)).unwrap_or_default();
    let organised = life.workplaces.contains(&own);
    if life.workplaces.contains(&domain(&read.from)) {
        return Some(true);
    }
    if words::is_life(text) {
        return Some(false);
    }
    // At a work address, from outside it.
    organised.then_some(true)
}

/// A subject without the "Re:"s in front of it.
fn subject_of(subject: &str) -> String {
    let mut rest = subject.trim();
    while let Some((head, tail)) = rest.split_once(':') {
        if !matches!(head.trim().to_lowercase().as_str(), "re" | "fwd" | "fw" | "sv" | "aw") {
            break;
        }
        rest = tail.trim();
    }
    one_line_ellipsized(&jatayu_core::hidden::strip_hidden(rest), 90)
}

fn read(life: &Life, t: &BriefThread) -> Option<Read> {
    let (_, messages) = life.vault.thread(t.thread_id).ok()?;
    let newest = messages.iter().filter(|m| !m.flags.draft).max_by_key(|m| m.date)?;
    let lower = |a: &str| a.trim().to_ascii_lowercase();
    let from = match t.waiting {
        MailWaiting::OnThem => {
            newest.to.iter().map(|a| lower(&a.email)).find(|a| !life.own.contains(a))?
        }
        _ => lower(&newest.from.email),
    };
    let whole = whole_words(life.vault, newest.id, &newest.snippet);
    let day = life.day_of(newest.date);
    let named = times::with_limits(&whole, day);
    let ahead = |n: &&times::Named| n.day >= life.today && !n.turned_down();
    let last = named
        .iter()
        .filter(ahead)
        .filter(|n| gives_the_last_day(n))
        .min_by_key(|n| (n.day, n.from));
    let by = last.map(|n| (n.day, n.from.filter(|_| n.or_else.is_none())));
    let by_says = last.map(|n| one_line_ellipsized(&n.sentence, NOTICE_CHARS)).unwrap_or_default();
    let about = named.iter().filter(ahead).map(|n| n.day).min();
    let mine = |list: &[Address]| list.iter().any(|a| life.own.contains(&lower(&a.email)));
    let by_name = || {
        let name = life.first_name.trim().to_lowercase();
        !name.is_empty()
            && whole.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| word == name)
    };
    let copied =
        t.waiting != MailWaiting::OnThem && !mine(&newest.to) && mine(&newest.cc) && !by_name();
    Some(Read {
        from,
        account: newest.account_id,
        day,
        quote: what_it_asks(&whole, &named),
        by,
        by_says,
        about,
        asked: words::asks(&whole),
        copied,
        whole,
    })
}

/// Whether the day `named` gives is a last one: "by Friday", "the form is due the
/// 30th".
fn gives_the_last_day(named: &times::Named) -> bool {
    if named.limit {
        return true;
    }
    let sentence = named.sentence.to_lowercase();
    // "She locks the rota on Wednesday, so tell me before then."
    if ["before then", "by then"].iter().any(|then| sentence.contains(then)) {
        return true;
    }
    let said = named.words.to_lowercase();
    let before = match sentence.find(&said) {
        Some(at) => sentence[..at].split_whitespace().rev().take(5).collect::<Vec<_>>(),
        None => return words::is_deadline(&sentence),
    };
    let before: Vec<&str> = before.into_iter().rev().collect();
    words::is_deadline(&before.join(" "))
        || said.starts_with("by ")
        || said.starts_with("before ")
        || words::is_deadline(&said)
}

/// The sentences of `whole` that hold what is asked, and by when, in their order.
fn what_it_asks(whole: &str, named: &[times::Named]) -> String {
    let sentences = sentences(whole);
    let weight = |s: &str| {
        let mut n = 0;
        if s.contains('?') {
            n += 4;
        }
        if words::asks(s) {
            n += 3;
        }
        if named.iter().any(|named| named.sentence.contains(s.trim()) || s.contains(&named.words)) {
            n += 2;
        }
        if !times::figures(s).is_empty() {
            n += 1;
        }
        if words::is_weighty(s) {
            n += 1;
        }
        n
    };
    let mut ranked: Vec<(usize, i32)> =
        sentences.iter().enumerate().map(|(i, s)| (i, weight(s))).collect();
    ranked.sort_by_key(|(i, n)| (std::cmp::Reverse(*n), *i));
    let mut taken = Vec::new();
    let mut chars = 0;
    for (i, n) in ranked {
        let long = sentences[i].chars().count();
        if (n == 0 && !taken.is_empty()) || taken.len() == 4 {
            break;
        }
        if chars + long > QUOTE_CHARS && !taken.is_empty() {
            continue;
        }
        chars += long;
        taken.push(i);
    }
    taken.sort_unstable();
    let quote = taken.iter().map(|&i| sentences[i].as_str()).collect::<Vec<_>>().join(" ");
    one_line_ellipsized(&jatayu_core::hidden::strip_hidden(&quote), QUOTE_CHARS)
}

/// `text` in sentences, without the greeting and the goodbye, which say nothing.
fn sentences(text: &str) -> Vec<String> {
    let mut out = super::check::sentences(text);
    out.retain(|s| s.split_whitespace().count() > 2 || s.contains('?'));
    out
}

/// How much of a later message is told.
const LATER_CHARS: usize = 120;

/// One sent or received message, as far as finding a later word needs.
#[cfg_attr(test, derive(Clone))]
struct Word {
    at: Timestamp,
    from: String,
    to: Vec<String>,
    thread: ThreadId,
    subject: String,
    /// How it begins.
    begins: String,
}

impl Word {
    /// Whether it is about what `with` was asked, or asked: it shares two of the words
    /// that say what that is, or one and reads as an answer ("yes, both nights"). A mail
    /// about lunch settles no contract.
    fn is_about(&self, subject: &str, quote: &str, with: &str) -> bool {
        let names: HashSet<String> = stems(with).into_iter().collect();
        let asked: HashSet<String> = stems(&format!("{subject} {quote}")).into_iter().collect();
        let said = stems(&format!("{} {}", self.subject, self.begins));
        let shared = said.iter().filter(|w| asked.contains(*w) && !names.contains(*w)).count();
        shared >= 2 || shared == 1 && words::answers_something(&self.begins)
    }
}

/// The last thing written since `thread` began waiting, in another conversation, the
/// way that could have closed it: from `other` to the person when they are the one
/// waiting, and from the person to them when a reply is owed. A question is often
/// answered under a new subject.
fn later_word<'a>(
    recent: &'a [Word],
    thread: &BriefThread,
    quote: &str,
    other: &String,
    own: &HashSet<String>,
) -> Option<&'a Word> {
    let since = recent.iter().filter(|w| w.thread != thread.thread_id && w.at > thread.since);
    let the_other_way = |w: &&Word| match thread.waiting {
        MailWaiting::OnThem => w.from == *other && w.to.iter().any(|a| own.contains(a)),
        MailWaiting::OnYou | MailWaiting::Unread => own.contains(&w.from) && w.to.contains(other),
    };
    // One that is about it before a later one that is not.
    since
        .filter(the_other_way)
        .max_by_key(|w| (w.is_about(&thread.subject, quote, &thread.with), w.at))
}

/// The messages in the Inbox and Sent of `accounts` since `since`.
fn words_since(vault: &Vault, accounts: &[AccountId], since: Timestamp) -> Vec<Word> {
    let mut out = Vec::new();
    let lower = |a: &str| a.trim().to_ascii_lowercase();
    for &account in accounts {
        let inbox = vault.mail_inbox(account).ok().flatten();
        let sent = vault
            .mailboxes(account)
            .unwrap_or_default()
            .into_iter()
            .find(|m| m.role == MailboxRole::Sent)
            .map(|m| m.id);
        let mut seen: HashSet<ThreadId> = HashSet::new();
        for mailbox in [inbox, sent].into_iter().flatten() {
            let Ok(page) = vault.list_threads(mailbox, &ThreadFilter::default(), None, 100) else {
                continue;
            };
            for thread in page.threads.iter().filter(|t| t.last_date > since) {
                if seen.len() >= LATER_THREADS || !seen.insert(thread.id) {
                    continue;
                }
                let Ok((_, messages)) = vault.thread(thread.id) else { continue };
                out.extend(messages.into_iter().filter(|m| !m.flags.draft && m.date > since).map(
                    |m| Word {
                        at: m.date,
                        from: lower(&m.from.email),
                        to: m.to.iter().chain(&m.cc).map(|a| lower(&a.email)).collect(),
                        thread: m.thread_id,
                        subject: subject_of(&m.subject),
                        begins: jatayu_core::hidden::strip_hidden(&m.snippet).into_owned(),
                    },
                ));
            }
        }
    }
    out
}

/// A message's own words, from its body where it has been fetched, and its
/// list preview where it has not.
fn whole_words(vault: &Vault, message: MailMessageId, snippet: &str) -> String {
    vault
        .body(message)
        .ok()
        .map(|body| {
            let cut: Vec<(u32, u32)> =
                body.quoted_ranges.iter().copied().chain(body.signature_range).collect();
            own_words(&body.text, &cut)
        })
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| snippet.to_string())
}

/// `text` without the byte ranges in `cut` or the mail quoted under it: a
/// reply's question is its own, not the one it answers.
fn own_words(text: &str, cut: &[(u32, u32)]) -> String {
    let kept: String = text
        .char_indices()
        .filter(|(i, _)| !cut.iter().any(|&(a, b)| *i >= a as usize && *i < b as usize))
        .map(|(_, c)| c)
        .collect();
    kept.lines()
        .take_while(|l| {
            let l = l.trim();
            !(l.starts_with("-----Original") || (l.starts_with("On ") && l.ends_with("wrote:")))
        })
        .filter(|l| !l.trim_start().starts_with('>'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Unread Priority and Important mail that is not already waiting on anybody, the
/// newest first.
fn unread(vault: &Vault, accounts: &[AccountId], listed: &[BriefThread]) -> Vec<BriefThread> {
    let already: HashSet<ThreadId> = listed.iter().map(|t| t.thread_id).collect();
    let mut out = Vec::new();
    for &account in accounts {
        for category in
            [jatayu_core::mail::Category::Priority, jatayu_core::mail::Category::Important]
        {
            let Ok(page) = vault.threads_in_category(account, category, None, 50) else { continue };
            out.extend(
                page.threads
                    .iter()
                    .filter(|t| t.unread_count > 0 && !already.contains(&t.id))
                    .map(super::build::unread_thread),
            );
        }
    }
    out.sort_by_key(|t| std::cmp::Reverse(t.since));
    out.truncate(NEWS);
    out
}

// ---- tasks ------------------------------------------------------------------

/// The most tasks read for one of the questions below.
const TASKS_READ: u32 = 500;

/// Their open tasks that are due up to the horizon or late, and the pressing ones
/// with no day.
pub(super) fn from_tasks(life: &Life) -> Vec<Found> {
    let oldest = life.today.checked_sub(Span::new().days(LATE_DAYS)).unwrap_or(life.today);
    let a_week = life.ahead.checked_add(Span::new().days(7)).unwrap_or(life.ahead);
    // Asked for by what puts a task on the list, so that a long list of others does not
    // crowd out the one that is due.
    let asked = |query: TaskQuery| {
        let statuses = TaskStatus::ALL.into_iter().filter(|s| s.is_open()).collect();
        let query = TaskQuery { statuses, limit: Some(TASKS_READ), ..query };
        life.vault.tasks(&query).unwrap_or_default()
    };
    let mut tasks = asked(TaskQuery {
        due_from: Some(oldest),
        due_to: Some(a_week.max(life.horizon)),
        sort: TaskSort::DueAsc,
        ..Default::default()
    });
    tasks.extend(asked(TaskQuery {
        has_due: Some(false),
        priority_at_least: Some(Priority::Urgent),
        ..Default::default()
    }));
    let planned: HashSet<_> = life
        .vault
        .blocks(&BlockQuery {
            from: Some(life.today),
            to: Some(life.horizon),
            ..Default::default()
        })
        .unwrap_or_default()
        .iter()
        .filter_map(|b| b.subject.task_id())
        .collect();
    tasks
        .iter()
        .filter(|t| t.assignee == Assignee::Owner && !t.is_session())
        .filter(|t| match t.due_date {
            // One they marked as pressing by its day is seen a week off.
            Some(due) if t.time_sensitive => due >= oldest && due <= a_week,
            Some(due) => due >= oldest && due <= life.horizon,
            None => t.priority >= Priority::Urgent,
        })
        .map(|t| one_task(life, t, planned.contains(&t.id)))
        .collect()
}

pub(super) fn one_task(life: &Life, t: &Task, planned: bool) -> Found {
    let title = one_line_ellipsized(&jatayu_core::hidden::strip_hidden(&t.title), 120);
    let notes = one_line_ellipsized(&jatayu_core::hidden::strip_hidden(&t.notes), NOTE_CHARS);
    let (purpose, work) = life.part_of(t);
    let mut entry = BriefEntry::new(EntryKind::Task, format!("task:{}", t.id), title.clone());
    entry.task_id = Some(t.id);
    entry.by = t.due_date;
    entry.by_time = t.due_time;
    entry.thread_id = t.source.as_ref().and_then(TaskSource::thread_id);
    entry.facts.push(format!("On their own list: {title}"));
    if let Some(due) = t.due_date {
        let by = by_words(due, t.due_time, life.vault.hour24());
        entry.facts.push(if due < life.today {
            format!("It was due {by}, and is still open.")
        } else {
            format!("Due {by}.")
        });
    }
    if !notes.is_empty() {
        entry.facts.push(format!("Their note on it: {notes}"));
    }
    if !purpose.is_empty() {
        entry.facts.push(format!("Part of: {purpose}"));
    }
    if let Some(minutes) = t.estimate_minutes.filter(|m| *m >= PLAN_WORTHY_MINUTES)
        && !planned
    {
        entry.facts.push(format!("It takes about {minutes} minutes, and no time is set aside."));
    }
    // Who it is for, by a name on a card that stands in its title: the first, or the
    // last after a "Ms".
    let in_title = |name: &str| {
        name.chars().count() >= 3
            && title.split(|c: char| !c.is_alphanumeric()).any(|word| word == name)
    };
    let named = life
        .cards
        .iter()
        .find(|c| in_title(c.title.split_whitespace().next().unwrap_or_default()))
        .or_else(|| {
            let last = |c: &&Item| c.title.split_whitespace().skip(1).last().is_some_and(in_title);
            life.cards.iter().find(last)
        });
    if let Some(card) = named {
        entry.who = card.title.clone();
    }
    if t.tags.iter().any(|tag| tag.trim().to_lowercase().starts_with("waiting")) {
        // "Terrence: the lane numbers" is not theirs to send.
        let who = named.map(|c| c.title.as_str()).unwrap_or("somebody else");
        entry.facts.insert(1, format!("They wait for it: it is {who} who has to do it."));
        entry.title = format!("Waiting for {title}");
        entry.waits = true;
    }
    // "Ben: section II", with "Asked Thursday" noted on it, is Ben's to do.
    let is_named = |c: &Item| {
        let first = c.title.split_whitespace().next().unwrap_or_default();
        title.split(':').next().is_some_and(|before| before == first || before == c.title)
    };
    entry.waits |= words::is_a_chase(&title, &entry.who)
        || title.contains(':') && named.is_some_and(is_named) && words::was_asked_for(&notes);
    let text = format!("{title} {notes}");
    Found {
        work: work.or(words::is_life(&title).then_some(false)),
        close: named.is_some_and(|c| life.is_close(&c.title, Some(c))),
        weighty: words::is_weighty(&text),
        firm: t.time_sensitive || t.source.is_some(),
        urgent: t.priority >= Priority::High,
        asked: false,
        optional: false,
        about: None,
        since: None,
        words: stems(&text).into_iter().collect(),
        entry,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::at;
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_later_word_is_one_going_the_other_way_in_another_thread() {
        let waiting = BriefThread {
            thread_id: ThreadId::new(),
            subject: "The room".into(),
            with: "Sam".into(),
            waiting: MailWaiting::OnThem,
            since: at(date(2026, 11, 13), 9, 0),
        };
        let word = |from: &str, to: &str, thread, day| Word {
            at: at(date(2026, 11, day), 9, 0),
            from: from.into(),
            to: vec![to.into()],
            thread,
            subject: "The room for Friday".into(),
            begins: "The big room is booked for us".into(),
        };
        let own: HashSet<String> = ["me@x.example".to_string()].into();
        let other = "sam@x.example".to_string();
        let since = |word: Word| later_word(&[word], &waiting, "", &other, &own).is_some();
        assert!(!since(word("sam@x.example", "me@x.example", waiting.thread_id, 14)));
        assert!(!since(word("sam@x.example", "me@x.example", ThreadId::new(), 12)));
        assert!(!since(word("me@x.example", "sam@x.example", ThreadId::new(), 14)));
        let answer = word("sam@x.example", "me@x.example", ThreadId::new(), 14);
        assert!(answer.is_about("The room", "Is the room booked for Friday?", "Sam"));
        assert!(!answer.is_about("The lease", "Could you send the signed lease?", "Sam"));
        let yes = Word { begins: "Yes! I'm at yours both nights".into(), ..answer.clone() };
        assert!(yes.is_about("The 23rd??", "Can the kids be with you those two nights?", "Sam"));
        assert!(!yes.is_about("The lease", "Could you send the signed lease?", "Sam"));
        assert!(since(answer));
    }

    #[test]
    fn a_message_is_quoted_without_what_it_quotes() {
        let text = "Yes, Friday works.\n> Does Friday work?\nOn Thu, Sam wrote:\nold words";
        assert_eq!(own_words(text, &[]), "Yes, Friday works.");
        assert_eq!(own_words("Hello -- sig", &[(6, 12)]), "Hello ");
    }

    #[test]
    fn what_is_quoted_is_what_is_asked_and_by_when() {
        let text = "Hi Sam,\nHope the week is good. We had a lovely time at the lake.\n\
                    Could you send me the signed lease by Wednesday at noon? The rent goes up to \
                    $1,450. Thanks so much for everything.\nPeg";
        let named = times::named(text, date(2026, 11, 13));
        let quote = what_it_asks(text, &named);
        assert!(quote.contains("signed lease by Wednesday at noon?"), "{quote}");
        assert!(quote.contains("$1,450"), "{quote}");
        assert!(!quote.contains("lovely time"), "{quote}");
    }
}
