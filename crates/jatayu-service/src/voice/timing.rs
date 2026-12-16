//! How long the assistant's work has been taking lately, so that what a
//! conversation says while it waits fits how long the wait will be (see
//! `session.rs`, item 6).
//!
//! A fixed rule -- a few words after so long, a phrase for every tool --
//! fits one speed of model. A quick one then says "Hmm, let me think" just as
//! its answer arrives, and holds the answer behind a phrase for a lookup that
//! took a tenth of a second; a slow one, or a provider having a bad hour,
//! leaves the person with a single "hmm" and then the working sound for as
//! long as it takes. So three things are timed, every time they happen:
//!
//! - **First words**: from a turn's start to the first thing it gives the
//!   voice to say, or the first tool it calls.
//! - **A step**: from the last of a round of tools finishing to the model's
//!   next words or call -- the model reading what the tools found.
//! - **Each tool**, by name: from starting to finishing.
//!
//! What is expected is the middle of the last [`KEPT`] of each, the slower of
//! the two middles when there are an even number -- the rule a voice's speed
//! is kept by ([`Synthesiser::rate`](crate::speech::synth::Synthesiser::rate)).
//! One odd turn moves nothing, and a model or a provider that has become
//! slower or quicker shows within three. It is kept for the whole process, as
//! a voice's speed is: every conversation starts knowing, and nothing is
//! written down -- after a restart the first few turns are timed afresh,
//! against what the session assumes until then.

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// How many of the latest times each expectation is read from.
const KEPT: usize = 5;

/// The most tools timed. The assistant's tools are a fixed set of names, far
/// fewer than this; it only stops names that are not (a connection's tools,
/// say) from growing without end.
const MAX_TOOLS: usize = 256;

/// The latest times of one thing.
#[derive(Debug, Clone, Default, PartialEq)]
struct Recent(VecDeque<Duration>);

impl Recent {
    fn add(&mut self, took: Duration) {
        if self.0.len() == KEPT {
            self.0.pop_front();
        }
        self.0.push_back(took);
    }

    /// The middle of them, the slower of the two middles when there are an
    /// even number; `None` until something has been timed.
    fn expected(&self) -> Option<Duration> {
        let mut times: Vec<Duration> = self.0.iter().copied().collect();
        times.sort_unstable();
        times.get(times.len() / 2).copied()
    }
}

#[derive(Debug, Default)]
struct Lately {
    first_words: Recent,
    step: Recent,
    tools: HashMap<String, Recent>,
}

static LATELY: LazyLock<Mutex<Lately>> = LazyLock::new(Mutex::default);

fn lately() -> std::sync::MutexGuard<'static, Lately> {
    LATELY.lock().unwrap_or_else(|e| e.into_inner())
}

/// How long a turn has lately taken to give the voice something to say, or
/// to call a tool.
pub(crate) fn first_words() -> Option<Duration> {
    lately().first_words.expected()
}

/// How long the model has lately taken over its next words once its tools
/// have finished.
pub(crate) fn step() -> Option<Duration> {
    lately().step.expected()
}

/// How long `tool` has lately taken to run.
pub(crate) fn tool(tool: &str) -> Option<Duration> {
    lately().tools.get(tool).and_then(Recent::expected)
}

pub(crate) fn note_first_words(took: Duration) {
    lately().first_words.add(took);
}

pub(crate) fn note_step(took: Duration) {
    lately().step.add(took);
}

pub(crate) fn note_tool(tool: &str, took: Duration) {
    let mut lately = lately();
    if !lately.tools.contains_key(tool) && lately.tools.len() >= MAX_TOOLS {
        return;
    }
    lately.tools.entry(tool.to_string()).or_default().add(took);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn nothing_is_expected_until_something_has_been_timed() {
        assert_eq!(Recent::default().expected(), None);
    }

    #[test]
    fn the_middle_of_the_latest_is_expected_and_one_odd_time_moves_nothing() {
        let mut recent = Recent::default();
        for took in [800, 900, 30_000, 850, 820] {
            recent.add(ms(took));
        }
        assert_eq!(recent.expected(), Some(ms(850)));
        // Of an even number, the slower middle.
        let mut two = Recent::default();
        two.add(ms(400));
        two.add(ms(900));
        assert_eq!(two.expected(), Some(ms(900)));
    }

    #[test]
    fn a_model_grown_slower_shows_within_three_turns() {
        let mut recent = Recent::default();
        for _ in 0..KEPT {
            recent.add(ms(700));
        }
        recent.add(ms(5_000));
        recent.add(ms(5_000));
        assert_eq!(recent.expected(), Some(ms(700)));
        recent.add(ms(5_000));
        assert_eq!(recent.expected(), Some(ms(5_000)));
    }

    #[test]
    fn each_tool_is_timed_by_its_name() {
        note_tool("timing_test_quick_tool", ms(100));
        note_tool("timing_test_slow_tool", ms(4_000));
        assert_eq!(tool("timing_test_quick_tool"), Some(ms(100)));
        assert_eq!(tool("timing_test_slow_tool"), Some(ms(4_000)));
        assert_eq!(tool("timing_test_never_ran"), None);
    }
}
