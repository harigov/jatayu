//! Who has the microphone or the speakers, and who may take them next.
//!
//! A meeting being recorded, a conversation with the assistant, a dictation
//! and something being read aloud each hold a slot of their own. Every one of
//! them is refused or let in here, and every question of whether anything has
//! the floor is asked here.
//!
//! The slots are locked in one order and no other: capture, voice, dictation,
//! listening. Two starts pressed together then either see each other or wait
//! for each other, and neither can hold what the other is waiting on.

use std::sync::{Mutex, MutexGuard};

use jatayu_service::error::{CommandError, CommandResult, codes};

use crate::dictation::DictationHandle;
use crate::listen::ListenHandle;
use crate::voice::VoiceHandle;

// What differs between the desktop shell and the phone's, picked once.
//
// Each shell's file supplies, with these names and signatures:
//
// * `CaptureSlot`, what a meeting being recorded holds: a phone records none,
//   so there it is a type with no values;
// * `reclaim`, which frees the slot of a recording that ended on its own.
#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
use desktop as platform;
#[cfg(mobile)]
mod mobile;
#[cfg(mobile)]
use mobile as platform;

use platform::{CaptureSlot, reclaim};

/// What can have the microphone or the speakers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Use {
    Meeting,
    Conversation,
    Dictation,
    Listening,
}

/// In the order their slots are locked.
const USES: [Use; 4] = [Use::Meeting, Use::Conversation, Use::Dictation, Use::Listening];

/// The slots there are to look at. `capture` is None on a phone, and a
/// recording started with no window has only that one. See
/// `AppState::floor`.
#[derive(Default)]
pub(crate) struct Floor<'a> {
    pub capture: Option<&'a Mutex<Option<CaptureSlot>>>,
    pub voice: Option<&'a Mutex<Option<VoiceHandle>>>,
    pub dictation: Option<&'a Mutex<Option<DictationHandle>>>,
    pub listen: Option<&'a Mutex<Option<ListenHandle>>>,
}

/// The slots of a [`Floor`], locked.
pub(crate) struct Guards<'a> {
    capture: Option<MutexGuard<'a, Option<CaptureSlot>>>,
    voice: Option<MutexGuard<'a, Option<VoiceHandle>>>,
    dictation: Option<MutexGuard<'a, Option<DictationHandle>>>,
    listen: Option<MutexGuard<'a, Option<ListenHandle>>>,
}

/// A floor that is asked for a slot it was not given is a mistake in the
/// caller, not something to carry on from.
const NOT_GIVEN: &str = "the floor was not given the slot being claimed";

impl Guards<'_> {
    pub fn capture(&mut self) -> &mut Option<CaptureSlot> {
        self.capture.as_deref_mut().expect(NOT_GIVEN)
    }

    pub fn voice(&mut self) -> &mut Option<VoiceHandle> {
        self.voice.as_deref_mut().expect(NOT_GIVEN)
    }

    pub fn dictation(&mut self) -> &mut Option<DictationHandle> {
        self.dictation.as_deref_mut().expect(NOT_GIVEN)
    }

    pub fn listen(&mut self) -> &mut Option<ListenHandle> {
        self.listen.as_deref_mut().expect(NOT_GIVEN)
    }

    fn holds(&self, held: Use) -> bool {
        match held {
            Use::Meeting => self.capture.as_ref().is_some_and(|slot| slot.is_some()),
            Use::Conversation => self.voice.as_ref().is_some_and(|slot| slot.is_some()),
            Use::Dictation => self.dictation.as_ref().is_some_and(|slot| slot.is_some()),
            Use::Listening => self.listen.as_ref().is_some_and(|slot| slot.is_some()),
        }
    }
}

impl<'a> Floor<'a> {
    /// Lock the slots in the one order, free that of a recording that has
    /// ended, say why `wanted` cannot be had, or run `claim`, which writes
    /// its slot, with all of them still locked.
    pub fn take<T>(
        &self,
        wanted: Use,
        claim: impl FnOnce(&mut Guards<'a>) -> T,
    ) -> CommandResult<T> {
        // Fields are built in the order written here, which is the order the
        // locks are taken in.
        let mut held = Guards {
            capture: self.capture.map(|slot| slot.lock().unwrap()),
            voice: self.voice.map(|slot| slot.lock().unwrap()),
            dictation: self.dictation.map(|slot| slot.lock().unwrap()),
            listen: self.listen.map(|slot| slot.lock().unwrap()),
        };
        // A recording that ended on its own may not have cleared its slot yet.
        if let Some(recording) = held.capture.as_deref_mut() {
            reclaim(recording);
        }
        // A recording is answered for first, and what is wanted already being
        // under way last.
        let mut others = USES;
        others.sort_by_key(|&other| other == wanted && other != Use::Meeting);
        if let Some(refused) =
            others.into_iter().filter(|&other| held.holds(other)).find_map(|o| refusal(wanted, o))
        {
            return Err(refused);
        }
        Ok(claim(&mut held))
    }

    /// What has the floor now, a meeting first. Each slot is locked for the
    /// look at it and let go before the next, and only as far as is asked for.
    pub fn holders(&self) -> impl Iterator<Item = Use> + '_ {
        USES.into_iter().filter(|&held| match held {
            Use::Meeting => taken(self.capture),
            Use::Conversation => taken(self.voice),
            Use::Dictation => taken(self.dictation),
            Use::Listening => taken(self.listen),
        })
    }
}

