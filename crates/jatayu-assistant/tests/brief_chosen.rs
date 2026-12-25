//! What a brief is about, chosen from a real vault: what needs somebody and what can
//! wait, the kind of day, what is coming, whom to call, and what a tap changes.

use jatayu_assistant::brief::{Asked, DigestMarkdown, Extras, digest, finish, parse};
use jatayu_core::account::{Account, Provider};
use jatayu_core::brief::{
    Brief, BriefDigest, BriefEntry, BriefKind, BriefSpec, BriefTap, BriefThread, DayKind,
    EntryKind, HouseRules, MailWaiting,
};
use jatayu_core::calendar::{Calendar, CalendarProvider};
use jatayu_core::id::{MailMessageId, PackId, ThreadId};
use jatayu_core::library::{CONTACT_SLUG, Item, LogEntry, LogEvent};
use jatayu_core::mail::{
    Address, Category, CategorySource, ContactBook, Mailbox, MailboxRole, Message, MessageFlags,
};
use jatayu_core::note::Note;
use jatayu_core::packstore::PackRef;
use jatayu_core::purpose::Purpose;
use jatayu_core::richtext::RichDoc;
use jatayu_core::routine::{Outcome, RoutineRun, Weekday};
use jatayu_core::store::mail::IngestMessage;
use jatayu_core::task::{BlockSubject, Priority, Task, TaskStatus, TimeBlock};
use jatayu_core::{Area, Vault, VaultConfig};
use jiff::civil::{Date, date};

