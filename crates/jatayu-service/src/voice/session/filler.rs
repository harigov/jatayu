//! What is said while the assistant works, and when the working sound plays.

use super::pacing::{Filler, OVERRUN, WORTH_FILLING, filler_delay, pulse_delay, spacing};
use super::turn::TurnState;
use super::{Session, Timed};
use crate::speech::synth::Synthesiser;
use crate::voice::VoiceState;
use crate::voice::phrases::Errand;
use std::time::Duration;
use tokio::time::Instant;

/// About how long the reply's first sentence is, in characters: what the
/// voice has to make before it can say anything, as the narrator reckons it.
const FIRST_SENTENCE: f64 = 60.0;

/// How fast a voice is taken to make speech, in characters a second, until it
/// has been timed: the narrator's own assumption.
const ASSUMED_VOICE_RATE: f64 = 60.0;

/// How long a voice heard as it makes a clip is taken to need for the first of
/// it, until it has been timed.
const ASSUMED_FIRST_SOUND: Duration = Duration::from_millis(500);

/// How soon a wait that has become slow is looked at again when it was no
/// moment for words -- something playing, somebody talking.
const SLOW_RECHECK: Duration = Duration::from_secs(1);

/// The most phrases one turn says, however long it works: past these, the
/// working sound alone.
pub(super) const MAX_PHRASES: u8 = 4;

impl Session {
    // ---- saying something while it works -----------------------------------

    /// (6) The decision model said what kind of work the turn is. If the
    /// first few words are still ahead and nothing else has given the turn
    /// something to say, they are dealt for that kind instead of thinking,
    /// and the next for it is made ready at once.
    pub(super) fn on_phrase_chosen(&mut self, turn: u64, errand: Option<Errand>) {
        let Some(errand) = errand else { return };
        let now = Instant::now();
        let applies = self.turn.as_ref().is_some_and(|t| {
            t.id == turn
                && !t.done
                && !t.cancelling
                && !t.failed
                && !t.spoken
                && t.due.is_some_and(|(at, current)| current == Errand::Thinking && at > now)
        });
        if !applies {
            return;
        }
        if let Some(t) = self.turn.as_mut()
            && let Some((at, _)) = t.due
        {
            t.due = Some((at, errand));
        }
        // Made now alongside the turn by a voice that has others to make it.
        // One on this computer has only itself, and the answer is not to wait
        // behind it: it has had its phrases made while it was listening.
        if self.pacing.filler != Filler::Never && !self.voice.made_here() {
            let next = self.phrasebook.peek(errand);
            self.voice.rehearse(next.to_string());
        }
    }

    /// (3) A tool call ends the text before it, so whatever the splitter was
    /// holding back to see what came next is a sentence now. Held, "Let me
    /// check your calendar." waited for the words after the call, and was
    /// said in front of the answer, long after it was meant.
    pub(super) fn text_before_a_tool(&mut self) {
        let Some(t) = self.turn.as_mut() else { return };
        let tail = t.splitter.finish();
        // What comes after the tool has been waited for as long as anything.
        t.splitter.open_early();
        if let Some(tail) = tail {
            self.enqueue_reply(tail);
        }
        // Nor does it wait for more to be said with it: nothing comes until
        // the tool is done.
        self.narrator.flush();
    }

    /// (6) A tool is about to run. Ending the conversation takes no time, and
    /// "One moment" -- or "Hmm, let me think" while the goodbye is written --
    /// says the opposite of what is happening.
    ///
    /// Nor for handing over the microphone (17): "Okay, one sec." in front of
    /// "Go ahead." has them waiting for nothing.
    ///
    /// Any other tool has its words now if the wait it begins -- the tool,
    /// and the model reading what it found -- is expected to be long enough
    /// to be worth them, and only once it has run [`OVERRUN`] past what was
    /// expected if not: a lookup in the vault that takes a tenth of a second
    /// is not held up behind "Let me check your calendar."
    ///
    /// Whether the tool has been seen to: its words said or set for later, or
    /// none wanted.
    pub(super) fn tool_phrase(&mut self, tool: &str) -> bool {
        if tool == crate::voice::END_TOOL || tool == crate::voice::DICTATE_TOOL {
            if let Some(t) = self.turn.as_mut() {
                t.due = None;
                t.quiet_until = None;
            }
            return true;
        }
        let errand = Errand::of(tool);
        let ahead = self.pacing.tool(tool) + self.pacing.step();
        if ahead >= WORTH_FILLING {
            if let Some(t) = self.turn.as_mut() {
                t.due = None;
            }
            return self.fill(errand);
        }
        let Some(t) = self.turn.as_mut() else { return false };
        t.due = Some((Instant::now() + ahead + OVERRUN, errand));
        true
    }