fn taken<T>(slot: Option<&Mutex<Option<T>>>) -> bool {
    slot.is_some_and(|slot| slot.lock().is_ok_and(|s| s.is_some()))
}

/// Why `wanted` cannot be had while `held` is: the whole table.
fn refusal(wanted: Use, held: Use) -> Option<CommandError> {
    use Use::{Conversation, Dictation, Listening, Meeting};
    let (code, why) = match (wanted, held) {
        (Meeting, Meeting) => ("already_running", "a recording is already in progress"),
        (Meeting, Conversation) => {
            ("conflict", "Stop talking to the assistant before recording a meeting.")
        }
        (Meeting, Dictation) => ("conflict", "Finish dictating before recording a meeting."),
        (Conversation, Meeting) => (
            codes::BUSY,
            "A meeting is being recorded, and it has the microphone. Stop recording to talk to the assistant.",
        ),
        (Conversation, Conversation) => (
            codes::BUSY,
            "You are already talking to the assistant, or the last conversation has not quite ended.",
        ),
        (Conversation, Dictation) => (
            codes::BUSY,
            "You are dictating, and it has the microphone. Finish dictating to talk to the assistant.",
        ),
        (Dictation, Meeting) => (
            codes::BUSY,
            "A meeting is being recorded, and it has the microphone. Stop recording to dictate.",
        ),
        (Dictation, Conversation) => (
            codes::BUSY,
            "You are talking to the assistant, which has the microphone. End the conversation to dictate.",
        ),
        (Dictation, Dictation) => {
            (codes::BUSY, "You are already dictating, or the last dictation has not quite ended.")
        }
        (Listening, Meeting) => (
            codes::BUSY,
            "A meeting is being recorded, and it would record this too. Stop recording to listen to something.",
        ),
        (Listening, Conversation) => (
            codes::BUSY,
            "You are talking to the assistant, which has the speakers. End the conversation to listen to something.",
        ),
        (Listening, Dictation) => (
            codes::BUSY,
            "You are dictating, and the microphone would hear it. Finish dictating to listen to something.",
        ),
        // What is being read aloud gives way: it is replaced by the next, and
        // stopped by whatever takes the microphone.
        (Meeting | Conversation | Dictation | Listening, Listening) => return None,
    };
    Some(CommandError::new(code, why))
}

// A recording's slot, which these fill, is a desktop's.
#[cfg(all(test, desktop))]
mod tests {
    use std::sync::TryLockError;
    use std::time::{Duration, Instant};

    use super::*;

    #[derive(Default)]
    struct Slots {
        capture: Mutex<Option<CaptureSlot>>,
        voice: Mutex<Option<VoiceHandle>>,
        dictation: Mutex<Option<DictationHandle>>,
        listen: Mutex<Option<ListenHandle>>,
    }

    impl Slots {
        fn floor(&self) -> Floor<'_> {
            Floor {
                capture: Some(&self.capture),
                voice: Some(&self.voice),
                dictation: Some(&self.dictation),
                listen: Some(&self.listen),
            }
        }

