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
use jatayu_service::startup::start_background;

/// Start the loops for `service`, for the life of the process, on Tauri's own
/// runtime (see [`start_background`]). Called after the shell has set the
/// service's event sink.
pub(crate) fn start(service: &Arc<Service>) {
    let background = start_background(service, tauri::async_runtime::handle().inner());
    // Held for the life of the process. The loops stop when the process
    // does, and nothing else should be able to stop them.
    std::mem::forget(background.stop);
}