    /// (6) When a turn that has said nothing says a few words for it, if it
    /// still has nothing to say by then: from how long it is expected to take
    /// to give the voice something, and the voice to make that into speech.
    pub(super) fn first_filler_after(&self) -> Option<Duration> {
        match self.pacing.filler {
            Filler::Never => None,
            #[cfg(test)]
            Filler::After(after) => Some(after),
            Filler::Expected => {
                Some(filler_delay(self.pacing.first_words() + self.making_first_sentence()))
            }
        }
    }

    /// How long the voice takes over a reply's first sentence before any of it
    /// can be heard: to its first sound, for one heard as it is made, and all of
    /// it, at the rate it has been making speech, for any other. Nothing when
    /// nothing is timed.
    pub(super) fn making_first_sentence(&self) -> Duration {
        if !self.pacing.timed() {
            return Duration::ZERO;
        }
        if self.voice.in_pieces() {
            return self.voice.first_sound().unwrap_or(ASSUMED_FIRST_SOUND);
        }
        let rate = self
            .voice
            .rate()
            .filter(|rate| rate.is_finite() && *rate > 0.0)
            .unwrap_or(ASSUMED_VOICE_RATE);
        Duration::from_secs_f64(FIRST_SENTENCE / rate)
    }

    /// The turn under way, while it is still working and still speaks.
    pub(super) fn working_turn(&self) -> Option<&TurnState> {
        self.turn.as_ref().filter(|t| !t.done && !t.cancelling && !t.failed)
    }

    /// (6) Whether the working sound holds off for a turn that has said
    /// nothing: until the moment its first few words were due, which come
    /// first.
    pub(super) fn holding_the_working_sound(&self) -> bool {
        self.working_turn()
            .is_some_and(|t| !t.spoken && t.quiet_until.is_some_and(|at| at > Instant::now()))
    }

    /// (12) Whether a session in `state` is working with nothing of its own
    /// playing or held, so that a wait in it may call for the working sound.
    pub(super) fn working_eligible(&self, state: VoiceState) -> bool {
        !self.stopping
            && self.dictation.is_none()
            && matches!(
                state,
                VoiceState::Understanding | VoiceState::Thinking | VoiceState::Speaking
            )
            && !self.narrator.playing()
            && !self.paused
    }

    /// (12) When the working sound may begin for the silent wait under way:
    /// now for a wait expected to be long, and after it has run over for a
    /// short one; held until a turn's first few words have been due, and
    /// never before a wait has had its moment.
    pub(super) fn pulse_after(&self) -> Option<Instant> {
        let since = self.working_since?;
        if self.holding_the_working_sound() {
            return self.working_turn().and_then(|t| t.quiet_until);
        }
        let (anchor, expected) = self.expected_wait_under_way();
        Some(anchor.max(since) + pulse_delay(expected))
    }

    /// (12) When the loop next wakes for the working sound: only while it is
    /// off and its moment is still ahead, so a wait already pulsing or one
    /// whose moment has passed wakes for nothing.
    pub(super) fn working_at(&self) -> Option<Instant> {
        if self.working || !self.working_eligible(self.derive_state()) {
            return None;
        }
        let at = self.pulse_after()?;
        (at > Instant::now()).then_some(at)
    }

    /// (12) What the silent wait under way is expected to be, and when it
    /// began: the tool and the model's step after it while a tool runs, the
    /// model's first words or next step while it is timed, the voice making a
    /// queued sentence while nothing is ready, and no expectation at all for a
    /// transcription or reading with nothing timed.
    fn expected_wait_under_way(&self) -> (Instant, Duration) {
        if let Some(t) = self.working_turn() {
            if let Some((name, began)) = t.tools.values().min_by_key(|(_, began)| *began) {
                return (*began, self.pacing.tool(name) + self.pacing.step());
            }
            if let Some((since, what)) = t.timing {
                let expected = match what {
                    Timed::FirstWords => self.pacing.first_words() + self.making_first_sentence(),
                    Timed::Step => self.pacing.step() + self.making_first_sentence(),
                };
                return (since, expected);
            }
            if let Some(queued) = t.queued_at {
                return (queued, self.making_first_sentence());
            }
        }
        (self.working_since.unwrap_or_else(Instant::now), Duration::ZERO)
    }

    /// (6) The turn has given the voice something to say, or called a tool:
    /// what was being timed is over, and how long it took is kept.
    pub(super) fn something_to_say(&mut self) {
        let timed = self.pacing.timed();
        let Some(t) = self.turn.as_mut() else { return };
        if let Some((since, what)) = t.timing.take()
            && timed
        {
            let took = since.elapsed();
            match what {
                Timed::FirstWords => crate::voice::timing::note_first_words(took),
                Timed::Step => crate::voice::timing::note_step(took),
            }
        }
    }

