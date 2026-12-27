//! Dose reminders and quiet-source notices, swept every minute by
//! `scheduler::tick` beside the task reminders.
//!
//! A due time is announced once, in the minute it falls due (or the first
//! sweep after, within five minutes -- a machine that slept through a dose
//! does not announce it an hour late). What was announced is remembered in
//! memory for the day; a restart within those five minutes may announce
//! once more, which is the better failure. A phone or fetched source quiet
//! for longer than `HealthSettings::stale_hours` gets one notice per quiet
//! spell. A body check-in reminder comes once a week, any daytime of the
//! week, and the notices kept in the vault stop a restart saying it again.
//!
//! Nothing here is a clinical alarm. A reminder says it is time for a
//! medication the person asked to be reminded of, by the name they gave it;
//! it never says what to take, or that a dose was missed. Names reach the
//! notification and nowhere else -- the log is told how many and what went
//! wrong, never which.

use crate::ctx::Scope;
use crate::events::{Level, Notification};
use crate::health::connectors;
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::health::{DueDose, HealthSource};
use jatayu_core::id::{BodyCheckinId, MedicationId};
use jatayu_core::notice::source_for_key;
use jatayu_core::text::time_of_day;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// How late a due time may be and still be announced.
const WINDOW: SignedDuration = SignedDuration::from_mins(5);

/// How long what was announced is remembered. Longer than the window by far
/// -- an entry only has to outlive the minutes it could be announced again
/// in -- and short enough that a long-running process does not collect them.
const REMEMBER: SignedDuration = SignedDuration::from_hours(24);

/// One pass. Never fails the scheduler: what goes wrong is logged.
pub async fn sweep(svc: &Arc<Service>, vault: &Arc<Vault>, now: Timestamp) {
    let looked = blocking({
        let vault = vault.clone();
        let svc = svc.clone();
        move || Ok(look(&vault, &svc.state.health_announced, now))
    })
    .await;
    let notices = match looked {
        Ok(notices) => notices,
        Err(e) => {
            tracing::warn!(code = %e.code, "could not look for doses and quiet sources");
            return;
        }
    };
    for notice in notices {
        svc.raise(notice);
    }
}

/// Everything to say this minute. A failure to look at one thing is logged
/// and does not cost the other.
fn look(vault: &Vault, memory: &Announced, now: Timestamp) -> Vec<Notification> {
    if !vault.supports_health() {
        return Vec::new();
    }
    let settings = match vault.health_settings() {
        Ok(settings) => settings,
        Err(e) => {
            tracing::warn!(code = e.code(), "could not read the health settings for reminders");
            return Vec::new();
        }
    };
    let tz = vault.zone_name();
    let zone = TimeZone::get(&tz).unwrap_or(TimeZone::UTC);
    let mut announced = memory.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let announced = announced.get_or_insert_with(HashMap::new);
    announced.retain(|_, at| now.duration_since(*at) < REMEMBER);

    let hour24 = vault.hour24();
    let mut notices = Vec::new();
    if settings.dose_reminders {
        match due_doses(vault, now, &tz, &zone) {
            Ok(due) => notices.extend(dose_notices(&due.0, &due.1, now, &zone, hour24, announced)),
            Err(e) => tracing::warn!(code = e.code(), "could not look for doses that are due"),
        }
    }
    if settings.stale_hours > 0 {
        match vault.health_sources() {
            Ok(sources) => {
                let after = settings.stale_hours;
                notices.extend(quiet_notices(&sources, after, now, &zone, hour24, announced))
            }
            Err(e) => tracing::warn!(code = e.code(), "could not look for quiet health sources"),
        }
    }
    if let Some(notice) =
        body_checkin_notice(vault, settings.body_checkin_weeks, now, &zone, announced)
    {
        notices.push(notice);
    }
    notices
}

