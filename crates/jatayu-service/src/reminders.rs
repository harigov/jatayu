//! Reminders: a task's [`remind_at`](jatayu_core::Task::remind_at) coming
//! round, on the scheduler's minute.
//!
//! What happens then depends on whose task it is.
//!
//! - **The person's.** They are sent the task -- on the desktop, on their
//!   phone, or both, as [`ReminderSettings::yours`] says. No model is asked
//!   anything: a reminder is the one thing here that must not fail the way a
//!   routine can, and "Call the dentist" needs no writing.
//! - **The assistant's.** It starts on it: a [`JobKind::Task`] is queued for
//!   the job worker, which does the task with the assistant's tools and sends
//!   what it did as [`ReminderSettings::assistants`] says -- see
//!   `jobs::task`. Late or not: the work is still owed.
//!
//! Either way the task is stamped [`reminded_at`](jatayu_core::Task::reminded_at)
//! before anything is sent, so a reminder goes once: a crash between the
//! stamp and the send loses one rather than repeating it every minute.
//!
//! # Late
//!
//! The app may have been shut, or the machine asleep, when a reminder came
//! due. One of theirs less than [`MISSED_AFTER`] late is still sent, saying
//! when it was for; anything older is stamped and left, because a week of
//! reminders arriving at once the morning somebody opens their laptop is
//! noise, and the tasks themselves are still there to be seen. The
//! assistant's own task is started however late, and told so.
//!
//! # On their phone
//!
//! The app on their phone takes it as a notification when it can be reached
//! ([`Service::tell_phone`]); otherwise the desktop has it.
//!
//! The phone apps also schedule what is coming up by themselves
//! ([`for_phone`]), so that they are told with this computer off or asleep.
//! An iPhone says which it has, and those are not pushed to it as well. An
//! Android phone is pushed them all the same, and shows each once, by its key
//! and moment, whichever comes first. It says which it has too, and is told of
//! those no longer coming ([`Service::withdraw_phone_reminders`]).
//!
//! [`ReminderSettings::yours`]: jatayu_core::ReminderSettings::yours
//! [`ReminderSettings::assistants`]: jatayu_core::ReminderSettings::assistants

use crate::ctx::Scope;
use crate::events::{Change, Kind, Level, Notification, Op};
use crate::service::{Service, blocking};
use jatayu_core::store::jobs::JobQuery;
use jatayu_core::store::tasks::TaskQuery;
use jatayu_core::text::time_of_day;
use jatayu_core::{Assignee, JobKind, ReminderSettings, ReminderTo, Task, Vault};
use jiff::{SignedDuration, Timestamp};
use serde::Serialize;
use std::sync::Arc;

/// How late a reminder may be and still be sent. A day: the evening's
/// reminder is still worth having the next morning, last week's is not.
pub const MISSED_AFTER: SignedDuration = SignedDuration::from_hours(24);

/// Where reminders go on this host. A phone holding its own vault is not a
/// desk anybody sits at, so there "this computer" means the phone too.
/// Nothing stored changes.
pub(crate) fn on_this_host(settings: ReminderSettings) -> ReminderSettings {
    routes_on(crate::host::capabilities().is_phone(), settings)
}

fn routes_on(phone: bool, mut settings: ReminderSettings) -> ReminderSettings {
    if phone {
        for to in [&mut settings.yours, &mut settings.assistants, &mut settings.time_sensitive] {
            if *to == ReminderTo::Desktop {
                *to = ReminderTo::Both;
            }
        }
    }
    settings
}

/// One pass: everything whose reminder is due, sent or started. Called by
/// the scheduler's tick, which has already checked the vault is open and
/// writable.
pub(crate) async fn sweep(service: &Arc<Service>) {
    let Some(vault) = service.get() else { return };
    let now = service.now();
    let found = blocking({
        let vault = vault.clone();
        move || Ok(take_due(&vault, now)?)
    })
    .await;
    let due = match found {
        Ok(due) => due,
        Err(e) => {
            tracing::warn!(error = %e.message, "could not look for reminders that are due");
            return;
        }
    };
    if due.changed {
        service.events().changed(Change::new(Kind::Task, Op::Updated));
    }
    if due.queued {
        service.events().changed(Change::new(Kind::Job, Op::Created));
        service.wake_jobs();
    }
    // Off the tick's path too: what a phone has scheduled may have been
    // finished, moved or deleted since it said.
    let phones = service.clone();
    tokio::spawn(async move { phones.withdraw_phone_reminders().await });
    for reminder in due.send {
        // Off the tick's path: pushing to a phone may take a moment, and the
        // routines due this same minute should not wait for it.
        let (service, vault) = (service.clone(), vault.clone());
        tokio::spawn(async move { send(&service, &vault, reminder, now).await });
    }
}

