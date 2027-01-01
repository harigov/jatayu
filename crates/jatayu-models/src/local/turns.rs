//! Who goes first when several want one model at once.
//!
//! Most models here answer one thing at a time: a second would only fight the
//! first for the same cores. What they are asked comes from people who are
//! waiting -- a spoken turn, the tools for a question just asked, a dictation
//! in another program -- and from work nobody is watching: a night's mail, an
//! hour's recording. So a model takes its turns through a [`Turnstile`]: one at
//! a time, and a person before whatever is queued behind nobody. What is
//! already running is finished first. It is milliseconds on a card and a few
//! seconds on the processor, and stopping it halfway would waste it.
//!
//! The recognisers on llama.cpp have a line of their own (`speech::on_llama`),
//! which can also stop between two words.

// Nothing takes a turn in a build that runs no model.
#![cfg_attr(not(any(feature = "speech", feature = "decisions")), allow(dead_code))]

use std::sync::{Condvar, Mutex};

/// Who wants the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// A person is waiting: the assistant choosing tools, a spoken turn.
    Interactive,
    /// Sorting mail, following up, a recording: nobody is waiting.
    Background,
}

impl Class {
    /// [`Class::Interactive`] inside [`interactive`], and background work
    /// otherwise.
    pub fn of_this_task() -> Self {
        if INTERACTIVE.try_with(|interactive| *interactive).unwrap_or(false) {
            Self::Interactive
        } else {
            Self::Background
        }
    }
}

tokio::task_local! {
    /// Set around a question somebody is waiting on. See [`interactive`].
    static INTERACTIVE: bool;
}

/// Run `question` as one a person is waiting on, not background work: the
/// decision model answers it before the questions queued for it (never in the
/// middle of one). Applies to the questions asked inside it on this task.
pub async fn interactive<F: std::future::Future>(question: F) -> F::Output {
    INTERACTIVE.scope(true, question).await
}

/// The order one model takes what it is asked in. See this module's doc.
#[derive(Default)]
pub struct Turnstile {
    turns: Mutex<Turns>,
    changed: Condvar,
}

#[derive(Default)]
struct Turns {
    /// Who has the model's turn now.
    holder: Option<Class>,
    /// How many people are waiting for it.
    interactive_waiting: usize,
}

/// A turn at the model. Dropping it gives the turn up.
#[must_use]
pub struct Turn<'a>(&'a Turnstile);

impl Turnstile {
    /// Wait for a turn as `class`. Blocks the thread it is called on, which
    /// is a blocking one.
    pub fn enter(&self, class: Class) -> Turn<'_> {
        let mut turns = self.turns.lock().unwrap_or_else(|e| e.into_inner());
        match class {
            Class::Interactive => {
                turns.interactive_waiting += 1;
                while turns.holder.is_some() {
                    turns = self.changed.wait(turns).unwrap_or_else(|e| e.into_inner());
                }
                turns.interactive_waiting -= 1;
            }
            Class::Background => {
                while turns.holder.is_some() || turns.interactive_waiting > 0 {
                    turns = self.changed.wait(turns).unwrap_or_else(|e| e.into_inner());
                }
            }
        }
        turns.holder = Some(class);
        Turn(self)
    }

    /// Whether anybody at all has the model now.
    pub fn busy(&self) -> bool {
        self.turns.lock().unwrap_or_else(|e| e.into_inner()).holder.is_some()
    }

    /// Whether a person has the model or waits for it. Background work does
    /// not count: a person who asks now waits for one piece of it at most.
    pub fn interactive_busy(&self) -> bool {
        let turns = self.turns.lock().unwrap_or_else(|e| e.into_inner());
        turns.interactive_waiting > 0 || turns.holder == Some(Class::Interactive)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.turns.lock().unwrap_or_else(|e| e.into_inner()).holder = None;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn only_a_person_makes_the_model_busy_for_asking() {
        let turnstile = Turnstile::default();
        {
            let _background = turnstile.enter(Class::Background);
            assert!(turnstile.busy());
            assert!(!turnstile.interactive_busy());
        }
        {
            let _interactive = turnstile.enter(Class::Interactive);
            assert!(turnstile.interactive_busy());
        }
        assert!(!turnstile.busy() && !turnstile.interactive_busy());
    }

    #[test]
    fn a_person_goes_before_queued_background_work() {
        let turnstile = Arc::new(Turnstile::default());
        let order = Arc::new(Mutex::new(Vec::new()));
        // Somebody's question holds the model while the others queue.
        let first = turnstile.enter(Class::Background);
        let mut waiting = Vec::new();
        for (name, class) in
            [("background", Class::Background), ("interactive", Class::Interactive)]
        {
            let (turnstile, order) = (turnstile.clone(), order.clone());
            waiting.push(std::thread::spawn(move || {
                let _turn = turnstile.enter(class);
                order.lock().unwrap().push(name);
            }));
            // Let each reach the queue before the next, so arrival order is
            // background first.
            std::thread::sleep(Duration::from_millis(100));
        }
        drop(first);
        for thread in waiting {
            thread.join().unwrap();
        }
        assert_eq!(*order.lock().unwrap(), ["interactive", "background"]);
    }

    #[tokio::test]
    async fn a_question_is_background_work_unless_somebody_waits_on_it() {
        assert_eq!(Class::of_this_task(), Class::Background);
        assert_eq!(interactive(async { Class::of_this_task() }).await, Class::Interactive);
    }
}
