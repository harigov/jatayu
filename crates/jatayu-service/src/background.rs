//! **A pass in the background**: what a phone does with the time its system
//! hands out while the app is closed. The shell calls [`pass`] with the
//! budget the system gave, and asks for its next turn at [`next_wake`].
//! A computer never needs this: its loops run all the time.
//!
//! See `docs/plans/phone-own-vault.md`, "Work while the app is closed".

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use jatayu_core::id::AccountId;
use jatayu_core::mail::OpKind;
use jatayu_core::practice::{PracticeKind, PracticeWork};
use jatayu_core::store::practice::PracticeQuery;
use jatayu_core::{JobQuery, Vault};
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

/// How soon a send must be due to be worth staying up for.
const SEND_SOON: SignedDuration = SignedDuration::from_mins(2);

/// How long past due a send still is: one that has waited longer is offline,
/// and must not hold the phone awake for ever.
const SEND_STILL_DUE: SignedDuration = SignedDuration::from_mins(5);

/// How soon work left over -- an overdue send, practice to be marked -- asks
/// for the next turn.
const LEFT_OVER: SignedDuration = SignedDuration::from_mins(5);

/// Work a loop does that a phone should not be put to sleep in the middle of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Work {
    /// An episode on its way.
    Download,
    /// Practice being marked or written.
    Practice,
    /// A round of fetching: feeds, banks, prices, health sources, calendars.
    Fetch,
}

/// How much of each [`Work`] is going on for one person.
#[derive(Debug, Default)]
pub(crate) struct AtWork([AtomicUsize; 3]);

impl AtWork {
    fn going(&self, work: Work) -> bool {
        self.0[work as usize].load(Ordering::SeqCst) > 0
    }
}

/// Counts one piece of work for as long as it is held.
pub(crate) struct WorkGuard {
    at_work: Arc<AtWork>,
    work: Work,
}

impl Drop for WorkGuard {
    fn drop(&mut self) {
        self.at_work.0[self.work as usize].fetch_sub(1, Ordering::SeqCst);
    }
}

/// Say that `work` is going on, until the guard is dropped.
pub(crate) fn working(service: &Service, work: Work) -> WorkGuard {
    let at_work = service.state.at_work.clone();
    at_work.0[work as usize].fetch_add(1, Ordering::SeqCst);
    WorkGuard { at_work, work }
}

/// Wake the scheduler, the jobs loop, the watches, the mail sync, a backup
/// that is due and every loop that fetches or finishes something, then wait
/// until everything has been quiet for a few seconds or `budget` is nearly
/// spent. Never longer than `budget`.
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
    crate::backup::task::run_if_due(service, &vault).await;
    wake_loops(service);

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

/// End the waits of the loops that would otherwise sleep through the pass: a
/// phone's clock stands still while it is asleep, so their timers come late.
fn wake_loops(service: &Arc<Service>) {
    service.state.pass_nudge.notify_waiters();
    service.listening.opened.now();
    service.listening.downloads.wake();
    crate::practice::task::wake(service);
    crate::money::stocks::ring(service);
}

/// When this vault next has something to do: the soonest of a routine's
/// next run, a sleeping job's wake time, a message waiting to be sent, a
/// backup, practice left to do, and half an hour from now for mail. `None`
/// without an open, unlocked vault. Never sooner than a minute from now.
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
    let left_over = now.checked_add(LEFT_OVER).ok()?;
    for account in mail_accounts(&vault) {
        if let Ok(Some(at)) = vault.next_pending_op_at(account) {
            soonest = soonest.min(if at > now { at } else { left_over });
        }
    }
    let backup = &service.state.backup;
    if !backup.managed()
        && let Ok(settings) = backup.settings(&vault)
        && let Some(destination) = &settings.destination
        && let Ok(status) = vault.backup_status()
        && let Some(at) = crate::backup::next_due(&settings, &status.for_destination(destination))
    {
        soonest = soonest.min(at);
    }
    // Not a card's questions: it can be asked without them, and with no model
    // to write them they wait for ever. The mail's wake is soon enough.
    if vault.practice_items(&PracticeQuery::working()).is_ok_and(|items| {
        items.iter().any(|item| {
            item.kind() != PracticeKind::Card || item.work != Some(PracticeWork::Prepare)
        })
    }) {
        soonest = soonest.min(left_over);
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
    if let Some(routine) = service.running_routine() {
        return Some(routine);
    }
    if service.get().is_some_and(|vault| sending_mail(&vault, service.now())) {
        return Some("Sending mail".to_string());
    }
    if service.state.backup.running() {
        return Some("Your backup".to_string());
    }
    if service.state.at_work.going(Work::Download) {
        return Some("An episode download".to_string());
    }
    service.state.at_work.going(Work::Practice).then(|| "Your practice".to_string())
}