/// What [`take_due`] found to do.
#[derive(Default)]
struct Due {
    /// The person's reminders, to send.
    send: Vec<Reminder>,
    /// Whether any task was written.
    changed: bool,
    /// Whether any of the assistant's tasks was handed to the job worker.
    queued: bool,
}

/// A reminder of one of the person's tasks, as it is sent.
struct Reminder {
    task: Task,
    /// When it was for.
    at: Timestamp,
    to: ReminderTo,
}

/// Stamp every task whose reminder is due, and say what is to be done about
/// each: a reminder to send, or a job queued for one of the assistant's.
fn take_due(vault: &Vault, now: Timestamp) -> jatayu_core::Result<Due> {
    let mut due = Due::default();
    if !vault.supports_tasks() {
        return Ok(due);
    }
    let routes = on_this_host(vault.agent_settings().map(|s| s.reminders).unwrap_or_default());
    let query = TaskQuery { reminders_due_by: Some(now), ..TaskQuery::open() };
    for task in vault.tasks(&query)? {
        // One task that cannot be dealt with -- the vault locked half way,
        // a job that would not queue -- is left for the next minute, and
        // does not take the ones already stamped with it: those are sent.
        let id = task.id;
        if let Err(e) = take_one(vault, task, now, routes, &mut due) {
            tracing::warn!(task = %id, error = %e, "could not deal with a reminder that is due");
        }
    }
    Ok(due)
}

/// [`take_due`] for one task.
fn take_one(
    vault: &Vault,
    mut task: Task,
    now: Timestamp,
    routes: ReminderSettings,
    due: &mut Due,
) -> jatayu_core::Result<()> {
    let Some(at) = task.next_reminder() else { return Ok(()) };
    match task.assignee {
        // The assistant's: queued, however late. The work is still owed, the
        // task is still open, and the job is told when it was meant for. Its
        // status moves when the job actually starts -- see `jobs::task` --
        // so one cancelled before then leaves nothing claiming to be under
        // way.
        Assignee::Assistant => {
            if !vault.supports_jobs() {
                return Ok(());
            }
            if !already_on_it(vault, &task)? {
                vault.queue_job(
                    JobKind::Task { task_id: task.id, title: task.title.clone() },
                    None,
                )?;
                due.queued = true;
            }
            stamp(vault, &mut task, now)?;
            due.changed = true;
        }
        Assignee::Owner => {
            stamp(vault, &mut task, now)?;
            due.changed = true;
            if now.duration_since(at) > MISSED_AFTER {
                tracing::info!(task = %task.id, "a reminder was missed by more than a day; not sent");
            } else {
                due.send.push(Reminder { at, to: routes.yours, task });
            }
        }
    }
    Ok(())
}

/// Write down that `task`'s reminder went out, as a change like any other --
/// its `updated_at` moves, so a proposal drafted against the task before
/// now is seen to be out of date rather than writing the stamp back out.
fn stamp(vault: &Vault, task: &mut Task, now: Timestamp) -> jatayu_core::Result<()> {
    task.reminded_at = Some(now);
    jatayu_core::Timestamped::touch(task);
    vault.save_task(task)
}

/// Whether a job for this task is already queued or running -- a second one
/// for the same task would do it twice.
fn already_on_it(vault: &Vault, task: &Task) -> jatayu_core::Result<bool> {
    Ok(vault.jobs(&JobQuery::unfinished())?.iter().any(|job| job.kind.task_id() == Some(task.id)))
}

/// Send one reminder where it is to go: for their phone, the app on it, else
/// the desktop. A phone that does not take it leaves the reminder on the
/// desktop, so it is never lost.
async fn send(service: &Arc<Service>, vault: &Arc<Vault>, reminder: Reminder, now: Timestamp) {
    let zone = vault
        .agent_settings()
        .map(|s| s.now().time_zone().clone())
        .unwrap_or(jiff::tz::TimeZone::UTC);
    let hour24 = vault.hour24();
    let late = (now.duration_since(reminder.at) > SignedDuration::from_mins(5))
        .then(|| time_of_day(reminder.at.to_zoned(zone.clone()).time(), hour24));
    let detail = detail(&reminder.task, late.as_deref(), now, &zone, hour24);
    let notice = notice(&reminder.task, &detail, reminder.at);
    let mut desktop = reminder.to.desktop();
    // The moment is theirs: it sounds in quiet hours, as it would here.
    if reminder.to.phone() && !service.tell_phone(&notice, None, false).await {
        tracing::info!(task = %reminder.task.id, "a reminder went to the desktop instead");
        desktop = true;
    }
    if desktop {
        service.raise(notice);
    }
}