/// The newest check-in's reminder, when one is due and has not been told
/// this week.
fn body_checkin_notice(
    vault: &Vault,
    every_weeks: u8,
    now: Timestamp,
    zone: &TimeZone,
    announced: &mut HashMap<String, Timestamp>,
) -> Option<Notification> {
    if every_weeks == 0 {
        return None;
    }
    let newest = match vault.list_body_checkins(None, None) {
        Ok(checkins) => checkins.into_iter().max_by_key(|c| c.at)?,
        Err(e) => {
            tracing::warn!(code = e.code(), "could not look for body check-ins to remind about");
            return None;
        }
    };
    let (weeks, key) = body_checkin_due(newest.id, newest.at, every_weeks, now, zone)?;
    let told = |key: &str| match vault.notice_log() {
        Ok(log) => log.notices.iter().any(|n| n.key.as_deref() == Some(key)),
        Err(e) => {
            // Not said rather than said twice; the next day asks again.
            tracing::warn!(code = e.code(), "could not read the notices for a check-in reminder");
            true
        }
    };
    if !first_telling(&key, now, announced, told) {
        return None;
    }
    Some(
        Notification::new(Level::Info, "Time for a body check-in")
            .body(format!("It has been {weeks} weeks. A few photos keep your progress going."))
            .domain(Scope::Health)
            .for_user()
            .key(key),
    )
}

/// Whether `key` is told now, for the first time. This process remembers
/// what it told for a day ([`REMEMBER`]); past that, or after a restart,
/// the notices the router keeps in the vault say whether it was told
/// already (`told`). Their 500 are some weeks of even a busy mailbox.
fn first_telling(
    key: &str,
    now: Timestamp,
    announced: &mut HashMap<String, Timestamp>,
    told: impl FnOnce(&str) -> bool,
) -> bool {
    if announced.contains_key(key) {
        return false;
    }
    announced.insert(key.to_string(), now);
    !told(key)
}

/// Whether a check-in is due a reminder: at least `every_weeks` weeks have
/// passed since `newest`, on the person's calendar, and it is daytime.
/// Answers the whole weeks since the check-in and the key.
///
/// Any day of a week is due, so a machine that is off on the check-in's
/// weekday still says it later that week; the key names the week, so it
/// is said once a week until the person checks in again.
fn body_checkin_due(
    id: BodyCheckinId,
    newest: Timestamp,
    every_weeks: u8,
    now: Timestamp,
    zone: &TimeZone,
) -> Option<(u32, String)> {
    if every_weeks == 0 {
        return None;
    }
    let local = now.to_zoned(zone.clone());
    let days = local.date().since(newest.to_zoned(zone.clone()).date()).ok()?.get_days();
    let weeks = u32::try_from(days / 7).ok()?;
    if days < 0 || weeks < u32::from(every_weeks) || !DAYTIME.contains(&local.hour()) {
        return None;
    }
    Some((weeks, format!("body-checkin:{id}:{weeks}")))
}

/// The hours a check-in reminder may come in: not before breakfast, and not
/// after the 22:00 the notices take for night when quiet hours are off.
const DAYTIME: std::ops::Range<i8> = 9..22;

/// Every due time that could be announced now, with the medications that
/// asked for reminders. Today's, and yesterday's when the window reaches back
/// across midnight in `tz`.
fn due_doses(
    vault: &Vault,
    now: Timestamp,
    tz: &str,
    zone: &TimeZone,
) -> jatayu_core::Result<(Vec<DueDose>, HashSet<MedicationId>)> {
    let today = now.to_zoned(zone.clone()).date();
    let earliest = now.checked_sub(WINDOW).unwrap_or(now).to_zoned(zone.clone()).date();
    let mut due = vault.doses_due(today, tz)?;
    if earliest != today {
        due.extend(vault.doses_due(earliest, tz)?);
    }
    let remind = vault.list_medications()?.into_iter().filter(|m| m.remind).map(|m| m.id).collect();
    Ok((due, remind))
}

