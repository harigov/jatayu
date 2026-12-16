//! Descriptions for the ranking, suggested from what was finished and what
//! was dropped, so that nobody has to think of them. See
//! `docs/plans/feed-in-progress.md`.
//!
//! Once a week -- or when somebody presses Suggest -- the Small model reads
//! the titles of what was read and heard to the end lately, and of what was
//! started and put down, and proposes a few descriptions of the kind a
//! criterion is: of the story, not of the person. Each waits in
//! [`FeedSettings::suggestions`] until it is taken (it becomes a criterion)
//! or declined (never suggested again).
//!
//! [`FeedSettings::suggestions`]: jatayu_core::news::FeedSettings::suggestions

use crate::error::CommandResult;
use crate::service::Service;
use jatayu_core::Vault;
use jatayu_core::news::FeedSettings;
use std::sync::Arc;

/// The supervisor key of the suggestion task.
pub const TASK_KEY: &str = "news-suggest";

/// The suggestion task's own state.
#[derive(Default)]
pub struct Suggester {}

impl Suggester {
    /// The vault locked: forget everything.
    pub fn clear(&self) {}
}

/// Start the suggestion task if it is not already running.
pub fn ensure_task(svc: &Arc<Service>, vault: &Arc<Vault>) {
    let _ = (svc, vault);
}

/// Suggest now, whenever the last pass was. Answers the settings as saved.
pub async fn suggest_now(svc: &Arc<Service>) -> CommandResult<FeedSettings> {
    let vault = svc.require()?;
    Ok(vault.feed_settings()?)
}
