//! Microsoft Graph: the calendars behind a Microsoft account.
//!
//! Graph, not the Outlook-flavoured IMAP endpoint mail reads from -- a
//! calendar is read over Graph even on an account whose mail is read over
//! IMAP, which is why `Provider::Microsoft`'s OAuth preset asks for
//! `Calendars.Read` alongside the IMAP/SMTP scopes rather than an
//! Outlook-namespaced one. Graph tokens are also a *different resource*
//! from the `outlook.office.com` one IMAP uses, which is the whole reason
//! [`super::tokens::Resource::Graph`] and its own `TokenCache` key exist --
//! see that module's doc.
//!
//! Every calendar is read the same way: a plain `calendarView` over
//! [`super::sync_window`], compared with what was there before. The
//! account's default calendar is read at `me/calendarView`, any other at
//! `me/calendars/{id}/calendarView`.
//!
//! # Occurrences, never a series
//!
//! An event here is a time on the calendar: a one-off, or one occurrence or
//! exception of a series, each with its own id. A series master holds a
//! series' pattern, so none is stored as an event, and a row held for one is
//! removed wherever it is dated (see [`cached_masters`]). `graph_write.rs`
//! relies on this: deleting or changing one event by its id touches that
//! event alone.
//!
//! `Prefer: outlook.timezone="UTC"` on every request is what makes
//! `start.dateTime`/`end.dateTime` parse as plain UTC instants without this
//! module needing the Windows time zone names Graph would otherwise quote
//! them in; where a zone name is still read back (`start.timeZone` itself,
//! or a value from before this header existed on an older response cached
//! by a proxy), [`jatayu_core::ics::resolve_tzid`] is the same table
//! `jatayu-core`'s own feed parser uses to turn `"Pacific Standard Time"`
//! into `"America/Los_Angeles"`.
//!
//! # Deletions are computed here
//!
//! A list of what is there says nothing about what has gone, so after each
//! read [`super::missing_from_full_resync`] finds whatever this vault
//! already had in the synced window that the list did not name, and removes
//! it. Only the events that differ from what is held are written, so a sync
//! that found nothing new reports nothing.
//!
//! # 403 is not a bad credential; 429 and 503 are retried
//!
//! Graph spends 403 on a calendar this account cannot read, not on a
//! rejected token -- that is what 401 means. So only a 401 is
//! [`codes::FORBIDDEN`] here, the code that moves the account to
//! `NeedsSignIn` (`mod.rs::note_if_credential_is_bad`); a 403 sets this
//! calendar's own `last_error` and leaves the account alone, the same as a
//! timeout would. 429 (Graph's own rate limit) and 503 (a transient outage)
//! are retried with a short backoff, honouring `Retry-After` when Graph
//! sends one -- see [`get_json_full_url`], which shares its wait and backoff
//! with `google.rs`'s own (`rest.rs`'s `waiting_out_limits`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::calendar::{
    AccountCalendarSource, AccountSyncCursor, Attendee, Calendar, CalendarOrigin, Event,
    EventStatus, SyncReport,
};
use jatayu_core::id::{CalendarId, EventId};
use jatayu_core::store::calendars::EventQuery;
use serde::Deserialize;

use super::rest::{RestApi, Step, waiting_out_limits};
use super::tokens::Resource;
use super::{
    MAX_API_BYTES, RemoteCalendar, deterministic_event_id, require_same_origin, retry_after_delay,
    sync_window,
};
use crate::error::{CommandError, CommandResult, codes};
use crate::http;
use crate::service::{Service, blocking};

pub(super) const GRAPH: RestApi = RestApi {
    base: Cow::Borrowed("https://graph.microsoft.com/v1.0"),
    name: "Microsoft Graph",
    possessive: "Microsoft Graph’s",
    writer: "Graph",
    product: "Outlook",
    signer: "Microsoft Graph",
    place: "in Outlook",
    resource: Resource::Graph,
    needs_oauth: "a Microsoft account must sign in with OAuth",
    // A write's two preferences, see `graph_write.rs`: `timezone="UTC"`, the
    // reads' own, so a time read back is a plain instant; and
    // `body-content-type="text"`, so a description read back is what a
    // textarea can show rather than an Outlook HTML document.
    headers: &[
        ("Prefer", "outlook.timezone=\"UTC\""),
        ("Prefer", "outlook.body-content-type=\"text\""),
    ],
    rate_limited: |status, _| matches!(status, 429 | 503),
    gave_up: |status| {
        format!("Microsoft Graph answered {status} too many times in a row; try again in a minute")
    },
};
/// Graph's own alias for the account's default calendar, used as its
/// `remote_id`: it is addressed as `me/calendar` rather than by an id.
const PRIMARY: &str = "primary";

#[derive(Deserialize)]
struct CalendarListResponse {
    #[serde(default)]
    value: Vec<GraphCalendarListItem>,
}

#[derive(Deserialize)]
struct GraphCalendarListItem {
    id: String,
    #[serde(default)]
    name: String,
    color: Option<String>,
    #[serde(default, rename = "isDefaultCalendar")]
    is_default: bool,
    #[serde(rename = "hexColor")]
    hex_color: Option<String>,
    /// Whether this account may add and change events here: false on a
    /// colleague's calendar shared for reading, true on every one of the
    /// account's own. Absent reads as true, the way a CalDAV collection's
    /// silence does -- the first refused write is what tells the truth then.
    #[serde(rename = "canEdit")]
    can_edit: Option<bool>,
}