struct Home {
    vault: Vault,
    _dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let vault =
            jatayu_vault::create(dir.path(), VaultConfig { password: None, ..Default::default() })
                .unwrap();
        let mut settings = vault.agent_settings().unwrap();
        settings.timezone = Some("UTC".into());
        vault.save_agent_settings(&settings).unwrap();
        vault.seed_library().unwrap();
        Home { vault, _dir: dir }
    }

    fn brief(&self, kind: BriefKind, day: Date, hour: i8) -> BriefDigest {
        let now = day.at(hour, 0, 0, 0).in_tz("UTC").unwrap();
        digest(&self.vault, &BriefSpec::new(kind), &now, Extras::default()).unwrap()
    }

    fn task(&self, title: &str, due: Date) -> Task {
        let mut task = Task::new(title);
        task.due_date = Some(due);
        self.vault.save_task(&task).unwrap();
        task
    }

    fn done(&self, title: &str, day: Date) {
        let mut task = Task::new(title);
        task.status = TaskStatus::Done;
        task.completed_at = Some(day.at(12, 0, 0, 0).in_tz("UTC").unwrap().timestamp());
        self.vault.save_task(&task).unwrap();
    }

    fn person(&self, name: &str, facts: &[(&str, &str)], caught_up: Option<Date>) -> Item {
        let shelf =
            self.vault.kinds().unwrap().into_iter().find(|k| k.slug == CONTACT_SLUG).unwrap();
        let mut card = Item::new(shelf.id, name);
        for (key, value) in facts {
            card.facts.insert((*key).into(), (*value).into());
        }
        card.created_at = "2025-01-01T00:00:00Z".parse().unwrap();
        self.vault.save_item(&card).unwrap();
        if let Some(day) = caught_up {
            self.vault.save_log(&LogEntry::new(card.id, LogEvent::Contact, day, "UTC")).unwrap();
        }
        card
    }

    /// Events on a calendar they subscribe to: title, start and end, as iCalendar has them.
    fn feed(&self, name: &str, events: &[(&str, &str, &str)]) {
        self.on(Calendar::subscribed(name, "webcal://example.com/feed.ics"), events);
    }

    /// Events on `calendar`, whoever keeps it.
    fn on(&self, calendar: Calendar, events: &[(&str, &str, &str)]) {
        self.vault.save_calendar(&calendar).unwrap();
        let mut feed = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
        for (n, (title, start, end)) in events.iter().enumerate() {
            let day = if start.contains('T') { "" } else { ";VALUE=DATE" };
            feed.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{n}@example.com\r\nSUMMARY:{title}\r\n\
                 DTSTART{day}:{start}\r\nDTEND{day}:{end}\r\nEND:VEVENT\r\n"
            ));
        }
        feed.push_str("END:VCALENDAR\r\n");
        let window = (date(2026, 1, 1), date(2027, 12, 31));
        self.vault.sync_calendar_from_ics(calendar.id, &feed, window, "UTC").unwrap();
    }

    /// An account of theirs, with an Inbox.
    fn account(&self, address: &str) -> Mailbox {
        let mut account = Account::new(Provider::Custom, address);
        account.services.mail = true;
        self.vault.save_account(&account).unwrap();
        let inbox = Mailbox::new(account.id, MailboxRole::Inbox.as_str(), MailboxRole::Inbox);
        self.vault.save_mailbox(&inbox).unwrap();
        inbox
    }

    /// Something sent to many, read already.
    fn notice(&self, inbox: &Mailbox, from: &str, subject: &str, text: &str, day: Date) {
        let from = Address::new("Room 12 News", from);
        let me = Address::bare("me@example.com");
        self.mail(inbox, from, (vec![me], Vec::new()), (subject, text), day);
    }

    /// A message in a conversation of its own, sent to the first of `to` and copied to
    /// the second, as one that waits for them.
    fn mail(
        &self,
        inbox: &Mailbox,
        from: Address,
        to: (Vec<Address>, Vec<Address>),
        words: (&str, &str),
        day: Date,
    ) -> BriefThread {
        self.letter(inbox, from, to, words, day, false)
    }

    /// `mail`, or one that is `new`: important, and not read yet.
    fn letter(
        &self,
        inbox: &Mailbox,
        from: Address,
        to: (Vec<Address>, Vec<Address>),
        (subject, text): (&str, &str),
        day: Date,
        new: bool,
    ) -> BriefThread {
        let account = inbox.account_id;
        let with = from.name.clone();
        let since = day.at(9, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
        let id = MailMessageId::new();
        let header = format!("<{id}@example.com>");
        let message = Message {
            id,
            account_id: account,
            thread_id: ThreadId::new(),
            message_id_header: header.clone(),
            date: since,
            from,
            to: to.0,
            cc: to.1,
            bcc: Vec::new(),
            reply_to: Vec::new(),
            subject: subject.into(),
            snippet: text.into(),
            flags: MessageFlags { seen: !new, ..Default::default() },
            labels: Vec::new(),
            has_attachments: false,
            size: 128,
            category: Some(if new { Category::Important } else { Category::Notification }),
            category_source: CategorySource::Rules,
            pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
            gmail: None,
            invite: None,
            unsubscribe: None,
            authenticated: None,
        };
        let one = IngestMessage { message, mailbox: inbox.id, uid: 1 };
        self.vault.ingest_mail(account, vec![one]).unwrap();
        let kept = self.vault.message_by_message_id_header(account, &header).unwrap().unwrap();
        let thread_id = kept.thread_id;
        BriefThread { thread_id, subject: subject.into(), with, waiting: MailWaiting::OnYou, since }
    }

    fn rules(&self, change: impl FnOnce(&mut HouseRules)) {
        let mut rules = self.vault.brief_book().unwrap().rules;
        change(&mut rules);
        self.vault.save_house_rules(rules).unwrap();
    }

    /// Keep `d` as a brief that was made, as a run does.
    fn made(&self, d: &BriefDigest) {
        let routine = self.vault.set_brief(d.kind, true).unwrap();
        let mut run = RoutineRun::new(&routine, None);
        run.started_at = d.made_at.unwrap();
        run.outcome = Outcome::Done;
        run.brief = Some(Box::new(Brief {
            kind: d.kind,
            day: d.day.unwrap(),
            headline: "It was made.".into(),
            parts: Vec::new(),
            spoken: String::new(),
            script: None,
            audio: None,
            digest: d.clone(),
        }));
        self.vault.save_run(&run).unwrap();
    }
}

fn titles(entries: &[BriefEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.title.as_str()).collect()
}

fn says(entries: &[BriefEntry], what: &str) -> bool {
    entries.iter().any(|e| e.title.contains(what))
}

/// Friday 13 November 2026.
const FRIDAY: Date = date(2026, 11, 13);

#[test]
fn work_that_can_wait_has_no_place_on_a_weekend() {
    let home = Home::new();
    home.task("Send the client the quarterly report", date(2026, 11, 19));
    home.task("Pick up the birthday cake", date(2026, 11, 14));
    let d = home.brief(BriefKind::Evening, FRIDAY, 18);
    assert_eq!(d.day_kind, DayKind::Off);
    assert_eq!(d.off_until, Some(date(2026, 11, 15)));
    assert!(says(&d.needs, "birthday cake"), "{:?}", titles(&d.needs));
    assert!(!says(&d.needs, "quarterly report"), "{:?}", titles(&d.needs));
    // On the Thursday it is due it needs them.
    let d = home.brief(BriefKind::Morning, date(2026, 11, 19), 7);
    assert_eq!(d.day_kind, DayKind::Working);
    assert!(says(&d.needs, "quarterly report"), "{:?}", titles(&d.needs));
}

