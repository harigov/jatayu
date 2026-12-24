//! What the supervised workers have in common: how one is started, and how
//! its loop waits. When each runs is its own business, and stays with it.
//!
//! Loops that keep their own shape say why where they are. So do these,
//! which are not workers of a [`Supervisor`](crate::supervisor::Supervisor)
//! started this way: the scheduler, the jobs worker, the watch loop and the
//! notice router run on the process's own stop signal; a mail account's task
//! is one per account and keeps the vault it was started with; a meeting's
//! pipeline is one per meeting and ends with it; and the server's backup
//! loop belongs to no one person's vault.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use jatayu_core::Vault;
use jiff::Timestamp;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;

use crate::service::Service;
use crate::supervisor::{Outcome, TaskResult};

/// Start `run` as the task `key`, if it `serves` the open vault. Idempotent --
/// see [`crate::supervisor::Supervisor::ensure`] -- so it is called from every
/// unlock and costs nothing when the task is already there.
///
/// The vault is looked up again each time the task starts rather than kept:
/// the supervisor keeps the factory for as long as the process runs, and a
/// vault held by it would keep its write lock through a close, so opening it
/// again would come up read-only, and a restart after switching would be
/// working on the wrong vault. `serves` is asked again of the one found.
pub(crate) fn ensure<F, Fut>(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    key: &'static str,
    serves: fn(&Vault) -> bool,
    run: F,
) where
    F: Fn(Arc<Service>, Arc<Vault>, watch::Receiver<bool>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = TaskResult> + Send + 'static,
{
    if !serves(vault) {
        return;
    }
    let svc_for_task = svc.clone();
    svc.supervisor().ensure(key, move |stop| {
        let svc = svc_for_task.clone();
        let run = run.clone();
        Box::pin(async move {
            match svc.get() {
                Some(vault) if serves(&vault) => run(svc, vault, stop).await,
                _ => Ok(Outcome::Done),
            }
        })
    });
}

/// Why [`rest`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Woke {
    /// The task was asked to stop, or nobody is left to ask it anything.
    Stop,
    /// `wake` was rung.
    Rung,
    /// `until` came.
    Due,
}

/// Wait for the stop, a ring of `wake`, or `until`, whichever is first. With
/// neither of the last two, only the stop ends it. A ring given while nobody
/// was waiting is kept by the [`Notify`] and ends the next wait at once.
pub(crate) async fn rest(
    stop: &mut watch::Receiver<bool>,
    wake: Option<&Notify>,
    until: Option<Instant>,
) -> Woke {
    let rung = async {
        match wake {
            Some(wake) => wake.notified().await,
            None => std::future::pending().await,
        }
    };
    let due = async {
        match until {
            Some(until) => tokio::time::sleep_until(until).await,
            None => std::future::pending().await,
        }
    };
    let asked = async {
        loop {
            // The sender gone, or a `true` sent. A `false` asks nothing.
            if stop.changed().await.is_err() || *stop.borrow() {
                break;
            }
        }
    };
    tokio::select! {
        () = asked => Woke::Stop,
        () = rung => Woke::Rung,
        () = due => Woke::Due,
    }
}

/// What `work` came to, or `None` when a stop arrived first, `work` having
/// been dropped. For work that may take minutes, which a stop does not wait
/// for: a lock must not wait on a model or a server that has stopped
/// answering.
pub(crate) async fn unless_stopped<T>(
    stop: &mut watch::Receiver<bool>,
    work: impl Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        done = work => Some(done),
        () = async { let _ = stop.wait_for(|stop| *stop).await; } => None,
    }
}

