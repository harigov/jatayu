//! Trackers and their readings.
//!
//! Both halves are vault records. A tracker used to be a field inside one
//! journal's sealed payload, which made "what am I tracking" a setting of that
//! journal and a habit something that belonged to one -- so `list_trackers` is
//! also where the one migration that cannot be a SQL step runs.

use crate::command;
use crate::ctx::Ctx;
use crate::domains::meta::scope_of;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use jatayu_core::measure::Access;
use jatayu_core::model::local_date_in;
use jatayu_core::store::trackers::{ReadingQuery, TrackerDay};
use jatayu_core::tracker::{Reading, Tracker, TrackerKind, TrackerSource};
use jatayu_core::{EntryId, Error, JournalId, ReadingId, TrackerId, Vault};
use serde::Deserialize;
use std::sync::Arc;

use super::Nothing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTracker {
    pub name: String,
    pub kind: TrackerKind,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Readings {
    pub query: ReadingQuery,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTracker {
    pub tracker: Tracker,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerRef {
    pub id: TrackerId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeTrackers {
    pub from: TrackerId,
    pub into: TrackerId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogReading {
    pub tracker_id: TrackerId,
    pub value: f64,
    pub date: jiff::civil::Date,
    #[serde(default)]
    pub at: Option<jiff::Timestamp>,
    /// Both optional: a reading logged from the Overview, or from the tray,
    /// was ticked on no page at all.
    #[serde(default)]
    pub journal_id: Option<JournalId>,
    #[serde(default)]
    pub entry_id: Option<EntryId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveReading {
    pub reading: Reading,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingRef {
    pub id: ReadingId,
}

// ---- trackers that count what a scope guards ---------------------------
//
// A tracker is a Trackers record, so the Trackers scope opens every one of
// them -- but one whose source is the Health app is a day's heart rate, one
// that counts time blocks is the calendar, one that follows speaking pace is
// somebody's meetings. A token must not read any of those through here what
// it cannot read through that domain's own commands, nor make a tracker that
// would, nor change one. `Ctx::access` says which domains a caller holds and
// the vault leaves the rest out of every read; what is left here is writing.

/// The refusal for naming a source `access` may not read, in the words every
/// other command refuses a scope in.
fn refuse_source(access: &Access, source: &TrackerSource) -> CommandResult<()> {
    let Some(domain) = access.refused_by(source) else { return Ok(()) };
    Err(CommandError::new(
        codes::FORBIDDEN,
        format!("this connection is not allowed to reach {}", scope_of(domain).as_str()),
    ))
}

/// Refuses, as not found, a tracker that is there and that `access` may not
/// see; an id naming nothing passes. For the writes where that is a thing to
/// do: making a tracker or a reading, deleting what may already be gone.
pub(super) fn refuse_hidden(
    vault: &Vault,
    access: &Access,
    id: TrackerId,
) -> jatayu_core::Result<()> {
    match vault.tracker(access, id) {
        Ok(_) => Ok(()),
        // Every tracker is listed only to tell "not there" from "not
        // theirs": nothing of it is answered.
        Err(e @ Error::NotFound { .. }) => {
            if vault.trackers(&Access::everything())?.iter().any(|t| t.id == id) {
                Err(e)
            } else {
                Ok(())
            }
        }
        Err(e) => Err(e),
    }
}

/// [`refuse_hidden`] for a reading: one on a tracker out of reach is a reading
/// that is not there.
fn refuse_hidden_reading(vault: &Vault, access: &Access, id: ReadingId) -> jatayu_core::Result<()> {
    match vault.reading(access, id) {
        Ok(_) => Ok(()),
        Err(e @ Error::NotFound { .. }) => match vault.reading(&Access::everything(), id) {
            Ok(_) => Err(e),
            Err(Error::NotFound { .. }) => Ok(()),
            Err(other) => Err(other),
        },
        Err(e) => Err(e),
    }
}

/// Mint a tracker, without saving it.
///
/// The id, the timestamps and the defaults come from here for the same reason
/// `new_journal` mints a journal: `crypto.randomUUID` needs a secure context
/// the packaged webview does not always provide, and a tracker that silently
/// fails to get an id is a tracker whose readings all pile up under the same
/// one.
async fn new_tracker(svc: Arc<Service>, _ctx: Ctx, args: NewTracker) -> CommandResult<Tracker> {
    let _ = svc.require()?;
    let mut tracker = Tracker::new(args.name, args.kind);
    tracker.normalize();
    Ok(tracker)
}

/// Every tracker in the vault.
async fn list_trackers(svc: Arc<Service>, ctx: Ctx, _args: Nothing) -> CommandResult<Vec<Tracker>> {
    let vault = svc.require()?;
    blocking(
        move || Ok(jatayu_core::store::bad_rows::skipping(|| vault.trackers(&ctx.access())).0?),
    )
    .await
}

/// Both sources are held to the scope: the one being saved, so a Health
/// tracker cannot be made by a caller that cannot read Health, and the one
/// already stored under this id, so a caller that cannot see a Health tracker
/// cannot rewrite it -- into a manual one, say, to read its name and readings
/// back -- either.
async fn save_tracker(svc: Arc<Service>, ctx: Ctx, args: SaveTracker) -> CommandResult<()> {
    let access = ctx.access();
    refuse_source(&access, &args.tracker.source)?;
    svc.on_vault(move |vault| {
        refuse_hidden(vault, &access, args.tracker.id)?;
        vault.save_tracker(&args.tracker)
    })
    .await
}

/// Fold one tracker into another, keeping both histories, and answer how many
/// readings moved.
async fn merge_trackers(svc: Arc<Service>, ctx: Ctx, args: MergeTrackers) -> CommandResult<u64> {
    let access = ctx.access();
    svc.on_vault(move |vault| {
        vault.tracker(&access, args.from)?;
        vault.tracker(&access, args.into)?;
        vault.merge_trackers(args.from, args.into)
    })
    .await
}

async fn list_readings(svc: Arc<Service>, ctx: Ctx, args: Readings) -> CommandResult<Vec<Reading>> {
    svc.on_vault_listing(move |vault| vault.readings(&ctx.access(), &args.query)).await
}

/// One row per tracker per day: the aggregate every chart is built from.
async fn tracker_days(
    svc: Arc<Service>,
    ctx: Ctx,
    args: Readings,
) -> CommandResult<Vec<TrackerDay>> {
    svc.on_vault(move |vault| vault.tracker_days(&ctx.access(), &args.query)).await
}

/// Record one value, and decide what "when" means.
///
/// The whole of that decision lives here, in one place, because it is the
/// question this domain is easiest to get quietly wrong:
///
/// * an explicit `at` is always believed -- the person corrected the time;
/// * ticking something on **today's** page records the minute, because that
///   minute is real: you are logging it as it happens;
/// * ticking something on a **past** page records the day and no minute at all.
///   Writing up Tuesday on Thursday says something true about Tuesday and
///   nothing whatever about 23:04, and a defaulted timestamp there would put a
///   mark on the calendar at an hour nothing happened.
async fn log_reading(svc: Arc<Service>, ctx: Ctx, args: LogReading) -> CommandResult<Reading> {
    let vault = svc.require()?;
    let now = svc.now();
    let tz = svc.zone_name();
    let access = ctx.access();
    blocking(move || {
        vault.tracker(&access, args.tracker_id)?;
        let at = match args.at {
            Some(at) => Some(at),
            None if args.date == local_date_in(now, &tz) => Some(now),
            None => None,
        };

        let mut reading = match at {
            Some(at) => Reading::at(args.tracker_id, at, &tz, args.value),
            None => Reading::on(args.tracker_id, args.date, args.value),
        };
        reading.tz = tz;
        reading.journal_id = args.journal_id;
        reading.entry_id = args.entry_id;
        vault.save_reading(&reading)?;
        // Read back rather than returned as written: the vault clamps the value
        // against the tracker's definition, and a caller should draw what was
        // stored rather than what it asked for.
        Ok(vault.reading(&access, reading.id)?)
    })
    .await
}

/// Update a reading that already exists: a corrected dose, a note, a time.
/// Held to the tracker the reading is going to, and to the one it is on now.
async fn save_reading(svc: Arc<Service>, ctx: Ctx, args: SaveReading) -> CommandResult<()> {
    let access = ctx.access();
    svc.on_vault(move |vault| {
        vault.tracker(&access, args.reading.tracker_id)?;
        refuse_hidden_reading(vault, &access, args.reading.id)?;
        vault.save_reading(&args.reading)
    })
    .await
}

async fn delete_reading(svc: Arc<Service>, ctx: Ctx, args: ReadingRef) -> CommandResult<()> {
    let access = ctx.access();
    svc.on_vault(move |vault| {
        refuse_hidden_reading(vault, &access, args.id)?;
        vault.delete_reading(args.id)
    })
    .await
}

/// Delete a tracker along with every reading it ever made, returning how many
/// went. Archiving is the non-destructive half and is a `save_tracker` with the
/// flag set.
async fn delete_tracker(svc: Arc<Service>, ctx: Ctx, args: TrackerRef) -> CommandResult<u64> {
    let access = ctx.access();
    svc.on_vault(move |vault| {
        refuse_hidden(vault, &access, args.id)?;
        vault.delete_tracker(args.id)
    })
    .await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "list_trackers", scope: Trackers, effect: Read,
        args: Nothing, returns: "Tracker[]", signature: &[],
        run: list_trackers,
    },
    command! {
        name: "save_tracker", scope: Trackers, effect: Write,
        change: Tracker / Updated,
        id: |a: &SaveTracker| Some(a.tracker.id.to_string()),
        records: Saves("a tracker", "trackers", Tracker),
        args: SaveTracker, returns: "void",
        signature: &[("tracker", "Tracker", true)],
        run: save_tracker,
    },
    command! {
        name: "merge_trackers", scope: Trackers, effect: Destructive,
        change: Tracker / Deleted,
        records: Says("Joined two trackers"),
        args: MergeTrackers, returns: "number",
        signature: &[("from", "TrackerId", true), ("into", "TrackerId", true)],
        run: merge_trackers,
    },
    command! {
        name: "new_tracker", scope: Trackers, effect: Read,
        args: NewTracker, returns: "Tracker",
        signature: &[("name", "string", true), ("kind", "TrackerKind", true)],
        run: new_tracker,
    },
    command! {
        name: "list_readings", scope: Trackers, effect: Read,
        args: Readings, returns: "Reading[]",
        signature: &[("query", "ReadingQuery", true)],
        run: list_readings,
    },
    command! {
        name: "tracker_days", scope: Trackers, effect: Read,
        args: Readings, returns: "TrackerDay[]",
        signature: &[("query", "ReadingQuery", true)],
        run: tracker_days,
    },
    command! {
        name: "log_reading", scope: Trackers, effect: Write,
        change: Reading / Created,
        records: Says("Logged a reading"),
        args: LogReading, returns: "Reading",
        signature: &[
            ("trackerId", "TrackerId", true),
            ("value", "number", true),
            ("date", "string", true),
            ("at", "string | null", false),
            ("journalId", "JournalId | null", false),
            ("entryId", "EntryId | null", false),
        ],
        run: log_reading,
    },
    command! {
        name: "save_reading", scope: Trackers, effect: Write,
        change: Reading / Updated,
        id: |a: &SaveReading| Some(a.reading.id.to_string()),
        records: Saves("a reading", "readings", Reading),
        args: SaveReading, returns: "void",
        signature: &[("reading", "Reading", true)],
        run: save_reading,
    },
    command! {
        name: "delete_reading", scope: Trackers, effect: Destructive,
        change: Reading / Deleted,
        id: |a: &ReadingRef| Some(a.id.to_string()),
        records: Deletes("a reading", "readings", Reading),
        args: ReadingRef, returns: "void",
        signature: &[("id", "ReadingId", true)],
        run: delete_reading,
    },
    command! {
        name: "delete_tracker", scope: Trackers, effect: Destructive,
        change: Tracker / Deleted,
        id: |a: &TrackerRef| Some(a.id.to_string()),
        records: Deletes("a tracker", "trackers", Tracker),
        args: TrackerRef, returns: "number",
        signature: &[("id", "TrackerId", true)],
        run: delete_tracker,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::{Caller, Scope};
    use jatayu_core::health::{Metric, Stat};

    fn holding(scopes: Vec<Scope>) -> Ctx {
        Ctx {
            caller: Caller::Local,
            scopes,
            proved_at: None,
            request_id: None,
            window: None,
            device_name: None,
            user: None,
        }
    }

    fn health() -> TrackerSource {
        TrackerSource::Health { metric: Metric::Steps, stat: Stat::Auto }
    }

    fn screen() -> TrackerSource {
        TrackerSource::ScreenTime { category: None, item: None }
    }

    #[test]
    fn a_tracker_counting_health_or_screen_time_needs_the_scope_of_what_it_counts() {
        let trackers_only = holding(vec![Scope::Trackers]).access();
        assert!(!trackers_only.source(&health()));
        assert!(!trackers_only.source(&screen()));
        assert!(trackers_only.source(&TrackerSource::Manual));
        // What a tracker counts from time blocks or the library is the
        // calendar's and the library's data as much as steps are Health's, so
        // a token for Trackers alone sees neither.
        for source in [TrackerSource::Time, TrackerSource::Finished { kind_id: None }] {
            assert!(!trackers_only.source(&source), "{source:?}");
        }

        let with_health = holding(vec![Scope::Trackers, Scope::Health]).access();
        assert!(with_health.source(&health()));
        assert!(!with_health.source(&screen()), "Health is not Screen time");

        let with_screen = holding(vec![Scope::Trackers, Scope::ScreenTime]).access();
        assert!(!with_screen.source(&health()));
        assert!(with_screen.source(&screen()));

        // `All` is the owner's window and every paired copy of it.
        let own = Ctx::local().access();
        assert!(own.source(&health()) && own.source(&screen()));
    }

    #[test]
    fn naming_a_source_out_of_reach_is_refused_as_every_other_scope_is() {
        let trackers_only = holding(vec![Scope::Trackers]).access();
        let err = refuse_source(&trackers_only, &health()).unwrap_err();
        assert_eq!(err.code, codes::FORBIDDEN);
        assert!(err.message.contains("health"), "{}", err.message);
        let err = refuse_source(&trackers_only, &screen()).unwrap_err();
        assert!(err.message.contains("screentime"), "{}", err.message);
        assert!(refuse_source(&trackers_only, &TrackerSource::Manual).is_ok());
        assert!(refuse_source(&Ctx::local().access(), &health()).is_ok());
    }
}
