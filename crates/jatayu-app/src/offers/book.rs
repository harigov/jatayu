//! The bookkeeping: the pending offers and what the hub remembers between
//! calls.

use super::*;

// ---- the bookkeeping --------------------------------------------------------

/// An offer waiting for an answer.
#[derive(Debug, Clone)]
pub(super) struct Pending {
    pub(super) payload: OfferPayload,
    /// When the offer stops being worth making -- a calendar meeting's end.
    /// A microphone offer with no event has none: it lasts as long as the
    /// call does, which [`on_mic_ended`] is told about.
    pub(super) expires: Option<jiff::Timestamp>,
}

/// The pending set and what has already been offered, with no window or
/// clock in it so it can be tested as plain data.
#[derive(Default)]
pub(super) struct Book {
    /// Oldest first.
    pub(super) pending: Vec<Pending>,
    /// Event keys offered by this process, with when that offer expires.
    ///
    /// Remembered past the answer, not only while pending: a "Not now"
    /// must not let the other way of noticing the same meeting offer it
    /// again a minute later. Forgotten once the meeting is over, because
    /// an event with a shared `uid` -- a repeating one, on a feed that does
    /// not give each occurrence its own -- is a different offer next week.
    pub(super) offered: HashMap<String, jiff::Timestamp>,
    /// Source of the `n` in `mic:{n}`.
    mic_count: u64,
    /// Offers that arrived while a recording was running, held back until
    /// it ends: one microphone, one call, but a meeting that starts while
    /// the last one is still being recorded is still a meeting to offer --
    /// back-to-back calls are exactly when that happens.
    pub(super) deferred: Vec<Pending>,
}

impl Book {
    /// Record that `key` is being offered, for an event ending at `until`.
    /// `false` if it already was, and so is not to be offered again.
    pub(super) fn mark_offered(
        &mut self,
        key: &str,
        until: jiff::Timestamp,
        now: jiff::Timestamp,
    ) -> bool {
        self.offered.retain(|_, end| *end > now);
        if self.offered.contains_key(key) {
            return false;
        }
        self.offered.insert(key.to_string(), until);
        true
    }

    /// Let `key` be offered again: an offer about a meeting that the
    /// microphone noticed early and then withdrew when that session ended
    /// (somebody testing their microphone before the call) must not keep
    /// the calendar's own offer at the meeting's start from being made.
    pub(super) fn forget_offered(&mut self, key: &str) {
        self.offered.remove(key);
    }

    /// Hold an offer back until the running recording ends.
    pub(super) fn defer(&mut self, payload: OfferPayload, expires: Option<jiff::Timestamp>) {
        self.deferred.retain(|p| p.payload.key != payload.key);
        self.deferred.push(Pending { payload, expires });
    }

    /// The held-back offers still worth making, oldest first; the rest are
    /// dropped.
    pub(super) fn take_deferred(&mut self, now: jiff::Timestamp) -> Vec<Pending> {
        std::mem::take(&mut self.deferred).into_iter().filter(|p| Self::live(p, now)).collect()
    }

    pub(super) fn next_mic_number(&mut self) -> u64 {
        self.mic_count += 1;
        self.mic_count
    }

    pub(super) fn push(&mut self, payload: OfferPayload, expires: Option<jiff::Timestamp>) {
        // A key is only ever pending once; a repeat replaces, keeping its
        // place, rather than showing two banners for one thing.
        match self.pending.iter_mut().find(|p| p.payload.key == payload.key) {
            Some(existing) => *existing = Pending { payload, expires },
            None => self.pending.push(Pending { payload, expires }),
        }
    }

    pub(super) fn live(p: &Pending, now: jiff::Timestamp) -> bool {
        p.expires.is_none_or(|end| end > now)
    }

    pub(super) fn find(&self, key: &str, now: jiff::Timestamp) -> Option<&Pending> {
        self.pending.iter().find(|p| p.payload.key == key && Self::live(p, now))
    }

