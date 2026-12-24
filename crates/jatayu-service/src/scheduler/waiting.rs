//! A run waiting on its person: where the question goes, and the run's clock,
//! which stops while it waits.

use super::run::{RUN_CEILING, RUN_TIMEOUT};
use crate::agent::{Asker, ConfirmAnswer, Reach};
use crate::asking::{DeskAsker, DeskOrPhone};
use crate::reach::FromRun;
use crate::service::{Service, blocking};
use jatayu_core::routine::Routine;
use jatayu_core::{ConversationId, Vault};
use std::sync::Arc;
use std::time::Duration;

/// The person at this computer, for a run of `routine` to ask on the panel
/// ([`crate::asking`]): whenever the app has handed a desk over, for every
/// routine but a dream, whose work is proposals decided in the app.
pub(super) fn desk_for(service: &Arc<Service>, routine: &Routine) -> Option<Arc<dyn DeskAsker>> {
    if routine.kind.is_dream() {
        return None;
    }
    service.desk_asker_any()
}

/// Whether a run of `routine` may wait on somebody -- their answer to a
/// question on their phone, or their picking up a call with its result -- and
/// so must run beside the tick rather than in it, for the reason
/// `RoutineRuntime::detach` gives in `runtime::routine`. A run with a desk to
/// ask may wait on the person at this computer for as long as one with a
/// phone may wait on them there.
pub(super) fn may_wait(service: &Arc<Service>, routine: &Routine) -> bool {
    let phone = !routine.kind.is_dream()
        && (routine.delivery.asks() || routine.delivery.calls())
        && service.app_reachable();
    phone || desk_for(service, routine).is_some()
}

/// How a run of `routine` reaches its person: who it may ask, and the places
/// its result will be sent, in words for the model.
///
/// Who it may ask is the person on the app on their phone when the routine
/// asks there, and the person at this computer when there is a `desk`: both
/// at once, the first answer taken ([`DeskOrPhone`]), every question pausing
/// the run's clock. With no desk it is the phone alone.
///
/// Only the places it will actually reach: a phone app that cannot be reached
/// is left out, so the model is not told its reply is going somewhere it is
/// not.
pub(super) async fn reach_for(
    service: &Arc<Service>,
    _vault: &Arc<Vault>,
    routine: &Routine,
    conversation: Option<ConversationId>,
    desk: Option<Arc<dyn DeskAsker>>,
    clock: &Arc<WaitClock>,
) -> Reach {
    let mut sent_to = Vec::new();
    let reachable = service.has_phone_app().await;
    if reachable && routine.delivery.phone {
        sent_to.push("a notification on their phone that opens this conversation".to_string());
    }
    if routine.delivery.email.is_some() {
        sent_to.push("email".to_string());
    }
    let phone = if !routine.kind.is_dream() && routine.delivery.asks() && reachable {
        let from = FromRun { routine: routine.name.clone(), conversation, job: None };
        Some(Arc::new(Paused { asker: service.phone_asker(from), clock: clock.clone() })
            as Arc<dyn Asker>)
    } else {
        None
    };
    let asker = match desk {
        Some(desk) => {
            // With the person's questions sent to notifications and no phone,
            // nobody is asked, and the run parks or refuses as it did before
            // there was a desk: as `park_unattended` says.
            let park = blocking({
                let vault = _vault.clone();
                move || Ok(vault.agent_settings()?.park_unattended)
            })
            .await
            .unwrap_or(false);
            let both = DeskOrPhone::new(desk, phone, routine.name.clone())
                .park_unasked(park)
                .until(service.runs_withdrawn())
                .budget(crate::asking::RUN_DESK_BUDGET);
            Some(Arc::new(Paused { asker: Arc::new(both), clock: clock.clone() }) as Arc<dyn Asker>)
        }
        None => phone,
    };
    Reach { asker, sent_to, ..Reach::default() }
}

