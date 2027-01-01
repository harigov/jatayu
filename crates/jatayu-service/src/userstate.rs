//! What used to be process-wide and is really one person's.
//!
//! A `Service` is one person's vault and everything that runs over it. Before
//! a server held several people, a few pieces of that person's session state
//! lived in `static`s -- one per process, which was the same thing as one per
//! person. With several `Service`s in one process that stops being true: a
//! cache keyed only by a blob id answers the wrong person, one person locking
//! closes everybody's browsers, one scheduler's wake goes to another's.
//!
//! Each such piece now lives here, one per `Service`, created with it and
//! dropped with it. A personal installation has one `Service`, so for it
//! nothing changes but where the state is kept.
//!
//! What stays process-wide on purpose -- the local model engines, the
//! public-API pacing, the HTTP pools, the shared public-only proxy -- is
//! machine state, not anybody's; see the `Machine` notes in
//! `docs/plans/multi-user.md`.

use std::sync::Arc;

/// See the module docs.
#[derive(Default)]
pub(crate) struct UserState {
    /// Live assistant turns, so a dream waits for this person's chat and
    /// nobody else's. See [`crate::agent::LiveTurns`].
    pub live_turns: crate::agent::LiveTurns,
    /// The scheduler's wake and its once-in-a-while marks. See
    /// [`crate::scheduler::SchedulerMarks`].
    pub sched: crate::scheduler::SchedulerMarks,
    /// The top bar's cached counts. See [`crate::glance::GlanceCache`].
    pub glance: crate::glance::GlanceCache,
    /// Automatic filing in flight. See [`crate::filing::FilingState`].
    pub filing: Arc<crate::filing::FilingState>,
    /// The steps of sessions being looked up. See [`crate::how_to::ahead`].
    pub how_to: Arc<crate::how_to::ahead::Ahead>,
    /// Mail threads whose deadline reading is resting after a model failure.
    pub deadlines_rested: crate::mail::deadlines::Rested,
    /// Medication-dose and quiet-source notices already raised. Not cleared
    /// when the vault locks: main kept it for the process, and a notice sent
    /// once a day must not come again after a lock and an unlock.
    pub health_announced: crate::health::reminders::Announced,
    /// The Apple Health import running, and its cancel flag.
    pub health_import: Arc<crate::health::import::ImportSlot>,
    /// Fetched health connectors: one turn per source, when each is next due,
    /// and which failures have been said. See
    /// [`crate::health::connectors::fetcher`].
    pub health_connectors: crate::health::connectors::fetcher::ConnectorRuntime,
    /// Wakes the Files reconciler (the folder watcher rings it too).
    pub files_wake: Arc<tokio::sync::Notify>,
    /// Wakes the documents indexer.
    pub documents_wake: Arc<tokio::sync::Notify>,
    /// Wakes the catalogue's pass. See [`crate::catalogue::task`].
    pub catalogue_wake: Arc<tokio::sync::Notify>,
    /// Wakes Practice's background pass. See [`crate::practice::task`].
    pub practice_wake: Arc<tokio::sync::Notify>,
    /// The deck being looked at or brought in. See
    /// [`crate::practice::decks`].
    pub practice_decks: crate::practice::decks::Decks,
    /// What waits to be listened to or looked at, and what is at work. See
    /// [`crate::extract::queue`].
    pub extract: crate::extract::queue::QueueState,
    /// What a loop is in the middle of. See [`crate::background::Work`].
    pub at_work: Arc<crate::background::AtWork>,
    /// Rung by each background pass, to end the waits of the loops that fetch.
    pub pass_nudge: Arc<tokio::sync::Notify>,
    /// The backup running for this person, its wake and what was said.
    pub backup: Arc<crate::backup::BackupSlot>,
    /// Who is using Jatayu, a stretch a device. See [`crate::activity`].
    pub uses: Arc<crate::activity::Uses>,
    /// Decrypted, scaled copies of pictures. See [`crate::covers::Covers`].
    pub covers: crate::covers::Covers,
    /// Remote pictures being fetched for mail bodies, and their write-back.
    pub mail_pictures: crate::mail::view::RemotePictures,
    /// The same for Feed stories.
    pub news_pictures: crate::mail::view::RemotePictures,
    /// Newsletter source-making turns.
    pub newsletters: crate::news::newsletters::NewsletterState,
    /// The assistant's browser sessions and their approvals.
    pub browser: Arc<crate::browser::BrowserState>,
    /// The browser the person uses, and the pages it is asked to read. See
    /// [`crate::browser::own`].
    pub own_browser: Arc<crate::browser::own::OwnBrowser>,
    /// Live MCP clients.
    pub hub: Arc<crate::connections::Hub>,
    /// Search-index opens in flight, which closing waits for.
    pub search_opens: Arc<crate::mail::sync::wiring::Opens>,
    /// What each conversation is in the middle of about places. See
    /// [`crate::desk::places`].
    pub places: crate::desk::places::Places,
}

impl UserState {
    /// The vault locked or closed: drop everything that holds plaintext or a
    /// credential read from it -- this person's, and only this person's.
    pub fn on_lock(&self) {
        self.covers.forget();
        self.browser.close_all();
        self.own_browser.on_lock();
        self.hub.close_all();
        self.backup.cancel();
        self.extract.clear();
        self.health_connectors.on_lock();
        self.practice_decks.clear();
        self.places.on_lock();
        self.how_to.on_lock();
    }
}
