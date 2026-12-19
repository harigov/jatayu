//! What the tidy pass did, kept so the person can see it and undo it.

use crate::id::{AccountId, ThreadId};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// What a tidy run did with its threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TidyAction {
    Archive,
    Trash,
}

/// One logged batch of threads the tidy pass moved, from one category or
/// from invitations, so the person can undo exactly what it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TidyRun {
    pub id: String,
    pub at: Timestamp,
    pub account: AccountId,
    /// The id of the category the threads were in; `None` for invitations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub action: TidyAction,
    pub threads: Vec<ThreadId>,
    /// Of a Trash run's threads, the ones that were not in the Inbox when
    /// they went: Undo archives them again once they are out of Trash,
    /// rather than leaving old mail from the archive in the Inbox.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outside_inbox: Vec<ThreadId>,
    #[serde(default)]
    pub undone: bool,
}

impl TidyRun {
    /// A fresh run, not yet undone.
    pub fn new(
        at: Timestamp,
        account: AccountId,
        category: Option<String>,
        action: TidyAction,
        threads: Vec<ThreadId>,
    ) -> Self {
        Self {
            id: uuid::Uuid::now_v7().to_string(),
            at,
            account,
            category,
            action,
            threads,
            outside_inbox: Vec::new(),
            undone: false,
        }
    }
}