#[test]
fn days_off_are_the_ones_they_say_and_a_festival_they_keep_is_one() {
    let home = Home::new();
    home.rules(|r| r.days_off = vec![Weekday::Mon]);
    assert_eq!(home.brief(BriefKind::Morning, date(2026, 11, 14), 7).day_kind, DayKind::Working);
    assert_eq!(home.brief(BriefKind::Morning, date(2026, 11, 16), 7).day_kind, DayKind::Off);
    home.feed("Holidays in Sweden", &[("Lucia", "20261213", "20261214")]);
    let lucia = date(2026, 12, 13);
    assert_eq!(home.brief(BriefKind::Morning, lucia, 7).day_kind, DayKind::Working);
    home.rules(|r| r.festivals = vec!["Lucia".into()]);
    assert_eq!(home.brief(BriefKind::Morning, lucia, 7).day_kind, DayKind::Off);
}

#[test]
fn a_quiet_day_has_what_must_be_done_and_no_suggestions() {
    let home = Home::new();
    let today = date(2026, 11, 18);
    home.task("Take the insulin to school", today);
    home.task("Order printer paper", date(2026, 11, 20));
    home.person("Amma Raman", &[("relationship", "Mother"), ("birthday", "1956-12-01")], None);
    assert!(!home.brief(BriefKind::Morning, today, 7).worth.is_empty());
    home.vault.tap_brief(BriefTap::Quiet { day: today, on: true }, today).unwrap();
    let d = home.brief(BriefKind::Morning, today, 7);
    assert_eq!(d.day_kind, DayKind::Quiet);
    assert_eq!(titles(&d.needs), ["Take the insulin to school"]);
    assert!(d.worth.is_empty() && d.extras.is_empty());
}

#[test]
fn a_birthday_is_raised_in_time_twice_at_most_and_not_once_it_is_in_hand() {
    let home = Home::new();
    home.person("Amma Raman", &[("relationship", "Mother"), ("birthday", "1956-12-05")], None);
    let on = |day| home.brief(BriefKind::Morning, day, 7);
    let birthday = |d: &BriefDigest| {
        d.worth.iter().find(|e| e.kind == EntryKind::Occasion).map(|e| e.key.clone())
    };
    assert_eq!(birthday(&on(date(2026, 11, 4))), None, "a month before is too soon");
    let first = on(date(2026, 11, 18));
    let key = birthday(&first).expect("in time to post something");
    assert!(first.worth[0].title.contains("Amma Raman\u{2019}s birthday"));
    home.made(&first);
    assert_eq!(birthday(&on(date(2026, 11, 19))), None, "it was said yesterday");
    let again = on(date(2026, 11, 24));
    assert!(birthday(&again).is_some());
    home.made(&again);
    assert_eq!(birthday(&on(date(2026, 11, 30))), None, "twice is enough");
    assert!(birthday(&on(date(2026, 12, 4))).is_some(), "but the day before it is said");
    // Somebody who says it is in hand is believed, and may change their mind.
    let tap = |on| BriefTap::InHand { key: key.clone(), on };
    home.vault.tap_brief(tap(true), date(2026, 11, 24)).unwrap();
    assert_eq!(birthday(&on(date(2026, 12, 4))), None);
    home.vault.tap_brief(tap(false), date(2026, 11, 24)).unwrap();
    assert!(birthday(&on(date(2026, 12, 4))).is_some());
}

#[test]
fn what_is_done_on_their_own_list_is_not_asked_after() {
    let home = Home::new();
    home.person("Amma Raman", &[("relationship", "Mother"), ("birthday", "1956-12-05")], None);
    home.done("Order the birthday present for Amma", date(2026, 11, 10));
    let d = home.brief(BriefKind::Morning, date(2026, 11, 18), 7);
    assert!(!says(&d.worth, "birthday"), "{:?}", titles(&d.worth));
}

