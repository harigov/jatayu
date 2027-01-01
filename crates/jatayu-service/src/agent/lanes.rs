//! Which of a step's tool calls may run at the same time.
//!
//! A model that wants the weather, the calendar and a web search asks for all
//! three in one step, and rig will run that many at once. Most of what makes
//! the gate safe was written for one call at a time, though: a question is
//! put, answered and acted on before the next is thought about, and a change
//! is seen by whatever comes after it. So calls are let through in **lanes**:
//!
//! - One that only looks something up, and asks nobody anything, shares the
//!   lane with others like it.
//! - Everything else -- a change, a question, the browser, a connected
//!   service -- has it alone: it waits for the calls before it to finish, and
//!   the calls after it wait for it.
//!
//! The lane is a fair queue, and rig starts a step's calls in the order the
//! model wrote them, so what a step does is what it would have done one call
//! at a time. Only lookups side by side are quicker.
//!
//! A place is given up when the call's result is reported, which rig does for
//! one the gate skipped too, but not for one a hook **stopped**: nothing here
//! stops a call, and a hook that did would have to give its place up first.
//!
//! # Why a lookup may be judged before the one beside it has answered
//!
//! The gate asks before opening an address the model made up once a
//! stranger's words are in the turn. Two calls in one step were both written
//! before either answered, so nothing the first brings back can have put
//! words into the second.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

/// The most tools of one step running at once. As many lookups as anybody
/// asks for in a breath; more would be a burst on one search engine.
pub(super) const TOOLS_AT_ONCE: usize = 6;

/// A call's place, given up when it is dropped.
enum Place {
    Shared { _held: OwnedRwLockReadGuard<()> },
    Alone { _held: OwnedRwLockWriteGuard<()> },
}

/// The lanes of one attempt at a turn. Made anew for each attempt: a run that
/// failed half way through a step leaves calls that will never report.
#[derive(Clone, Default)]
pub(super) struct Lanes {
    order: Arc<RwLock<()>>,
    /// Whose place is held, by rig's id for the call.
    held: Arc<Mutex<HashMap<String, Place>>>,
}

impl Lanes {
    /// Wait for `call`'s turn. `shares` says it may run beside others that
    /// share. Nothing may be awaited between the call arriving and this, or
    /// it would lose its place in the queue.
    pub(super) async fn enter(&self, call: &str, shares: bool) {
        let place = if shares {
            Place::Shared { _held: self.order.clone().read_owned().await }
        } else {
            Place::Alone { _held: self.order.clone().write_owned().await }
        };
        self.held.lock().unwrap().insert(call.to_string(), place);
    }

    /// Whether `call` is sharing the lane.
    pub(super) fn is_sharing(&self, call: &str) -> bool {
        matches!(self.held.lock().unwrap().get(call), Some(Place::Shared { .. }))
    }

    /// `call` was sharing and turns out to have something to ask, because of
    /// what finished while it waited: it goes to the back of the queue, to
    /// ask with nothing else running.
    pub(super) async fn have_alone(&self, call: &str) {
        self.leave(call);
        self.enter(call, false).await;
    }

    /// `call` is over, however it went.
    pub(super) fn leave(&self, call: &str) {
        self.held.lock().unwrap().remove(call);
    }

    /// The step is over: anything still held belongs to a call that never
    /// said it had finished.
    pub(super) fn clear(&self) {
        self.held.lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Whether `enter` is through within a moment.
    async fn through(lanes: &Lanes, call: &str, shares: bool) -> bool {
        tokio::time::timeout(Duration::from_millis(20), lanes.enter(call, shares)).await.is_ok()
    }

    #[tokio::test(start_paused = true)]
    async fn lookups_run_side_by_side() {
        let lanes = Lanes::default();
        assert!(through(&lanes, "weather", true).await);
        assert!(through(&lanes, "calendar", true).await);
        assert!(lanes.is_sharing("weather") && lanes.is_sharing("calendar"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_waits_for_the_lookups_before_it_and_holds_the_ones_after() {
        let lanes = Lanes::default();
        lanes.enter("list", true).await;
        let change = tokio::spawn({
            let lanes = lanes.clone();
            async move { lanes.enter("create", false).await }
        });
        tokio::task::yield_now().await;
        assert!(!change.is_finished(), "the lookup before it is still running");
        // One that came after the change does not slip past it to join the
        // lookup that is running.
        let after = tokio::spawn({
            let lanes = lanes.clone();
            async move { lanes.enter("list again", true).await }
        });
        tokio::task::yield_now().await;
        assert!(!after.is_finished(), "a lookup overtook the change written before it");

        lanes.leave("list");
        change.await.unwrap();
        assert!(!after.is_finished());
        lanes.leave("create");
        after.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn one_with_a_question_after_all_asks_alone() {
        let lanes = Lanes::default();
        lanes.enter("page", true).await;
        lanes.enter("search", true).await;
        let asks = tokio::spawn({
            let lanes = lanes.clone();
            async move { lanes.have_alone("page").await }
        });
        tokio::task::yield_now().await;
        assert!(!asks.is_finished(), "the search is still running");
        lanes.leave("search");
        asks.await.unwrap();
        assert!(!lanes.is_sharing("page"));
        assert!(!through(&lanes, "another", true).await, "nothing runs beside a question");
    }

    #[tokio::test(start_paused = true)]
    async fn a_step_that_is_over_leaves_nothing_held() {
        let lanes = Lanes::default();
        lanes.enter("lost", false).await;
        assert!(!through(&lanes, "next", true).await);
        lanes.clear();
        assert!(through(&lanes, "next", true).await);
    }
}