/// A reminder of `task` set for `at`, as a notification with `detail` under
/// its title.
fn notice(task: &Task, detail: &str, at: Timestamp) -> Notification {
    let notice = Notification::new(Level::Info, task.title.trim())
        .domain(Scope::Tasks)
        .for_user()
        .key(format!("reminder:{}", task.id))
        .at(at);
    // Nothing to add to its title: say what it is, so no phone shows an empty
    // line under it.
    notice.body(if detail.is_empty() { "Reminder." } else { detail })
}

/// What the one asking for the phone's list may see.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MayHear {
    pub tasks: bool,
    pub calendars: bool,
    pub health: bool,
}

/// Before a dose on a paired phone's list: the dose may have been logged on
/// the computer since, and the phone not opened to hear of it.
const IF_NOT_TAKEN: &str = "If you haven’t taken it yet.";

/// A reminder for the app on the person's phone to show by itself when its
/// moment comes, so it is told with this computer off too. What it says is
/// what this computer would have sent then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneReminder {
    pub key: String,
    pub at: Timestamp,
    pub title: String,
    pub body: Option<String>,
    /// Where a tap goes in the app.
    pub url: String,
    /// Its words are private: a phone that hides those shows the title and a
    /// phrase of ours.
    pub private: bool,
    /// Its moment is in their quiet hours: shown without a sound.
    pub quiet: bool,
}

impl PhoneReminder {
    pub(crate) fn of(notification: &Notification, at: Timestamp) -> Self {
        let notice = crate::notices::sink::notice_of(notification, at);
        let payload = crate::notices::channels::push_payload(&notice);
        PhoneReminder {
            key: payload.tag,
            at,
            title: payload.title,
            private: !crate::notices::channels::may_show_words(notice.domain.as_deref()),
            quiet: false,
            body: payload.full.or(payload.body),
            // Its own address: what a phone shows by itself has no notice
            // for the page to look up.
            url: notice.address(),
        }
    }
}

/// How far ahead a phone is given its reminders: over a weekend away from
/// this computer. What changes here in the meantime the phone learns when the
/// app is next opened, so no further.
const PHONE_AHEAD: SignedDuration = SignedDuration::from_hours(3 * 24);

/// The person's own reminders coming up that go to their phone, soonest first:
/// tasks, deadlines, events and doses, as far as `may` allows.
pub(crate) fn for_phone(
    service: &Service,
    vault: &Vault,
    may: MayHear,
) -> jatayu_core::Result<Vec<PhoneReminder>> {
    let now = service.now();
    let until = now.checked_add(PHONE_AHEAD).unwrap_or(now);
    let zone = service.zone();
    let hour24 = vault.hour24();
    let routes = on_this_host(vault.agent_settings().map(|s| s.reminders).unwrap_or_default());
    // An app they switched off says nothing, here or there.
    let off = vault.apps_off();
    let off = |notice: &Notification| crate::notices::sink::switched_off(notice, &off);
    let mut out = Vec::new();
    let mut add = |notice: Notification| {
        if let Some(at) = notice.at.filter(|_| !off(&notice)) {
            out.push(PhoneReminder::of(&notice, at));
        }
    };
    if may.tasks && routes.yours.phone() && vault.supports_tasks() {
        let query = TaskQuery { reminders_due_by: Some(until), ..TaskQuery::open() };
        for task in vault.tasks(&query)? {
            let Some(at) = task.next_reminder() else { continue };
            if task.assignee == Assignee::Owner && at > now {
                add(notice(&task, &detail(&task, None, at, &zone, hour24), at));
            }
        }
    }
    if may.tasks && routes.time_sensitive.phone() && vault.supports_tasks() {
        crate::deadlines::coming(vault, now, until, &zone)?.into_iter().for_each(&mut add);
    }
    if may.health {
        let paired = !crate::host::capabilities().is_phone();
        for mut notice in crate::health::reminders::coming(vault, now, until)? {
            if paired {
                let due = notice.body.take().unwrap_or_default();
                notice.body = Some(format!("{IF_NOT_TAKEN} {due}"));
            }
            add(notice);
        }
    }
    if may.calendars && vault.supports_calendars() {
        let events = crate::arrivals::for_phone(vault, routes.events, now, until, &zone)?;
        out.extend(events.into_iter().filter(|(n, _)| !off(n)).map(|(_, reminder)| reminder));
    }
    out.sort_by(|a, b| (a.at, &a.key).cmp(&(b.at, &b.key)));
    out.truncate(crate::push::MAX_HELD);
    Ok(out)
}

