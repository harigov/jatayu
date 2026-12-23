//! How a worker learns that a request has its engine.

std::thread_local! {
    /// What a request's thread runs when its engine's own lock is in hand --
    /// say `Started`, for the requests that may wait for it. See
    /// [`engine_entered`].
    static ENTERED: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Called by an engine the moment the request on this thread has the engine
/// to itself: the decision model's turn and lock, a recogniser's lock. On a
/// shared server requests queue for those, sometimes for a long while, and a
/// request's hard limit must measure the work, not the wait -- otherwise a
/// queue behind somebody's long transcription gets the whole worker killed.
/// Does nothing on a thread that did not ask for it (every personal install,
/// and every request that is not queued).
pub fn engine_entered() {
    if let Some(started) = ENTERED.with(|e| e.borrow_mut().take()) {
        started();
    }
}

/// Run `f` at the next [`engine_entered`] on this thread.
pub fn on_entered(f: Box<dyn FnOnce()>) {
    ENTERED.with(|e| *e.borrow_mut() = Some(f));
}

/// Drop what [`on_entered`] left, for a request that never took its engine.
pub fn forget_entered() {
    ENTERED.with(|e| e.borrow_mut().take());
}
