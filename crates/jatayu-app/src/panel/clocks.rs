//! The clocks of the cards that go by themselves, without an app.

use super::*;

// ---- the clocks, without an app ---------------------------------------------------

/// The hub's count of each card's [`Expiry`], which cards are being read, and
/// which wait undrawn.
#[derive(Debug, Default)]
pub(super) struct Clocks {
    /// One per card on the stack that has an expiry.
    pub(super) running: HashMap<String, Clock>,
    /// The cards the person is reading, whether or not they have a clock: a
    /// card held when its expiry appears starts with its clock stopped.
    pub(super) held: HashSet<String>,
    /// The cards beyond the first [`MAX_SHOWN`], under "+N more": not drawn,
    /// so not seen, so not counting down. A card only ever moves up the
    /// stack, so one of these starts counting, with the whole of its time,
    /// when a card above it goes; should one ever move down, it stops.
    pub(super) waiting: HashSet<String>,
}

/// One card's count down.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Clock {
    /// What the owner asked for. Either changing starts the count again.
    pub(super) after_ms: u64,
    pub(super) action: String,
    /// What was left when the clock was last started or stopped.
    pub(super) left: Duration,
    /// When it was last started; none while the card is held.
    pub(super) since: Option<Instant>,
    /// It ran out and the owner has been told.
    rang: bool,
}

impl Clock {
    pub(super) fn new(expiry: &Expiry, held: bool, now: Instant) -> Clock {
        Clock {
            after_ms: expiry.after_ms,
            action: expiry.action.clone(),
            left: Duration::from_millis(expiry.after_ms),
            since: (!held).then_some(now),
            rang: false,
        }
    }

    /// Whether this is the clock for `expiry`, as the owner set it.
    pub(super) fn counts(&self, expiry: &Expiry) -> bool {
        self.after_ms == expiry.after_ms && self.action == expiry.action
    }

    /// What is left at `now`.
    fn left_at(&self, now: Instant) -> Duration {
        match self.since {
            _ if self.rang => Duration::ZERO,
            Some(since) => self.left.saturating_sub(now.saturating_duration_since(since)),
            None => self.left,
        }
    }

    /// When it runs out, if it is counting.
    pub(super) fn deadline(&self) -> Option<Instant> {
        if self.rang { None } else { self.since.map(|since| since + self.left) }
    }

    pub(super) fn stop(&mut self, now: Instant) {
        if self.since.is_some() {
            self.left = self.left_at(now);
            self.since = None;
        }
    }

    pub(super) fn start(&mut self, now: Instant) {
        if self.since.is_none() {
            self.since = Some(now);
        }
    }
}

impl Clocks {
    /// Bring the clocks in line with `stack` at `now`: a clock for every card
    /// with an expiry, new for one that is new or was changed, and none for
    /// anything else; counting for the cards drawn, and stopped for those
    /// held or waiting beyond them.
    pub(super) fn sync(&mut self, stack: &[Panel], now: Instant) {
        self.held.retain(|id| stack.iter().any(|p| p.id == *id));
        self.running.retain(|id, clock| {
            stack.iter().any(|p| p.id == *id && p.expires.as_ref().is_some_and(|e| clock.counts(e)))
        });
        self.waiting = stack[shown(stack).len()..].iter().map(|p| p.id.clone()).collect();
        for panel in stack {
            if let Some(expiry) = &panel.expires
                && !self.running.contains_key(&panel.id)
            {
                let stopped = self.held.contains(&panel.id) || self.waiting.contains(&panel.id);
                self.running.insert(panel.id.clone(), Clock::new(expiry, stopped, now));
            }
        }
        for (id, clock) in &mut self.running {
            if self.held.contains(id) || self.waiting.contains(id) {
                clock.stop(now);
            } else {
                clock.start(now);
            }
        }
    }

    /// The person is reading the card `id` (`held`), or has stopped. Its
    /// clock, if it has one, stops or goes on from where it was -- unless the
    /// card waits undrawn, when it stays stopped. True if the hold changed on
    /// a card with a clock.
    pub(super) fn hold(&mut self, id: &str, held: bool, now: Instant) -> bool {
        let changed = if held { self.held.insert(id.to_string()) } else { self.held.remove(id) };
        let waiting = self.waiting.contains(id);
        match self.running.get_mut(id) {
            Some(clock) if changed => {
                if held || waiting {
                    clock.stop(now)
                } else {
                    clock.start(now)
                }
                true
            }
            _ => false,
        }
    }

    /// Let go of every hold at `now`: whatever was holding them is gone. True
    /// if a hold was let go on a card with a clock.
    pub(super) fn release_all(&mut self, now: Instant) -> bool {
        let held: Vec<String> = self.held.iter().cloned().collect();
        let mut changed = false;
        for id in held {
            changed |= self.hold(&id, false, now);
        }
        changed
    }

    /// The earliest moment a clock that is counting runs out.
    pub(super) fn next(&self) -> Option<Instant> {
        self.running.values().filter_map(Clock::deadline).min()
    }

    /// The cards whose clocks have run out at `now`, with the action each
    /// owner is to be told, in order of id. Each is marked, so it is told
    /// once.
    pub(super) fn due(&mut self, now: Instant) -> Vec<(String, String)> {
        let mut due: Vec<(String, String)> = self
            .running
            .iter_mut()
            .filter(|(_, clock)| clock.deadline().is_some_and(|at| at <= now))
            .map(|(id, clock)| {
                clock.rang = true;
                (id.clone(), clock.action.clone())
            })
            .collect();
        due.sort();
        due
    }

    /// Whether the card `id`'s clock ran out and is still the one that did:
    /// the owner, told, neither changed its expiry nor took it away.
    pub(super) fn ran_out(&self, id: &str) -> bool {
        self.running.get(id).is_some_and(|clock| clock.rang)
    }

    /// Fill in `panel`'s expiry as a renderer is sent it: the time left at
    /// `now`, and whether the card is held.
    pub(super) fn fill(&self, panel: &mut Panel, now: Instant) {
        let Some(expiry) = panel.expires.as_mut() else { return };
        expiry.held = self.held.contains(&panel.id);
        expiry.remaining_ms = match self.running.get(&panel.id) {
            Some(clock) => u64::try_from(clock.left_at(now).as_millis()).unwrap_or(u64::MAX),
            None => expiry.after_ms,
        };
    }
}
