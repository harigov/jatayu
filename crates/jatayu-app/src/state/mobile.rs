//! What the phone shell holds beyond the session: nothing. It serves no
//! vault, records nothing and keeps no copy of a server's files.

use std::sync::Arc;

use crate::remote::Remote;

/// What [`super::AppState`] holds for the phone alone.
#[derive(Default)]
pub(super) struct Shell;

/// What a connection just made starts: nothing here.
pub(super) struct Attached;

impl Shell {
    pub(super) fn attach(&self, _remote: &Arc<Remote>) -> Attached {
        Attached
    }

    pub(super) fn keep(&self, _attached: Attached) {}

    pub(super) fn detach(&self) {}
}
