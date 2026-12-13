//! Being asked to stop.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod other;
#[cfg(not(unix))]
use other as platform;

/// Until somebody asks the server to stop: Ctrl-C at a terminal, or -- on a
/// Unix system -- the `SIGTERM` a service manager sends (`systemctl stop`, a
/// reboot). Both get the same orderly shutdown, so a server run as a service
/// still waits for its scheduler and locks its vault on the way out instead
/// of dying mid-write.
pub(crate) async fn stop_requested() {
    platform::stop_requested().await
}
