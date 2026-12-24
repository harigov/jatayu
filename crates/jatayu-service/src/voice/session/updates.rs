//! News from background work: waiting for a gap in the conversation, and
//! saying it there.

use super::{ECHO_TAIL, Session};
use crate::speech::text::sentences;
use crate::voice::phrases as text;
use tokio::time::Instant;

/// How many waiting updates are read out in full when they are said together.
/// A session left open while a watch reports every few minutes, or a long
/// turn that background work finished several times over, would otherwise read
/// out a page of news in one go. The rest are not dropped without a word: the
/// session says how many more there are ("And 3 more."), and each of them is
/// in the thread.
pub(super) const MAX_SAID_TOGETHER: usize = 5;

impl Session {
    // ---- updates from background work ------------------------------------------

    /// (13) Whether this is a gap in which an update may be said: nobody to
    /// talk over, nothing of the session's own to talk over, and nothing it is
    /// in the middle of that an update would break into.
    ///
    /// - Nobody is talking or being understood, and no words wait to begin a
    ///   turn. An update never cuts in while the person is talking.
    /// - **Muted does not matter.** Muting stops the session listening; what it
    ///   says itself -- a reply, something read aloud -- goes on playing, and
    ///   so does an update. (While muted nobody can be heard to talk over it,
    ///   but they chose that, and can unmute or press stop.)
    /// - The microphone is **not taken** (18): the person is on a call, and
    ///   it waits until they are back.
    /// - No turn is running -- one that has ended counts, and its reply is
    ///   then all in the narrator, so "nothing outstanding" below is also
    ///   "the reply has played".
    /// - No confirmation is waiting, whether it is asked aloud or on a card:
    ///   a question has to be the last thing they heard.
    /// - Nothing is being read aloud or about to be, and nothing of the
    ///   session's own is queued, being made or playing.
    /// - The conversation is **not ending**. The goodbye is the last thing
    ///   said; an update after it would keep the person on a call they have
    ///   just been told is over. It stays queued, and is said if they talk
    ///   again and the conversation goes on. The goodbye logic does not look
    ///   at updates, so one never holds it up.
    /// - **Nothing is being dictated** (17). Every word they say is going
    ///   onto a page, and an update said into the middle of it would be
    ///   heard as a break in what they were saying, and be typed. It waits
    ///   for the dictation to be over.
    fn at_a_gap(&self) -> bool {
        !self.stopping
            && !self.interrupted
            && !self.ending
            && self.dictation.is_none()
            && !self.speaking
            && !self.paused
            && self.understanding == 0
            && self.pending_prompt.is_none()
            && self.turn.as_ref().is_none_or(|t| t.done)
            && self.confirm.is_none()
            && self.reading.is_none()
            && self.to_read.is_empty()
            && !self.audio_outstanding()
    }

    /// (13) Say the waiting updates if this is the gap for it, after the beat
    /// of silence that follows whatever was last played -- or note when that
    /// beat is up, so the loop wakes for it. Called after every wake.
    pub(super) fn settle_updates(&mut self) {
        if self.updates.is_empty() || !self.at_a_gap() {
            self.update_at = None;
            return;
        }
        // The end of the last sentence may still be in the air, and the person
        // who is about to answer it has not had their moment: the beat the
        // echo check allows for is also the beat they are given.
        if let Some(at) = self.last_played.map(|at| at + ECHO_TAIL)
            && at > Instant::now()
        {
            self.update_at = Some(at);
            return;
        }
        self.update_at = None;
        self.say_updates();
    }

    /// (13) Say everything waiting, together, as the session's own speech:
    /// not part of any reply, and in the echo record like anything said. Not
    /// said again if the person talks over it. Past [`MAX_SAID_TOGETHER`] the
    /// rest are counted, not read.
    fn say_updates(&mut self) {
        let said: Vec<Vec<String>> = self
            .updates
            .drain(..)
            .map(|update| sentences(&update))
            .filter(|parts| !parts.is_empty())
            .collect();
        if said.is_empty() {
            return;
        }
        let total = said.len();
        self.say(text::update_lead(total).to_string());
        for sentence in said.into_iter().take(MAX_SAID_TOGETHER).flatten() {
            self.say(sentence);
        }
        if total > MAX_SAID_TOGETHER {
            self.say(text::more_updates(total - MAX_SAID_TOGETHER));
        }
    }
}