    pub(super) fn remove(&mut self, key: &str) -> Option<Pending> {
        let at = self.pending.iter().position(|p| p.payload.key == key)?;
        Some(self.pending.remove(at))
    }

    /// Take every pending offer `pick` chooses, oldest first.
    pub(super) fn take_where(&mut self, pick: impl Fn(&Pending) -> bool) -> Vec<Pending> {
        let (taken, kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.pending).into_iter().partition(|p| pick(p));
        self.pending = kept;
        taken
    }

    /// Pending offers that have not expired, oldest first.
    pub(super) fn payloads(&self, now: jiff::Timestamp) -> Vec<OfferPayload> {
        self.pending.iter().filter(|p| Self::live(p, now)).map(|p| p.payload.clone()).collect()
    }

    /// The oldest pending offer a recording could start from -- what the
    /// tray's "Take notes for ..." names. One that is not `ready` is
    /// skipped: a menu item that can only fail is worse than none.
    pub(super) fn oldest_ready(&self, now: jiff::Timestamp) -> Option<&OfferPayload> {
        self.pending
            .iter()
            .filter(|p| Self::live(p, now) && p.payload.ready && !p.payload.automatic)
            .map(|p| &p.payload)
            .next()
    }

    pub(super) fn oldest(&self, now: jiff::Timestamp) -> Option<&OfferPayload> {
        self.pending.iter().filter(|p| Self::live(p, now)).map(|p| &p.payload).next()
    }
}

impl Inner {
    /// How long ago the last stop was; zero when there was none, which
    /// [`rejoin_for`] never looks at.
    pub(super) fn last_stop_elapsed(&self) -> std::time::Duration {
        self.last_stop.as_ref().map(|l| l.at.elapsed()).unwrap_or_default()
    }
}

#[derive(Default)]
pub(super) struct Inner {
    pub(super) book: Book,
    /// The recording that is running started during, or was joined by, a
    /// microphone session -- so it stops when that session does, if the
    /// person asked for that.
    pub(super) mic_linked: bool,
    /// Whichever application held the microphone last, for the words on
    /// "the call ended".
    pub(super) mic_app: Option<String>,
    /// When the running recording started, if one is running.
    pub(super) recording_started: Option<std::time::Instant>,
    /// The running recording's id, title and meeting.
    pub(super) running: Option<Running>,
    /// The recording that stopped last, until it is carried on or the rejoin
    /// window passes.
    pub(super) last_stop: Option<LastStop>,
    /// Keys of notifications raised that are not pending offers -- "Taking
    /// notes for ... (Stop)" and "Call ended" -- so they can be taken down
    /// when they stop being true, and when the vault locks.
    pub(super) shown: Vec<String>,
    /// The corner card, when one is up.
    pub(super) notice: Option<Card>,
    /// Bumped whenever a countdown is replaced or cancelled, so the task
    /// that was counting stops without starting a recording. The faces that
    /// keep their time up to date ([`spawn_clock`]) answer to it too.
    pub(super) countdown_gen: u64,
    /// The offer whose recording is being started right now -- by a press,
    /// or by its countdown running out -- so a press in the same instant as
    /// the countdown's end does not start it twice.
    pub(super) starting: Option<String>,
    /// Briefs by the offer's key, as the service sent them -- before the
    /// meeting, so the card has one the moment it goes up -- with a talking
    /// point ticked on the card marked done here as well. Dropped with the
    /// offer, and all at once on lock.
    pub(super) briefs: HashMap<String, MeetingBrief>,
}

impl Inner {
    /// The offer the card asks to join, if the card is `key`'s and the offer
    /// is still pending.
    pub(super) fn asking(&self, key: &str, now: jiff::Timestamp) -> Option<OfferPayload> {
        let shown =
            self.notice.as_ref().is_some_and(|n| n.key == key && n.phase == CardPhase::Join);
        shown.then(|| self.book.find(key, now).map(|p| p.payload.clone())).flatten()
    }

