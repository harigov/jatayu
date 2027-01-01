//! When each stage of a turn was reached, for one line in the log: what a wait
//! somebody noticed was made of. Times only, and never a word of what was said.
//!
//! The line is written once the first of the reply has been heard, or once the
//! turn is over without that ([`TurnState`](super::turn::TurnState) being let
//! go of), and reads in the order things happen:
//!
//! - `quiet`: from their last word until the turn was taken as over.
//! - `words`: from then until the words were known. Nothing, when they were
//!   worked out at the pause.
//! - `phrase`: from the turn's start until the first of a few words of the
//!   session's own was ready to play, if any were said.
//! - `model`: until the model's first word or tool call, and `text` until the
//!   first word of the reply, which with tools is after them.
//! - `tools`: how many ran, and `tools_took` from the first beginning to the
//!   last finishing.
//! - `asked` and `sound`: until the first of the reply was given to the voice,
//!   and until the first of the sound of it was ready to play.
//! - `held`: how much of the time since the sound was ready it was held for
//!   somebody talking, or some sound.
//! - `late`: how much later than its own length the first clip was reported as
//!   played: the connection, and what the device keeps ready.
//!
//! All but the first two are from the turn's start.

use std::time::Duration;
use tokio::time::Instant;

/// What the module says, for one turn.
#[derive(Debug)]
pub(super) struct Stages {
    /// Its number in the session.
    turn: u64,
    began: Instant,
    pub(super) heard: Heard,
    phrase: Option<Instant>,
    model: Option<Instant>,
    text: Option<Instant>,
    tools: usize,
    tools_began: Option<Instant>,
    tools_ended: Option<Instant>,
    asked: Option<Instant>,
    sound: Option<Instant>,
    /// The clip the first of the reply is in, and how much of it has been
    /// made so far.
    first_clip: Option<(u64, Duration)>,
    /// Playback has been held since then, and how long before that.
    held_since: Option<Instant>,
    held: Duration,
    late: Option<Duration>,
    written: bool,
}

/// How long it took to know what they said.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Heard {
    pub(super) quiet: Option<Duration>,
    pub(super) words: Option<Duration>,
}

impl Stages {
    pub(super) fn new(turn: u64, heard: Heard) -> Self {
        Self {
            turn,
            began: Instant::now(),
            heard,
            phrase: None,
            model: None,
            text: None,
            tools: 0,
            tools_began: None,
            tools_ended: None,
            asked: None,
            sound: None,
            first_clip: None,
            held_since: None,
            held: Duration::ZERO,
            late: None,
            written: false,
        }
    }

    pub(super) fn wrote(&mut self) {
        let now = Instant::now();
        self.model.get_or_insert(now);
        self.text.get_or_insert(now);
    }

    pub(super) fn called(&mut self) {
        self.model.get_or_insert_with(Instant::now);
    }

    pub(super) fn tool_began(&mut self) {
        self.called();
        self.tools += 1;
        self.tools_began.get_or_insert_with(Instant::now);
    }

    pub(super) fn tool_ended(&mut self) {
        self.tools_ended = Some(Instant::now());
    }

    pub(super) fn asked_for_the_reply(&mut self) {
        self.asked.get_or_insert_with(Instant::now);
    }

    pub(super) fn phrase_ready(&mut self) {
        self.phrase.get_or_insert_with(Instant::now);
    }

    /// `length` more of clip `id` of the reply is ready to play.
    pub(super) fn reply_ready(&mut self, id: u64, length: Duration) {
        self.sound.get_or_insert_with(Instant::now);
        let (first, made) = self.first_clip.get_or_insert((id, Duration::ZERO));
        if *first == id {
            *made += length;
        }
    }

    /// Playback is held, or is not.
    pub(super) fn holding(&mut self, held: bool) {
        match (held, self.held_since) {
            (true, None) if self.sound.is_some() && !self.written => {
                self.held_since = Some(Instant::now());
            }
            (false, Some(since)) => {
                self.held += since.elapsed();
                self.held_since = None;
            }
            _ => {}
        }
    }

    /// Clip `id` has been heard: the end of what this is for, if it is the
    /// first of the reply.
    pub(super) fn played(&mut self, id: u64) {
        self.holding(false);
        if let (Some((first, length)), Some(sound)) = (self.first_clip, self.sound)
            && id >= first
            && !self.written
        {
            // Of one heard whole along with those after it nothing can be told.
            self.late = (id == first).then(|| sound.elapsed().saturating_sub(length + self.held));
            self.write();
        }
    }

    /// Write the line, unless it has been.
    pub(super) fn write(&mut self) {
        if std::mem::replace(&mut self.written, true) {
            return;
        }
        let since = |at: Option<Instant>| at.map(|at| ms(at.duration_since(self.began)));
        let tools_took = self
            .tools_began
            .zip(self.tools_ended)
            .map(|(began, ended)| ms(ended.saturating_duration_since(began)));
        tracing::info!(
            turn = self.turn,
            quiet = self.heard.quiet.map(ms),
            words = self.heard.words.map(ms),
            phrase = since(self.phrase),
            model = since(self.model),
            tools = self.tools,
            tools_took,
            text = since(self.text),
            asked = since(self.asked),
            sound = since(self.sound),
            held = ms(self.held),
            late = self.late.map(ms),
            "a spoken turn, in milliseconds"
        );
    }
}

fn ms(time: Duration) -> u64 {
    time.as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pass(ms: u64) {
        tokio::time::advance(Duration::from_millis(ms)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn how_late_a_clip_was_heard_leaves_out_its_length_and_any_hold() {
        let mut stages = Stages::new(1, Heard::default());
        pass(300).await;
        stages.wrote();
        pass(100).await;
        stages.reply_ready(4, Duration::from_millis(200));
        pass(100).await;
        stages.reply_ready(4, Duration::from_millis(800));
        // Another clip's length is not the first one's.
        stages.reply_ready(5, Duration::from_secs(9));
        stages.holding(true);
        stages.holding(true);
        pass(400).await;
        stages.holding(false);
        pass(1050).await;
        stages.played(4);
        assert_eq!(stages.held, Duration::from_millis(400));
        assert_eq!(stages.late, Some(Duration::from_millis(150)));
        assert!(stages.written);
    }

    #[tokio::test(start_paused = true)]
    async fn a_phrase_being_heard_is_not_the_reply_being_heard() {
        let mut stages = Stages::new(1, Heard::default());
        stages.phrase_ready();
        stages.played(2);
        assert!(!stages.written);
        stages.reply_ready(3, Duration::from_millis(10));
        stages.played(2);
        assert!(!stages.written);
        stages.played(3);
        assert!(stages.written);
    }
}
