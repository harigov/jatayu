//! What starts behind a vault's service, in one place for every shell: the
//! command line's server (one person's or several), the desktop's own window
//! and the phone's own vault. A fourth loop added here is added to all of
//! them.

use std::sync::Arc;

use tokio::task::JoinHandle;

use crate::service::Service;
use crate::supervisor::Supervisor;

/// What a running service needs besides its listeners: the assistant's
/// scheduler, background jobs and the mail supervisor, with the handles to
/// stop them. One person's, so a server holding several people's vaults has
/// one of these for each.
pub struct Background {
    pub supervisor: Arc<Supervisor>,
    /// Tells the scheduler and the job worker to finish their tick and stop.
    /// The loops also stop when this is dropped, so a shell that runs them for
    /// the life of the process forgets it.
    pub stop: tokio::sync::watch::Sender<bool>,
    pub scheduling: JoinHandle<()>,
    pub working: JoinHandle<()>,
}

/// Start the loops and the mail supervisor for `service`, on `rt`.
///
/// A handle rather than `tokio::spawn`, because the app calls this from
/// Tauri's setup, which is not inside a runtime: it passes Tauri's own, never
/// a second one. Two runtimes would double the blocking pool and, worse, would
/// mean the vault's single-writer rule was being kept by two sets of threads
/// that know nothing about each other.
///
/// Called after the service's event sink is set, so the supervisor's
/// announcements reach it from its very first task. The scheduler and jobs do
/// nothing until the vault is unlocked. The refreshers are not started here:
/// see [`Service::start_refreshers`] and [`Service::opened`].
pub fn start_background(service: &Arc<Service>, rt: &tokio::runtime::Handle) -> Background {
    // The assistant's routines. This is the shape the feature was built for: a
    // machine under a desk, no window anywhere, and a seven o'clock brief that
    // happens anyway.
    let (stop, listen) = tokio::sync::watch::channel(false);
    let scheduling = rt.spawn(crate::scheduler::run(service.clone(), listen.clone()));
    // Background jobs, beside the scheduler rather than inside it -- see
    // `crate::jobs` -- and stopped with it.
    let working = rt.spawn(crate::jobs::run(service.clone(), listen));
    // Mail's per-account sync tasks, tied to this vault's lock through
    // `Service::locked` and `Service::unlocked` -- see `crate::supervisor`'s
    // module doc.
    let supervisor = Arc::new(Supervisor::new(service.events()));
    service.set_supervisor(supervisor.clone());
    Background { supervisor, stop, scheduling, working }
}
