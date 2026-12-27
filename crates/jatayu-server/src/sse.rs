//! What the service says, fanned out to everyone connected.
//!
//! One [`Broadcaster`] per audience -- a personal server's one, or each person's
//! own on a server holding several, never a channel two people share -- and one
//! stream per client. It is an
//! [`EventSink`], so the service does not learn that it is being watched by
//! anybody: the same `changed` a desktop window turns into a list refresh
//! becomes a line on a wire here.
//!
//! # Why the origin is filtered on this side
//!
//! A client that made a write is told about it by the response to that write.
//! Telling it again over the event stream would make every save reload the list
//! it was made in -- under the cursor, mid-scroll. So a stream drops the changes
//! whose origin is the client reading it. Doing that here rather than in each
//! client means a client that forgets cannot flicker.
//!
//! # What a stream is told depends on what it may read
//!
//! A new-mail notice carries the sender, the subject and the first words of a
//! message; a dose reminder names a medicine; a meeting offer carries a title
//! and a join link. Those are the vault's contents, and a stream that was sent
//! everything would give them to any token that could open one. So every
//! stream is built from the scopes of the caller that opened it, and
//! [`is_for`] decides, event by event, whether those scopes may hear it:
//! a notice only if it names a domain the scopes hold, a change only if its
//! kind belongs to one, a meeting offer only to the calendar or the meetings,
//! and the lock state to everyone, because every client has to leave the
//! screen it is on. What was never classified reaches [`Scope::All`] and
//! nobody narrower. See [`Notification::domain`] and
//! [`jatayu_service::events::Kind::scope`].
//!
//! # A slow reader is dropped, not waited for
//!
//! `broadcast` gives every receiver a bounded buffer and tells a receiver that
//! fell behind that it missed some. That is the right failure: a phone on a bad
//! connection must not be able to stall the window on the machine holding the
//! vault. A client that is told it lagged reloads everything, which is correct
//! and rare.

use axum::response::sse::{Event, KeepAlive, Sse};
use futures::stream::Stream;
use jatayu_service::ctx::Scope;
use jatayu_service::events::{Change, EventSink, MeetingOffer, Notification};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::broadcast;

use crate::wire::KEEPALIVE;

/// How many events a client may fall behind by before it is told it missed
/// some. A window's worth of a busy sync, and no more.
const BACKLOG: usize = 256;

/// One thing the server has to say, in the shape a client reads -- the one type
/// both ends share, in [`crate::wire`].
pub use crate::wire::ServerEvent as Outgoing;

impl Outgoing {
    fn name(&self) -> &'static str {
        match self {
            Outgoing::Notify(_) => "notify",
            Outgoing::Changed(_) => "changed",
            Outgoing::LockState { .. } => "lockState",
            Outgoing::MeetingOffer(_) => "meetingOffer",
            Outgoing::Ring(_) => "ring",
        }
    }

    /// Who made this happen, if anybody. Used to keep a client from being told
    /// about its own writes.
    fn origin(&self) -> Option<&str> {
        match self {
            Outgoing::Changed(change) => change.origin.as_deref(),
            _ => None,
        }
    }
}

/// May a stream opened by a caller holding `scopes` be told `event`?
///
/// Pure, and the only place that decides it, so that what each kind of
/// caller hears is one table a test can walk rather than a check each send
/// remembers. A notice with no domain, and a change of a kind no scope
/// covers, are answered `false` for everyone but [`Scope::All`]: the
/// default for anything not classified is that it is not delivered.
fn is_for(scopes: &[Scope], event: &Outgoing) -> bool {
    match event {
        Outgoing::LockState { .. } => true,
        Outgoing::Notify(notice) => match notice.domain {
            Some(domain) => domain.granted_by(scopes),
            None => Scope::All.granted_by(scopes),
        },
        Outgoing::Changed(change) => match change.kind.scope() {
            Some(domain) => domain.granted_by(scopes),
            None => Scope::All.granted_by(scopes),
        },
        // An offer is a calendar event with a recording attached to it: the
        // title, the calendar's name and the way in. Either reading the
        // calendars or running the meetings is a good enough reason to see it.
        Outgoing::MeetingOffer(_) => {
            Scope::Calendars.granted_by(scopes) || Scope::Meetings.granted_by(scopes)
        }
        // A call can be about anything -- a mail, a dose -- and its title
        // says what, so only a reader holding every scope is told it, as a
        // notice nobody classified is.
        Outgoing::Ring(_) => Scope::All.granted_by(scopes),
    }
}

