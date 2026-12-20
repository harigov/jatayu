//! **A pass in the background**: what a phone does with the time its system
//! hands out while the app is closed. The shell calls [`pass`] with the
//! budget the system gave, and asks for its next turn at [`next_wake`].
//! A computer never needs this: its loops run all the time.
//!
//! See `docs/plans/phone-own-vault.md`, "Work while the app is closed".

use std::sync::Arc;
use std::time::Duration;

use jatayu_core::JobQuery;
use jiff::{SignedDuration, Timestamp};

use crate::service::Service;

/// What a pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PassReport {
    /// It found an open, unlocked vault and woke its loops.
    pub ran: bool,
    /// Everything went quiet before the budget ran out.
    pub settled: bool,
    /// When to ask the system for time next: [`next_wake`] after the pass.
    pub next_wake: Option<Timestamp>,
}

/// How long everything must have been quiet before a pass calls itself
/// settled.
const QUIET_FOR: Duration = Duration::from_secs(3);

/// How often a pass looks at whether things have gone quiet.
const POLL: Duration = Duration::from_millis(500);

/// Time kept back from the budget so the shell can answer the system.
const RESERVE: Duration = Duration::from_secs(2);

/// How soon after now the mail sync is asked for again.
const MAIL_EVERY: SignedDuration = SignedDuration::from_mins(30);

/// The soonest a next wake may be: asking the system for time more often
/// than this only wastes the battery.
const AT_LEAST: SignedDuration = SignedDuration::from_secs(60);

/// Wake the scheduler, the jobs loop, the watches and the mail sync, then
/// wait until everything has been quiet for a few seconds or `budget` is
/// nearly spent. Never longer than `budget`.
pub async fn pass(service: &Arc<Service>, budget: Duration) -> PassReport {
    let Some(vault) = service.get() else { return PassReport::default() };
    if !vault.is_unlocked() {
        return PassReport::default();
    }
    let deadline = tokio::time::Instant::now() + budget.saturating_sub(RESERVE);

    // The scheduler's loop makes the tick -- due routines, reminders,
    // snoozes, queued runs -- so runs stay one at a time; the pass waits for
    // it to be over before anything can count as quiet. If the budget ends
    // first the tick simply carries on without us: the loop never drops one
    // half way (see the warning in `scheduler::run`).
    let mark = service.tick_scheduler();
    service.wake_jobs();
    wake_mail(service, &vault);

    let mut quiet_since: Option<tokio::time::Instant> = None;
    let mut settled = false;
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        let tick_over = service.scheduler_ticked_since(mark);
        if tick_over && is_quiet(service) {
            let since = *quiet_since.get_or_insert(now);
            if now.duration_since(since) >= QUIET_FOR {
                settled = true;
                break;
            }
        } else {
            quiet_since = None;
        }
        tokio::time::sleep(POLL.min(deadline - now)).await;
    }
    PassReport { ran: true, settled, next_wake: next_wake(service) }
}

/// Ask every mail account to sync now: start its task if it is not running
/// and wake it if it is waiting. The same two calls the `sync_account`
/// command makes.
fn wake_mail(service: &Arc<Service>, vault: &Arc<jatayu_core::Vault>) {
    let Ok(accounts) = vault.accounts() else { return };
    for account in accounts.into_iter().filter(|a| a.services.mail) {
        crate::mail::sync::wiring::ensure_account_task(service, vault, account.id);
        if let Some(statuses) = service.mail_statuses() {
            statuses.nudge(account.id);
        }
    }
}

/// When this vault next has something to do: the soonest of a routine's
/// next run, a sleeping job's wake time, and half an hour from now for mail.
/// `None` without an open, unlocked vault. Never sooner than a minute from
/// now.
pub fn next_wake(service: &Service) -> Option<Timestamp> {
    let vault = service.get()?;
    if !vault.is_unlocked() {
        return None;
    }
    let now = service.now();
    let zoned = service.now_zoned();
    let mut soonest = now.checked_add(MAIL_EVERY).ok()?;
    if let Ok(routines) = vault.routines() {
        for at in routines.iter().filter_map(|r| r.next_due(&zoned)) {
            soonest = soonest.min(at);
        }
    }
    if let Ok(jobs) = vault.jobs(&JobQuery::waiting()) {
        for at in jobs.iter().filter_map(|j| j.wake_at) {
            soonest = soonest.min(at);
        }
    }
    Some(soonest.max(now.checked_add(AT_LEAST).ok()?))
}

/// What is running now that should keep going behind the app -- a job's
/// title, a routine's name -- or `None` when nothing is.
pub fn busy(service: &Service) -> Option<String> {
    if let Some(id) = service.running_job() {
        let title = service.get().and_then(|vault| vault.job(id).ok()).map(|job| job.title());
        return Some(title.unwrap_or_else(|| "A job".to_string()));
    }
    service.running_routine()
}

/// Nothing is running: no job or routine, nothing carried out beside the
/// scheduler's tick (the model's passes over the mail a sync brought), and
/// no mail account part way through a sync.
pub fn is_quiet(service: &Service) -> bool {
    busy(service).is_none() && !service.detached_runs_going() && !mail_syncing(service)
}

/// Some mail account is connecting or fetching: not waiting for the next
/// one, nor holding `IDLE` with everything in.
fn mail_syncing(service: &Service) -> bool {
    use crate::mail::sync::status::Phase;
    service.mail_statuses().is_some_and(|statuses| {
        statuses
            .all()
            .iter()
            .any(|p| matches!(p.phase, Phase::Connecting | Phase::Headers | Phase::Bodies))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_pass_with_no_vault_does_nothing_and_says_so() {
        let service = Arc::new(Service::new());
        let report = pass(&service, Duration::from_secs(30)).await;
        assert_eq!(report, PassReport::default());
        assert!(!report.ran);
    }

    #[test]
    fn without_a_vault_there_is_no_next_wake_and_nothing_is_busy() {
        let service = Service::new();
        assert_eq!(next_wake(&service), None);
        assert_eq!(busy(&service), None);
        assert!(is_quiet(&service));
    }
}