pub async fn discover(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
) -> CommandResult<Vec<RemoteCalendar>> {
    let token = GRAPH.bearer(svc, vault, account).await?;
    let url = format!("{}/me/calendars", GRAPH.base);
    let body: CalendarListResponse = get_json(&url, &token).await?;
    Ok(body
        .value
        .into_iter()
        .map(|item| RemoteCalendar {
            writable: item.can_edit.unwrap_or(true),
            remote_id: if item.is_default { PRIMARY.to_string() } else { item.id },
            name: item.name,
            // Graph's "named colour" (`lightBlue`, `auto`, ...) is not a hex
            // triple the interface's swatches can use; `hexColor` is, when
            // the tenant has set one, and is preferred over it.
            color: item.hex_color.or(item.color).filter(|c| c.starts_with('#')),
            source: AccountCalendarSource::Graph,
        })
        .collect())
}

/// Bring `calendar` up to date from `api`, which is [`GRAPH`] but under
/// test -- see `google.rs`'s `sync`.
async fn sync(
    api: &RestApi,
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
    calendar: &Calendar,
) -> CommandResult<SyncReport> {
    let CalendarOrigin::Account { remote_id, .. } = &calendar.origin else {
        return Err(CommandError::new(codes::INVALID, "not an account calendar"));
    };
    let base: &str = &api.base;
    let token = api.bearer(svc, vault, account).await?;

    let window = sync_window();
    let items = windowed_sync(base, &token, remote_id).await?;

    let mut upsert = Vec::new();
    // Listed, and not to be kept: cancelled, without a start, or a master.
    let mut gone: HashSet<EventId> = HashSet::new();
    for item in &items {
        match to_event(calendar.id, item, svc.now()) {
            Some(event) => upsert.push(event),
            None => {
                gone.insert(deterministic_event_id(calendar.id, &item.id));
            }
        }
    }
    let held = held_events(vault, calendar.id).await?;
    gone.extend(cached_masters(&held, &items));

    let kept: HashSet<EventId> = upsert.iter().map(|e| e.id).chain(gone.iter().copied()).collect();
    gone.extend(super::missing_from_full_resync(vault, calendar.id, window, &kept).await?);
    let remove_ids: Vec<EventId> = gone.into_iter().collect();
    let held: HashMap<EventId, &Event> = held.iter().map(|e| (e.id, e)).collect();
    upsert.retain(|new| held.get(&new.id).is_none_or(|old| !unchanged(old, new)));

    // No cursor: each read is the whole window. A delta link left in the
    // record is neither followed nor kept.
    let cursor = AccountSyncCursor::default();
    let vault = vault.clone();
    let id = calendar.id;
    blocking(move || Ok(vault.sync_account_calendar(id, &upsert, &remove_ids, cursor)?)).await
}

/// Every event this vault holds for one calendar, on any day.
async fn held_events(vault: &Arc<Vault>, calendar_id: CalendarId) -> CommandResult<Vec<Event>> {
    let vault = vault.clone();
    blocking(move || {
        Ok(vault.events(&EventQuery { calendar_id: Some(calendar_id), ..Default::default() })?)
    })
    .await
}

/// The `held` rows that are a series master. One is known by another event,
/// held or just `listed`, naming its id as the series it belongs to.
fn cached_masters(held: &[Event], listed: &[GraphEvent]) -> Vec<EventId> {
    let masters: HashSet<&str> = held
        .iter()
        .filter_map(|e| e.series.as_deref())
        .chain(listed.iter().filter_map(|item| item.series_master_id.as_deref()))
        .collect();
    held.iter().filter(|e| masters.contains(e.uid.as_str())).map(|e| e.id).collect()
}

/// Whether `new` says what `old` already does, whenever each was read.
fn unchanged(old: &Event, new: &Event) -> bool {
    Event { updated_at: old.updated_at, ..new.clone() } == *old
}

