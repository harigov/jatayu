//! What the Fn key's going down and up mean, once Fn as half of a
//! combination is told apart.
//!
//! Fn on its own is a key to talk with, and Fn with Delete is how a Mac laptop
//! deletes forwards. Both begin with Fn going down, so a press is reported
//! only once Fn has been down for [`GRACE`] with nothing else pressed, or has
//! come up again by itself. A function of its inputs, so that it is tested
//! on every platform though only macOS listens.

use std::time::Duration;

/// How long Fn is down on its own before it counts as pressed: long enough
/// for the other key of a combination, short enough not to be noticed.
pub const GRACE: Duration = Duration::from_millis(150);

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

/// What that comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Nothing,
    /// Say [`Input::Waited`] with this number after [`GRACE`].
    Wait(u64),
    Press,
    Release,
    /// Down and up again within the grace: both, one after the other.
    Tap,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Up,
    /// Down, and not yet known to be on its own.
    Waiting(u64),
    /// Down, and reported as pressed.
    Pressed,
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
    pub fn hear(&mut self, input: Input) -> Output {
        match (self.state, input) {
            // Down again while it is thought to be pressed: the release went
            // missing. It is given now, and the new press is let go by -- the
            // person presses once more -- rather than begin at the same instant.
            (State::Pressed, Input::Down { .. }) => {
                self.state = State::Combined;
                Output::Release
            }
            (_, Input::Down { alone: true }) => {
                self.presses += 1;
                self.state = State::Waiting(self.presses);
                Output::Wait(self.presses)
            }
            (_, Input::Down { alone: false }) => {
                self.state = State::Combined;
                Output::Nothing
            }
            (State::Waiting(press), Input::Waited(over)) if press == over => {
                self.state = State::Pressed;
                Output::Press
            }
            (State::Waiting(_), Input::Other) => {
                self.state = State::Combined;
                Output::Nothing
            }
            (state, Input::Up) => {
                self.state = State::Up;
                match state {
                    State::Waiting(_) => Output::Tap,
                    State::Pressed => Output::Release,
                    State::Up | State::Combined => Output::Nothing,
                }
            }
            (_, Input::Other | Input::Waited(_)) => Output::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: Input = Input::Down { alone: true };

    fn outputs(inputs: &[Input]) -> Vec<Output> {
        let mut watch = Watch::default();
        inputs.iter().map(|&i| watch.hear(i)).collect()
    }

    #[test]
    fn held_on_its_own_it_is_a_press_and_a_release() {
        assert_eq!(
            outputs(&[DOWN, Input::Waited(1), Input::Up]),
            [Output::Wait(1), Output::Press, Output::Release]
        );
    }

    #[test]
    fn let_go_within_the_grace_it_is_a_tap_and_the_wait_says_nothing_more() {
        assert_eq!(
            outputs(&[DOWN, Input::Up, Input::Waited(1)]),
            [Output::Wait(1), Output::Tap, Output::Nothing]
        );
    }

    #[test]
    fn with_another_key_it_is_nothing_until_it_is_pressed_again() {
        assert_eq!(
            outputs(&[DOWN, Input::Other, Input::Waited(1), Input::Other, Input::Up, DOWN]),
            [
                Output::Wait(1),
                Output::Nothing,
                Output::Nothing,
                Output::Nothing,
                Output::Nothing,
                Output::Wait(2)
            ]
        );
        assert_eq!(
            outputs(&[Input::Down { alone: false }, Input::Up]),
            [Output::Nothing, Output::Nothing]
        );
    }

    #[test]
    fn a_key_typed_while_talking_does_not_let_go() {
        assert_eq!(
            outputs(&[DOWN, Input::Waited(1), Input::Other, Input::Up])[2..],
            [Output::Nothing, Output::Release]
        );
    }

    #[test]
    fn an_old_wait_does_not_press_for_a_new_one() {
        assert_eq!(
            outputs(&[DOWN, Input::Up, DOWN, Input::Waited(1), Input::Waited(2)])[2..],
            [Output::Wait(2), Output::Nothing, Output::Press]
        );
    }

    #[test]
    fn a_release_that_went_missing_is_given_at_the_next_press() {
        assert_eq!(
            outputs(&[DOWN, Input::Waited(1), DOWN, Input::Up, DOWN])[2..],
            [Output::Release, Output::Nothing, Output::Wait(2)]
        );
    }
}
