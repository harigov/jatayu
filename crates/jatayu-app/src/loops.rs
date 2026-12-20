//! The loops that do the assistant's work while nobody is looking: the
//! scheduler (routines, reminders, the day's passes), the jobs loop, and the
//! supervisor that runs each mail account's sync. Both shells start them the
//! same way, once, at start -- the desktop for its own vault, the phone for a
//! vault it keeps itself (`docs/plans/phone-own-vault.md`). They do nothing at
//! all while there is no vault or it is locked, which is the point: a window
//! that has never been opened must not be what decides whether the seven
//! o'clock brief happens.

use std::sync::Arc;

use jatayu_service::service::Service;

/// Start the loops for `service`, for the life of the process.
///
/// On Tauri's own runtime, never a second one: two runtimes would double the
/// blocking pool and, worse, would mean the vault's single-writer rule was
/// being kept by two sets of threads that know nothing about each other.
/// Called after the shell has set the service's event sink, so the
/// supervisor's announcements reach the window from its very first task.
pub(crate) fn start(service: &Arc<Service>) {
    let (stop, listen) = tokio::sync::watch::channel(false);
    // Held for the life of the process. The loops stop when the process
    // does, and nothing else should be able to stop them.
    std::mem::forget(stop);
    tauri::async_runtime::spawn(jatayu_service::scheduler::run(service.clone(), listen.clone()));
    // Background jobs, beside the scheduler rather than inside it -- see
    // `jatayu_service::jobs` -- on the same stop signal.
    tauri::async_runtime::spawn(jatayu_service::jobs::run(service.clone(), listen));
    // The mail phase's per-account sync tasks, tied to this vault's lock
    // through `Service::locked` and `Service::unlocked` -- see
    // `jatayu_service::supervisor`'s module doc.
    service.set_supervisor(Arc::new(jatayu_service::supervisor::Supervisor::new(service.events())));
}