#[derive(Debug, Deserialize)]
struct EventPage {
    #[serde(default)]
    value: Vec<GraphEvent>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GraphEvent {
    id: String,
    #[serde(default)]
    subject: String,
    #[serde(rename = "bodyPreview", default)]
    body_preview: String,
    location: Option<GraphLocation>,
    start: Option<GraphWhen>,
    end: Option<GraphWhen>,
    #[serde(rename = "isAllDay", default)]
    is_all_day: bool,
    #[serde(rename = "showAs", default)]
    show_as: String,
    #[serde(rename = "isCancelled", default)]
    is_cancelled: bool,
    organizer: Option<GraphAttendeeWrap>,
    #[serde(default)]
    attendees: Vec<GraphAttendeeWrap>,
    #[serde(rename = "webLink", default)]
    web_link: String,
    #[serde(rename = "@removed")]
    removed: Option<serde_json::Value>,
    /// `singleInstance`, `occurrence`, `exception` or `seriesMaster`.
    #[serde(rename = "type")]
    kind: Option<String>,
    /// Set on every instance of a recurring event, to the id of the series
    /// master they all expand from -- stable across occurrences, unlike
    /// `id` itself. Absent on a one-off event. See [`Event::series`]
    /// (`jatayu_core::calendar`) and `detect::series_key`'s own doc.
    #[serde(rename = "seriesMasterId")]
    series_master_id: Option<String>,
    /// The iCalendar UID, present on every event and shared by every
    /// occurrence of a recurring one -- the fallback when
    /// `seriesMasterId` is absent.
    #[serde(rename = "iCalUId")]
    i_cal_u_id: Option<String>,
    /// Whether this account organised it -- [`Event::own`]. Left unknown
    /// when an answer leaves it out, rather than guessed either way.
    #[serde(rename = "isOrganizer")]
    is_organizer: Option<bool>,
    /// Graph's one reminder: whether it is on, and how long before.
    #[serde(rename = "isReminderOn")]
    is_reminder_on: Option<bool>,
    #[serde(rename = "reminderMinutesBeforeStart")]
    reminder_minutes_before_start: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct GraphLocation {
    #[serde(rename = "displayName", default)]
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct GraphWhen {
    #[serde(rename = "dateTime")]
    date_time: String,
    #[serde(rename = "timeZone")]
    time_zone: String,
}

#[derive(Debug, Deserialize)]
struct GraphAttendeeWrap {
    #[serde(rename = "emailAddress")]
    email_address: GraphEmailAddress,
    /// `required`, `optional` or `resource` -- a room.
    #[serde(rename = "type", default)]
    kind: String,
    status: Option<GraphResponseStatus>,
}

#[derive(Debug, Deserialize)]
struct GraphResponseStatus {
    /// `none`, `organizer`, `tentativelyAccepted`, `accepted`, `declined`
    /// or `notResponded`.
    #[serde(default)]
    response: String,
}

#[derive(Debug, Deserialize)]
struct GraphEmailAddress {
    #[serde(default)]
    name: String,
    #[serde(default)]
    address: String,
}

impl GraphAttendeeWrap {
    fn label(&self) -> String {
        if !self.email_address.name.is_empty() {
            self.email_address.name.clone()
        } else {
            self.email_address.address.clone()
        }
    }

    /// As [`Event::guests`] holds it; `None` for a room.
    fn guest(&self) -> Option<Attendee> {
        let email = self.email_address.address.trim();
        if self.kind == "resource" || email.is_empty() {
            return None;
        }
        let response = self.status.as_ref().and_then(|s| write::response(&s.response));
        Some(Attendee {
            email: email.to_string(),
            name: self.email_address.name.trim().to_string(),
            response,
        })
    }
}

/// Everything on one calendar inside [`super::sync_window`], page by page.
/// [`sync`] compares the result with what this vault already had inside that
/// window, through [`super::missing_from_full_resync`], the same way a
/// feed's whole-calendar replace does.
///
/// `base` is [`GRAPH`]'s in production and a mock server's own address under
/// test.
async fn windowed_sync(
    base: &str,
    token: &str,
    calendar_remote_id: &str,
) -> CommandResult<Vec<GraphEvent>> {
    let (from, to) = sync_window();
    // `primary` is an alias of this module's, not an id Graph would take.
    let view = if calendar_remote_id == PRIMARY {
        "me/calendarView".to_string()
    } else {
        format!("me/calendars/{calendar_remote_id}/calendarView")
    };
    // Graph's own page is ten events, which for three years of a busy
    // calendar is hundreds of requests.
    let url = format!(
        "{base}/{view}?startDateTime={}&endDateTime={}&$top=100",
        rfc3339_start(from),
        rfc3339_start(to)
    );
    let mut items = Vec::new();
    let mut next = Some(url);
    while let Some(url) = next.take() {
        let page: EventPage = get_json_full_url(&url, token).await?;
        items.extend(page.value.into_iter().filter(|e| e.removed.is_none()));
        // It is about to carry the access token, so it has to be Graph's own.
        if let Some(link) = &page.next_link {
            require_same_origin(link, base, "Microsoft Graph")?;
        }
        next = page.next_link;
    }
    Ok(items)
}

/// One Graph event, mapped into this vault's shape. `None` when it is
/// cancelled, is a series master, or is missing the one thing every
/// occurrence needs -- a start. `sync` reads that as "this id is not an event
/// on the calendar" and removes rather than drops it silently.
fn to_event(calendar_id: CalendarId, item: &GraphEvent, now: jiff::Timestamp) -> Option<Event> {
    if item.is_cancelled || item.kind.as_deref() == Some("seriesMaster") {
        return None;
    }
    let start = item.start.as_ref()?;
    let end = item.end.as_ref().unwrap_or(start);
    let start_zone = graph_zone(&start.time_zone);
    let end_zone = graph_zone(&end.time_zone);
    let start_ts = parse_graph_datetime(&start.date_time, &start_zone)?;
    let end_ts = parse_graph_datetime(&end.date_time, &end_zone)?.max(start_ts);
    let local_date = start_ts.to_zoned(start_zone.clone()).date();
    let mut end_date = end_ts.to_zoned(end_zone).date();
    // Graph's all-day `end.dateTime` is exclusive, like RFC 5545's.
    if item.is_all_day && end_date > local_date {
        end_date = end_date.yesterday().unwrap_or(end_date);
    }

    Some(Event {
        id: deterministic_event_id(calendar_id, &item.id),
        calendar_id,
        uid: item.id.clone(),
        title: if item.subject.is_empty() {
            "(no title)".to_string()
        } else {
            item.subject.clone()
        },
        description: item.body_preview.clone(),
        location: item.location.as_ref().map(|l| l.display_name.clone()).unwrap_or_default(),
        start: start_ts,
        end: end_ts,
        local_date,
        end_date: end_date.max(local_date),
        tz: start.time_zone.clone(),
        all_day: item.is_all_day,
        status: EventStatus::Confirmed,
        organizer: item.organizer.as_ref().map(GraphAttendeeWrap::label).unwrap_or_default(),
        attendees: item.attendees.iter().map(GraphAttendeeWrap::label).collect(),
        guests: item.attendees.iter().filter_map(GraphAttendeeWrap::guest).collect(),
        url: item.web_link.clone(),
        busy: !matches!(item.show_as.as_str(), "free" | "workingElsewhere"),
        series: item.series_master_id.clone().or_else(|| item.i_cal_u_id.clone()),
        own: item.is_organizer,
        // Said nothing, said off, or said when.
        alerts: match (item.is_reminder_on, item.reminder_minutes_before_start) {
            (None, _) => None,
            (Some(true), Some(minutes)) => {
                Some(jatayu_core::calendar::tidy_alerts(i32::try_from(minutes).ok()))
            }
            (Some(_), _) => Some(Vec::new()),
        },
        updated_at: now,
    })
}

/// Graph's own zone name, resolved to an IANA one this application's own
/// `jiff` can look up. `Prefer: outlook.timezone="UTC"` (every request this
/// module makes carries it -- see [`get_json_full_url`]) means this is
/// almost always literally `"UTC"`; the fallback through
/// [`jatayu_core::ics::resolve_tzid`] -- the same Windows-zone table a
/// subscribed Outlook feed is read through -- covers a cached or
/// unexpectedly-timezoned response rather than assuming one can never
/// arrive.
fn graph_zone(name: &str) -> jiff::tz::TimeZone {
    let iana = jatayu_core::ics::resolve_tzid(name).unwrap_or_else(|| name.to_string());
    jiff::tz::TimeZone::get(&iana).unwrap_or(jiff::tz::TimeZone::UTC)
}

/// Graph's `dateTime` is a local wall-clock reading with no offset of its
/// own -- `"2026-09-14T09:00:00.0000000"` -- meant to be read in whatever
/// `timeZone` said alongside it.
fn parse_graph_datetime(raw: &str, zone: &jiff::tz::TimeZone) -> Option<jiff::Timestamp> {
    let trimmed = raw.split('.').next().unwrap_or(raw);
    let dt = jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M:%S", trimmed).ok()?;
    dt.to_zoned(zone.clone()).ok().map(|z| z.timestamp())
}

fn rfc3339_start(d: jiff::civil::Date) -> String {
    format!("{d}T00:00:00Z")
}

async fn get_json<T: serde::de::DeserializeOwned>(url: &str, token: &str) -> CommandResult<T> {
    get_json_full_url(url, token).await
}

/// A GET with a bearer token and the `outlook.timezone` preference header,
/// retrying a 429 or a 503 with a short backoff before giving up -- see the
/// module doc's "403 is not a bad credential; 429 and 503 are retried".
async fn get_json_full_url<T: serde::de::DeserializeOwned>(
    url: &str,
    token: &str,
) -> CommandResult<T> {
    waiting_out_limits(|| async move {
        let response = http::client()?
            .get(url)
            .bearer_auth(token)
            // What makes `GraphWhen::date_time` a plain UTC instant rather
            // than a Windows-zoned local time -- see the module doc.
            .header("Prefer", "outlook.timezone=\"UTC\"")
            .send()
            .await
            .map_err(|e| {
                // `reqwest`'s own text names the address it was asking.
                CommandError::new(
                    http::transport_code(&e),
                    format!("could not reach Microsoft Graph: {}", http::strip_url(&e.to_string())),
                )
            })?;
        let status = response.status().as_u16();
        if status == 401 {
            return Err(CommandError::new(
                codes::FORBIDDEN,
                "Microsoft Graph refused this account’s credential",
            ));
        }
        if status == 403 {
            // This account can reach Graph fine; this calendar specifically
            // cannot be read. Not a credential problem -- see the module
            // doc -- so it must not move the account to `NeedsSignIn`.
            return Err(CommandError::new(
                codes::NETWORK,
                "Microsoft Graph refused this request: this account cannot read that calendar"
                    .to_string(),
            ));
        }
        if status == 429 || status == 503 {
            let gave_up = CommandError::new(
                codes::RATE_LIMITED,
                format!(
                    "Microsoft Graph answered {status} too many times in a row; it will be \
                     tried again on the next sync"
                ),
            );
            return Ok(Step::Wait { after: retry_after_delay(response.headers()), gave_up });
        }
        if !response.status().is_success() {
            return Err(CommandError::new(
                codes::NETWORK,
                format!("Microsoft Graph answered {status}"),
            ));
        }
        let body = http::read_capped(response, MAX_API_BYTES, || {
            "Microsoft Graph’s answer was larger than this app will read".to_string()
        })
        .await?;
        serde_json::from_slice(&body).map(Step::Done).map_err(|e| {
            CommandError::new(
                codes::NETWORK,
                format!("could not read Microsoft Graph’s answer: {e}"),
            )
        })
    })
    .await
}

/// This source's [`super::CalendarProtocol`] -- see `caldav.rs`'s own
/// `CalDavProvider` for why this thin wrapper exists.
pub(crate) struct GraphProvider;

impl super::CalendarProtocol for GraphProvider {
    fn discover<'a>(
        &'a self,
        svc: &'a Arc<Service>,
        vault: &'a Arc<Vault>,
        account: &'a Account,
    ) -> super::BoxFuture<'a, CommandResult<Vec<RemoteCalendar>>> {
        Box::pin(discover(svc, vault, account))
    }

    fn sync<'a>(
        &'a self,
        svc: &'a Arc<Service>,
        vault: &'a Arc<Vault>,
        account: &'a Account,
        calendar: &'a Calendar,
    ) -> super::BoxFuture<'a, CommandResult<SyncReport>> {
        Box::pin(sync(&GRAPH, svc, vault, account, calendar))
    }

    fn create<'a>(
        &'a self,
        svc: &'a Arc<Service>,
        vault: &'a Arc<Vault>,
        account: &'a Account,
        calendar: &'a Calendar,
        draft: &'a jatayu_core::calendar::EventDraft,
    ) -> super::BoxFuture<'a, CommandResult<()>> {
        Box::pin(write::create(&GRAPH, svc, vault, account, calendar, draft))
    }

    fn load<'a>(
        &'a self,
        svc: &'a Arc<Service>,
        vault: &'a Arc<Vault>,
        account: &'a Account,
        _calendar: &'a Calendar,
        event: &'a jatayu_core::calendar::Event,
    ) -> super::BoxFuture<'a, CommandResult<jatayu_core::calendar::EditableEvent>> {
        Box::pin(write::load(&GRAPH, svc, vault, account, event))
    }

    fn update<'a>(
        &'a self,
        svc: &'a Arc<Service>,
        vault: &'a Arc<Vault>,
        account: &'a Account,
        _calendar: &'a Calendar,
        event: &'a jatayu_core::calendar::Event,
        draft: &'a jatayu_core::calendar::EventDraft,
        scope: jatayu_core::calendar::EventScope,
    ) -> super::BoxFuture<'a, CommandResult<()>> {
        Box::pin(write::update(&GRAPH, svc, vault, account, event, draft, scope))
    }

    fn delete<'a>(
        &'a self,
        svc: &'a Arc<Service>,
        vault: &'a Arc<Vault>,
        account: &'a Account,
        _calendar: &'a Calendar,
        event: &'a jatayu_core::calendar::Event,
        scope: jatayu_core::calendar::EventScope,
    ) -> super::BoxFuture<'a, CommandResult<()>> {
        Box::pin(write::delete(&GRAPH, svc, vault, account, event, scope))
    }
}