/// The reminders to send for `due` right now, each at most once.
///
/// A due time is announced when it is not more than [`WINDOW`] ago, has
/// nothing logged against it, and belongs to a medication that asked for
/// reminders; `announced` is what stops the next minute saying it again.
fn dose_notices(
    due: &[DueDose],
    remind: &HashSet<MedicationId>,
    now: Timestamp,
    zone: &TimeZone,
    hour24: bool,
    announced: &mut HashMap<String, Timestamp>,
) -> Vec<Notification> {
    let mut notices = Vec::new();
    for dose in due {
        let age = now.duration_since(dose.due_at);
        if dose.dose.is_some()
            || !remind.contains(&dose.medication_id)
            || age.is_negative()
            || age > WINDOW
        {
            continue;
        }
        let notice = dose_notice(dose, zone, hour24);
        let Some(key) = notice.key.clone() else { continue };
        if announced.insert(key, dose.due_at).is_some() {
            continue;
        }
        notices.push(notice);
    }
    notices
}

/// The reminder of one due time.
fn dose_notice(dose: &DueDose, zone: &TimeZone, hour24: bool) -> Notification {
    let at = time_of_day(dose.due_at.to_zoned(zone.clone()).time(), hour24);
    Notification::new(Level::Info, format!("Time for {}", dose.name.trim()))
        .body(format!("Due at {at}"))
        .domain(Scope::Health)
        .for_user()
        .key(format!("dose:{}:{}", dose.medication_id, dose.due_at.as_second()))
        .at(dose.due_at)
}

/// The dose reminders between `now` and `until`, for the phone to show by
/// itself. None with dose reminders off, or muted: what the router would not
/// send from here, the phone does not say either.
pub(crate) fn coming(
    vault: &Vault,
    now: Timestamp,
    until: Timestamp,
) -> jatayu_core::Result<Vec<Notification>> {
    let mut notices = Vec::new();
    if !vault.supports_health() || !vault.health_settings()?.dose_reminders {
        return Ok(notices);
    }
    let source = source_for_key(Some("dose:"), Some(Scope::Health.as_str()));
    if vault.notice_settings()?.pref(source).is_some_and(|p| p.muted) {
        return Ok(notices);
    }
    let tz = vault.zone_name();
    let zone = TimeZone::get(&tz).unwrap_or(TimeZone::UTC);
    let remind: HashSet<MedicationId> =
        vault.list_medications()?.into_iter().filter(|m| m.remind).map(|m| m.id).collect();
    let hour24 = vault.hour24();
    let mut day = now.to_zoned(zone.clone()).date();
    let last = until.to_zoned(zone.clone()).date();
    while day <= last {
        for dose in vault.doses_due(day, &tz)? {
            let coming = dose.due_at > now && dose.due_at <= until;
            if coming && dose.dose.is_none() && remind.contains(&dose.medication_id) {
                notices.push(dose_notice(&dose, &zone, hour24));
            }
        }
        let Ok(next) = day.tomorrow() else { break };
        day = next;
    }
    Ok(notices)
}

