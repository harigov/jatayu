//! One made-up person, read from `data/personas/<slug>/` and loaded
//! into a vault of their own as their life stood at a moment.
//!
//! The format of the files is `scripts/evals/FORMAT.md`; what is wrong with a
//! file is `scripts/evals/check.py`'s to say, so what is wrong here panics.
//! `key.json`, the answers, is read for one thing only: which conversations to
//! ask for a reply to. Nothing in it reaches the vault.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use jatayu_core::account::{Account, Identity, MailAi, Provider};
use jatayu_core::brief::HouseRules;
use jatayu_core::calendar::{AccountCalendarSource, AccountSyncCursor, Attendee};
use jatayu_core::id::{EventId, MailMessageId, MailboxId, ThreadId};
use jatayu_core::library::{LogEntry, LogEvent};
use jatayu_core::llm::ModelSettings;
use jatayu_core::mail::{
    Address, AttendeeResponse, Body, CategorizeInput, CategoryRules, CategorySource, ContactBook,
    Invite, InviteAttendee, InviteMethod, ListUnsubscribe, MailWriting, Mailbox, MailboxRole,
    Message, MessageFlags, PartRef, SortedBy, categorize_with_starting, compose,
};
use jatayu_core::meeting::{EventRef, Recording, Stage};
use jatayu_core::packstore::PackRef;
use jatayu_core::plan::Attention;
use jatayu_core::purpose::{Area, Goal};
use jatayu_core::routine::Weekday;
use jatayu_core::store::mail::IngestMessage;
use jatayu_core::task::{BlockSubject, TimeBlock};
use jatayu_core::vault::PeriodPlanText;
use jatayu_core::{
    Calendar, Event, EventStatus, Item, MailDoc, Note, NoteOrigin, Period, Priority, Profile,
    Project, Task, TaskStatus, Vault,
};
use jatayu_service::Service;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::support;

// ---- the files --------------------------------------------------------------

#[derive(Deserialize)]
pub struct PersonFile {
    pub slug: String,
    first_name: String,
    last_name: String,
    born: Option<Date>,
    city: String,
    pub timezone: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    writing_instructions: String,
    pub moments: Moments,
    /// What they told setup about their life.
    #[serde(default)]
    rules: Rules,
    accounts: Vec<AccountFile>,
    people: Vec<Known>,
}

/// The Sunday morning, the Monday evening and the Tuesday the evals look at, and the
/// two that are about the rest of life.
#[derive(Deserialize, Clone, Copy)]
pub struct Moments {
    pub weekly: DateTime,
    pub evening: DateTime,
    pub now: DateTime,
    /// The evening before their days off.
    pub weekend: DateTime,
    /// The morning of a hard day, after all the others.
    #[serde(default)]
    pub quiet: Option<DateTime>,
}

impl Moments {
    /// The first of them, which is when a vault begins.
    fn first(&self) -> DateTime {
        self.weekly.min(self.weekend)
    }
}

/// [`HouseRules`], with whoever comes first by their id in the file.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Rules {
    days_off: Vec<Weekday>,
    festivals: Vec<String>,
    first: Vec<String>,
    evenings: Vec<Weekday>,
}

#[derive(Deserialize)]
struct AccountFile {
    id: String,
    address: String,
    name: String,
    provider: String,
    #[serde(default)]
    signature: String,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Deserialize)]
struct Known {
    id: String,
    name: String,
    emails: Vec<String>,
    #[serde(default)]
    relationship: Option<String>,
    #[serde(default)]
    company: Option<String>,
    #[serde(default)]
    birthday: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    /// Where their mail is sent from, when that is not where the person is.
    #[serde(default)]
    timezone: Option<String>,
    #[serde(default)]
    card: bool,
    #[serde(default)]
    circle: Option<String>,
    #[serde(default)]
    caught_up: Option<Date>,
    #[serde(default)]
    celebrates: Option<String>,
    #[serde(default)]
    key_dates: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Life {
    areas: Vec<AreaFile>,
    goals: Vec<GoalFile>,
    projects: Vec<ProjectFile>,
    tasks: Vec<TaskFile>,
    calendars: Vec<CalendarFile>,
    events: Vec<EventFile>,
    blocks: Vec<BlockFile>,
    notes: Vec<NoteFile>,
    meeting_notes: Vec<MeetingNoteFile>,
    plans: Vec<PlanFile>,
}

#[derive(Deserialize)]
struct AreaFile {
    id: String,
    name: String,
    #[serde(default)]
    notes: Option<String>,
}

#[derive(Deserialize)]
struct GoalFile {
    id: String,
    area: String,
    title: String,
    #[serde(default)]
    why: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    by: Option<Date>,
    #[serde(default)]
    attention: Option<Attention>,
}

#[derive(Deserialize)]
struct ProjectFile {
    id: String,
    name: String,
    #[serde(default)]
    goal: Option<String>,
    #[serde(default)]
    area: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    due: Option<Date>,
}

#[derive(Deserialize)]
struct TaskFile {
    id: String,
    title: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    due: Option<Date>,
    #[serde(default)]
    time: Option<Time>,
    #[serde(default)]
    priority: Option<Priority>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    goal: Option<String>,
    #[serde(default)]
    area: Option<String>,
    #[serde(default)]
    created: Option<DateTime>,
    #[serde(default)]
    done: Option<DateTime>,
}

#[derive(Deserialize)]
struct CalendarFile {
    id: String,
    name: String,
    /// None on a feed: a school's calendar, public holidays.
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    feed: bool,
}

#[derive(Deserialize)]
struct EventFile {
    id: String,
    calendar: String,
    title: String,
    /// A date for an all-day event, a date and time for any other.
    start: String,
    end: String,
    #[serde(default)]
    all_day: bool,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    with: Vec<String>,
    #[serde(default)]
    organizer: Option<String>,
    #[serde(default)]
    response: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Deserialize)]