/// Creating, changing and deleting events -- see `accountcal`'s module doc,
/// "Writing". A child module rather than a sibling, so it shares this
/// file's private request helpers instead of having them re-exported.
#[path = "graph_write.rs"]
mod write;

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::mail::AttendeeResponse;

    #[test]
    fn windows_zone_names_resolve_through_the_shared_table() {
        // The same table `jatayu_core::ics` uses for a subscribed Outlook
        // feed -- see `graph_zone`'s doc -- so a Windows zone name and its
        // IANA equivalent must parse the same `dateTime` to the same instant.
        let windows = parse_graph_datetime(
            "2026-01-15T09:00:00.0000000",
            &graph_zone("Pacific Standard Time"),
        )
        .unwrap();
        let iana =
            parse_graph_datetime("2026-01-15T09:00:00.0000000", &graph_zone("America/Los_Angeles"))
                .unwrap();
        assert_eq!(windows, iana);
    }

    #[test]
    fn an_unrecognised_zone_name_falls_back_to_utc_rather_than_failing() {
        let zone = graph_zone("Not A Real Zone");
        let parsed = parse_graph_datetime("2026-01-15T09:00:00.0000000", &zone).unwrap();
        let utc =
            parse_graph_datetime("2026-01-15T09:00:00.0000000", &jiff::tz::TimeZone::UTC).unwrap();
        assert_eq!(parsed, utc);
    }

    /// A two-page mock of the default calendar's view: page two is reached
    /// only through `@odata.nextLink`.
    async fn mock_view_pages() -> String {
        use axum::Json;
        use axum::routing::get;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let base = format!("http://127.0.0.1:{port}");
        let next_link = format!("{base}/page2");

        let app = axum::Router::new()
            .route(
                "/me/calendarView",
                get(move || {
                    let next_link = next_link.clone();
                    async move {
                        Json(serde_json::json!({
                            "value": [{"id": "evt-1", "subject": "First"}],
                            "@odata.nextLink": next_link,
                        }))
                    }
                }),
            )
            .route(
                "/page2",
                get(|| async {
                    Json(serde_json::json!({
                        "value": [{"id": "evt-2", "subject": "Second"}],
                    }))
                }),
            );
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        base
    }

    #[tokio::test]
    async fn the_default_calendar_is_read_page_by_page_from_its_own_view() {
        let base = mock_view_pages().await;
        let items = windowed_sync(&base, "token-does-not-matter-here", PRIMARY)
            .await
            .expect("the mock server answers both pages");
        let ids: Vec<&str> = items.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["evt-1", "evt-2"]);
    }

    // ---- a link that names another server is never followed ---------------

    /// A mock whose one page, at `path`, carries `link` under `link_key`,
    /// and which records the `Authorization` of every request it is sent, so
    /// a test can see where the bearer token did and did not go.
    async fn mock_page_naming(
        path: &'static str,
        link_key: &'static str,
        link: String,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use axum::Json;
        use axum::routing::get;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_for_route = seen.clone();
        let app = axum::Router::new().route(
            path,
            get(move |headers: axum::http::HeaderMap| {
                let link = link.clone();
                let seen = seen_for_route.clone();
                async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default()
                        .to_string();
                    seen.lock().unwrap().push(auth);
                    Json(serde_json::json!({ "value": [], link_key: link }))
                }
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        (format!("http://127.0.0.1:{port}"), seen)
    }

    #[tokio::test]
    async fn a_next_link_to_another_server_is_not_followed_with_the_token() {
        // The "other server" is a second local listener on a different port:
        // the same host, but not the same origin, which is what a check on
        // the host name alone would have let through.
        let (elsewhere, elsewhere_seen) =
            mock_page_naming("/x", "@odata.nextLink", "http://127.0.0.1:1/x".into()).await;
        let (base, seen) =
            mock_page_naming("/me/calendarView", "@odata.nextLink", format!("{elsewhere}/x")).await;
        let err = windowed_sync(&base, "secret-token", PRIMARY).await.unwrap_err();
        assert!(err.message.contains("some other server"), "{}", err.message);
        assert!(!err.message.contains("127.0.0.1"), "{}", err.message);
        assert_eq!(seen.lock().unwrap().len(), 1, "only the first page was asked for");
        assert!(elsewhere_seen.lock().unwrap().is_empty(), "the token was sent nowhere else");
    }

    #[tokio::test]
    async fn another_calendars_next_link_to_another_server_is_refused_too() {
        let (elsewhere, elsewhere_seen) =
            mock_page_naming("/x", "@odata.nextLink", "http://127.0.0.1:1/x".into()).await;
        let (base, _seen) = mock_page_naming(
            "/me/calendars/cal1/calendarView",
            "@odata.nextLink",
            format!("{elsewhere}/x"),
        )
        .await;
        let err = windowed_sync(&base, "secret-token", "cal1").await.unwrap_err();
        assert!(err.message.contains("some other server"), "{}", err.message);
        assert!(elsewhere_seen.lock().unwrap().is_empty(), "the token was sent nowhere else");
    }

    // ---- finding 2: 403 is not a bad credential; 429 and 503 are retried --

    async fn mock_status_then_ok(
        first_status: axum::http::StatusCode,
        retry_after: Option<&'static str>,
    ) -> (String, std::sync::Arc<std::sync::atomic::AtomicU32>) {
        use axum::Json;
        use axum::response::IntoResponse;
        use axum::routing::get;
        use std::sync::atomic::{AtomicU32, Ordering};

        let calls = std::sync::Arc::new(AtomicU32::new(0));
        let calls_for_route = calls.clone();
        let app = axum::Router::new().route(
            "/x",
            get(move || {
                let calls_for_route = calls_for_route.clone();
                async move {
                    let call = calls_for_route.fetch_add(1, Ordering::SeqCst);
                    if call == 0 {
                        let mut resp = first_status.into_response();
                        if let Some(ra) = retry_after {
                            resp.headers_mut().insert(
                                axum::http::header::RETRY_AFTER,
                                axum::http::HeaderValue::from_static(ra),
                            );
                        }
                        resp
                    } else {
                        Json(serde_json::json!({"value": []})).into_response()
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        (format!("http://127.0.0.1:{port}/x"), calls)
    }

    #[tokio::test]
    async fn a_429_is_retried_honouring_retry_after_and_then_succeeds() {
        let (url, calls) =
            mock_status_then_ok(axum::http::StatusCode::TOO_MANY_REQUESTS, Some("0")).await;
        let page: EventPage =
            get_json_full_url(&url, "tok").await.expect("retried, then succeeded");
        assert!(page.value.is_empty());
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2, "one retry, then success");
    }

    #[tokio::test]
    async fn a_503_is_also_retried_the_same_way() {
        let (url, calls) =
            mock_status_then_ok(axum::http::StatusCode::SERVICE_UNAVAILABLE, Some("0")).await;
        let _: EventPage = get_json_full_url(&url, "tok").await.expect("retried, then succeeded");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_403_sets_this_calendars_failure_not_the_accounts_credential() {
        use axum::response::IntoResponse;
        use axum::routing::get;
        use std::sync::atomic::{AtomicU32, Ordering};

        let calls = std::sync::Arc::new(AtomicU32::new(0));
        let calls_for_route = calls.clone();
        let app = axum::Router::new().route(
            "/x",
            get(move || {
                calls_for_route.fetch_add(1, Ordering::SeqCst);
                async { axum::http::StatusCode::FORBIDDEN.into_response() }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}/x");
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });

        let err = get_json_full_url::<EventPage>(&url, "tok").await.unwrap_err();
        assert_ne!(
            err.code,
            codes::FORBIDDEN,
            "a calendar this account cannot read must not look like a bad credential"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1, "not a rate limit, so never retried");
    }

    #[tokio::test]
    async fn a_401_is_still_reported_as_forbidden() {
        use axum::response::IntoResponse;
        use axum::routing::get;

        let app = axum::Router::new()
            .route("/x", get(|| async { axum::http::StatusCode::UNAUTHORIZED.into_response() }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}/x");
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });

        let err = get_json_full_url::<EventPage>(&url, "tok").await.unwrap_err();
        assert_eq!(err.code, codes::FORBIDDEN);
    }

    // ---- the default calendar's whole sync ----------------------------------

    /// `pub(super)` so the writing half's own tests (`graph_write.rs`) build
    /// on the same one -- see `google.rs`'s `test_vault` for why it is not
    /// simply shared with `tests/support/vault.rs`.
    pub(super) fn test_vault() -> (Arc<Service>, Arc<Vault>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig {
            name: "Test".into(),
            backend: "sqlite".into(),
            settings: Default::default(),
            password: None,
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            auto_lock_seconds: 900,
            forget_key_seconds: 0,
        };
        let vault = jatayu_vault::create(dir.path(), config).unwrap();
        let svc = Arc::new(Service::new());
        let vault = svc.set(vault);
        (svc, vault, dir)
    }

    /// The default calendar of a signed-in account against a mock whose view
    /// answers `pages` in turn, the last one again once they run out.
    struct Primary {
        api: RestApi,
        svc: Arc<Service>,
        vault: Arc<Vault>,
        account: jatayu_core::account::Account,
        calendar: Calendar,
        _dir: tempfile::TempDir,
    }

    impl Primary {
        async fn answering(pages: Vec<serde_json::Value>) -> Self {
            use axum::Json;
            use axum::routing::get;
            use jatayu_core::account::{Account, AccountSecret, AuthMethod, Provider};
            use std::sync::atomic::{AtomicUsize, Ordering};

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let base = format!("http://127.0.0.1:{port}");
            let calls = std::sync::Arc::new(AtomicUsize::new(0));
            let app = axum::Router::new()
                .route(
                    "/token",
                    axum::routing::post(|| async {
                        Json(serde_json::json!({
                            "access_token": "access-1",
                            "token_type": "Bearer",
                            "expires_in": 3600,
                        }))
                    }),
                )
                .route(
                    "/me/calendarView",
                    get(move || {
                        let call = calls.fetch_add(1, Ordering::SeqCst);
                        let page = pages[call.min(pages.len() - 1)].clone();
                        async move { Json(serde_json::json!({ "value": page })) }
                    }),
                );
            tokio::spawn(async move {
                axum::serve(listener, app).await.ok();
            });

            let (svc, vault, dir) = test_vault();
            let mut account = Account::new(Provider::Microsoft, "person@example.com");
            account.services.calendar = true;
            account.auth = AuthMethod::OAuth {
                client_id: "test-client".into(),
                auth_url: "https://example.test/auth".into(),
                token_url: format!("{base}/token"),
                scopes: vec!["Calendars.Read".into()],
            };
            vault.save_account(&account).unwrap();
            vault
                .save_account_secret(
                    account.id,
                    &AccountSecret {
                        refresh_token: Some("refresh-1".into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            let calendar = Calendar::from_account(
                account.id,
                account.provider,
                AccountCalendarSource::Graph,
                PRIMARY,
                "Calendar",
            );
            vault.save_calendar(&calendar).unwrap();
            Self { api: GRAPH.at(&base), svc, vault, account, calendar, _dir: dir }
        }

        async fn sync(&self) -> SyncReport {
            let calendar = self.vault.calendar(self.calendar.id).unwrap();
            sync(&self.api, &self.svc, &self.vault, &self.account, &calendar).await.expect("synced")
        }

        fn uids(&self) -> Vec<String> {
            let mut uids: Vec<String> = self
                .vault
                .events(&EventQuery { calendar_id: Some(self.calendar.id), ..Default::default() })
                .unwrap()
                .into_iter()
                .map(|e| e.uid)
                .collect();
            uids.sort();
            uids
        }

        /// Put a row in the vault for `uid`, dated `days` from today, with
        /// the cursor an earlier sync left.
        fn holding(&self, uid: &str, series: &str, days: i64) {
            let day = jatayu_core::model::today_local()
                .checked_add(jiff::Span::new().days(days))
                .unwrap();
            let when = format!("{day}T09:00:00");
            let mut item = bare_graph_event(uid);
            item.start = Some(GraphWhen { date_time: when.clone(), time_zone: "UTC".into() });
            item.end = Some(GraphWhen { date_time: when, time_zone: "UTC".into() });
            item.i_cal_u_id = Some(series.to_string());
            let event = to_event(self.calendar.id, &item, jiff::Timestamp::now()).unwrap();
            let cursor = AccountSyncCursor {
                token: Some("https://graph.microsoft.com/v1.0/stored-delta".into()),
                ..Default::default()
            };
            self.vault.sync_account_calendar(self.calendar.id, &[event], &[], cursor).unwrap();
        }
    }

    /// An event of the mock's, `days` from today so it is inside the window.
    fn listed(id: &str, kind: &str, master: Option<&str>, days: i64) -> serde_json::Value {
        let day =
            jatayu_core::model::today_local().checked_add(jiff::Span::new().days(days)).unwrap();
        serde_json::json!({
            "id": id, "type": kind, "seriesMasterId": master, "subject": "Standup",
            "start": {"dateTime": format!("{day}T09:00:00.0000000"), "timeZone": "UTC"},
            "end": {"dateTime": format!("{day}T09:30:00.0000000"), "timeZone": "UTC"},
        })
    }

    #[tokio::test]
    async fn a_series_master_is_never_stored_and_one_already_held_is_removed() {
        let s = Primary::answering(vec![serde_json::json!([
            listed("master-1", "seriesMaster", None, 1),
            listed("inst-1", "occurrence", Some("master-1"), 1),
            listed("moved-1", "exception", Some("master-1"), 8),
        ])])
        .await;
        // Dated before the window, where nothing else would reach it.
        s.holding("master-1", "040000008200", -800);

        s.sync().await;

        assert_eq!(s.uids(), vec!["inst-1", "moved-1"]);
        let calendar = s.vault.calendar(s.calendar.id).unwrap();
        assert_eq!(calendar.account_sync.token, None, "the stored delta link is let go");
    }

    #[tokio::test]
    async fn a_master_the_list_no_longer_speaks_of_is_known_by_the_events_naming_it() {
        let s = Primary::answering(vec![serde_json::json!([])]).await;
        s.holding("master-2", "040000008200", -800);
        s.holding("inst-old", "master-2", -790);

        s.sync().await;

        assert_eq!(s.uids(), vec!["inst-old"], "the past occurrence stays, the master does not");
    }

    #[tokio::test]
    async fn an_event_the_list_no_longer_names_is_removed_on_the_next_sync() {
        let s = Primary::answering(vec![
            serde_json::json!([
                listed("evt-a", "singleInstance", None, 1),
                listed("evt-b", "singleInstance", None, 2),
            ]),
            serde_json::json!([listed("evt-a", "singleInstance", None, 1)]),
        ])
        .await;
        let first = s.sync().await;
        assert_eq!((first.events, first.removed), (2, 0));
        assert_eq!(s.uids(), vec!["evt-a", "evt-b"]);
        let second = s.sync().await;
        assert_eq!((second.events, second.removed), (0, 1), "what did not change is not written");
        assert_eq!(s.uids(), vec!["evt-a"]);
    }

    // ---- Event::series mapping ----------------------------------------------

    fn bare_graph_event(id: &str) -> GraphEvent {
        GraphEvent {
            id: id.to_string(),
            subject: "Weekly standup".into(),
            body_preview: String::new(),
            location: None,
            start: Some(GraphWhen {
                date_time: "2026-09-16T09:00:00.0000000".into(),
                time_zone: "UTC".into(),
            }),
            end: Some(GraphWhen {
                date_time: "2026-09-16T09:30:00.0000000".into(),
                time_zone: "UTC".into(),
            }),
            is_all_day: false,
            show_as: "busy".into(),
            is_cancelled: false,
            organizer: None,
            attendees: Vec::new(),
            web_link: String::new(),
            removed: None,
            kind: None,
            series_master_id: None,
            i_cal_u_id: None,
            is_organizer: None,
            is_reminder_on: None,
            reminder_minutes_before_start: None,
        }
    }

    #[test]
    fn a_reminder_that_is_on_is_the_events_alert_and_one_that_is_off_is_not() {
        let mut item: GraphEvent = serde_json::from_value(serde_json::json!({
            "id": "a",
            "start": { "dateTime": "2026-09-16T09:00:00.0000000", "timeZone": "UTC" },
            "end": { "dateTime": "2026-09-16T09:30:00.0000000", "timeZone": "UTC" },
            "isReminderOn": true,
            "reminderMinutesBeforeStart": 15,
        }))
        .unwrap();
        let event = to_event(CalendarId::new(), &item, jiff::Timestamp::now()).unwrap();
        assert_eq!(event.alerts, Some(vec![15]));
        item.is_reminder_on = Some(false);
        let event = to_event(CalendarId::new(), &item, jiff::Timestamp::now()).unwrap();
        assert_eq!(event.alerts, Some(vec![]), "switched off is said, and kept");
        item.is_reminder_on = None;
        let event = to_event(CalendarId::new(), &item, jiff::Timestamp::now()).unwrap();
        assert_eq!(event.alerts, None);
    }

    /// Guests keep their address and answer; a room is not a guest.
    #[test]
    fn attendees_become_guests_with_their_answers_and_rooms_are_left_out() {
        let item: GraphEvent = serde_json::from_value(serde_json::json!({
            "id": "a",
            "start": { "dateTime": "2026-09-16T09:00:00.0000000", "timeZone": "UTC" },
            "end": { "dateTime": "2026-09-16T09:30:00.0000000", "timeZone": "UTC" },
            "attendees": [
                { "type": "required", "status": { "response": "accepted" },
                  "emailAddress": { "name": "Petra Raman", "address": "petra@example.com" } },
                { "type": "optional", "status": { "response": "tentativelyAccepted" },
                  "emailAddress": { "name": "", "address": "bob@example.com" } },
                { "type": "required", "status": { "response": "declined" },
                  "emailAddress": { "name": "Dev", "address": "dev@example.com" } },
                { "type": "resource", "status": { "response": "accepted" },
                  "emailAddress": { "name": "Room 4", "address": "room4@example.com" } }
            ]
        }))
        .unwrap();
        let event = to_event(CalendarId::new(), &item, jiff::Timestamp::now()).unwrap();
        let guests: Vec<(&str, Option<AttendeeResponse>)> =
            event.guests.iter().map(|g| (g.email.as_str(), g.response)).collect();
        assert_eq!(
            guests,
            vec![
                ("petra@example.com", Some(AttendeeResponse::Accepted)),
                ("bob@example.com", Some(AttendeeResponse::Tentative)),
                ("dev@example.com", Some(AttendeeResponse::Declined)),
            ]
        );
    }

    /// The finding this guards: `calendarView` mints a fresh `id` per
    /// occurrence of a recurring event, so two occurrences of the same
    /// series must still map to the same `Event::series` -- here,
    /// `seriesMasterId`, which Graph keeps stable across every instance.
    #[test]
    fn series_master_id_becomes_the_events_series() {
        let mut item = bare_graph_event("instance-1");
        item.series_master_id = Some("master-abc".into());
        item.i_cal_u_id = Some("040000008200...".into());
        let event = to_event(CalendarId::new(), &item, jiff::Timestamp::now()).unwrap();
        assert_eq!(event.series.as_deref(), Some("master-abc"), "seriesMasterId wins");
    }

    /// `iCalUId` is present on every event and is the fallback when
    /// `seriesMasterId` is absent -- a one-off event still gets a `series`,
    /// harmlessly identical to its own durable id.
    #[test]
    fn i_cal_u_id_is_the_series_when_there_is_no_series_master_id() {
        let mut item = bare_graph_event("evt-1");
        item.i_cal_u_id = Some("040000008200...".into());
        let event = to_event(CalendarId::new(), &item, jiff::Timestamp::now()).unwrap();
        assert_eq!(event.series.as_deref(), Some("040000008200..."));
    }

    #[test]
    fn an_event_with_neither_field_has_no_series() {
        let item = bare_graph_event("evt-1");
        let event = to_event(CalendarId::new(), &item, jiff::Timestamp::now()).unwrap();
        assert_eq!(event.series, None);
    }

    /// `isOrganizer` is what says whether the grid may offer a drag; an
    /// answer that leaves it out leaves it unknown, not "theirs".
    #[test]
    fn is_organizer_becomes_whether_the_event_is_this_accounts_own() {
        let mut item = bare_graph_event("evt-1");
        let read = |item: &GraphEvent| to_event(CalendarId::new(), item, jiff::Timestamp::now());
        assert_eq!(read(&item).unwrap().own, None, "not said, not guessed");
        item.is_organizer = Some(true);
        assert_eq!(read(&item).unwrap().own, Some(true));
        item.is_organizer = Some(false);
        assert_eq!(read(&item).unwrap().own, Some(false));
    }
}