    /// The offer the card is showing as joined -- counting down for, or
    /// asking about -- if it is still pending.
    pub(super) fn joined(&self, now: jiff::Timestamp) -> Option<OfferPayload> {
        let card = self
            .notice
            .as_ref()
            .filter(|n| matches!(n.phase, CardPhase::Countdown | CardPhase::Ask))?;
        self.book.find(&card.key, now).map(|p| p.payload.clone())
    }

    /// Claim starting `key`'s recording. False if it is being started already.
    pub(super) fn claim_start(&mut self, key: &str) -> bool {
        if self.starting.as_deref() == Some(key) {
            return false;
        }
        self.starting = Some(key.to_string());
        true
    }

    pub(super) fn release_start(&mut self, key: &str) {
        if self.starting.as_deref() == Some(key) {
            self.starting = None;
        }
    }

    /// `key`'s card as it is drawn now: its face, from the offer and whatever
    /// brief is kept for it. `None` if the card is not up, or is another
    /// offer's, or the offer is no longer pending.
    pub(super) fn panel(
        &self,
        key: &str,
        now: jiff::Timestamp,
        zone: &TimeZone,
    ) -> Option<crate::panel::Panel> {
        let card = self.notice.as_ref().filter(|n| n.key == key)?;
        let pending = self.book.find(key, now)?;
        let brief = self.briefs.get(key);
        Some(meeting_panel(card.phase, card.seconds, &pending.payload, brief, now, zone))
    }

    /// The card for one tick of the countdown `generation` is counting:
    /// `seconds` left, drawn from the brief already kept. `None` once
    /// anything has replaced or cancelled that countdown.
    pub(super) fn tick(
        &mut self,
        key: &str,
        generation: u64,
        seconds: u32,
        now: jiff::Timestamp,
        zone: &TimeZone,
    ) -> Option<crate::panel::Panel> {
        if self.countdown_gen != generation {
            return None;
        }
        self.notice.as_mut().filter(|n| n.key == key)?.seconds = seconds;
        self.panel(key, now, zone)
    }

    /// Keep `brief` for the offer it names, in place of any older one. A brief
    /// arrives before its offer does, so there is no offer to drop it with if
    /// the meeting never gets one; what is over is dropped here instead, the
    /// next time a brief comes, and a brief for a meeting already over is not
    /// kept at all.
    pub(super) fn keep_brief(&mut self, brief: MeetingBrief, now: jiff::Timestamp) {
        self.briefs.retain(|_, b| b.end > now);
        if brief.end > now {
            self.briefs.insert(brief.key.clone(), brief);
        }
    }

    /// The talking point of `key`'s brief that is `task`, and whether it is
    /// already ticked. `None` if the brief has no such point, which is also
    /// what a press on a card whose brief has gone looks like.
    pub(super) fn point(&self, key: &str, task: TaskId) -> Option<bool> {
        let brief = self.briefs.get(key)?;
        brief.talking_points.iter().find(|p| p.task_id == task).map(|p| p.done)
    }

    /// Tick `task` off in `key`'s brief.
    pub(super) fn tick_point(&mut self, key: &str, task: TaskId) {
        let Some(brief) = self.briefs.get_mut(key) else { return };
        for point in brief.talking_points.iter_mut().filter(|p| p.task_id == task) {
            point.done = true;
        }
    }
}

/// Held in Tauri state: the offers still waiting for an answer, and what
/// the hub needs to remember between calls.
#[derive(Default)]
pub struct Offers {
    pub(super) inner: Mutex<Inner>,
    /// Held while the tray is brought up to date. Updating it is slow (the
    /// menu is built on the main thread) and runs off the async runtime, so
    /// two updates can overlap; this makes the later one -- which reads the
    /// pending set when it gets the lock -- also the last to draw.
    pub(super) tray: Mutex<()>,
}

impl Offers {
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        f(&mut self.inner.lock().unwrap())
    }
}

pub(super) fn offers(app: &AppHandle) -> tauri::State<'_, Offers> {
    app.state::<Offers>()
}