pub struct Broadcaster {
    tx: broadcast::Sender<(u64, Outgoing)>,
    /// What this run of the server calls itself, so a position from before a
    /// restart is never taken for one from this run.
    boot: String,
    /// How many events have been said: the position of the last one. Held
    /// while sending and while subscribing, so that the position a stream
    /// starts at is exactly the last event it will not be sent.
    said: Mutex<u64>,
    /// How many of the open streams are to a computer that could record a
    /// meeting.
    recorders: Arc<AtomicUsize>,
}

/// One open stream's place in that count, given up when the stream goes.
struct Recorder(Arc<AtomicUsize>);

impl Recorder {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count.clone())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Default for Broadcaster {
    fn default() -> Self {
        Self::new()
    }
}

impl Broadcaster {
    pub fn new() -> Self {
        Self {
            tx: broadcast::channel(BACKLOG).0,
            boot: format!("{:016x}", rand::random::<u64>()),
            said: Mutex::new(0),
            recorders: Arc::default(),
        }
    }

    /// A stream for one client, skipping what that client did itself and
    /// what its `scopes` do not let it hear -- see [`is_for`] -- and ending
    /// once `until` turns true: for a browser, whose stream must end with its
    /// session rather than carry on telling a signed-out page what changed.
    /// See `crate::web`.
    ///
    /// Whatever was already sent before `until` turned is delivered first.
    /// That is not a nicety: the vault locking says `lockState` and *then*
    /// ends every session, and a stream that ended on the second without
    /// passing on the first left the page to find out by failing to
    /// reconnect.
    pub fn stream_until(
        &self,
        me: String,
        scopes: Vec<Scope>,
        until: tokio::sync::watch::Receiver<bool>,
    ) -> Sse<impl Stream<Item = Result<Event, std::convert::Infallible>> + use<>> {
        Sse::new(self.events_until(me, scopes, until))
            .keep_alive(KeepAlive::new().interval(KEEPALIVE))
    }

    /// [`Broadcaster::stream_until`] for a paired device, whose stream must
    /// not outlast its place on the device list: it ends once `end` finishes.
    /// `records` says the device is a computer that could record a meeting,
    /// which is counted for as long as the stream is open -- if its `scopes`
    /// let it record one.
    ///
    /// `end` is part of the stream rather than a task beside it, so it goes
    /// when the client does, and nothing is left waiting each time one
    /// reconnects.
    pub fn stream_while<E: Future<Output = ()> + Send + 'static>(
        &self,
        me: String,
        scopes: Vec<Scope>,
        records: bool,
        end: E,
    ) -> Sse<impl Stream<Item = Result<Event, std::convert::Infallible>> + use<E>> {
        let recorder = (records && Scope::Meetings.granted_by(&scopes))
            .then(|| Recorder::new(&self.recorders));
        Sse::new(self.events_while(me, scopes, recorder, Box::pin(end)))
            .keep_alive(KeepAlive::new().interval(KEEPALIVE))
    }

    fn events_until(
        &self,
        me: String,
        scopes: Vec<Scope>,
        mut until: tokio::sync::watch::Receiver<bool>,
    ) -> impl Stream<Item = Result<Event, std::convert::Infallible>> + use<> {
        let end = async move {
            let _ = until.wait_for(|ended| *ended).await;
        };
        self.events_while(me, scopes, None, Box::pin(end))
    }

    /// The frames of one stream. The first is `at`, the position it starts
    /// from, so that a client can tell a stream that missed nothing from one
    /// that did; every one after carries its event's position as its id,
    /// including the events this reader is not told, which are sent as the
    /// id alone.
    fn events_while(
        &self,
        me: String,
        scopes: Vec<Scope>,
        recorder: Option<Recorder>,
        end: Pin<Box<dyn Future<Output = ()> + Send>>,
    ) -> impl Stream<Item = Result<Event, std::convert::Infallible>> + use<> {
        let (rx, at) = {
            let said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
            (self.tx.subscribe(), *said)
        };
        let boot = self.boot.clone();
        let first = Event::default()
            .event("at")
            .json_data(position(&boot, at))
            .unwrap_or_else(|_| Event::default().comment("unencodable"));
        let rest = futures::stream::unfold(
            (rx, end, me, scopes, boot, recorder),
            |(mut rx, mut end, me, scopes, boot, recorder)| async move {
                let next = tokio::select! {
                    // Biased, events first: anything already in the channel
                    // when the session ends still goes out.
                    biased;
                    received = rx.recv() => received,
                    () = &mut end => return None,
                };
                let frame = match next {
                    Ok((n, event)) => {
                        let id = position(&boot, n);
                        if event.origin().is_some_and(|origin| origin == me)
                            || !is_for(&scopes, &event)
                        {
                            Event::default().id(id)
                        } else {
                            encode(id, &event)
                        }
                    }
                    // Fell behind. Say so rather than skipping silently: a
                    // client that missed a change has a stale list and must
                    // read it again.
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        Event::default().event("lagged").data(n.to_string())
                    }
                    Err(broadcast::error::RecvError::Closed) => return None,
                };
                Some((Ok(frame), (rx, end, me, scopes, boot, recorder)))
            },
        );
        futures::StreamExt::chain(futures::stream::iter([Ok(first)]), rest)
    }

    fn send(&self, event: Outgoing) {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        *said += 1;
        // An error here means nobody is listening, which is the ordinary state
        // of a server with no clients connected.
        let _ = self.tx.send((*said, event));
    }

    /// How many streams are open. For the settings screen, and for tests.
    pub fn listeners(&self) -> usize {
        self.tx.receiver_count()
    }
}