/// Run `turn` to its end, or stop it once it has *worked* for
/// [`RUN_TIMEOUT`]. `None` means it was stopped.
///
/// Working, not existing: the time it spent waiting on its person's answer
/// is not counted, because a run that asked at seven and was answered at half
/// past has not been running for half an hour. [`RUN_CEILING`] still bounds
/// the whole thing, answers included.
///
/// Tokio's clock rather than the system's, so a test that pauses time and
/// jumps past the budget sees the run stopped.
pub(super) async fn run_within_budget<F, T>(turn: F, clock: &WaitClock) -> Option<T>
where
    F: std::future::Future<Output = T>,
{
    let started = tokio::time::Instant::now();
    let mut turn = std::pin::pin!(turn);
    loop {
        let elapsed = started.elapsed();
        let worked = elapsed.saturating_sub(clock.waited());
        let left = RUN_TIMEOUT.saturating_sub(worked).min(RUN_CEILING.saturating_sub(elapsed));
        if left.is_zero() && (!clock.is_waiting() || elapsed >= RUN_CEILING) {
            return None;
        }
        // While it waits on an answer the budget is not spent, so look again
        // in a while rather than at a deadline that keeps moving.
        let nap = if left.is_zero() { Duration::from_secs(5) } else { left };
        tokio::select! {
            done = &mut turn => return Some(done),
            () = tokio::time::sleep(nap) => {}
        }
    }
}

/// How long a run has spent waiting on its person's answers.
///
/// Counts questions that overlap once: a model can ask for two deletions in
/// one breath, and they are put one after the other, but the run is waiting
/// either way and only the wall clock matters.
#[derive(Default)]
pub(super) struct WaitClock {
    state: std::sync::Mutex<WaitState>,
}

#[derive(Default)]
struct WaitState {
    /// Waits that have ended, added up.
    waited: Duration,
    /// How many questions are open, and since when the first of them was.
    open: u32,
    since: Option<tokio::time::Instant>,
}

impl WaitClock {
    /// Start waiting, until the guard drops.
    fn wait(self: &Arc<Self>) -> Waiting {
        let mut state = self.state.lock().unwrap();
        if state.open == 0 {
            state.since = Some(tokio::time::Instant::now());
        }
        state.open += 1;
        Waiting(self.clone())
    }

    fn waited(&self) -> Duration {
        let state = self.state.lock().unwrap();
        state.waited + state.since.map(|s| s.elapsed()).unwrap_or_default()
    }

    fn is_waiting(&self) -> bool {
        self.state.lock().unwrap().open > 0
    }
}

struct Waiting(Arc<WaitClock>);

impl Drop for Waiting {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.open = state.open.saturating_sub(1);
        if state.open == 0
            && let Some(since) = state.since.take()
        {
            state.waited += since.elapsed();
        }
    }
}

/// An asker whose questions pause a run's clock while they wait: the desk's
/// and the phone's, which know nothing of the run. The two waits overlap, and
/// overlapping waits are counted once.
struct Paused {
    asker: Arc<dyn Asker>,
    clock: Arc<WaitClock>,
}

