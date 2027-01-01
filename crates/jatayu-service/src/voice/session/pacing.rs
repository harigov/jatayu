//! When the session says something of its own while the assistant works, and
//! how long it waits first: the constants, [`Pacing`], which tests set, and
//! the sums made from them.

use crate::voice::phrases::Errand;
use std::time::Duration;

// ---- saying something while it works (6) ----------------------------------
//
// What the session says while a turn works is timed from how long the work is
// expected to take ([`crate::voice::timing`]): a wait that will be over before a few
// words could be said gets none, and one that will go on gets them at once
// rather than after a silence. Words come late only for a turn that runs over
// what was expected -- which is then news worth the words.

/// How much later than its first sentence alone would have the start of a
/// reply, or of something read aloud, may be said, to take its second
/// sentence with it: a voice handed two at once carries the first on into the
/// second rather than starting each afresh
/// ([`Narrator::waiting`](crate::speech::narrate::Narrator::waiting)). Waiting
/// for the second sentence to be written and the time to make it both count, so a
/// slow voice takes none of it, and the end of the reply, a tool call or a second
/// sentence that would not fit ends the wait at once.
const FIRST_WAIT: Duration = Duration::from_millis(500);

/// The soonest a few words are said for a turn that has said nothing ("Hmm,
/// let me think."), when its wait is expected to be long: about when somebody
/// across a table would have made a sound. The turn begins once they have been
/// quiet for more than half a second ([`SETTLED_SECONDS`], in
/// [`crate::speech::detect`]), so this is most of a second after their last word. It
/// is also what the decision model has to say what kind of work it is.
///
/// [`SETTLED_SECONDS`]: crate::speech::detect::SETTLED_SECONDS
pub(super) const FILLER_EARLY: Duration = Duration::from_millis(250);

/// How much of a wait must still be ahead for a few words to be worth saying
/// for it: about as long as the words take to say. Less, and the answer
/// arrives while they are said and waits behind them.
pub(super) const WORTH_FILLING: Duration = Duration::from_millis(1200);

/// How far past when it was expected to have something to say a turn may run
/// before a few words say it is still going.
pub(super) const OVERRUN: Duration = Duration::from_millis(800);

/// The bounds on when a few words come for a turn expected to be quick that
/// runs over. Never sooner than the old fixed moment, by which a quick model
/// has usually answered; never later than a silence anybody would wonder
/// about.
pub(super) const FILLER_SOONEST: Duration = Duration::from_millis(1200);

pub(super) const FILLER_LATEST: Duration = Duration::from_millis(2500);

/// How much of a wait must still be expected ahead for the working sound to
/// start at once. A gap of a second or so passes in silence, which is less
/// distracting than a pulse; a wait of several seconds is filled.
pub(super) const WORTH_PULSE: Duration = Duration::from_secs(2);

/// The bounds on when the working sound begins for a wait expected to be
/// short that runs over: never before this much of the wait has passed, and
/// never later than a silence anybody would wonder about.
pub(super) const PULSE_SOONEST: Duration = Duration::from_millis(1500);

pub(super) const PULSE_LATEST: Duration = Duration::from_millis(2500);

/// Until anything has been timed ([`crate::voice::timing`]): how long a turn's first
/// words, and the model's next words after its tools, are taken to take. A
/// quick model's, so that a new session neither thinks aloud in front of a
/// quick answer nor says a phrase for every lookup; three turns replace it.
const FIRST_WORDS_UNTIL_TIMED: Duration = Duration::from_millis(1000);

const STEP_UNTIL_TIMED: Duration = Duration::from_millis(1000);

/// How long a tool is taken to take until it has been timed, by what it does:
/// the web is slow, what is in the vault quick.
fn tool_until_timed(errand: Errand) -> Duration {
    Duration::from_millis(match errand {
        Errand::Web => 2500,
        Errand::Weather => 1500,
        Errand::Mail | Errand::Finding | Errand::Changing => 800,
        Errand::Calendar => 400,
        Errand::Tasks => 300,
        _ => 1000,
    })
}

/// How long a wait may go on with no sign of the turn getting anywhere -- and
/// at least twice what it usually takes -- before the person is told it is
/// slow ("This is taking longer than usual."). A provider having a bad hour
/// is the usual reason, and the working sound alone says nothing about it.
const SLOW_AFTER: Duration = Duration::from_secs(8);

/// How long after the provider failed, and the turn asked it again, the
/// session waits before saying so: a retry that answers at once needs no
/// words.
const RETRY_GRACE: Duration = Duration::from_millis(1500);