/// The line under a reminder's title: when it is due, and when it was for if
/// it is late.
fn detail(
    task: &Task,
    late: Option<&str>,
    now: Timestamp,
    zone: &jiff::tz::TimeZone,
    hour24: bool,
) -> String {
    let mut parts = Vec::new();
    if let Some(day) = task.due_date {
        let today = now.to_zoned(zone.clone()).date();
        let when = match day {
            d if d == today => "today".to_string(),
            d if d < today => format!("was due {}", d.strftime("%a %-d %b")),
            d => d.strftime("%a %-d %b").to_string(),
        };
        let when = if when.starts_with("was") { when } else { format!("Due {when}") };
        match task.due_time {
            Some(time) => parts.push(format!("{when} at {}", time_of_day(time, hour24))),
            None => parts.push(when),
        }
    }
    if let Some(at) = late {
        parts.push(format!("This was for {at}"));
    }
    parts.join(" \u{b7} ")
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::events::{Change, EventSink};
    use jatayu_core::notice::Channel;
    use std::sync::Mutex;

    /// What the service said to the outside, behind the router's sink.
    #[derive(Clone, Default)]
    struct Told(Arc<Mutex<Vec<Notification>>>);

    impl EventSink for Told {
        fn notify(&self, notification: Notification) {
            self.0.lock().unwrap().push(notification);
        }
        fn changed(&self, _: Change) {}
    }

    /// A service with an open vault.
    fn setup() -> (tempfile::TempDir, Arc<Service>, Arc<Vault>, Told) {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig {
            password: Some("correct horse battery".into()),
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            ..Default::default()
        };
        let told = Told::default();
        let service = Arc::new(Service::new());
        service.set_events(Arc::new(told.clone()));
        let vault = service.set(jatayu_vault::create(dir.path(), config).unwrap());
        (dir, service, vault, told)
    }

    async fn remind(service: &Arc<Service>, vault: &Arc<Vault>, to: ReminderTo) {
        let now = Timestamp::now();
        let reminder = Reminder { task: Task::new("Call the dentist"), at: now, to };
        send(service, vault, reminder, now).await;
    }

    #[tokio::test]
    async fn a_phone_is_given_the_reminders_that_go_to_it() {
        let (_dir, service, vault, _) = setup();
        let now = service.now();
        let soon = now + SignedDuration::from_hours(2);
        let task = |title: &str, at: Timestamp| {
            let mut task = Task::new(title);
            task.created_at = now - SignedDuration::from_hours(1);
            task.remind_at = Some(at);
            vault.save_task(&task).unwrap();
            task
        };
        let dentist = task("Call the dentist", soon);
        task("Next month", now + SignedDuration::from_hours(30 * 24));
        task("Already due", now - SignedDuration::from_mins(1));
        let mut theirs = task("The assistant's", soon);
        theirs.assignee = Assignee::Assistant;
        vault.save_task(&theirs).unwrap();

        let may = MayHear { tasks: true, calendars: true, health: true };
        let list = || for_phone(&service, &vault, may).unwrap();
        assert_eq!(list(), [], "reminders go to the desktop until somebody says otherwise");
        let mut settings = vault.agent_settings().unwrap();
        settings.reminders.yours = ReminderTo::Both;
        vault.save_agent_settings(&settings).unwrap();
        let given = list();
        assert_eq!(given.len(), 1, "{given:?}");
        assert_eq!(given[0].key, format!("reminder:{}", dentist.id));
        assert_eq!((given[0].title.as_str(), given[0].at), ("Call the dentist", soon));
        assert!(!given[0].private);
        let others = MayHear { tasks: false, ..may };
        assert_eq!(for_phone(&service, &vault, others).unwrap(), [], "not its to see");
    }

    #[test]
    fn this_computer_is_the_phone_too_only_on_a_phone_with_its_own_vault() {
        let settings = ReminderSettings::default();
        assert_eq!(routes_on(false, settings), settings);
        let on_phone = routes_on(true, settings);
        assert_eq!(on_phone.yours, ReminderTo::Both);
        assert_eq!(on_phone.assistants, ReminderTo::Phone, "a choice of the phone stands");
        assert_eq!(on_phone.time_sensitive, ReminderTo::Both);
    }

    #[test]
    fn a_phone_is_given_the_deadline_mornings_still_to_come() {
        let (_dir, service, vault, _) = setup();
        let now = service.now();
        let mut task = Task::new("File taxes");
        task.created_at = now - SignedDuration::from_hours(1);
        task.time_sensitive = true;
        task.due_date = now.to_zoned(service.zone()).date().tomorrow().ok();
        vault.save_task(&task).unwrap();
        let may = MayHear { tasks: true, calendars: false, health: false };
        let given = for_phone(&service, &vault, may).unwrap();
        assert!(!given.is_empty());
        for one in &given {
            assert_eq!(one.key, format!("deadline:{}", task.id));
            assert!(one.at > now && one.at <= now + PHONE_AHEAD, "{one:?}");
        }
        task.nudged_at = Some(now + PHONE_AHEAD);
        vault.save_task(&task).unwrap();
        assert_eq!(for_phone(&service, &vault, may).unwrap(), [], "already sent");
    }

    #[test]
    fn a_dose_is_given_to_a_paired_phone_as_a_question_and_only_to_who_may_hear() {
        let (_dir, service, vault, _) = setup();
        let at = service.now() + SignedDuration::from_hours(2);
        let now = service.now();
        let medication = serde_json::from_value(serde_json::json!({
            "id": jatayu_core::id::MedicationId::new(),
            "name": "Metformin",
            "schedule": {
                "type": "daily",
                "times": [at.to_zoned(vault.zone()).strftime("%H:%M:00").to_string()],
            },
            "createdAt": now,
            "updatedAt": now,
        }))
        .unwrap();
        vault.save_medication(&medication).unwrap();
        let may = MayHear { tasks: false, calendars: false, health: true };
        let given = for_phone(&service, &vault, may).unwrap();
        assert!(!given.is_empty());
        assert_eq!(given[0].title, "Time for Metformin");
        let body = given[0].body.as_deref().unwrap_or_default();
        assert!(body.starts_with("If you haven’t taken it yet. Due at "), "{body}");
        let deaf = MayHear { health: false, ..may };
        assert_eq!(for_phone(&service, &vault, deaf).unwrap(), []);
    }

    #[tokio::test]
    async fn a_reminder_for_the_phone_is_a_push_when_the_app_takes_it() {
        let (_dir, service, vault, told) = setup();
        let apple = crate::push::testing::phone_app(&service, 200).await;
        remind(&service, &vault, ReminderTo::Phone).await;
        assert_eq!(apple.titles(), ["Call the dentist"]);
        assert!(told.0.lock().unwrap().is_empty(), "no desktop notification");
    }

    #[tokio::test]
    async fn a_reminder_for_both_is_one_push_one_notification_and_one_notice() {
        let (_dir, service, vault, told) = setup();
        let apple = crate::push::testing::phone_app(&service, 200).await;
        remind(&service, &vault, ReminderTo::Both).await;
        crate::notices::run::pass(&service).await;
        crate::notices::run::pass(&service).await;
        assert_eq!(apple.titles(), ["Call the dentist"], "pushed once");
        assert_eq!(told.0.lock().unwrap().len(), 1);
        let notices = service.notices_now();
        assert_eq!(notices.len(), 1, "{notices:?}");
        let channels: Vec<_> = notices[0].deliveries.iter().map(|d| d.channel).collect();
        assert!(channels.contains(&Channel::Push), "{channels:?}");
        assert!(channels.contains(&Channel::Desktop), "{channels:?}");
    }

    #[tokio::test]
    async fn a_reminder_apple_refuses_goes_to_the_desktop() {
        let (_dir, service, vault, told) = setup();
        crate::push::testing::phone_app(&service, 400).await;
        remind(&service, &vault, ReminderTo::Phone).await;
        assert_eq!(told.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_line_under_says_when_it_is_due_and_when_it_was_for() {
        let zone = jiff::tz::TimeZone::UTC;
        let today = Timestamp::now().to_zoned(zone.clone()).date();
        let mut task = Task::new("Call the dentist");
        assert_eq!(detail(&task, None, Timestamp::now(), &zone, false), "");
        task.due_date = Some(today);
        task.due_time = Some(jiff::civil::time(17, 0, 0, 0));
        assert_eq!(detail(&task, None, Timestamp::now(), &zone, false), "Due today at 5:00 pm");
        assert_eq!(
            detail(&task, Some("9:00 am"), Timestamp::now(), &zone, false),
            "Due today at 5:00 pm \u{b7} This was for 9:00 am"
        );
    }
}