/// Nothing is running: nothing [`busy`] names, no round of fetching, nothing
/// carried out beside the scheduler's tick (the model's passes over the mail a
/// sync brought), and no mail account part way through a sync.
pub fn is_quiet(service: &Service) -> bool {
    busy(service).is_none()
        && !service.state.at_work.going(Work::Fetch)
        && !service.detached_runs_going()
        && !mail_syncing(service)
}

fn mail_accounts(vault: &Vault) -> Vec<AccountId> {
    let accounts = vault.accounts().unwrap_or_default();
    accounts.into_iter().filter(|a| a.services.mail).map(|a| a.id).collect()
}

/// A message is going out, or is about to.
fn sending_mail(vault: &Vault, now: Timestamp) -> bool {
    let (Ok(soon), Ok(since)) = (now.checked_add(SEND_SOON), now.checked_sub(SEND_STILL_DUE))
    else {
        return false;
    };
    mail_accounts(vault).into_iter().any(|account| {
        vault.in_flight_ops(account).is_ok_and(|ops| ops.iter().any(|op| op.kind == OpKind::Send))
            || vault.due_unthreaded_ops(account, soon, 100).is_ok_and(|ops| {
                ops.iter().any(|op| op.kind == OpKind::Send && op.not_before >= since)
            })
    })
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

    fn with_a_send_due_at(from_now: SignedDuration) -> (tempfile::TempDir, Arc<Service>) {
        use jatayu_core::account::{Account, Provider};
        use jatayu_core::id::DraftId;
        use jatayu_core::mail::{Op, OpTarget, Origin};

        let (dir, vault) = crate::mail::sync::wiring::tests::test_vault();
        let service = Arc::new(Service::new());
        let vault = service.set(vault);
        let account = Account::new(Provider::Fastmail, "me@example.com");
        vault.save_account(&account).unwrap();
        let at = service.now().checked_add(from_now).unwrap();
        let send =
            Op::new(account.id, OpKind::Send, OpTarget::Draft(DraftId::new()), Origin::Person);
        vault.enqueue_op(&send.not_before(at)).unwrap();
        (dir, service)
    }

    #[tokio::test]
    async fn a_message_about_to_go_is_something_to_stay_up_for() {
        let (_dir, service) = with_a_send_due_at(SignedDuration::from_mins(1));
        assert_eq!(busy(&service).as_deref(), Some("Sending mail"));
    }

    #[tokio::test]
    async fn a_message_for_later_only_sets_the_next_wake() {
        let (_dir, service) = with_a_send_due_at(SignedDuration::from_mins(20));
        assert_eq!(busy(&service), None);
        let latest = service.now().checked_add(SignedDuration::from_mins(20)).unwrap();
        assert!(next_wake(&service).unwrap() <= latest);
    }

    #[tokio::test]
    async fn a_message_long_overdue_does_not_hold_the_phone_awake() {
        let (_dir, service) = with_a_send_due_at(SignedDuration::from_mins(-30));
        assert_eq!(busy(&service), None);
    }

    #[tokio::test]
    async fn a_cards_questions_do_not_ask_for_an_early_wake() {
        use jatayu_core::practice::{PracticeBody, PracticeCard, PracticeItem, PracticeOrigin};

        let (_dir, vault) = crate::mail::sync::wiring::tests::test_vault();
        let service = Arc::new(Service::new());
        let vault = service.set(vault);
        let body = PracticeBody::Card(PracticeCard::new("Ownership moves"));
        let mut card = PracticeItem::new(None, PracticeOrigin::Written, body, service.now());
        card.work = Some(PracticeWork::Prepare);
        vault.add_practice_item(&card).unwrap();
        let soon = service.now().checked_add(LEFT_OVER).unwrap();
        assert!(next_wake(&service).unwrap() > soon);
    }

    #[test]
    fn work_is_busy_until_its_guard_is_dropped() {
        let service = Service::new();
        let download = working(&service, Work::Download);
        assert_eq!(busy(&service).as_deref(), Some("An episode download"));
        drop(download);
        assert_eq!(busy(&service), None);

        let fetch = working(&service, Work::Fetch);
        assert_eq!(busy(&service), None, "a fetch is not worth a notice");
        assert!(!is_quiet(&service));
        drop(fetch);
        assert!(is_quiet(&service));
    }
}