impl Asker for Paused {
    fn confirm(
        &self,
        kind: &str,
        subject: &str,
        can_park: bool,
        site: Option<&str>,
    ) -> futures::future::BoxFuture<'static, ConfirmAnswer> {
        let asked = self.asker.confirm(kind, subject, can_park, site);
        let clock = self.clock.clone();
        Box::pin(async move {
            let _waiting = clock.wait();
            asked.await
        })
    }

    fn ask(
        &self,
        question: String,
        choices: Vec<String>,
    ) -> futures::future::BoxFuture<'static, Option<String>> {
        let asked = self.asker.ask(question, choices);
        let clock = self.clock.clone();
        Box::pin(async move {
            let _waiting = clock.wait();
            asked.await
        })
    }

    // Forwarded rather than left to the defaults, which would say every
    // question was put: a phone that did not take one must still be able to
    // say so, or the desk beside it could never decide.
    fn put_confirm(
        &self,
        kind: &str,
        subject: &str,
        can_park: bool,
        site: Option<&str>,
    ) -> futures::future::BoxFuture<'static, Option<ConfirmAnswer>> {
        let asked = self.asker.put_confirm(kind, subject, can_park, site);
        let clock = self.clock.clone();
        Box::pin(async move {
            let _waiting = clock.wait();
            asked.await
        })
    }

    fn put_ask(
        &self,
        question: String,
        choices: Vec<String>,
    ) -> futures::future::BoxFuture<'static, Option<Option<String>>> {
        let asked = self.asker.put_ask(question, choices);
        let clock = self.clock.clone();
        Box::pin(async move {
            let _waiting = clock.wait();
            asked.await
        })
    }

    fn asks_remotely(&self) -> bool {
        self.asker.asks_remotely()
    }

    fn records(&self) -> bool {
        self.asker.records()
    }

    fn beside_desk(&self, desk_id: &str) -> Option<Arc<dyn Asker>> {
        let asker = self.asker.beside_desk(desk_id)?;
        Some(Arc::new(Paused { asker, clock: self.clock.clone() }))
    }

    fn desk_answered(&self, answer: &str) {
        self.asker.desk_answered(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::routine::{DreamScope, Trigger};

    // ---- the desk -----------------------------------------------------------

    /// A desk that puts nothing: all these tests need is that there is one.
    struct NoDesk;

    impl DeskAsker for NoDesk {
        fn confirm(
            &self,
            _question: crate::asking::DeskQuestion,
        ) -> futures::future::BoxFuture<'static, Option<ConfirmAnswer>> {
            Box::pin(async { None })
        }

        fn ask(
            &self,
            _ask: crate::asking::DeskAsk,
        ) -> futures::future::BoxFuture<'static, Option<Option<String>>> {
            Box::pin(async { None })
        }

        fn withdraw(&self, _id: &str) {}
    }

    fn every_day_at_seven(name: &str) -> Routine {
        let at = jiff::civil::time(7, 0, 0, 0);
        Routine::new(
            name,
            "Look at my day.",
            Trigger::Schedule { at, days: Vec::new(), day_of_month: None },
        )
    }

    #[test]
    fn a_routine_may_ask_at_the_desk_and_so_runs_beside_the_tick_but_a_dream_does_not() {
        let service = Arc::new(Service::new());
        let routine = every_day_at_seven("Morning look");
        let dream = Routine::dream(DreamScope::Day);
        // No desk, no phone: nobody to wait on, as before.
        assert!(desk_for(&service, &routine).is_none());
        assert!(!may_wait(&service, &routine));

        service.set_desk_asker(Arc::new(NoDesk));
        assert!(desk_for(&service, &routine).is_some());
        assert!(may_wait(&service, &routine), "it may wait on the person at the desk");
        // A dream's work is proposals, decided in the app.
        assert!(desk_for(&service, &dream).is_none());
        assert!(!may_wait(&service, &dream));
    }

    /// Answers after `after`, of tokio's paused clock.
    struct Slow {
        after: Duration,
    }

    impl Asker for Slow {
        fn confirm(
            &self,
            _kind: &str,
            _subject: &str,
            _can_park: bool,
            _site: Option<&str>,
        ) -> futures::future::BoxFuture<'static, ConfirmAnswer> {
            let after = self.after;
            Box::pin(async move {
                tokio::time::sleep(after).await;
                ConfirmAnswer::Confirm
            })
        }

        fn ask(
            &self,
            _question: String,
            _choices: Vec<String>,
        ) -> futures::future::BoxFuture<'static, Option<String>> {
            let after = self.after;
            Box::pin(async move {
                tokio::time::sleep(after).await;
                Some("Friday".to_string())
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_question_at_the_desk_pauses_the_runs_clock_while_it_waits() {
        let clock = Arc::new(WaitClock::default());
        let asker = Paused {
            asker: Arc::new(Slow { after: Duration::from_secs(600) }),
            clock: clock.clone(),
        };

        assert_eq!(
            asker.confirm("destructive", "the deck", true, None).await,
            ConfirmAnswer::Confirm
        );
        assert!(!clock.is_waiting());
        assert_eq!(clock.waited(), Duration::from_secs(600));
        assert_eq!(asker.ask("Which day?".into(), Vec::new()).await.as_deref(), Some("Friday"));
        assert_eq!(
            clock.waited(),
            Duration::from_secs(1_200),
            "ten minutes more, not counted as work"
        );
    }
}