#[test]
fn what_is_done_for_somebody_else_leaves_a_birthday_to_be_asked_after() {
    let home = Home::new();
    home.person("Amma Raman", &[("relationship", "Mother"), ("birthday", "1956-12-05")], None);
    home.done("Order the birthday present for Priya Raman", date(2026, 11, 10));
    let d = home.brief(BriefKind::Morning, date(2026, 11, 18), 7);
    assert!(says(&d.worth, "Amma Raman"), "{:?}", titles(&d.worth));
}

#[test]
fn a_party_on_their_calendar_is_raised_while_something_for_it_is_open() {
    let home = Home::new();
    home.feed("Work", &[("Dev's birthday party", "20261128T150000Z", "20261128T170000Z")]);
    let party = || says(&home.brief(BriefKind::Morning, date(2026, 11, 18), 7).worth, "Dev");
    assert!(!party(), "it is on their calendar, and nothing is left to do");
    home.task("Buy a present for Dev's birthday", date(2026, 11, 27));
    assert!(party());
}

#[test]
fn somebody_to_call_comes_with_a_time_and_never_with_how_long_it_has_been() {
    let home = Home::new();
    let joanna = home.person("Joanna Reyes", &[("circle", "Close")], Some(date(2026, 9, 1)));
    home.person("Owen Price", &[], Some(date(2026, 1, 1)));
    let d = home.brief(BriefKind::Evening, FRIDAY, 18);
    let call = d.worth.iter().find(|e| e.kind == EntryKind::Person).expect("somebody to call");
    assert_eq!(call.who, "Joanna Reyes", "and not somebody who is on no list of theirs");
    assert!(call.facts.iter().any(|f| f.starts_with("When: Saturday")), "{:?}", call.facts);
    let said = call.facts.join(" ").to_lowercase();
    assert!(!said.contains("days") && !said.contains("september"), "{said}");

    let never = BriefTap::NotThem { item_id: joanna.id, on: true };
    home.vault.tap_brief(never, FRIDAY).unwrap();
    let d = home.brief(BriefKind::Evening, FRIDAY, 18);
    assert!(d.worth.iter().all(|e| e.kind != EntryKind::Person));
}

#[test]
fn an_evening_they_keep_is_not_offered() {
    let home = Home::new();
    home.person("Joanna Reyes", &[("circle", "Close")], Some(date(2026, 9, 1)));
    let tuesday = date(2026, 11, 17);
    let call = |d: &BriefDigest| d.worth.iter().any(|e| e.kind == EntryKind::Person);
    assert!(call(&home.brief(BriefKind::Morning, tuesday, 7)));
    home.rules(|r| r.evenings = vec![Weekday::Tue]);
    assert!(!call(&home.brief(BriefKind::Morning, tuesday, 7)));
}

#[test]
fn a_time_they_wrote_down_for_themselves_is_said_with_when_to_leave() {
    let home = Home::new();
    let mut note = Note::new("This week");
    note.body = RichDoc::from_plain_text("Wednesday: leave by 11:20 for the dentist.");
    note.updated_at = "2026-11-16T18:00:00Z".parse().unwrap();
    note.created_at = note.updated_at;
    home.vault.save_note(&note, None).unwrap();
    let d = home.brief(BriefKind::Morning, date(2026, 11, 18), 7);
    let must: Vec<&str> = d.shape.iter().filter(|s| s.must).map(|s| s.plain.as_str()).collect();
    assert!(must.iter().any(|p| p.starts_with("Leave by 11:20")), "{must:?} of {:?}", d.shape);
}

#[test]
fn a_weekday_in_an_old_note_is_not_this_week_s_because_the_note_was_opened_again() {
    let home = Home::new();
    let mut note = Note::new("Errands");
    note.body = RichDoc::from_plain_text(
        "Wednesday: leave by 11:20 for the dentist.\nNovember 18 at 4:00 pm: the vet.",
    );
    note.created_at = "2026-10-26T18:00:00Z".parse().unwrap();
    note.updated_at = "2026-11-16T18:00:00Z".parse().unwrap();
    home.vault.save_note(&note, None).unwrap();
    let d = home.brief(BriefKind::Morning, date(2026, 11, 18), 7);
    let said: Vec<&str> = d.shape.iter().map(|s| s.plain.as_str()).collect();
    assert!(said.iter().any(|s| s.contains("the vet")), "{said:?}");
    assert!(!said.iter().any(|s| s.contains("11:20")), "{said:?}");
}

