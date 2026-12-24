//! Money's moving parts: talking to Plaid, the sign-in that links a bank,
//! the refresher that keeps linked accounts current, and reading a bank's
//! export file. See `docs/plans/money.md`.
//!
//! ```text
//!   plaid      the API: fixed hosts, no redirects, credentials only in
//!              request bodies, every answer size-capped; Plaid's sign
//!              convention turned round here and nowhere else
//!   link       Hosted Link: a sign-in page Plaid serves, opened in the
//!              person's own browser, polled until it finishes -- so no
//!              Plaid script ever runs in this application's webview
//!   refresh    one link's sync, and the supervised loop that gives every
//!              link its turn
//!   prices     the price provider's API (Twelve Data), as calls and
//!              answers: daily closes and symbol search
//!   stocks     the supervised loop that keeps every stock's prices current
//!              and says when one crosses an alert
//!   subscriptions  saying what is new about the subscriptions, once, after
//!              transactions arrive
//!   import     OFX/QFX and CSV, pure: text in, `ImportedTxn`s out
//! ```
//!
//! # What may leave the vault, and to where
//!
//! The Plaid credentials and a link's access token go to Plaid's own API
//! host for the environment they belong to and nowhere else: the host is a
//! constant ([`jatayu_core::money::PlaidEnvironment::base_url`]), not a
//! setting, so nothing can point them at a server of somebody else's
//! choosing. Nothing in this module logs a request body, and every error
//! that reaches a person or the vault is Plaid's own error message, never a
//! request.

pub mod import;
pub mod link;
pub mod plaid;
pub mod prices;
pub mod refresh;
pub mod stocks;
pub mod subscriptions;

use crate::service::Service;
use crate::worker;
use jatayu_core::Vault;
use jatayu_core::id::BankLinkId;
use jiff::SignedDuration;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// The supervisor key of the one refresher task.
pub const TASK_KEY: &str = "money";

/// The first wait after a failure, doubled for each one after it.
const BACKOFF_FIRST_MINUTES: i64 = 15;

/// The longest wait after failures.
const BACKOFF_MOST_MINUTES: i64 = 24 * 60;

/// How long to wait after a failure, of a bank's link or of a stock's price,
/// given how many came before it: 15 minutes, then 30, an hour, two... capped
/// at a day.
fn backoff(failures_before: u32) -> SignedDuration {
    let minutes = BACKOFF_FIRST_MINUTES.saturating_mul(1i64 << failures_before.min(16));
    SignedDuration::from_mins(minutes.min(BACKOFF_MOST_MINUTES))
}

/// What one link's sync did -- what `sync_bank_links` answers with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub link_id: BankLinkId,
    pub added: u32,
    pub updated: u32,
    pub removed: u32,
    /// The bank wants the person to sign in again.
    pub needs_login: bool,
    /// Why it failed, in words for a person, nothing secret. `None` on
    /// success.
    pub error: Option<String>,
}

impl SyncReport {
    pub fn failed(link_id: BankLinkId, error: impl Into<String>) -> Self {
        Self {
            link_id,
            added: 0,
            updated: 0,
            removed: 0,
            needs_login: false,
            error: Some(error.into()),
        }
    }

    /// Did this sync change anything a list would show?
    pub fn changed(&self) -> bool {
        self.added + self.updated + self.removed > 0
    }
}

/// This session's Money state: Hosted Link sessions in flight, one lock per
/// link so two syncs of one link never race their cursors, and which links'
/// failures have already been said out loud. All of it goes when the vault
/// locks -- a link session holds a Plaid link token, which is a bearer
/// credential for the few minutes it lives.
#[derive(Default)]
pub struct MoneyRuntime {
    pub(crate) sessions: Mutex<HashMap<String, link::Session>>,
    sync_turns: Mutex<HashMap<BankLinkId, Arc<tokio::sync::Mutex<()>>>>,
    reported: Mutex<HashSet<BankLinkId>>,
    /// The prices loop's pacing, and its one turn at a time.
    pub(crate) stocks: stocks::Runtime,
}

impl MoneyRuntime {
    /// Held while `id` syncs, by the refresher and by "Sync now" alike.
    pub(crate) fn sync_turn(&self, id: BankLinkId) -> Arc<tokio::sync::Mutex<()>> {
        self.sync_turns.lock().unwrap_or_else(|p| p.into_inner()).entry(id).or_default().clone()
    }

    /// Note that `id` failed. True the first time, so an outage is said once.
    pub(crate) fn failed(&self, id: BankLinkId) -> bool {
        self.reported.lock().unwrap_or_else(|p| p.into_inner()).insert(id)
    }

    /// Note that `id` synced, so its next outage is news again.
    pub(crate) fn recovered(&self, id: BankLinkId) {
        self.reported.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
    }

    /// Forget everything: the vault locked or closed.
    pub(crate) fn on_lock(&self) {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner()).clear();
        // The sync turns are kept: they hold no secret, and a "Sync now"
        // still answering when the vault locked holds one. Dropped here, a
        // quick unlock would hand the refresher a fresh lock for the same
        // link and let the two race its cursor.
        self.reported.lock().unwrap_or_else(|p| p.into_inner()).clear();
        self.stocks.on_lock();
    }
}

/// A written amount with its currency, for a notice: the symbol for the three
/// most seen, the code after the number for the rest.
pub(crate) fn with_currency(number: &str, currency: &str) -> String {
    match currency {
        "USD" => format!("${number}"),
        "GBP" => format!("£{number}"),
        "EUR" => format!("€{number}"),
        "" => number.to_string(),
        code => format!("{number} {code}"),
    }
}

/// Write the starter categories if the vault has none, then start the
/// refresher if it is not already running. Idempotent -- see
/// [`crate::supervisor::Supervisor::ensure`] -- so it is called from every
/// unlock and costs nothing when the task is already there.
pub fn ensure_task(svc: &Arc<Service>, vault: &Arc<Vault>) {
    if !vault.supports_money() {
        return;
    }
    if let Err(e) = vault.ensure_money_defaults() {
        tracing::warn!("money: could not write the starter categories: {e}");
    }
    worker::ensure(svc, vault, TASK_KEY, Vault::supports_money, refresh::run);
}