/// How long to sleep for something due at `next`: no less than `min` and no
/// more than `max`, which is also the sleep when nothing is due.
///
/// Something already due, after a pass that has just done all it could, is
/// something that pass could not fetch or store. Asking again in a moment
/// would not help, so that too is `max`, not `min`.
pub(crate) fn sleep_until_due(
    next: Option<Timestamp>,
    now: Timestamp,
    min: Duration,
    max: Duration,
) -> Duration {
    let Some(next) = next else { return max };
    let millis = next.as_millisecond() - now.as_millisecond();
    if millis <= 0 {
        return max;
    }
    Duration::from_millis(millis as u64).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::SignedDuration;

    const HOUR: Duration = Duration::from_secs(3600);

    fn later(by: Duration) -> Option<Instant> {
        Some(Instant::now() + by)
    }

    #[tokio::test(start_paused = true)]
    async fn a_rest_ends_at_its_deadline() {
        let (_tx, mut stop) = watch::channel(false);
        let began = Instant::now();
        assert_eq!(rest(&mut stop, None, later(HOUR)).await, Woke::Due);
        assert_eq!(began.elapsed(), HOUR);
    }

    #[tokio::test(start_paused = true)]
    async fn a_rest_ends_at_a_ring_even_one_given_before_it() {
        let (_tx, mut stop) = watch::channel(false);
        let wake = Notify::new();
        wake.notify_one();
        let began = Instant::now();
        assert_eq!(rest(&mut stop, Some(&wake), later(HOUR)).await, Woke::Rung);
        assert_eq!(began.elapsed(), Duration::ZERO);
        // The one ring is spent.
        assert_eq!(rest(&mut stop, Some(&wake), later(HOUR)).await, Woke::Due);
    }

    #[tokio::test(start_paused = true)]
    async fn a_rest_ends_at_a_stop_or_when_nobody_can_send_one() {
        let (tx, mut stop) = watch::channel(false);
        let (rested, ()) = tokio::join!(rest(&mut stop, None, None), async {
            tokio::time::sleep(HOUR).await;
            tx.send(true).unwrap();
        });
        assert_eq!(rested, Woke::Stop);

        let (tx, mut stop) = watch::channel(false);
        drop(tx);
        assert_eq!(rest(&mut stop, None, later(HOUR)).await, Woke::Stop);
    }

    #[tokio::test(start_paused = true)]
    async fn a_false_sent_does_not_end_a_rest_or_move_its_deadline() {
        let (tx, mut stop) = watch::channel(false);
        let began = Instant::now();
        let (rested, ()) = tokio::join!(rest(&mut stop, None, later(HOUR)), async {
            tokio::time::sleep(HOUR / 2).await;
            tx.send(false).unwrap();
        });
        assert_eq!(rested, Woke::Due);
        assert_eq!(began.elapsed(), HOUR);
    }

    /// Says so when it is dropped.
    struct Dropped<'a>(&'a std::cell::Cell<bool>);

    impl Drop for Dropped<'_> {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn work_is_answered_unless_a_stop_drops_it() {
        let (tx, mut stop) = watch::channel(false);
        let work = async {
            tokio::time::sleep(HOUR).await;
            7
        };
        assert_eq!(unless_stopped(&mut stop, work).await, Some(7));

        let dropped = std::cell::Cell::new(false);
        let held = Dropped(&dropped);
        let work = async move {
            let _held = held;
            std::future::pending::<()>().await;
        };
        let (done, ()) = tokio::join!(unless_stopped(&mut stop, work), async {
            tx.send(true).unwrap();
        });
        assert_eq!(done, None);
        assert!(dropped.get());
    }

    #[test]
    fn the_sleep_is_until_the_next_due_within_its_bounds() {
        let now = Timestamp::from_second(1_800_000_000).unwrap();
        let (min, max) = (Duration::from_secs(60), Duration::from_secs(1800));
        let sleep = |next| sleep_until_due(next, now, min, max);
        let after = |secs| Some(now + SignedDuration::from_secs(secs));
        assert_eq!(sleep(None), max);
        assert_eq!(sleep(after(0)), max);
        assert_eq!(sleep(after(-60)), max);
        assert_eq!(sleep(after(5)), min);
        assert_eq!(sleep(after(600)), Duration::from_secs(600));
        assert_eq!(sleep(after(6 * 3600)), max);
    }
}
