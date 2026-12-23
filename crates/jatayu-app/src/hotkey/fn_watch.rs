//! What the Fn key's going down and up mean, once Fn as half of a
//! combination is told apart.
//!
//! Fn on its own is a key to talk with, and Fn with Delete is how a Mac laptop
//! deletes forwards. Both begin with Fn going down, so a press is reported
//! only once Fn has been down for [`GRACE`] with nothing else pressed, or has
//! come up again by itself; and it is taken back if the other key comes a
//! little later than that. A function of its inputs, so that it is tested on
//! every platform though only macOS listens.

use std::time::{Duration, Instant};

/// How long Fn is down on its own before it counts as pressed: long enough
/// for the other key of most combinations, short enough not to be noticed.
pub const GRACE: Duration = Duration::from_millis(150);

/// Another key this soon after Fn makes a combination of them, though the
/// press has been reported. Later than this somebody is talking, and a key
/// brushed is not a reason to throw away what they said.
const COMBINES_WITHIN: Duration = Duration::from_secs(1);

/// Something the keyboard did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Fn went down; `alone` is whether no other modifier was held.
    Down {
        alone: bool,
    },
    Up,
    /// Any other key went down.
    Other,
    /// [`GRACE`] is over for the press that asked for it.
    Waited(u64),
}

/// What that comes to. `since` is when Fn went down, which is when a press
/// happened however late it is reported: what a hold is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Nothing,
    /// Say [`Input::Waited`] with this number after [`GRACE`].
    Wait(u64),
    Press {
        since: Instant,
    },
    Release,
    /// Down and up again within the grace: a press and a release.
    Tap {
        since: Instant,
    },
    /// The press reported for `since` was half of a combination after all.
    TakeBack {
        since: Instant,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Up,
    /// Down, and not yet known to be on its own.
    Waiting { press: u64, since: Instant },
    /// Down, and reported as pressed.
    Pressed { since: Instant },
    /// Down as half of a combination: nothing to report until it is up.
    Combined,
}

#[derive(Debug, Default)]
pub struct Watch {
    state: State,
    /// Numbers the presses, so that a wait begun for one says nothing about
    /// the next.
    presses: u64,
}

impl Watch {
    pub fn hear(&mut self, input: Input, at: Instant) -> Output {
        let (state, output) = match (self.state, input) {
            // Down again while it is thought to be pressed: the release went
            // missing. It is given now, and the new press is let go by -- the
            // person presses once more -- rather than begin at the same instant.
            (State::Pressed { .. }, Input::Down { .. }) => (State::Combined, Output::Release),
            (_, Input::Down { alone: true }) => {
                self.presses += 1;
                let press = self.presses;
                (State::Waiting { press, since: at }, Output::Wait(press))
            }
            (_, Input::Down { alone: false }) => (State::Combined, Output::Nothing),
            (State::Waiting { press, since }, Input::Waited(over)) if press == over => {
                (State::Pressed { since }, Output::Press { since })
            }
            (State::Waiting { .. }, Input::Other) => (State::Combined, Output::Nothing),
            (State::Pressed { since }, Input::Other)
                if at.saturating_duration_since(since) < COMBINES_WITHIN =>
            {
                (State::Combined, Output::TakeBack { since })
            }
            (State::Waiting { since, .. }, Input::Up) => (State::Up, Output::Tap { since }),
            (State::Pressed { .. }, Input::Up) => (State::Up, Output::Release),
            (_, Input::Up) => (State::Up, Output::Nothing),
            (state, Input::Other | Input::Waited(_)) => (state, Output::Nothing),
        };
        self.state = state;
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: Input = Input::Down { alone: true };

    fn at(ms: u64) -> Instant {
        // One base for every call, so differences are what the test says.
        static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *BASE.get_or_init(Instant::now) + Duration::from_millis(ms)
    }

    fn outputs(inputs: &[(u64, Input)]) -> Vec<Output> {
        let mut watch = Watch::default();
        inputs.iter().map(|&(ms, input)| watch.hear(input, at(ms))).collect()
    }

    #[test]
    fn held_on_its_own_it_is_a_press_from_when_it_went_down_and_a_release() {
        assert_eq!(
            outputs(&[(0, DOWN), (150, Input::Waited(1)), (2_000, Input::Up)]),
            [Output::Wait(1), Output::Press { since: at(0) }, Output::Release]
        );
    }

    #[test]
    fn let_go_within_the_grace_it_is_a_tap_and_the_wait_says_nothing_more() {
        assert_eq!(
            outputs(&[(0, DOWN), (90, Input::Up), (150, Input::Waited(1))]),
            [Output::Wait(1), Output::Tap { since: at(0) }, Output::Nothing]
        );
    }

    #[test]
    fn with_another_key_it_is_nothing_until_it_is_pressed_again() {
        let combined = [
            (0, DOWN),
            (100, Input::Other),
            (150, Input::Waited(1)),
            (300, Input::Other),
            (400, Input::Up),
            (500, DOWN),
        ];
        let said = outputs(&combined);
        assert_eq!(said[0], Output::Wait(1));
        assert!(said[1..5].iter().all(|o| *o == Output::Nothing));
        assert_eq!(said[5], Output::Wait(2));
        assert_eq!(
            outputs(&[(0, Input::Down { alone: false }), (900, Input::Up)]),
            [Output::Nothing, Output::Nothing]
        );
    }

    #[test]
    fn another_key_soon_after_the_press_takes_it_back_once_and_with_no_release() {
        let slow = [
            (0, DOWN),
            (150, Input::Waited(1)),
            (350, Input::Other),
            (500, Input::Other),
            (700, Input::Up),
        ];
        assert_eq!(
            outputs(&slow)[2..],
            [Output::TakeBack { since: at(0) }, Output::Nothing, Output::Nothing]
        );
    }

    #[test]
    fn a_key_brushed_while_talking_does_not_let_go() {
        let talking =
            [(0, DOWN), (150, Input::Waited(1)), (3_000, Input::Other), (4_000, Input::Up)];
        assert_eq!(outputs(&talking)[2..], [Output::Nothing, Output::Release]);
    }

    #[test]
    fn an_old_wait_does_not_press_for_a_new_one() {
        let twice = [
            (0, DOWN),
            (50, Input::Up),
            (100, DOWN),
            (150, Input::Waited(1)),
            (250, Input::Waited(2)),
        ];
        assert_eq!(
            outputs(&twice)[2..],
            [Output::Wait(2), Output::Nothing, Output::Press { since: at(100) }]
        );
    }

    #[test]
    fn a_release_that_went_missing_is_given_at_the_next_press() {
        let missed =
            [(0, DOWN), (150, Input::Waited(1)), (9_000, DOWN), (9_100, Input::Up), (9_500, DOWN)];
        assert_eq!(outputs(&missed)[2..], [Output::Release, Output::Nothing, Output::Wait(2)]);
    }
}