/// One notice a day for each source that sends by itself -- Health Auto
/// Export, this app's own phone build reading Apple Health or Health
/// Connect, or a connector fetching on a timer ([`arrives_unasked`]) -- that
/// has not been heard from for `stale_hours`. A paused source is quiet on purpose and is left
/// alone -- a phone's own source is paused when Health is turned off on the
/// phone, so stopping it there is never reported as it going quiet -- and
/// one never heard from counts from when it was set up.
///
/// [`arrives_unasked`]: jatayu_core::health::HealthSource::arrives_unasked
fn quiet_notices(
    sources: &[HealthSource],
    stale_hours: u32,
    now: Timestamp,
    zone: &TimeZone,
    hour24: bool,
    announced: &mut HashMap<String, Timestamp>,
) -> Vec<Notification> {
    let after = SignedDuration::from_hours(i64::from(stale_hours));
    let mut notices = Vec::new();
    for source in sources {
        if !source.arrives_unasked() || source.paused {
            continue;
        }
        let heard = source.heard_at().unwrap_or(source.created_at);
        if now.duration_since(heard) <= after {
            continue;
        }
        // Once per quiet spell for a phone or fetched source: one that went
        // quiet because it was paired again, Jatayu taken off it, or a sensor
        // that ended and was not replaced leaves a source that will never
        // hear from it again, and a notice every day for ever would be noise.
        // Keyed by when it was last heard from, so the next spell -- after it
        // sent something -- is told too.
        let key = format!("health-stale:{}:{}", source.id, heard.as_second());
        // A fetched source is fetched by this application, so its silence is
        // the device's or the sharing's, and a sign-in that stopped working
        // is said on its own (`connectors::fetcher`), not here. Left before
        // the spell is marked told, so that it is told once signing in again
        // brings nothing.
        if source.fetched && source.status.needs_sign_in {
            continue;
        }
        if announced.insert(key.clone(), now).is_some() {
            continue;
        }
        let heard_at = heard.to_zoned(zone.clone());
        let since =
            format!("{}, {}", heard_at.strftime("%a %-d %b"), time_of_day(heard_at.time(), hour24));
        // Its words are its connector's.
        if source.fetched {
            let info = connectors::registry().get(&source.connector).map(|e| &e.info);
            let what = info.map(|i| i.quiet_words.trim()).filter(|w| !w.is_empty());
            let mut notice = Notification::new(
                Level::Info,
                format!(
                    "No {} from {} since {since}",
                    what.unwrap_or("readings"),
                    source.name.trim()
                ),
            )
            .domain(Scope::Health)
            .for_user()
            .key(key);
            if let Some(hint) = info.map(|i| i.quiet_hint.trim()).filter(|h| !h.is_empty()) {
                notice = notice.body(hint);
            }
            notices.push(notice);
            continue;
        }
        // What usually stops it: the phone app sends while it runs (and in
        // the background when iOS allows), or its access to health data may
        // have been turned off.
        let why = "Open Jatayu on your phone and check it can still read your health data.";
        notices.push(
            Notification::new(Level::Info, format!("No health data from your phone since {since}"))
                .body(format!("{} has sent nothing since. {why}", source.name.trim()))
                .domain(Scope::Health)
                .for_user()
                .key(key),
        );
    }
    notices
}