/// How long after the last thing played another phrase may be said in the
/// same turn -- for its next tool, or to say it is slow. Doubled for each
/// phrase said after the first ([`spacing`]), so a long wait is told it is
/// still going now and then, and five quick calls are not chatter.
pub(super) const AGAIN_AFTER: Duration = Duration::from_secs(5);

/// When the session says something of its own while the assistant works, and
/// how long a reply's first words may wait for more: the constants above,
/// except in tests, most of which want none of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pacing {
    /// When a turn that has said nothing says a few words for it.
    pub(super) filler: Filler,
    /// [`AGAIN_AFTER`].
    pub(super) again_after: Duration,
    /// [`FIRST_WAIT`].
    pub(super) first_wait: Duration,
    /// How long the work is taken to take.
    pub(super) expect: Expect,
    /// [`SLOW_AFTER`]. `None` never says a wait is slow.
    pub(super) slow_after: Option<Duration>,
    /// [`RETRY_GRACE`]. `None` never says the model is being asked again.
    pub(super) retry_grace: Option<Duration>,
}

/// When a turn that has said nothing says a few words for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Filler {
    /// Never: nothing is said before there is something to say, the working
    /// sound plays from the start, and nothing is rehearsed.
    Never,
    /// After this long, whatever is expected.
    #[cfg(test)]
    After(Duration),
    /// When the wait expected says ([`filler_delay`]).
    Expected,
}

/// How long the assistant's work is taken to take.
#[derive(Debug, Clone, Copy)]
pub(super) enum Expect {
    /// As timed in this process ([`crate::voice::timing`]), and timed as it goes.
    Timed,
    /// Fixed, and nothing timed: first words, a step and every tool each take
    /// this long, and the voice makes speech in no time.
    #[cfg(test)]
    Fixed { first_words: Duration, step: Duration, tool: Duration },
}

impl Default for Pacing {
    fn default() -> Self {
        Self {
            filler: Filler::Expected,
            again_after: AGAIN_AFTER,
            first_wait: FIRST_WAIT,
            expect: Expect::Timed,
            slow_after: Some(SLOW_AFTER),
            retry_grace: Some(RETRY_GRACE),
        }
    }
}

impl Pacing {
    pub(super) fn timed(&self) -> bool {
        matches!(self.expect, Expect::Timed)
    }

    /// How long a turn is expected to take to give the voice something to
    /// say or to call a tool.
    pub(super) fn first_words(&self) -> Duration {
        match self.expect {
            Expect::Timed => crate::voice::timing::first_words().unwrap_or(FIRST_WORDS_UNTIL_TIMED),
            #[cfg(test)]
            Expect::Fixed { first_words, .. } => first_words,
        }
    }

    /// How long the model is expected to take over its next words once its
    /// tools have finished.
    pub(super) fn step(&self) -> Duration {
        match self.expect {
            Expect::Timed => crate::voice::timing::step().unwrap_or(STEP_UNTIL_TIMED),
            #[cfg(test)]
            Expect::Fixed { step, .. } => step,
        }
    }

    /// How long `tool` is expected to take to run.
    pub(super) fn tool(&self, tool: &str) -> Duration {
        match self.expect {
            Expect::Timed => crate::voice::timing::tool(tool)
                .unwrap_or_else(|| tool_until_timed(Errand::of(tool))),
            #[cfg(test)]
            Expect::Fixed { tool: took, .. } => took,
        }
    }
}

/// (6) How long after a turn begins a few words are said for it, if it has
/// said nothing by then, given how long it is `expected` to take to have
/// something to say. A wait that will still have [`WORTH_FILLING`] to go at
/// [`FILLER_EARLY`] is filled then; a shorter one is left alone, and is
/// filled only if it runs [`OVERRUN`] past what was expected.
pub(super) fn filler_delay(expected: Duration) -> Duration {
    if expected >= FILLER_EARLY + WORTH_FILLING {
        FILLER_EARLY
    } else {
        (expected + OVERRUN).clamp(FILLER_SOONEST, FILLER_LATEST)
    }
}

/// (12) How long into a wait expected to take `expected` the working sound
/// begins: at once for a wait that will be long, and only once a shorter one
/// has run over -- and never before [`PULSE_SOONEST`], so a gap of a second
/// is left silent and one of several seconds is filled.
pub(super) fn pulse_delay(expected: Duration) -> Duration {
    if expected >= WORTH_PULSE {
        Duration::ZERO
    } else {
        (expected + OVERRUN).clamp(PULSE_SOONEST, PULSE_LATEST)
    }
}

/// (6) How long after the last thing played a phrase may follow `said`
/// already said in a turn: `again_after`, doubled for each said after the
/// first.
pub(super) fn spacing(again_after: Duration, said: u8) -> Duration {
    again_after.saturating_mul(1 << said.saturating_sub(1).min(4))
}