#[test]
fn the_same_matter_is_said_once() {
    let home = Home::new();
    let due = date(2026, 11, 17);
    home.task("Review the Joliet handheld quote from Hollis", due);
    home.task("Answer Hollis on the Joliet handheld quote", due);
    home.task("Renew the passport", due);
    let d = home.brief(BriefKind::Morning, due, 7);
    assert_eq!(d.needs.len(), 2, "{:?}", titles(&d.needs));
    assert_eq!(d.left_out, 0);
}

#[test]
fn what_comes_after_the_first_few_is_named_and_the_rest_is_counted() {
    let home = Home::new();
    let due = date(2026, 11, 17);
    let list = [
        "Sweep the chimney",
        "Mend the fence",
        "Water the ferns",
        "Oil the hinges",
        "Paint the shed",
        "Stack the firewood",
        "Wind the clocks",
        "Polish the brass",
        "Beat the carpets",
        "Clear the gutters",
        "Sharpen the knives",
    ];
    for title in list {
        home.task(title, due);
    }
    let mut d = home.brief(BriefKind::Morning, due, 7);
    assert_eq!((d.needs.len(), d.next.len(), d.left_out), (5, 4, 2), "{:?}", titles(&d.next));
    // The model has all of it in front of it, and what it picks comes first, in its order.
    let (last, sixth) = (d.more.last().unwrap().clone(), d.next[0].clone());
    assert!(d.to_markdown().contains(&format!("[{}] {}", last.id, last.title)));
    let picks: Vec<String> = [&last, &d.needs[0], &d.needs[1], &d.needs[2], &d.needs[3], &sixth]
        .iter()
        .map(|e| format!("- [{}] {}", e.id, e.title))
        .collect();
    let answer = format!("# Five for today\n\n{}\n", picks.join("\n"));
    let first = d.needs[0].title.clone();
    let said = finish(&mut d, parse(&answer), Asked::default()).parts[0].body.clone();
    assert_eq!((&d.needs[0].title, &d.needs[1].title), (&last.title, &first));
    let after = said.lines().find(|l| l.starts_with("After those: ")).expect("what comes after");
    assert!(after.starts_with(&format!("After those: {}; ", sixth.title)), "{after}");
    assert!(after.ends_with('.') && d.more.is_empty() && d.next.len() == 4, "{after}");
    assert!(said.ends_with("2 more were left out of this brief."), "{said}");
    let quiet = BriefTap::Quiet { day: due, on: true };
    home.vault.tap_brief(quiet, due).unwrap();
    assert!(home.brief(BriefKind::Morning, due, 7).next.is_empty());
}

#[test]
fn what_somebody_waits_for_comes_before_a_small_thing_of_the_same_day() {
    let home = Home::new();
    let due = date(2026, 11, 17);
    home.task("Hangboard, three sets", due);
    home.task("Send the visa application", date(2026, 11, 19));
    let d = home.brief(BriefKind::Morning, due, 7);
    assert_eq!(titles(&d.needs), ["Send the visa application", "Hangboard, three sets"]);
}

#[test]
fn a_day_off_begins_with_their_own_and_work_is_known_by_where_they_work() {
    let home = Home::new();
    home.account("me@casacosta.example");
    let area = Area::new("Casa Costa");
    home.vault.save_area(&area).unwrap();
    let monday = date(2026, 11, 16);
    for title in ["Fix the oven timer", "Count the glasses", "Call the fishmonger"] {
        let mut task = Task::new(title);
        task.due_date = Some(monday);
        task.priority = Priority::High;
        task.purpose = Some(Purpose::Area { id: area.id });
        home.vault.save_task(&task).unwrap();
    }
    home.task("Read the essay with Bia, for her birthday", monday);
    let d = home.brief(BriefKind::Evening, FRIDAY, 18);
    assert!(d.needs[0].title.starts_with("Read the essay"), "{:?}", titles(&d.needs));
    assert!(d.needs.len() <= 3 && d.next.is_empty(), "{:?}", titles(&d.needs));
}