/// What has been announced, by notification key, and the time each was for.
/// One per person's `Service`: it was a `static`, which on a server holding
/// several people would have grown with all of their keys and outlived each
/// of their sessions.
#[derive(Default)]
pub struct Announced(Mutex<Option<HashMap<String, Timestamp>>>);

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::health::{Connector, Dose, SourceStatus};

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn due(medication: MedicationId, name: &str, due_at: Timestamp) -> DueDose {
        DueDose { medication_id: medication, name: name.into(), due_at, dose: None, overdue: false }
    }

    fn asked(ids: &[MedicationId]) -> HashSet<MedicationId> {
        ids.iter().copied().collect()
    }

    fn source(connector: Connector, last: Option<Timestamp>, created: Timestamp) -> HealthSource {
        HealthSource {
            id: jatayu_core::id::HealthSourceId::new(),
            connector,
            name: "Phone".into(),
            paused: false,
            status: SourceStatus { last_received_at: last, ..SourceStatus::default() },
            token_id: String::new(),
            fetched: false,
            created_at: created,
            updated_at: created,
        }
    }

    #[test]
    fn a_dose_falling_due_this_minute_is_announced_by_name_and_keyed() {
        let medication = MedicationId::new();
        let now = at("2026-11-15T08:00:30Z");
        let due_at = at("2026-11-15T08:00:00Z");
        let mut announced = HashMap::new();
        let notices = dose_notices(
            &[due(medication, "Levothyroxine", due_at)],
            &asked(&[medication]),
            now,
            &TimeZone::UTC,
            false,
            &mut announced,
        );
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "Time for Levothyroxine");
        assert_eq!(notices[0].at, Some(due_at), "what a phone knows it by");
        assert_eq!(notices[0].body.as_deref(), Some("Due at 8:00 am"));
        assert_eq!(
            notices[0].key,
            Some(format!("dose:{medication}:{}", due_at.as_second())),
            "keyed by the medication and the due time"
        );
    }

    #[test]
    fn a_dose_is_announced_once_however_many_minutes_it_stays_in_the_window() {
        let medication = MedicationId::new();
        let due_at = at("2026-11-15T08:00:00Z");
        let mut announced = HashMap::new();
        let list = [due(medication, "Metformin", due_at)];
        let remind = asked(&[medication]);
        let mut sweep = |now: &str| {
            dose_notices(&list, &remind, at(now), &TimeZone::UTC, false, &mut announced).len()
        };
        let counts = (sweep("2026-11-15T08:01:00Z"), sweep("2026-11-15T08:02:00Z"));
        assert_eq!(counts, (1, 0));
    }

    #[test]
    fn a_dose_not_yet_due_or_more_than_five_minutes_late_is_left_alone() {
        let medication = MedicationId::new();
        let due_at = at("2026-11-15T08:00:00Z");
        let list = [due(medication, "Metformin", due_at)];
        let remind = asked(&[medication]);
        for now in ["2026-11-15T07:59:59Z", "2026-11-15T08:05:01Z", "2026-11-15T09:00:00Z"] {
            let mut announced = HashMap::new();
            let notices =
                dose_notices(&list, &remind, at(now), &TimeZone::UTC, false, &mut announced);
            assert!(notices.is_empty(), "announced at {now}");
            assert!(announced.is_empty(), "remembered what it did not say at {now}");
        }
    }

    #[test]
    fn a_dose_already_taken_or_not_asked_about_is_not_announced() {
        let (asked_for, silent) = (MedicationId::new(), MedicationId::new());
        let due_at = at("2026-11-15T08:00:00Z");
        let mut taken = due(asked_for, "Metformin", due_at);
        let now = at("2026-11-15T08:01:00Z");
        taken.dose = Some(
            serde_json::from_value::<Dose>(serde_json::json!({
                "id": jatayu_core::id::DoseId::new(),
                "medicationId": asked_for,
                "at": now,
                "createdAt": now,
                "updatedAt": now,
            }))
            .unwrap(),
        );
        let untaken_but_silent = due(silent, "Vitamin D", due_at);
        let mut announced = HashMap::new();
        let notices = dose_notices(
            &[taken, untaken_but_silent],
            &asked(&[asked_for]),
            now,
            &TimeZone::UTC,
            false,
            &mut announced,
        );
        assert!(notices.is_empty(), "{:?}", notices.iter().map(|n| &n.title).collect::<Vec<_>>());
    }

    #[test]
    fn a_dose_is_shown_at_the_local_time_it_was_for() {
        let medication = MedicationId::new();
        let zone = TimeZone::get("America/Los_Angeles").unwrap();
        // 16:00 UTC is 8:00 in Los Angeles in November.
        let due_at = at("2026-11-15T16:00:00Z");
        let mut announced = HashMap::new();
        let notices = dose_notices(
            &[due(medication, "Levothyroxine", due_at)],
            &asked(&[medication]),
            at("2026-11-15T16:00:10Z"),
            &zone,
            false,
            &mut announced,
        );
        assert_eq!(notices[0].body.as_deref(), Some("Due at 8:00 am"));
    }

    #[test]
    fn a_source_quiet_past_the_limit_is_said_once_per_spell() {
        let now = at("2026-11-15T12:00:00Z");
        let heard = Some(at("2026-11-14T06:00:00Z"));
        let quiet = source(Connector::APPLE_HEALTH, heard, at("2026-10-01T00:00:00Z"));
        let list = std::slice::from_ref(&quiet);
        let mut announced = HashMap::new();
        let first = quiet_notices(list, 24, now, &TimeZone::UTC, false, &mut announced);
        assert_eq!(first.len(), 1);
        let title = &first[0].title;
        assert!(title.starts_with("No health data from your phone since"), "{title}");
        let spell = at("2026-11-14T06:00:00Z").as_second();
        assert_eq!(first[0].key, Some(format!("health-stale:{}:{spell}", quiet.id)));
        let evening = at("2026-11-15T18:00:00Z");
        let later = quiet_notices(list, 24, evening, &TimeZone::UTC, false, &mut announced);
        assert!(later.is_empty(), "said again the same spell");
        let tomorrow = at("2026-11-16T12:00:00Z");
        let next_day = quiet_notices(list, 24, tomorrow, &TimeZone::UTC, false, &mut announced);
        assert!(next_day.is_empty(), "still the same spell");
        let later_heard = source(
            Connector::APPLE_HEALTH,
            Some(at("2026-11-16T06:00:00Z")),
            at("2026-10-01T00:00:00Z"),
        );
        let new_spell = quiet_notices(
            std::slice::from_ref(&later_heard),
            24,
            at("2026-11-18T12:00:00Z"),
            &TimeZone::UTC,
            false,
            &mut announced,
        );
        assert_eq!(new_spell.len(), 1, "a new spell after hearing from it is told");
    }

    #[test]
    fn a_source_heard_from_lately_paused_or_not_a_phone_is_not_quiet() {
        let now = at("2026-11-15T12:00:00Z");
        let long_ago = at("2026-10-01T00:00:00Z");
        let this_morning = Some(at("2026-11-15T06:00:00Z"));
        let recent = source(Connector::APPLE_HEALTH, this_morning, long_ago);
        let mut paused = source(Connector::APPLE_HEALTH, Some(long_ago), long_ago);
        paused.paused = true;
        let export = source(Connector::APPLE_EXPORT, Some(long_ago), long_ago);
        let manual = source(Connector::MANUAL, None, long_ago);
        let mut announced = HashMap::new();
        let list = [recent, paused, export, manual];
        let notices = quiet_notices(&list, 24, now, &TimeZone::UTC, false, &mut announced);
        assert!(notices.is_empty());
    }

    #[test]
    fn the_phones_own_sources_go_quiet() {
        let now = at("2026-11-15T12:00:00Z");
        let long_ago = at("2026-10-01T00:00:00Z");
        let heard = Some(at("2026-11-13T06:00:00Z"));
        let iphone = source(Connector::APPLE_HEALTH, heard, long_ago);
        let android = source(Connector::HEALTH_CONNECT, heard, long_ago);
        let mut paused = source(Connector::HEALTH_CONNECT, heard, long_ago);
        paused.paused = true;
        let fresh = source(Connector::APPLE_HEALTH, Some(at("2026-11-15T11:00:00Z")), long_ago);
        let mut announced = HashMap::new();
        let list = [iphone.clone(), android.clone(), paused, fresh];
        let notices = quiet_notices(&list, 24, now, &TimeZone::UTC, false, &mut announced);
        assert_eq!(notices.len(), 2, "{:?}", notices.iter().map(|n| &n.key).collect::<Vec<_>>());
        let spell = at("2026-11-13T06:00:00Z").as_second();
        assert_eq!(notices[0].key, Some(format!("health-stale:{}:{spell}", iphone.id)));
        assert_eq!(notices[1].key, Some(format!("health-stale:{}:{spell}", android.id)));
        let body = notices[0].body.as_deref().unwrap_or_default();
        assert!(body.contains("Open Jatayu on your phone"), "{body}");
        assert!(!body.contains("Health Auto Export"), "{body}");
    }

    /// A fetched source says what its connector says is missing, with the
    /// connector's own hint, once a spell -- and nothing while it waits for
    /// the person to sign in again, which is said on its own. Its silence is
    /// its newest reading's: it was fetched a minute ago, and the service
    /// answered, but the sensor sent nothing.
    #[test]
    fn a_fetched_source_goes_quiet_in_its_connector_s_words() {
        let now = at("2026-11-15T12:00:00Z");
        let long_ago = at("2026-10-01T00:00:00Z");
        let heard = Some(at("2026-11-13T06:00:00Z"));
        let fetched_just_now = Some(at("2026-11-15T11:59:00Z"));
        let mut sensor = source(Connector::new("libre").unwrap(), fetched_just_now, long_ago);
        sensor.fetched = true;
        sensor.status.newest_sample_at = heard;
        sensor.name = "Sam Lee".into();
        let mut waiting = sensor.clone();
        waiting.id = jatayu_core::id::HealthSourceId::new();
        waiting.status.needs_sign_in = true;
        // Not fetched: a source of a connector nobody fetches is never quiet.
        let imported = source(Connector::new("libreView").unwrap(), heard, long_ago);
        let mut announced = HashMap::new();
        let list = [sensor.clone(), waiting.clone(), imported];
        let notices = quiet_notices(&list, 24, now, &TimeZone::UTC, false, &mut announced);
        assert_eq!(notices.len(), 1, "{:?}", notices.iter().map(|n| &n.title).collect::<Vec<_>>());
        assert!(
            notices[0].title.starts_with("No glucose from Sam Lee since"),
            "{}",
            notices[0].title
        );
        let body = notices[0].body.as_deref().unwrap_or_default();
        assert!(body.contains("sensor may have ended"), "{body}");
        let spell = at("2026-11-13T06:00:00Z").as_second();
        assert_eq!(notices[0].key, Some(format!("health-stale:{}:{spell}", sensor.id)));
        let tomorrow = at("2026-11-16T12:00:00Z");
        assert!(
            quiet_notices(&list, 24, tomorrow, &TimeZone::UTC, false, &mut announced).is_empty()
        );

        // Signed in again, and still nothing from the sensor: now it is told.
        waiting.status.needs_sign_in = false;
        let notices =
            quiet_notices(&[waiting.clone()], 24, tomorrow, &TimeZone::UTC, false, &mut announced);
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].key, Some(format!("health-stale:{}:{spell}", waiting.id)));
    }

    /// A phone that went quiet for good -- paired again, Jatayu taken off it --
    /// would otherwise be announced every day for ever: once per quiet spell,
    /// and again only after it sent something and went quiet again.
    #[test]
    fn a_quiet_phone_is_said_once_a_spell_not_once_a_day() {
        let long_ago = at("2026-10-01T00:00:00Z");
        let mut android =
            source(Connector::HEALTH_CONNECT, Some(at("2026-11-13T06:00:00Z")), long_ago);
        let mut announced = HashMap::new();
        let on = |when: &str, list: &[HealthSource], announced: &mut HashMap<_, _>| {
            quiet_notices(list, 24, at(when), &TimeZone::UTC, false, announced).len()
        };
        assert_eq!(on("2026-11-15T12:00:00Z", &[android.clone()], &mut announced), 1);
        assert_eq!(on("2026-11-16T12:00:00Z", &[android.clone()], &mut announced), 0);
        assert_eq!(on("2026-11-20T12:00:00Z", &[android.clone()], &mut announced), 0);
        android.status.last_received_at = Some(at("2026-11-21T06:00:00Z"));
        assert_eq!(on("2026-11-21T12:00:00Z", &[android.clone()], &mut announced), 0);
        assert_eq!(on("2026-11-23T12:00:00Z", &[android], &mut announced), 1, "a new spell");
    }

    #[test]
    fn a_body_checkin_reminder_is_due_after_weeks_in_daytime_and_once_a_week() {
        let id = BodyCheckinId::new();
        let newest = at("2026-10-01T08:00:00Z");
        let zone = TimeZone::UTC;
        // Four weeks default: 27 days is not yet due, 28 days is.
        assert_eq!(body_checkin_due(id, newest, 4, at("2026-10-28T10:00:00Z"), &zone), None);
        assert_eq!(
            body_checkin_due(id, newest, 4, at("2026-10-29T08:00:00Z"), &zone),
            None,
            "before 9:00"
        );
        let (weeks, key) =
            body_checkin_due(id, newest, 4, at("2026-10-29T09:00:00Z"), &zone).unwrap();
        assert_eq!(weeks, 4);
        assert_eq!(key, format!("body-checkin:{id}:4"));
        assert!(body_checkin_due(id, newest, 4, at("2026-10-29T21:30:00Z"), &zone).is_some());
        assert_eq!(
            body_checkin_due(id, newest, 4, at("2026-10-29T22:00:00Z"), &zone),
            None,
            "22:00 is night"
        );
        // A machine off on the check-in's weekday is told later that week,
        // under the same week's key.
        for day in ["2026-10-30", "2026-11-01", "2026-11-04"] {
            let later = body_checkin_due(id, newest, 4, at(&format!("{day}T10:00:00Z")), &zone);
            assert_eq!(later, Some((4, key.clone())), "{day}");
        }
        // The key moves on with the week, so the next week is announced once more.
        let (weeks5, key5) =
            body_checkin_due(id, newest, 4, at("2026-11-05T10:00:00Z"), &zone).unwrap();
        assert_eq!(weeks5, 5);
        assert_ne!(key5, key);
        // The weeks are the person's own: 23:30 in New York is already the
        // next day in UTC.
        let late = at("2026-10-02T03:30:00Z");
        let new_york = TimeZone::get("America/New_York").unwrap();
        assert!(body_checkin_due(id, late, 4, at("2026-10-28T14:00:00Z"), &new_york).is_none());
        assert!(body_checkin_due(id, late, 4, at("2026-10-29T14:00:00Z"), &new_york).is_some());
        // Off is off, and a check-in in the future is not due.
        assert_eq!(body_checkin_due(id, newest, 0, at("2026-11-05T10:00:00Z"), &zone), None);
        assert_eq!(body_checkin_due(id, newest, 4, at("2026-09-01T10:00:00Z"), &zone), None);
    }

    #[test]
    fn a_check_in_reminder_is_told_once_a_week_across_restarts() {
        let key = "body-checkin:x:4";
        let first = at("2026-10-29T09:00:00Z");
        let mut announced = HashMap::new();
        let never = |_: &str| false;
        assert!(first_telling(key, first, &mut announced, never), "told the first time");
        assert!(!first_telling(key, first, &mut announced, never), "not the next minute");
        // A restart forgets; the notices in the vault remember.
        let mut restarted = HashMap::new();
        let in_log = |k: &str| k == key;
        assert!(!first_telling(key, at("2026-10-29T14:00:00Z"), &mut restarted, in_log));
        // As does a day later, when this process has let it go.
        let mut next_day = HashMap::new();
        assert!(!first_telling(key, at("2026-10-30T10:00:00Z"), &mut next_day, in_log));
        // Another week's key is told.
        assert!(first_telling(
            "body-checkin:x:5",
            at("2026-11-05T10:00:00Z"),
            &mut next_day,
            in_log
        ));
    }

    #[test]
    fn a_source_never_heard_from_counts_from_when_it_was_set_up() {
        let now = at("2026-11-15T12:00:00Z");
        let mut announced = HashMap::new();
        let fresh = source(Connector::APPLE_HEALTH, None, at("2026-11-15T06:00:00Z"));
        assert!(quiet_notices(&[fresh], 24, now, &TimeZone::UTC, false, &mut announced).is_empty());
        let old = source(Connector::APPLE_HEALTH, None, at("2026-11-10T06:00:00Z"));
        assert_eq!(quiet_notices(&[old], 24, now, &TimeZone::UTC, false, &mut announced).len(), 1);
    }
}