        fn fill(&self, held: Use) {
            match held {
                Use::Meeting => *self.capture.lock().unwrap() = Some(CaptureSlot::Starting),
                Use::Conversation => {
                    *self.voice.lock().unwrap() = Some(VoiceHandle::Starting(Default::default()))
                }
                Use::Dictation => {
                    *self.dictation.lock().unwrap() =
                        Some(DictationHandle::Starting(Default::default()))
                }
                Use::Listening => {
                    *self.listen.lock().unwrap() =
                        Some(ListenHandle::Starting { id: 0, held: Default::default() })
                }
            }
        }
    }

    /// What is wanted, what holds the floor, and the code and sentence.
    type Row = (Use, Use, Option<(&'static str, &'static str)>);

    #[test]
    fn each_is_refused_or_let_in_by_what_holds_the_floor() {
        use Use::{Conversation, Dictation, Listening, Meeting};
        let table: [Row; 16] = [
            (Meeting, Meeting, Some(("already_running", "a recording is already in progress"))),
            (
                Meeting,
                Conversation,
                Some(("conflict", "Stop talking to the assistant before recording a meeting.")),
            ),
            (
                Meeting,
                Dictation,
                Some(("conflict", "Finish dictating before recording a meeting.")),
            ),
            (Meeting, Listening, None),
            (
                Conversation,
                Meeting,
                Some((
                    "busy",
                    "A meeting is being recorded, and it has the microphone. Stop recording to talk to the assistant.",
                )),
            ),
            (
                Conversation,
                Conversation,
                Some((
                    "busy",
                    "You are already talking to the assistant, or the last conversation has not quite ended.",
                )),
            ),
            (
                Conversation,
                Dictation,
                Some((
                    "busy",
                    "You are dictating, and it has the microphone. Finish dictating to talk to the assistant.",
                )),
            ),
            (Conversation, Listening, None),
            (
                Dictation,
                Meeting,
                Some((
                    "busy",
                    "A meeting is being recorded, and it has the microphone. Stop recording to dictate.",
                )),
            ),
            (
                Dictation,
                Conversation,
                Some((
                    "busy",
                    "You are talking to the assistant, which has the microphone. End the conversation to dictate.",
                )),
            ),
            (
                Dictation,
                Dictation,
                Some((
                    "busy",
                    "You are already dictating, or the last dictation has not quite ended.",
                )),
            ),
            (Dictation, Listening, None),
            (
                Listening,
                Meeting,
                Some((
                    "busy",
                    "A meeting is being recorded, and it would record this too. Stop recording to listen to something.",
                )),
            ),
            (
                Listening,
                Conversation,
                Some((
                    "busy",
                    "You are talking to the assistant, which has the speakers. End the conversation to listen to something.",
                )),
            ),
            (
                Listening,
                Dictation,
                Some((
                    "busy",
                    "You are dictating, and the microphone would hear it. Finish dictating to listen to something.",
                )),
            ),
            (Listening, Listening, None),
        ];
        for wanted in USES {
            for held in USES {
                assert!(
                    table.iter().any(|row| (row.0, row.1) == (wanted, held)),
                    "{wanted:?} against {held:?} is not in the table"
                );
            }
        }
        for (wanted, held, expected) in table {
            let slots = Slots::default();
            slots.fill(held);
            let mut claimed = false;
            let answer = slots.floor().take(wanted, |_| claimed = true);
            let refused = answer.err().map(|e| (e.code, e.message));
            let expected = expected.map(|(code, why)| (code.to_string(), why.to_string()));
            assert_eq!(refused, expected, "{wanted:?} against {held:?}");
            assert_eq!(claimed, expected.is_none(), "{wanted:?} against {held:?}");
            assert!(slots.floor().holders().eq([held]), "{held:?} holds the floor");
        }
    }

    fn locked<T>(slot: &Mutex<T>) -> bool {
        matches!(slot.try_lock(), Err(TryLockError::WouldBlock))
    }

    /// With one slot held elsewhere, a claim must be waiting on it holding
    /// every slot before it in the order and none after it.
    #[test]
    fn the_slots_are_locked_in_the_one_order() {
        for (stopped_at, waited_on) in USES.into_iter().enumerate() {
            let slots = Slots::default();
            let each = || {
                [
                    locked(&slots.capture),
                    locked(&slots.voice),
                    locked(&slots.dictation),
                    locked(&slots.listen),
                ]
            };
            let (capture, voice, dictation, listen);
            (capture, voice, dictation, listen) = (
                (stopped_at == 0).then(|| slots.capture.lock().unwrap()),
                (stopped_at == 1).then(|| slots.voice.lock().unwrap()),
                (stopped_at == 2).then(|| slots.dictation.lock().unwrap()),
                (stopped_at == 3).then(|| slots.listen.lock().unwrap()),
            );
            std::thread::scope(|scope| {
                let claim = scope.spawn(|| slots.floor().take(Use::Listening, |_| ()));
                let deadline = Instant::now() + Duration::from_secs(5);
                while !each()[..stopped_at].iter().all(|&l| l) && Instant::now() < deadline {
                    std::thread::yield_now();
                }
                // Time to have taken one it should not have.
                std::thread::sleep(Duration::from_millis(50));
                let seen = each();
                // Before any assertion, so a failure cannot leave the other
                // thread waiting for ever.
                drop((capture, voice, dictation, listen));
                claim.join().unwrap().expect("nothing holds the floor");
                let expected: [bool; 4] = std::array::from_fn(|i| i <= stopped_at);
                assert_eq!(seen, expected, "waiting on {waited_on:?}");
            });
        }
    }
}