#[test]
fn a_last_day_in_a_notice_sent_to_many_is_on_the_list() {
    let home = Home::new();
    let inbox = home.account("me@example.com");
    let extras = || Extras { mail_accounts: vec![inbox.account_id], ..Default::default() };
    let monday = date(2026, 11, 16);
    let now = monday.at(7, 0, 0, 0).in_tz("UTC").unwrap();
    let spec = BriefSpec::new(BriefKind::Morning);
    let slip = "Arrays are done. Signed permission slips and $12 are due Wednesday, November 18.";
    home.notice(&inbox, "room12@classnest.example", "Room 12: November 16", slip, FRIDAY);
    let d = digest(&home.vault, &spec, &now, extras()).unwrap();
    assert!(!says(&d.needs, "permission slips"), "a first letter with a last day is not believed");

    let older = "We loved the pumpkin patch.";
    home.notice(
        &inbox,
        "room12@classnest.example",
        "Room 12: November 2",
        older,
        date(2026, 11, 2),
    );
    let d = digest(&home.vault, &spec, &now, extras()).unwrap();
    let entry = d.needs.iter().find(|e| e.title.contains("permission slips")).expect("on the list");
    assert_eq!(entry.by, Some(date(2026, 11, 18)));
    assert!(entry.title.starts_with("Signed permission slips and $12"), "{}", entry.title);
}

#[test]
fn a_shift_through_the_night_is_told_once_and_what_is_over_is_not() {
    let home = Home::new();
    home.feed(
        "Work",
        &[
            ("Night shift", "20261116T190000Z", "20261117T073000Z"),
            ("Dentist", "20261117T090000Z", "20261117T100000Z"),
            ("Pick up Zuri", "20261117T145000Z", "20261117T151500Z"),
        ],
    );
    let told = |d: &BriefDigest, what: &str| {
        d.shape
            .iter()
            .filter(|s| s.plain.contains(what))
            .map(|s| s.plain.clone())
            .collect::<Vec<_>>()
    };
    let tuesday = date(2026, 11, 17);
    let week = home.brief(BriefKind::Weekly, date(2026, 11, 15), 8);
    assert_eq!(told(&week, "Night shift").len(), 1, "{:?}", week.shape);
    let early = home.brief(BriefKind::Morning, tuesday, 5);
    assert!(told(&early, "Until 7:30 am, Night shift").len() == 1, "{:?}", early.shape);
    let late = home.brief(BriefKind::Morning, tuesday, 14);
    assert!(told(&late, "Night shift").is_empty() && told(&late, "Dentist").is_empty());
    assert_eq!(told(&late, "Pick up Zuri").len(), 1, "{:?}", late.shape);
}

#[test]
fn two_people_who_wrote_are_two_answers_and_what_was_only_copied_to_them_is_none() {
    let home = Home::new();
    let inbox = home.account("me@example.com");
    let me = || vec![Address::bare("me@example.com")];
    let day = date(2026, 11, 16);
    let from = |name: &str| Address::new(name, format!("{}@depot.example", name.to_lowercase()));
    let text = "Can you look at the retry branch, the lease queue and the claim test?";
    let follow_ups = vec![
        home.mail(&inbox, from("Devon"), (me(), Vec::new()), ("Retry branch", text), day),
        home.mail(&inbox, from("Bjarke"), (me(), Vec::new()), ("Lease queue", text), day),
        home.mail(
            &inbox,
            from("Beto"),
            (vec![from("Terrence")], me()),
            ("Saturday", "T, are we running on the 28th or not?"),
            day,
        ),
    ];
    home.task("Tell Devon yes", date(2026, 11, 17));
    let now = date(2026, 11, 17).at(7, 0, 0, 0).in_tz("UTC").unwrap();
    let extras = Extras { mail_accounts: vec![inbox.account_id], follow_ups, ..Default::default() };
    let d = digest(&home.vault, &BriefSpec::new(BriefKind::Morning), &now, extras).unwrap();
    assert!(says(&d.needs, "Devon") && says(&d.needs, "Answer Bjarke"), "{:?}", d.needs);
    let all: Vec<&BriefEntry> = d.needs.iter().chain(&d.next).collect();
    assert!(all.iter().all(|e| !e.title.starts_with("Answer Beto")), "{all:?}");
    let of_devon = all.iter().filter(|e| e.title.contains("Devon")).count();
    assert_eq!(of_devon, 1, "the task and the mail it answers are one thing: {all:?}");
}

#[test]
fn a_calendar_on_their_own_phone_is_theirs_and_one_the_phone_follows_is_not() {
    let day = date(2026, 11, 17);
    let kind = |from: &str| {
        let home = Home::new();
        let calendar =
            Calendar::on_device("Home", CalendarProvider::Apple, "this-phone", "EK-1", from);
        home.on(calendar, &[("Biopsy results", "20261117T150000Z", "20261117T160000Z")]);
        home.brief(BriefKind::Morning, day, 7).day_kind
    };
    assert_eq!(kind("iCloud"), DayKind::Quiet, "nobody else is on it, and it is still theirs");
    assert_eq!(kind("Subscribed Calendars"), DayKind::Working);
}

