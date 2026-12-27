//! What a phone does with a connection: nothing beyond the shared half. It
//! lends no desk, administers no server and keeps no copy of the server's
//! files.

use jatayu_server::client::RemoteClient;
use jatayu_service::events::{Change, Notification};
use std::sync::Arc;

/// What a phone keeps for a connection beyond the shared half: nothing.
#[derive(Default)]
pub(super) struct Held;

impl Held {
    /// Copies of its files written out to be shared go with the connection.
    pub(super) fn ended(&mut self) {
        crate::handoff::sweep(std::time::Duration::ZERO);
    }
}

pub(super) fn lend_desk(
    _app: &tauri::AppHandle,
    _client: &Arc<RemoteClient>,
    _stop: tokio::sync::watch::Receiver<bool>,
) {
}

pub(super) fn on_change(_me: &str, _change: &Change) {}

pub(super) fn wants(_notification: &Notification) -> bool {
    true
}

pub(super) fn on_unlocked(_me: &str) {}

pub(crate) fn forget_connection(_id: &str) {}