    /// (6) When the wait under way becomes slow:
    /// [`SLOW_AFTER`](super::pacing::SLOW_AFTER), or twice what it usually takes if
    /// that is longer, since the last sign of the turn getting anywhere -- or since
    /// the tool running longest began, a tool saying nothing while it runs. Not while
    /// a question waits on the person, and not before it may be said again.
    fn slow_at(&self) -> Option<Instant> {
        let after = self.pacing.slow_after?;
        let t = self.working_turn()?;
        if self.confirm.is_some() || t.phrases >= MAX_PHRASES {
            return None;
        }
        let (since, usual) = match t.tools.values().min_by_key(|(_, began)| *began) {
            Some((name, began)) => (*began, self.pacing.tool(name)),
            None => match t.timing {
                Some((_, Timed::Step)) => (t.progress, self.pacing.step()),
                _ => (t.progress, self.pacing.first_words()),
            },
        };
        let at = since + after.max(usual.saturating_mul(2));
        Some(t.slow_not_before.map_or(at, |not_before| at.max(not_before)))
    }

    /// (6) When the loop next wakes for what is said while a turn works: a
    /// few words due, a wait becoming slow, or the end of the quiet the
    /// working sound keeps for a turn that has said nothing.
    pub(super) fn phrase_at(&self) -> Option<Instant> {
        let t = self.working_turn()?;
        let quiet = t.quiet_until.filter(|&at| !t.spoken && at > Instant::now());
        [t.due.map(|(at, _)| at), self.slow_at(), quiet].into_iter().flatten().min()
    }

    /// (6) The loop woke for it: say what is due, and say the wait is slow if
    /// it has become so -- each only if this is a moment for words, and the
    /// working sound has it if not.
    pub(super) fn phrase_due(&mut self) {
        let now = Instant::now();
        let slow = self.slow_at().is_some_and(|at| at <= now);
        let Some(t) = self.turn.as_mut() else { return };
        if let Some((_, errand)) = t.due.take_if(|(at, _)| *at <= now) {
            if errand == Errand::Retrying {
                t.said_retry = true;
            }
            self.fill(errand);
        }
        if slow {
            self.fill(Errand::Slow);
            let again_after = self.pacing.again_after;
            if let Some(t) = self.turn.as_mut() {
                let wait = spacing(again_after, t.phrases.saturating_add(1)).max(SLOW_RECHECK);
                t.slow_not_before = Some(now + wait);
            }
        }
    }

    /// (6) Say a few words for what the assistant is busy with, if this is a
    /// moment for them and there are some that can be said at once, and have the
    /// next for the same errand rehearsed. Whether they were said.
    fn fill(&mut self, errand: Errand) -> bool {
        if !self.may_fill() {
            return false;
        }
        let Some(phrase) = self.phrase_for(errand) else { return false };
        if let Some(t) = self.turn.as_mut() {
            t.phrases += 1;
        }
        self.say(phrase.to_string());
        if self.pacing.filler != Filler::Never {
            let next = self.phrasebook.peek(errand);
            self.to_rehearse.push(next);
        }
        true
    }

    /// (6) A phrase for `errand` that is ready to be said: one that had to be
    /// made first would come late, and the answer, if it came meanwhile, would
    /// wait behind it. Words that do for any work stand in for ones that are
    /// not ready, and with neither nothing is said.
    fn phrase_for(&mut self, errand: Errand) -> Option<&'static str> {
        if self.pacing.filler != Filler::Expected {
            return Some(self.phrasebook.deal(errand));
        }
        let voice = &self.voice;
        [Some(errand), errand.failing_that()]
            .into_iter()
            .flatten()
            .find_map(|errand| self.phrasebook.deal_ready(errand, |phrase| voice.is_ready(phrase)))
    }

    /// (6) Whether a phrase may be said now. Only for a turn still working,
    /// with nothing else being said or about to be, nobody talking or being
    /// understood, and no question waiting on them. The first words of a
    /// turn may come at once -- its reply's count, so a model that said "let
    /// me check" itself is not echoed -- and later ones only once the working
    /// sound has had the floor for [`AGAIN_AFTER`](super::pacing::AGAIN_AFTER), and
    /// longer for each said ([`spacing`]).
    fn may_fill(&self) -> bool {
        let Some(t) = self.turn.as_ref() else { return false };
        if t.done || t.cancelling || t.failed || t.phrases >= MAX_PHRASES {
            return false;
        }
        if self.stopping
            || self.speaking
            || self.understanding > 0
            || self.confirm.is_some()
            || self.audio_outstanding()
        {
            return false;
        }
        let gap = spacing(self.pacing.again_after, t.phrases);
        !t.spoken || self.last_played.is_some_and(|at| at.elapsed() >= gap)
    }
}