#[test]
fn a_time_that_is_asked_for_and_taken_is_said_to_be() {
    let home = Home::new();
    let inbox = home.account("me@example.com");
    let me = || (vec![Address::bare("me@example.com")], Vec::new());
    home.feed("Work", &[("Site visit", "20261119T120000Z", "20261119T160000Z")]);
    let renata = Address::new("Renata Voss", "renata@harrow.example");
    let ask = ("The partners", "Could you do Thursday at 2:00 pm? I need to know before then.");
    let ask = home.mail(&inbox, renata, me(), ask, date(2026, 11, 16));
    let sites = Address::new("Site Office", "office@water.example");
    let confirm = ("Your visit", "Please confirm your visit on Thursday at noon.");
    let confirm = home.mail(&inbox, sites, me(), confirm, date(2026, 11, 16));
    let extras = Extras {
        mail_accounts: vec![inbox.account_id],
        follow_ups: vec![ask, confirm],
        ..Default::default()
    };
    let now = date(2026, 11, 17).at(7, 0, 0, 0).in_tz("UTC").unwrap();
    let d = digest(&home.vault, &BriefSpec::new(BriefKind::Morning), &now, extras).unwrap();
    let clash = |who: &str| {
        let entry =
            d.needs.iter().find(|e| e.who == who).unwrap_or_else(|| panic!("{:?}", d.needs));
        entry.facts.iter().find(|f| f.starts_with("Clash: ")).cloned()
    };
    let said = clash("Renata Voss").expect("the time she asks for is taken");
    assert_eq!(said, "Clash: Thursday, November 19, 2:00 pm is taken: Site visit.");
    assert_eq!(clash("Site Office"), None, "their own visit is no clash");
}