struct BlockFile {
    title: String,
    start: DateTime,
    minutes: u32,
    #[serde(default)]
    task: Option<String>,
}

#[derive(Deserialize)]
struct NoteFile {
    title: String,
    body: String,
    created: DateTime,
}

#[derive(Deserialize)]
struct MeetingNoteFile {
    event: String,
    body: String,
}

#[derive(Deserialize)]
struct PlanFile {
    period: Period,
    day: Date,
    body: String,
    #[serde(default)]
    agreed: bool,
}

#[derive(Deserialize)]
struct MailFile {
    threads: Vec<ThreadFile>,
}

#[derive(Deserialize)]
struct ThreadFile {
    id: String,
    account: String,
    subject: String,
    place: String,
    messages: Vec<MessageFile>,
}

#[derive(Deserialize)]
struct MessageFile {
    at: DateTime,
    from: String,
    to: Vec<String>,
    #[serde(default)]
    cc: Vec<String>,
    body: String,
    #[serde(default)]
    attachments: Vec<String>,
    #[serde(default = "yes")]
    read: bool,
    #[serde(default)]
    headers: Headers,
    #[serde(default)]
    invite: Option<InviteFile>,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Headers {
    list_unsubscribe: Option<String>,
    list_id: Option<String>,
    precedence: Option<String>,
    auto_submitted: Option<String>,
}

#[derive(Deserialize)]
struct InviteFile {
    title: String,
    start: String,
    end: String,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    response: Option<String>,
}

/// The one thing read out of `key.json`: which conversations are asked about.
#[derive(Deserialize)]
pub struct Cases {
    #[serde(default)]
    pub replies: Vec<Case>,
    #[serde(default)]
    pub nudges: Vec<Case>,
}

#[derive(Deserialize)]
pub struct Case {
    pub thread: String,
}

fn folder(slug: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/personas").join(slug)
}

fn read<T: DeserializeOwned>(slug: &str, file: &str) -> T {
    let path = folder(slug).join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Everybody there is, by folder name.
pub fn everybody() -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(folder(""))
        .expect("the personas folder")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().join("person.json").exists())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

// ---- the person in a vault --------------------------------------------------

/// One of their accounts, and the folders their mail is filed in.
pub struct Mailer {
    pub account: Account,
    inbox: Mailbox,
    sent: Mailbox,
    archive: Mailbox,
}

/// A person, the vault they are being loaded into, and how far that has got.
pub struct World {
    pub svc: Arc<Service>,
    pub vault: Arc<Vault>,
    pub clock: Arc<support::clock::FakeClock>,
    pub person: PersonFile,
    pub cases: Cases,
    pub mailers: BTreeMap<String, Mailer>,
    /// The vault's thread for each thread of `mail.json` that has begun.
    pub threads: BTreeMap<String, ThreadId>,
    /// What the free rules made of each thread's newest message on arrival.
    pub starting: BTreeMap<String, String>,
    zone: TimeZone,
    life: Life,
    mail: MailFile,
    book: ContactBook,
    /// The messages in the vault, as (thread, message) places in `mail`.
    stored: BTreeSet<(usize, usize)>,
    /// Each stored message's HTML, which the reply to it quotes.
    html: HashMap<(usize, usize), (Address, Timestamp, String)>,
    tasks: HashMap<String, Task>,
    projects: HashMap<String, Project>,
    goals: HashMap<String, Goal>,
    areas: HashMap<String, Area>,
    events: HashMap<String, Event>,
    uid: u32,
    _dir: tempfile::TempDir,
}

/// Wait for the count of stored mail that opening a vault starts. It saves the
/// contact book, and one that finished late would save an empty one over ours.
fn contacts_counted(vault: &Vault) {
    if tokio::runtime::Handle::try_current().is_err() {
        return; // nothing was started
    }
    let counted = || vault.mail_contacts().is_ok_and(|book| book.backfilled);
    let began = std::time::Instant::now();
    // Hands this thread's other work over: ten people wait here at once.
    tokio::task::block_in_place(|| {
        while !counted() {
            assert!(began.elapsed().as_secs() < 20, "the contact book was never counted");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });
}

impl World {
    /// Who they are and what does not change over the three days: the models,
    /// the accounts, the goals, the people they know and the calendar.
    pub fn new(slug: &str, models: &ModelSettings, configure: impl FnOnce(&Vault)) -> Self {
        let person: PersonFile = read(slug, "person.json");
        let zone = TimeZone::get(&person.timezone).expect("a time zone");
        let (svc, dir) = support::vault::service(None);
        let start = person.moments.first().to_zoned(zone.clone()).unwrap().timestamp();
        let clock = Arc::new(support::clock::FakeClock::at(start));
        svc.set_clock(clock.clone());
        let vault = svc.get().unwrap();
        // First of all: it is what the vault takes its own time zone from.
        vault
            .save_agent_settings(&jatayu_core::AgentSettings {
                enabled: true,
                timezone: Some(person.timezone.clone()),
                ..Default::default()
            })
            .unwrap();
        vault.save_model_settings(models).unwrap();
        configure(&vault);
        contacts_counted(&vault);

        let mut world = World {
            cases: read(slug, "key.json"),
            life: read(slug, "life.json"),
            mail: read(slug, "mail.json"),
            svc,
            vault,
            clock,
            person,
            zone,
            mailers: BTreeMap::new(),
            threads: BTreeMap::new(),
            starting: BTreeMap::new(),
            book: ContactBook::default(),
            stored: BTreeSet::new(),
            html: HashMap::new(),
            tasks: HashMap::new(),
            projects: HashMap::new(),
            goals: HashMap::new(),
            areas: HashMap::new(),
            events: HashMap::new(),
            uid: 0,
            _dir: dir,
        };
        world.who_they_are(models);
        world.house_rules();
        world.purposes();
        world.contacts();
        world.calendars();
        world
    }

    /// Their wall clock as a moment in time.
    pub fn at(&self, local: DateTime) -> Timestamp {
        local.to_zoned(self.zone.clone()).unwrap().timestamp()
    }

    /// Long enough ago that nothing is new.
    fn long_ago(&self) -> Timestamp {
        self.at(self.person.moments.now) - SignedDuration::from_hours(24 * 75)
    }

    fn who_they_are(&mut self, models: &ModelSettings) {
        let p = &self.person;
        self.vault
            .save_profile(&Profile {
                first_name: p.first_name.clone(),
                last_name: p.last_name.clone(),
                born: p.born,
                location: p.city.clone(),
                about: p.about.clone(),
                ..Default::default()
            })
            .unwrap();
        self.vault
            .save_mail_writing(&MailWriting {
                instructions: p.writing_instructions.clone(),
                use_calendar: true,
                use_notes: Some(true),
                ..Default::default()
            })
            .unwrap();
        let then = self.long_ago();
        for file in &p.accounts {
            let provider = match file.provider.as_str() {
                "gmail" | "google" => Provider::Google,
                "outlook" | "microsoft" => Provider::Microsoft,
                "icloud" => Provider::ICloud,
                "fastmail" => Provider::Fastmail,
                "yahoo" => Provider::Yahoo,
                _ => Provider::Custom,
            };
            let mut account = Account::new(provider, file.address.as_str());
            account.display_name = file.name.clone();
            account.signature_html = signature(&file.signature);
            account.identities = file
                .aliases
                .iter()
                .map(|alias| Identity {
                    name: file.name.clone(),
                    address: alias.clone(),
                    signature_html: account.signature_html.clone(),
                })
                .collect();
            account.services.mail = true;
            account.mail_ai =
                MailAi { categorize: true, auto_draft: true, summaries: true, writing: true };
            account.assistant_provider_acknowledged = Some(models.acknowledgement_name());
            account.created_at = then;
            account.updated_at = then;
            self.vault.save_account(&account).unwrap();
            let folder = |name: &str, role| {
                let mailbox = Mailbox::new(account.id, name, role);
                self.vault.save_mailbox(&mailbox).unwrap();
                mailbox
            };
            let mailer = Mailer {
                inbox: folder("INBOX", MailboxRole::Inbox),
                sent: folder("Sent", MailboxRole::Sent),
                archive: folder("Archive", MailboxRole::Archive),
                account,
            };
            let _drafts = {
                let mailbox = Mailbox::new(mailer.account.id, "Drafts", MailboxRole::Drafts);
                self.vault.save_mailbox(&mailbox).unwrap();
                mailbox
            };
            self.mailers.insert(file.id.clone(), mailer);
        }
    }

    fn house_rules(&self) {
        let rules = &self.person.rules;
        let named = |id: &String| {
            let known = self.person.people.iter().find(|known| known.id == *id);
            known.unwrap_or_else(|| panic!("nobody is {id}")).name.clone()
        };
        self.vault
            .save_house_rules(HouseRules {
                days_off: rules.days_off.clone(),
                festivals: rules.festivals.clone(),
                first: rules.first.iter().map(named).collect(),
                evenings: rules.evenings.clone(),
                connections: false,
            })
            .unwrap();
    }

    fn purposes(&mut self) {
        let then = self.long_ago();
        for (n, file) in self.life.areas.iter().enumerate() {
            let mut area = Area::new(file.name.as_str());
            area.notes = file.notes.clone().unwrap_or_default();
            area.sort_order = n as i32;
            (area.created_at, area.updated_at) = (then, then);
            self.vault.save_area(&area).unwrap();
            self.areas.insert(file.id.clone(), area);
        }
        for (n, file) in self.life.goals.iter().enumerate() {
            let mut goal = Goal::new(self.areas[&file.area].id, file.title.as_str());
            goal.why = file.why.clone().unwrap_or_default();
            goal.notes = file.notes.clone().unwrap_or_default();
            goal.horizon = file.by;
            goal.attention = file.attention.unwrap_or(Attention::Nudge);
            goal.sort_order = n as i32;
            (goal.created_at, goal.updated_at) = (then, then);
            self.vault.save_goal(&goal).unwrap();
            self.goals.insert(file.id.clone(), goal);
        }
        for (n, file) in self.life.projects.iter().enumerate() {
            let mut project = Project::new(file.name.as_str());
            project.notes = file.notes.clone().unwrap_or_default();
            project.due_date = file.due;
            project.purpose = self.purpose(file.goal.as_deref(), file.area.as_deref());
            project.sort_order = n as i32;
            (project.created_at, project.updated_at) = (then, then);
            self.vault.save_project(&project).unwrap();
            self.projects.insert(file.id.clone(), project);
        }
    }

    fn purpose(
        &self,
        goal: Option<&str>,
        area: Option<&str>,
    ) -> Option<jatayu_core::purpose::Purpose> {
        goal.map(|id| self.goals[id].purpose()).or_else(|| area.map(|id| self.areas[id].purpose()))
    }

    /// A card for whoever has one, and everybody with one counted as written
    /// to before: the mail starts two weeks ago, and the friendship did not.
    fn contacts(&mut self) {
        self.vault.seed_library().unwrap();
        let shelf = self
            .vault
            .kinds()
            .unwrap()
            .into_iter()
            .find(|kind| kind.slug == jatayu_core::library::CONTACT_SLUG)
            .expect("the contacts shelf");
        let then = self.long_ago();
        for known in self.person.people.iter().filter(|known| known.card) {
            let mut card = Item::new(shelf.id, known.name.as_str());
            let mut fact = |name: &str, value: Option<&str>| {
                if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
                    card.facts.insert(name.into(), value.into());
                }
            };
            fact("email", Some(&known.emails.join(", ")));
            fact("relationship", known.relationship.as_deref());
            fact("company", known.company.as_deref());
            fact("birthday", known.birthday.as_deref());
            fact("circle", known.circle.as_deref());
            fact("celebrates", known.celebrates.as_deref());
            fact("key_dates", known.key_dates.as_deref());
            card.notes = known.notes.clone().unwrap_or_default();
            (card.created_at, card.updated_at) = (then, then);
            self.vault.save_item(&card).unwrap();
            if let Some(day) = known.caught_up {
                let tz = self.person.timezone.as_str();
                self.vault.save_log(&LogEntry::new(card.id, LogEvent::Contact, day, tz)).unwrap();
            }
            for email in &known.emails {
                self.book.record_sent_to(email, &known.name);
                self.book.record_received_from(email, &known.name);
            }
        }
    }

    fn calendars(&mut self) {
        let then = self.long_ago();
        for file in &self.life.calendars {
            if file.feed {
                self.feed(file);
                continue;
            }
            let account = file.account.as_ref().expect("an account, on a calendar that is no feed");
            let account = &self.mailers[account].account;
            let source = match account.provider {
                Provider::Google => AccountCalendarSource::Google,
                Provider::Microsoft => AccountCalendarSource::Graph,
                _ => AccountCalendarSource::CalDav,
            };
            let calendar = Calendar::from_account(
                account.id,
                account.provider,
                source,
                format!("/{}/", file.id),
                file.name.as_str(),
            );
            self.vault.save_calendar(&calendar).unwrap();
            let mut events = Vec::new();
            for event in self.life.events.iter().filter(|e| e.calendar == file.id) {
                let made = self.event(event, file.account.as_ref().unwrap(), calendar.id, then);
                events.push(made.clone());
                self.events.insert(event.id.clone(), made);
            }
            self.vault
                .sync_account_calendar(calendar.id, &events, &[], AccountSyncCursor::default())
                .unwrap();
        }
    }

    /// A calendar they subscribe to, as its address would answer.
    fn feed(&self, file: &CalendarFile) {
        let calendar = Calendar::subscribed(
            file.name.as_str(),
            format!("https://{}.example/feed.ics", file.id),
        );
        self.vault.save_calendar(&calendar).unwrap();
        let mut ics = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//made up//EN\r\n");
        for event in self.life.events.iter().filter(|e| e.calendar == file.id) {
            let stamp = |at: &str, ends: bool| {
                if event.all_day {
                    let day: Date = at.parse().unwrap();
                    let day = if ends { day.tomorrow().unwrap() } else { day };
                    format!(";VALUE=DATE:{}", day.strftime("%Y%m%d"))
                } else {
                    let at = self.at(at.parse().unwrap()).to_zoned(TimeZone::UTC);
                    format!(":{}", at.strftime("%Y%m%dT%H%M%SZ"))
                }
            };
            let start = stamp(&event.start, false);
            let end = stamp(&event.end, true);
            let place = event.location.as_deref().unwrap_or_default().replace(',', "\\,");
            ics.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{}@{}\r\nDTSTAMP:20260901T000000Z\r\nDTSTART{start}\r\n\
                 DTEND{end}\r\nSUMMARY:{}\r\nLOCATION:{place}\r\nEND:VEVENT\r\n",
                event.id,
                self.person.slug,
                event.title.replace(',', "\\,")
            ));
        }
        ics.push_str("END:VCALENDAR\r\n");
        let now = self.person.moments.now.date();
        let window = (
            now.checked_sub(SignedDuration::from_hours(24 * 90)).unwrap(),
            now.checked_add(SignedDuration::from_hours(24 * 120)).unwrap(),
        );
        self.vault
            .sync_calendar_from_ics(calendar.id, &ics, window, &self.person.timezone)
            .unwrap();
    }

    fn event(
        &self,
        file: &EventFile,
        account: &str,
        calendar_id: jatayu_core::id::CalendarId,
        then: Timestamp,
    ) -> Event {
        let (start, end) = self.span(&file.start, &file.end, file.all_day);
        let last = if file.all_day { file.end.parse().unwrap() } else { self.day(end) };
        let organizer = file.organizer.as_deref().unwrap_or("me");
        let mine = is_me(organizer);
        let me = self.address("me", account);
        let mut guests = Vec::new();
        if !file.with.is_empty() || !mine {
            guests.push(Attendee {
                email: me.email.clone(),
                name: me.name.clone(),
                response: Some(answer(file.response.as_deref(), mine)),
            });
        }
        let host = self.address(organizer, account);
        for who in &file.with {
            let who = self.address(who, account);
            if who.email != host.email || mine {
                guests.push(Attendee {
                    email: who.email,
                    name: who.name,
                    response: Some(AttendeeResponse::Accepted),
                });
            }
        }
        if !mine {
            guests.push(Attendee {
                email: host.email.clone(),
                name: host.name.clone(),
                response: Some(AttendeeResponse::Accepted),
            });
        }
        Event {
            id: EventId::new(),
            calendar_id,
            uid: format!("{}@{}", file.id, self.person.slug),
            title: file.title.clone(),
            description: file.description.clone().unwrap_or_default(),
            location: file.location.clone().unwrap_or_default(),
            start,
            end,
            local_date: self.day(start),
            end_date: last,
            tz: self.person.timezone.clone(),
            all_day: file.all_day,
            status: EventStatus::Confirmed,
            organizer: shown(&host),
            attendees: guests.iter().map(|g| format!("{} <{}>", g.name, g.email)).collect(),
            guests,
            url: String::new(),
            busy: !file.all_day,
            series: None,
            own: Some(mine),
            alerts: None,
            updated_at: then,
        }
    }

    fn day(&self, at: Timestamp) -> Date {
        at.to_zoned(self.zone.clone()).date()
    }

    /// When something starts and ends. An all-day one runs to the midnight
    /// after its last day.
    fn span(&self, start: &str, end: &str, all_day: bool) -> (Timestamp, Timestamp) {
        if all_day {
            let start: Date = start.parse().unwrap();
            let end: Date = end.parse::<Date>().unwrap().tomorrow().unwrap();
            let midnight = |day: Date| day.to_zoned(self.zone.clone()).unwrap().timestamp();
            (midnight(start), midnight(end))
        } else {
            (self.at(start.parse().unwrap()), self.at(end.parse().unwrap()))
        }
    }

    /// Somebody as the files write them: an id, `me`, `me:alias` or a whole
    /// address.
    fn address(&self, who: &str, account: &str) -> Address {
        let account = &self.mailers[account].account;
        if who == "me" {
            return Address::new(account.display_name.as_str(), account.address.as_str());
        }
        if let Some(alias) = who.strip_prefix("me:") {
            return Address::new(account.display_name.as_str(), alias);
        }
        if let Some(known) = self.person.people.iter().find(|known| known.id == who) {
            return Address::new(known.name.as_str(), known.emails[0].as_str());
        }
        match who.rsplit_once('<') {
            Some((name, email)) => Address::new(
                name.trim().trim_matches('"').trim(),
                email.trim().trim_end_matches('>').trim(),
            ),
            None => Address::bare(who.trim()),
        }
    }

    // ---- as it stood at a moment ------------------------------------------

    /// Bring the vault up to `moment`: the mail that had come, the tasks as
    /// they were, what was on the calendar and written down by then. Each
    /// moment has to be later than the one before.
    pub fn advance(&mut self, moment: DateTime) {
        let now = self.at(moment);
        self.clock.set(now);
        self.bring_mail(now);
        self.bring_tasks(now);
        self.bring_notes(now);
        self.bring_blocks(now);
        self.they_were_in_touch(now);
        self.calendars_are_fresh(now);
        self.forecast(now);
    }

    /// What the application logs of its own accord on the card of whoever they keep in
    /// touch with: mail they sent, and meetings with them.
    fn they_were_in_touch(&self, now: Timestamp) {
        let tz = &self.person.timezone;
        self.vault.log_sent_mail(self.long_ago(), now, tz).unwrap();
        self.vault.log_meetings(self.day(self.long_ago()), now, tz).unwrap();
    }

    /// Calendars synced a moment ago by the clock the run goes by, without
    /// which the times somebody is free are not offered at all.
    pub fn calendars_are_fresh(&self, now: Timestamp) {
        for mut calendar in self.vault.calendars().unwrap() {
            calendar.last_synced_at = Some(now);
            calendar.updated_at = now;
            self.vault.save_calendar(&calendar).unwrap();
        }
    }

    fn bring_mail(&mut self, now: Timestamp) {
        let mut due: Vec<(DateTime, usize, usize)> = Vec::new();
        for (t, thread) in self.mail.threads.iter().enumerate() {
            for (m, message) in thread.messages.iter().enumerate() {
                if !self.stored.contains(&(t, m)) && self.at(message.at) <= now {
                    due.push((message.at, t, m));
                }
            }
        }
        due.sort();
        let sorting = self.vault.mail_sorting().unwrap();
        let mut docs = Vec::new();
        for (_, t, m) in due {
            let (message, body, mailbox, starting) = self.message(t, m);
            let account = message.account_id;
            self.uid += 1;
            self.vault
                .ingest_mail(
                    account,
                    vec![IngestMessage { message: message.clone(), mailbox, uid: self.uid }],
                )
                .unwrap();
            self.vault.save_body(&body).unwrap();
            let chosen = starting.and_then(|id| sorting.by_id(id));
            if let Some(chosen) = chosen {
                self.vault
                    .sort_mail_message_by(
                        message.id,
                        chosen.treat_as,
                        &chosen.id,
                        SortedBy::Rules,
                        None,
                    )
                    .unwrap();
            }
            let to = |list: &[Address]| {
                list.iter().map(|a| a.email.as_str()).collect::<Vec<_>>().join(" ")
            };
            docs.push(MailDoc {
                message_key: message.id.to_string(),
                thread_key: message.thread_id.to_string(),
                account: account.to_string(),
                mailboxes: vec![mailbox.to_string()],
                from: message.from.email.clone(),
                to: to(&message.to),
                cc: to(&message.cc),
                subject: message.subject.clone(),
                body_text: body.text.clone(),
                labels: Vec::new(),
                date: message.date,
                has_attachment: message.has_attachments,
                unread: !message.flags.seen,
                starred: false,
            });
            self.stored.insert((t, m));
        }
        self.vault.save_mail_contacts(&self.book).unwrap();
        let index = self.svc.mail_index().expect("a mail index");
        index.index(&docs).unwrap();
        index.commit().unwrap();
    }

    /// One message as a sync would have stored it, with the signature its
    /// sender's account adds and the mail it answers quoted underneath.
    fn message(&mut self, t: usize, m: usize) -> (Message, Body, MailboxId, Option<&'static str>) {
        let thread = &self.mail.threads[t];
        let file = &thread.messages[m];
        let mailer = &self.mailers[&thread.account];
        let from = self.address(&file.from, &thread.account);
        let mine = is_me(&file.from);
        let all = |list: &[String]| -> Vec<Address> {
            list.iter().map(|who| self.address(who, &thread.account)).collect()
        };
        let (to, cc) = (all(&file.to), all(&file.cc));
        let date = self.at(file.at);

        let mut html = jatayu_core::mail::voice::text_to_html(&file.body);
        if mine {
            html.push_str(&mailer.account.signature_html);
        }
        if m > 0 {
            let (who, when, words) = &self.html[&(t, m - 1)];
            html = compose::quote_reply(&html, who, *when, words);
        }
        let text = jatayu_mail::text::html_to_text(&html);

        let id = MailMessageId::new();
        let thread_id = *self.threads.entry(thread.id.clone()).or_default();
        let invite = file.invite.as_ref().map(|invite| {
            let all_day = !invite.start.contains('T');
            let (start, end) = self.span(&invite.start, &invite.end, all_day);
            let attendee =
                |address: &Address, response| InviteAttendee { address: address.clone(), response };
            let mine = answer(invite.response.as_deref(), false);
            Invite {
                uid: format!("{}@{}", thread.id, self.person.slug),
                method: InviteMethod::Request,
                summary: invite.title.clone(),
                start,
                end,
                all_day,
                location: invite.location.clone().filter(|l| !l.is_empty()),
                organizer: from.clone(),
                attendees: to.iter().map(|a| attendee(a, mine)).collect(),
                my_response: Some(mine),
                recurrence: None,
            }
        });
        let parts: Vec<PartRef> = file
            .attachments
            .iter()
            .map(|name| PartRef {
                cid: None,
                filename: Some(name.clone()),
                mime_type: mime(name).into(),
                size: 48_000,
                blob: None,
                attached: true,
            })
            .collect();

        // What sync does with a header: the rules that need no model.
        let subject =
            if m == 0 { thread.subject.clone() } else { compose::reply_subject(&thread.subject) };
        let headers = &file.headers;
        let input = CategorizeInput {
            from: &from.email,
            list_id: headers.list_id.as_deref(),
            list_unsubscribe: headers.list_unsubscribe.as_deref(),
            precedence: headers.precedence.as_deref(),
            auto_submitted: headers.auto_submitted.as_deref(),
            subject: Some(&subject),
            gmail_labels: &[],
            ever_written_to: self.book.has_sent_to(&from.email),
            invite: invite.is_some(),
        };
        let (category, starting) = categorize_with_starting(&input, &CategoryRules::default());
        self.starting.insert(thread.id.clone(), format!("{category:?}"));

        if mine {
            for a in to.iter().chain(&cc) {
                self.book.record_sent_to(&a.email, &a.name);
            }
        } else {
            self.book.record_received_from(&from.email, &from.name);
        }

        let mailbox = match (mine, thread.place.as_str()) {
            (true, _) => mailer.sent.id,
            (false, "inbox") => mailer.inbox.id,
            (false, _) => mailer.archive.id,
        };
        let message = Message {
            id,
            account_id: mailer.account.id,
            thread_id,
            message_id_header: format!("<{id}@{}.example>", self.person.slug),
            date,
            from: from.clone(),
            to,
            cc,
            bcc: vec![],
            reply_to: vec![],
            subject,
            snippet: jatayu_mail::text::snippet(&text),
            flags: MessageFlags { seen: mine || file.read, ..MessageFlags::default() },
            labels: vec![],
            has_attachments: !parts.is_empty(),
            size: html.len() as u64,
            category: Some(category),
            category_source: CategorySource::Rules,
            invite,
            pack: self.header(&file.from, &mailer.account, date),
            gmail: None,
            unsubscribe: headers
                .list_unsubscribe
                .as_deref()
                .and_then(|header| ListUnsubscribe::parse(header, None)),
            authenticated: None,
        };
        let range = |r: std::ops::Range<usize>| (r.start as u32, r.end as u32);
        let body = Body {
            message_id: id,
            html_sanitised: html.clone(),
            quoted_ranges: jatayu_mail::text::quoted_ranges(&text).into_iter().map(range).collect(),
            signature_range: jatayu_mail::text::signature_range(&text).map(range),
            text,
            parts,
            remote_images: vec![],
        };
        self.html.insert((t, m), (from, date, html));
        (message, body, mailbox, starting)
    }

    /// The one line of a message's source that anything here reads back: when it was
    /// sent, by the clock of whoever sent it.
    fn header(&self, who: &str, account: &Account, date: Timestamp) -> PackRef {
        let known = self.person.people.iter().find(|known| known.id == who);
        let zone = match known.and_then(|known| known.timezone.as_deref()) {
            Some(name) => TimeZone::get(name).unwrap(),
            None => self.zone.clone(),
        };
        let date = jiff::fmt::rfc2822::to_string(&date.to_zoned(zone)).unwrap();
        let raw = format!("Date: {date}\r\n\r\n");
        let packs = self.svc.packs().expect("the pack store opens whenever a vault does");
        packs.append_batch(&account.id.to_string(), &[raw.as_bytes()]).unwrap().remove(0)
    }

    fn bring_tasks(&mut self, now: Timestamp) {
        let then = self.long_ago();
        for file in &self.life.tasks {
            let created = file.created.map_or(then, |at| self.at(at));
            let done = file.done.map(|at| self.at(at)).filter(|at| *at <= now);
            if created > now {
                continue;
            }
            let had = self.tasks.get(&file.id);
            if had.is_some_and(|task| task.completed_at.is_some() || done.is_none()) {
                continue;
            }
            let mut task = had.cloned().unwrap_or_else(|| {
                let project = file.project.as_ref().map(|id| self.projects[id].id);
                let mut task = Task::new(file.title.as_str()).in_project(project);
                task.notes = file.notes.clone().unwrap_or_default();
                task.due_date = file.due;
                task.due_time = file.time;
                task.priority = file.priority.unwrap_or(Priority::None);
                task.tags = file.tags.clone();
                task.purpose = self.purpose(file.goal.as_deref(), file.area.as_deref());
                (task.created_at, task.updated_at) = (created, created);
                task
            });
            if let Some(done) = done {
                task.status = TaskStatus::Done;
                task.completed_at = Some(done);
                task.updated_at = done;
            }
            self.vault.save_task(&task).unwrap();
            self.tasks.insert(file.id.clone(), task);
        }
    }

    fn bring_notes(&mut self, now: Timestamp) {
        let mut later = Vec::new();
        for file in std::mem::take(&mut self.life.notes) {
            let created = self.at(file.created);
            if created > now {
                later.push(file);
                continue;
            }
            let mut note = Note::written(file.title.as_str(), &file.body);
            (note.created_at, note.updated_at) = (created, created);
            self.vault.save_note(&note, None).unwrap();
        }
        self.life.notes = later;

        let mut later = Vec::new();
        for file in std::mem::take(&mut self.life.meeting_notes) {
            let event = &self.events[&file.event];
            if event.end > now {
                later.push(file);
                continue;
            }
            let mut note = Note::written_by(NoteOrigin::Meeting, event.title.as_str(), &file.body);
            (note.created_at, note.updated_at) = (event.end, event.end);
            self.vault.save_note(&note, None).unwrap();
            let mut recording = Recording::new(
                event.title.as_str(),
                Some(EventRef::from_event(event, "Calendar")),
                jatayu_core::meeting::template::starter().id,
            );
            recording.started_at = event.start;
            recording.ended_at = Some(event.end);
            recording.stage = Stage::Done;
            recording.note_id = Some(note.id);
            recording.tz = self.person.timezone.clone();
            recording.updated_at = event.end;
            self.vault.save_recording(&recording).unwrap();
        }
        self.life.meeting_notes = later;

        // A plan is written at the start of what it plans, or just before.
        let today = self.day(now);
        let mut later = Vec::new();
        for file in std::mem::take(&mut self.life.plans) {
            if file.day > today.checked_add(SignedDuration::from_hours(24)).unwrap() {
                later.push(file);
                continue;
            }
            let (entry, _) = self
                .vault
                .write_period_plan(
                    PeriodPlanText {
                        period: file.period,
                        day: file.day,
                        title: None,
                        body: &file.body,
                        expect: None,
                    },
                    &self.person.timezone,
                )
                .unwrap();
            if file.agreed {
                self.vault.agree_period_plan(entry.id, file.day, entry.updated_at).unwrap();
            }
        }
        self.life.plans = later;
    }

    /// The day's blocks, once the tasks they are for are there. Saving one
    /// settles it by the machine's clock, which is past every day here, so
    /// they are settled again by this one.
    fn bring_blocks(&mut self, now: Timestamp) {
        let then = self.long_ago();
        let mut later = Vec::new();
        for file in std::mem::take(&mut self.life.blocks) {
            let task = file.task.as_ref().map(|id| self.tasks.get(id));
            let subject = match task {
                None => BlockSubject::Adhoc,
                Some(Some(task)) => BlockSubject::Task { id: task.id },
                Some(None) => {
                    later.push(file);
                    continue;
                }
            };
            let mut block = TimeBlock::new(
                subject,
                self.at(file.start),
                file.minutes,
                self.person.timezone.as_str(),
            );
            block.title = file.title.clone();
            (block.created_at, block.updated_at) = (then, then);
            self.vault.save_block(&block).unwrap();
        }
        self.life.blocks = later;
        self.vault.settle_blocks(now, None).unwrap();
    }

    /// A forecast of our own: the same for everybody, a wet day in the middle.
    /// Without it a brief asks a real one for a city.
    fn forecast(&self, now: Timestamp) {
        use jatayu_core::weather::{Day, Report, UnitLabels};
        let miles = self.person.timezone.starts_with("America/")
            && self.person.timezone != "America/Toronto";
        let warm = |c: f64| Some(if miles { c * 9.0 / 5.0 + 32.0 } else { c });
        let today = self.day(now);
        let days = (0..9)
            .map(|n| {
                let date = today.checked_add(jiff::Span::new().days(n)).unwrap();
                let wet = date.weekday() == jiff::civil::Weekday::Wednesday;
                Day {
                    date: date.to_string(),
                    condition: if wet { "Rain" } else { "Partly cloudy" }.into(),
                    high: warm(if wet { 9.0 } else { 12.0 }),
                    low: warm(4.0),
                    precipitation_chance: Some(if wet { 80 } else { 10 }),
                    precipitation: Some(if wet && !miles { 9.0 } else { 0.0 }),
                    wind_max: Some(14.0),
                    wind_gusts_max: Some(24.0),
                    wind_direction_dominant: None,
                    wind_direction_dominant_compass: None,
                    sunrise: None,
                    sunset: None,
                }
            })
            .collect();
        let units = if miles {
            UnitLabels { temperature: "°F", wind: "mph", precipitation: "in" }
        } else {
            UnitLabels { temperature: "°C", wind: "km/h", precipitation: "mm" }
        };
        self.svc.weather_cache_put(
            &self.person.city,
            Report {
                place: self.person.city.clone(),
                latitude: 0.0,
                longitude: 0.0,
                timezone: self.person.timezone.clone(),
                units,
                current: None,
                days,
                air_quality: None,
            },
        );
    }

    /// How many messages the files hold, and how many are in the vault.
    pub fn counts(&self) -> (usize, usize) {
        (self.mail.threads.iter().map(|t| t.messages.len()).sum(), self.stored.len())
    }

    /// The threads whose newest message, so far, is somebody else's and still
    /// in the Inbox.
    pub fn waiting_in_the_inbox(&self) -> Vec<String> {
        self.mail
            .threads
            .iter()
            .enumerate()
            .filter(|(_, thread)| thread.place == "inbox")
            .filter(|(t, thread)| {
                (0..thread.messages.len())
                    .rfind(|m| self.stored.contains(&(*t, *m)))
                    .is_some_and(|m| !is_me(&thread.messages[m].from))
            })
            .map(|(_, thread)| thread.id.clone())
            .collect()
    }
}

/// `me`, or `me:` and an alias. Not `meera`.
fn is_me(who: &str) -> bool {
    who == "me" || who.starts_with("me:")
}

/// `Name <address>`, or the address alone.
fn shown(who: &Address) -> String {
    if who.name.is_empty() { who.email.clone() } else { format!("{} <{}>", who.name, who.email) }
}

fn answer(said: Option<&str>, mine: bool) -> AttendeeResponse {
    match said {
        Some("accepted") => AttendeeResponse::Accepted,
        Some("tentative") => AttendeeResponse::Tentative,
        Some("declined") => AttendeeResponse::Declined,
        _ if mine => AttendeeResponse::Accepted,
        _ => AttendeeResponse::NeedsAction,
    }
}

/// A signature as an account keeps it: one paragraph, a line each.
fn signature(plain: &str) -> String {
    if plain.trim().is_empty() {
        return String::new();
    }
    let lines: Vec<String> =
        plain.lines().map(|line| jatayu_core::markup::escape_html(line).to_string()).collect();
    format!("<p>{}</p>", lines.join("<br>"))
}

fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "csv" => "text/csv",
        _ => "application/octet-stream",
    }
}