/// Where a stream is: which run of the server, and how many events into it.
fn position(boot: &str, n: u64) -> String {
    format!("{boot}:{n}")
}

/// One event as a server-sent event: its position, its name, and itself as
/// JSON.
fn encode(id: String, event: &Outgoing) -> Event {
    Event::default()
        .id(id)
        .event(event.name())
        .json_data(event)
        .unwrap_or_else(|_| Event::default().comment("unencodable"))
}

impl EventSink for Broadcaster {
    fn notify(&self, notification: Notification) {
        self.send(Outgoing::Notify(notification));
    }

    fn changed(&self, change: Change) {
        self.send(Outgoing::Changed(change));
    }

    fn lock_state(&self, locked: bool) {
        self.send(Outgoing::LockState { locked });
    }

    fn meeting_offer(&self, offer: MeetingOffer) {
        self.send(Outgoing::MeetingOffer(offer));
    }

    fn ring(&self, ring: jatayu_service::events::Ring) {
        self.send(Outgoing::Ring(ring));
    }

    fn recorders(&self) -> usize {
        self.recorders.load(Ordering::SeqCst)
    }
}

/// Send to several sinks at once.
///
/// What the desktop app runs while it is sharing: the window still needs its
/// events, and so does every paired device. Neither can be told to look at the
/// other's.
pub struct Fanout(Vec<std::sync::Arc<dyn EventSink>>);

impl Fanout {
    pub fn new(sinks: Vec<std::sync::Arc<dyn EventSink>>) -> Self {
        Self(sinks)
    }
}

impl EventSink for Fanout {
    fn notify(&self, notification: Notification) {
        for sink in &self.0 {
            sink.notify(notification.clone());
        }
    }

    fn changed(&self, change: Change) {
        for sink in &self.0 {
            sink.changed(change.clone());
        }
    }

    fn lock_state(&self, locked: bool) {
        for sink in &self.0 {
            sink.lock_state(locked);
        }
    }

    fn meeting_offer(&self, offer: MeetingOffer) {
        for sink in &self.0 {
            sink.meeting_offer(offer.clone());
        }
    }

    fn ring(&self, ring: jatayu_service::events::Ring) {
        for sink in &self.0 {
            sink.ring(ring.clone());
        }
    }