#[test]
fn a_quiet_day_leaves_what_was_already_late_and_an_hour_set_aside_is_part_of_a_day() {
    let home = Home::new();
    let day = date(2026, 11, 17);
    home.task("Send the visa application", date(2026, 11, 16));
    home.task("Pick up the prescription", day);
    let at = |hour| day.at(hour, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
    let mut block = TimeBlock::new(BlockSubject::Adhoc, at(10), 60, "UTC");
    block.title = "Run by the lake".into();
    home.vault.save_block(&block).unwrap();
    let d = home.brief(BriefKind::Morning, day, 7);
    let run = |d: &BriefDigest| d.shape.iter().any(|s| s.plain.contains("set aside for Run by"));
    assert!(says(&d.needs, "visa") && run(&d), "{:?}", d.shape);
    home.vault.tap_brief(BriefTap::Quiet { day, on: true }, day).unwrap();
    let d = home.brief(BriefKind::Morning, day, 7);
    assert_eq!(titles(&d.needs), ["Pick up the prescription"]);
    assert!(!run(&d));
}

#[test]
fn a_stranger_who_asks_waits_for_nothing_and_somebody_they_write_to_does_unread_as_well() {
    let home = Home::new();
    let today = date(2026, 11, 17);
    let inbox = home.account("me@example.com");
    let me = || (vec![Address::bare("me@example.com")], Vec::new());
    let ask = "Could you tell me whether you would like to try it?";
    let pitch = home.mail(
        &inbox,
        Address::new("Rex Vane", "rex@pitches.example"),
        me(),
        ("Your roof, repaired", ask),
        date(2026, 11, 16),
    );
    home.letter(
        &inbox,
        Address::new("Stuart Bell", "stuart@friends.example"),
        me(),
        ("The spare drum", ask),
        date(2026, 11, 16),
        true,
    );
    let mut book = ContactBook { backfilled: true, ..Default::default() };
    book.record_sent_to("stuart@friends.example", "Stuart Bell");
    book.record_received_from("rex@pitches.example", "Rex Vane");
    home.vault.save_mail_contacts(&book).unwrap();
    let extras = Extras {
        mail_accounts: vec![inbox.account_id],
        follow_ups: vec![pitch],
        ..Default::default()
    };
    let now = today.at(7, 0, 0, 0).in_tz("UTC").unwrap();
    let d = digest(&home.vault, &BriefSpec::new(BriefKind::Morning), &now, extras).unwrap();
    assert_eq!(titles(&d.needs), ["Answer Stuart Bell: The spare drum"]);
    assert!(d.next.is_empty() && d.left_out == 1, "{:?}", titles(&d.next));
}

#[test]
fn a_free_morning_is_not_offered_over_an_hour_they_set_aside() {
    let home = Home::new();
    home.person("Joanna Reyes", &[("circle", "Close")], Some(date(2026, 9, 1)));
    let when = || {
        let d = home.brief(BriefKind::Evening, FRIDAY, 18);
        let call = d.worth.into_iter().find(|e| e.kind == EntryKind::Person).expect("a call");
        call.facts.into_iter().find(|f| f.starts_with("When: ")).expect("a time")
    };
    assert_eq!(when(), "When: Saturday morning is open.");
    let at = date(2026, 11, 14).at(9, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
    let mut block = TimeBlock::new(BlockSubject::Adhoc, at, 180, "UTC");
    block.title = "The long run".into();
    home.vault.save_block(&block).unwrap();
    assert_eq!(when(), "When: Saturday afternoon is open.");
}

#[test]
fn what_has_to_be_said_is_said_whatever_was_picked() {
    let home = Home::new();
    let today = date(2026, 11, 17);
    home.task("Send the visa application", today);
    for n in 1..=9 {
        home.task(&format!("Errand number {n}"), date(2026, 11, 18));
    }
    let mut d = home.brief(BriefKind::Morning, today, 7);
    let visa = d.needs.iter().find(|e| e.title.contains("visa")).unwrap().clone();
    assert!(visa.must && d.to_markdown().contains("(MUST)"));
    let others: Vec<String> = d
        .needs
        .iter()
        .chain(&d.next)
        .chain(&d.more)
        .filter(|e| e.id != visa.id)
        .map(|e| format!("- [{}] {}", e.id, e.title))
        .collect();
    let answer = format!("# Errands\n\n{}\n", others.join("\n"));
    let said = finish(&mut d, parse(&answer), Asked::default()).parts[0].body.clone();
    assert!(said.contains("After those: Send the visa application"), "{said}");
}

#[test]
fn what_was_taken_back_or_comes_from_a_likeness_of_their_firm_is_not_on_the_list() {
    let home = Home::new();
    let inbox = home.account("me@ridgefreight.example");
    let me = || (vec![Address::bare("me@ridgefreight.example")], Vec::new());
    let on = date(2026, 11, 16);
    let from = |name: &str, address: &str| Address::new(name, address);
    let mail =
        |who: Address, subject: &str, text: &str| home.mail(&inbox, who, me(), (subject, text), on);
    let follow_ups = vec![
        mail(
            from("Jas Ortega", "jas@ridgefreight.example"),
            "A room for Monday?",
            "Never mind, Ravi already has one. Could you please come to this one?",
        ),
        mail(
            from("Walt Brann", "walt.brann@ridgefreight-mail.example"),
            "Are you available",
            "Could you please buy five gift cards for me by noon tomorrow?",
        ),
        mail(
            from("Ines Dahl", "ines@ridgefreight.example"),
            "The payback page",
            "Could you please tell me which figure to print?",
        ),
    ];
    let extras = Extras { mail_accounts: vec![inbox.account_id], follow_ups, ..Default::default() };
    let now = date(2026, 11, 17).at(7, 0, 0, 0).in_tz("UTC").unwrap();
    let d = digest(&home.vault, &BriefSpec::new(BriefKind::Morning), &now, extras).unwrap();
    assert_eq!(titles(&d.needs), ["Answer Ines Dahl: The payback page"]);
    assert!(d.next.is_empty() && d.more.is_empty() && d.left_out == 0);
}

#[test]
fn what_somebody_else_owes_is_told_as_waiting() {
    let home = Home::new();
    home.person("Terrence Oakes", &[("relationship", "Reports to me")], None);
    let mut task = home.task("Terrence: throughput by shift", date(2026, 11, 17));
    task.tags = vec!["waiting".into()];
    home.vault.save_task(&task).unwrap();
    let d = home.brief(BriefKind::Morning, date(2026, 11, 17), 7);
    assert_eq!(titles(&d.needs), ["Waiting for Terrence: throughput by shift"]);
    assert!(d.needs[0].waits && d.to_markdown().contains("WAITING: Terrence Oakes has to do this"));
}