    fn recorders(&self) -> usize {
        self.0.iter().map(|sink| sink.recorders()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use jatayu_service::events::{Kind, Level, Op};

    fn notice(domain: Option<Scope>) -> Outgoing {
        let notice = Notification::new(Level::Info, "Ada Lovelace").body("Re: the engine");
        Outgoing::Notify(match domain {
            Some(domain) => notice.domain(domain),
            None => notice,
        })
    }

    fn changed(kind: Kind) -> Outgoing {
        Outgoing::Changed(Change::new(kind, Op::Updated))
    }

    fn offer() -> Outgoing {
        Outgoing::MeetingOffer(MeetingOffer {
            event_id: jatayu_core::id::EventId::new(),
            calendar_id: jatayu_core::id::CalendarId::new(),
            uid: "uid".into(),
            series: None,
            title: "Design sync".into(),
            start: jiff::Timestamp::UNIX_EPOCH,
            end: jiff::Timestamp::UNIX_EPOCH,
            calendar_name: "Work".into(),
            automatic: false,
            join_url: Some("https://meet.example/abc".into()),
            ready: true,
            auto_record: false,
            alone: false,
        })
    }

    #[test]
    fn a_notice_reaches_only_a_stream_that_holds_its_domain() {
        let mail = notice(Some(Scope::Mail));
        assert!(is_for(&[Scope::Mail], &mail));
        assert!(is_for(&[Scope::Tasks, Scope::Mail], &mail));
        assert!(is_for(&[Scope::All], &mail));
        assert!(!is_for(&[Scope::Tasks], &mail));
        assert!(!is_for(&[Scope::Calendars, Scope::Journals], &mail));
        assert!(!is_for(&[], &mail));
    }

    #[test]
    fn a_notice_nobody_classified_reaches_only_a_stream_holding_everything() {
        let unclassified = notice(None);
        assert!(is_for(&[Scope::All], &unclassified));
        assert!(!is_for(&[Scope::Mail], &unclassified));
        assert!(!is_for(&[Scope::Mail, Scope::Health, Scope::Calendars], &unclassified));
    }

    #[test]
    fn a_change_reaches_only_a_stream_that_holds_its_kinds_domain() {
        assert!(is_for(&[Scope::Tasks], &changed(Kind::Task)));
        assert!(is_for(&[Scope::Health], &changed(Kind::Dose)));
        assert!(is_for(&[Scope::Mail], &changed(Kind::Thread)));
        assert!(is_for(&[Scope::All], &changed(Kind::Txn)));
        assert!(!is_for(&[Scope::Tasks], &changed(Kind::Txn)));
        assert!(!is_for(&[Scope::Tasks], &changed(Kind::Thread)));
        assert!(!is_for(&[Scope::Library, Scope::Notes], &changed(Kind::LabResult)));
    }

    #[test]
    fn a_change_no_scope_covers_reaches_only_a_stream_holding_everything() {
        for kind in [Kind::Settings, Kind::BackgroundTask] {
            assert!(is_for(&[Scope::All], &changed(kind)), "{kind:?}");
            assert!(
                !is_for(&[Scope::Mail, Scope::Agent, Scope::Journals], &changed(kind)),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn a_meeting_offer_reaches_the_calendar_and_the_meetings_and_nobody_else() {
        assert!(is_for(&[Scope::Calendars], &offer()));
        assert!(is_for(&[Scope::Meetings], &offer()));
        assert!(is_for(&[Scope::All], &offer()));
        assert!(!is_for(&[Scope::Mail, Scope::Tasks, Scope::Notes], &offer()));
        assert!(!is_for(&[], &offer()));
    }

    #[test]
    fn the_lock_state_reaches_every_stream() {
        let locked = Outgoing::LockState { locked: true };
        assert!(is_for(&[], &locked));
        assert!(is_for(&[Scope::Tasks], &locked));
        assert!(is_for(&[Scope::All], &locked));
    }

    /// The whole path, not only the predicate: what a narrow stream is never
    /// sent does not turn up on the wire, and what it is sent does.
    #[tokio::test]
    async fn a_narrow_stream_is_sent_only_what_it_may_read() {
        let broadcaster = Broadcaster::new();
        let (ended, until) = tokio::sync::watch::channel(false);
        let stream = broadcaster.events_until("device".into(), vec![Scope::Tasks], until);
        broadcaster.notify(Notification::new(Level::Info, "Ada Lovelace").domain(Scope::Mail));
        broadcaster
            .notify(Notification::new(Level::Info, "Time for Metformin").domain(Scope::Health));
        broadcaster.notify(Notification::new(Level::Info, "Unclassified"));
        broadcaster.meeting_offer(match offer() {
            Outgoing::MeetingOffer(offer) => offer,
            _ => unreachable!(),
        });
        broadcaster.changed(Change::new(Kind::Thread, Op::Updated));
        broadcaster.changed(Change::new(Kind::Task, Op::Created));
        broadcaster.lock_state(true);
        let _ = ended.send(true);
        let events = told(stream).await;
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(events[0].contains("changed") && events[0].contains("task"), "{events:?}");
        assert!(events[1].contains("lockState"), "{events:?}");
        let said = events.join("\n");
        for secret in ["Ada Lovelace", "Metformin", "Unclassified", "Design sync", "meet.example"] {
            assert!(!said.contains(secret), "{secret} leaked: {said}");
        }
    }

    /// A change a device made without naming a window is its own and is not
    /// sent back; one made from a named window is stamped `{device}#{window}`
    /// and is, so that the device's other windows hear it.
    #[tokio::test]
    async fn a_windows_change_reaches_its_device_and_a_bare_one_does_not() {
        let broadcaster = Broadcaster::new();
        let (ended, until) = tokio::sync::watch::channel(false);
        let stream = broadcaster.events_until("me".into(), vec![Scope::All], until);
        let mut own = Change::new(Kind::Task, Op::Created);
        own.origin = Some("me".into());
        let mut window = Change::new(Kind::Task, Op::Updated);
        window.origin = Some("me#local".into());
        let mut other = Change::new(Kind::Task, Op::Deleted);
        other.origin = Some("you#local".into());
        broadcaster.changed(own);
        broadcaster.changed(window);
        broadcaster.changed(other);
        let _ = ended.send(true);
        let events = told(stream).await;
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(events[0].contains("me#local"), "{events:?}");
        assert!(events[1].contains("you#local"), "{events:?}");
    }

    /// The order the vault locking happens in: `lockState` is said, then the
    /// session ends. The stream must carry the first before it stops for the
    /// second.
    #[tokio::test]
    async fn what_was_said_before_a_session_ended_still_goes_out() {
        let broadcaster = Broadcaster::new();
        let (ended, until) = tokio::sync::watch::channel(false);
        let stream = broadcaster.events_until("web-me".into(), vec![Scope::All], until);
        broadcaster.lock_state(true);
        let _ = ended.send(true);
        let events = told(stream).await;
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(events[0].contains("lockState"), "{events:?}");
    }

    #[tokio::test]
    async fn a_session_that_has_ended_hears_nothing_more() {
        let broadcaster = Broadcaster::new();
        let (ended, until) = tokio::sync::watch::channel(false);
        let stream = broadcaster.events_until("web-me".into(), vec![Scope::All], until);
        let _ = ended.send(true);
        let events = told(stream).await;
        assert!(events.is_empty());
    }

    /// The frames that say something: not the position a stream starts at,
    /// nor the bare id of an event its reader is not told.
    async fn told(
        stream: impl Stream<Item = Result<Event, std::convert::Infallible>>,
    ) -> Vec<String> {
        frames(stream)
            .await
            .into_iter()
            .filter(|frame| frame.contains("data:") && !frame.contains("event: at"))
            .collect()
    }

    async fn frames(
        stream: impl Stream<Item = Result<Event, std::convert::Infallible>>,
    ) -> Vec<String> {
        stream.map(|e| format!("{:?}", e.unwrap())).collect().await
    }

    /// A stream starts by saying where it is, and every event moves it on by
    /// one whether or not this reader is told it, so that a client coming
    /// back to the position it left at has missed nothing.
    #[tokio::test]
    async fn every_event_has_a_position_whether_or_not_it_is_told() {
        let broadcaster = Broadcaster::new();
        broadcaster.lock_state(false);
        let (ended, until) = tokio::sync::watch::channel(false);
        let stream = broadcaster.events_until("device".into(), vec![Scope::Tasks], until);
        broadcaster.changed(Change::new(Kind::Thread, Op::Updated));
        broadcaster.changed(Change::new(Kind::Task, Op::Created));
        let _ = ended.send(true);
        let frames = frames(stream).await;
        let boot = &broadcaster.boot;
        assert_eq!(frames.len(), 3, "{frames:?}");
        assert!(frames[0].contains("event: at") && frames[0].contains(&format!("{boot}:1")));
        assert!(frames[1].contains(&format!("id: {boot}:2")), "{frames:?}");
        assert!(!frames[1].contains("data:"), "{frames:?}");
        assert!(frames[2].contains(&format!("id: {boot}:3")), "{frames:?}");
        assert_ne!(*boot, Broadcaster::new().boot);
    }

    #[tokio::test]
    async fn a_computer_is_counted_for_as_long_as_its_stream_is_open() {
        let broadcaster = Broadcaster::new();
        let computer =
            broadcaster.stream_while("a".into(), vec![Scope::All], true, std::future::pending());
        let phone =
            broadcaster.stream_while("b".into(), vec![Scope::All], false, std::future::pending());
        // Nor one that may not record.
        let narrow = broadcaster.stream_while(
            "c".into(),
            vec![Scope::Calendars],
            true,
            std::future::pending(),
        );
        assert_eq!(broadcaster.recorders(), 1);
        assert_eq!(broadcaster.listeners(), 3);
        drop(narrow);
        drop(computer);
        assert_eq!(broadcaster.recorders(), 0);
        drop(phone);
    }
}
