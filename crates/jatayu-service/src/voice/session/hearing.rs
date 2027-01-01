//! What is made of the words heard: an answer, an echo, a goodbye, or the
//! start of a turn.

use super::{ECHO_TAIL, Said, Session, Utterance};
use crate::agent::ConfirmAnswer;
use crate::voice::confirm::{self, SpokenAnswer};
use crate::voice::phrases::{self as text, Errand};
use std::time::Duration;
use tokio::time::Instant;

/// How far back what was said counts as something that might be coming back
/// through the microphone.
const ECHO_WINDOW: Duration = Duration::from_secs(30);

/// How far back what was said counts for a fragment of one or two words
/// ([`text::is_echo_fragment`]). The echo check proper looks back
/// [`ECHO_WINDOW`], and is satisfied only by three words; a word or two is
/// likely to be somewhere in half a minute of speech, and is the assistant's
/// only when it was said a moment ago. A sentence is put down here when its
/// audio is ready, not when it has played, and a long one can play for six or
/// seven seconds after that -- so eight, which the rule's other conditions
/// (begun while something played, no stop word, no word that answers) keep
/// from catching the person.
const FRAGMENT_WINDOW: Duration = Duration::from_secs(8);

impl Session {
    // ---- words -------------------------------------------------------------

    /// (4, 16) What `utterance` had said at a pause it may go on from. Nothing
    /// is made of it yet -- except that when the assistant is being held up for
    /// it, and there is nothing in it for the assistant, it ends there: a cough,
    /// an "um" or the room's own echo must not keep a reply waiting while it is
    /// seen whether more follows. The same is made of it as if it had ended by
    /// itself. While only listening an "um" is kept, being the start of what
    /// comes after it.
    ///
    /// Words of ours are echo only where they sound `finished`: somebody who
    /// begins with them ("The dentist on Friday... move it to four") has more
    /// to say, and is judged on all of it. And never while a question waits for
    /// an answer that these words give: "not the dentist appointment" has most
    /// of the question in it.
    pub(super) fn on_words_so_far(&mut self, utterance: u64, text: &str, finished: bool) {
        let Some(facts) = self.utterances.get(&utterance).copied() else { return };
        let holding_up = self.paused || self.audio_outstanding() || self.working_turn().is_some();
        if !holding_up || self.dictating() {
            return;
        }
        let asking = self.confirm.as_ref().is_some_and(|c| c.voice && c.question.is_some());
        if asking && confirm::spoken_answer(text) != SpokenAnswer::Unclear {
            return;
        }
        let following = facts.over_playing && text::is_backchannel(text);
        if text::is_filler(text) || following || (finished && self.is_only_the_room(text, facts)) {
            self.control.let_go(utterance, text);
        }
    }

    /// (4, 16) Whether `text` is our own voice coming back, or a murmur over
    /// it: whatever was being said goes on.
    fn is_only_the_room(&mut self, text: &str, utterance: Utterance) -> bool {
        // 4. Their own voice or ours coming back: carry on as if nothing
        // happened.
        let in_the_air = utterance.over_audio || self.audio_outstanding();
        if in_the_air && self.is_echo(text) {
            return true;
        }
        // 16. A word or two of what was being said, coming back, is the room
        // and not the person -- but only when they began while it was playing:
        // after it, a word or two is as likely to be their answer to it
        // ("Friday", to "Thursday or Friday?"). Never a stop word, which a
        // reply is as likely to contain as anything and which must always stop
        // it; and never a word that answers (`is_echo_fragment`).
        if utterance.over_playing
            && !text::is_stop_word(text)
            && self.is_fragment_of_what_was_said(text)
        {
            return true;
        }
        // 16. Somebody listening says "mm-hmm" over a reply: they are
        // following, and it goes on. Said after it, or over something that is
        // only the end of it, it is as much an answer as anything.
        utterance.over_playing && text::is_backchannel(text)
    }

    /// What to do with what somebody said, heard as surely as `confidence`
    /// says -- which only goes with the words to a turn they begin, and
    /// decides nothing here.
    pub(super) async fn on_words(
        &mut self,
        text: String,
        utterance: Utterance,
        confidence: Option<f32>,
    ) {
        // 16. Nothing, or nothing but a filler ("um", "hmm"): not a turn,
        // not an interruption, and not an answer either -- a question being
        // waited on is not asked again for it.
        if text.is_empty() || text::is_filler(&text) {
            self.resume_if_paused();
            return;
        }
        // 7. An answer to the question just asked: only if they began after it
        // had finished, so that the question cannot approve itself through
        // the speakers, and only to the question it was said to.
        let current = self.confirm.as_ref().filter(|c| c.voice).and_then(|c| c.question);
        let answers_it = utterance.answers.is_some() && utterance.answers == current;
        if answers_it && self.asking() {
            match confirm::spoken_answer(&text) {
                SpokenAnswer::Yes => return self.answer_confirmation(ConfirmAnswer::Confirm),
                SpokenAnswer::No => return self.answer_confirmation(ConfirmAnswer::Decline),
                SpokenAnswer::Unclear => {
                    if self.is_echo(&text) {
                        self.resume_if_paused();
                        return;
                    }
                    // A stop word is not an unclear answer, and nor is a
                    // goodbye ("that's all"): each falls through to being
                    // what it is -- the turn stopped, or the conversation
                    // ended -- rather than the question asked again.
                    if !text::is_stop_word(&text) && !text::is_closing(&text) {
                        self.resume_if_paused();
                        self.ask_again_or_click();
                        return;
                    }
                }
            }
        }
        // Said over the question, too soon after it, or to another one. It
        // cannot approve anything, but "no" is safe to take at its word, and a
        // "yes" is no reason to throw the question away: it goes on, and is
        // answered when it has finished.
        if !answers_it && current.is_some() {
            match confirm::spoken_answer(&text) {
                SpokenAnswer::No => return self.answer_confirmation(ConfirmAnswer::Decline),
                SpokenAnswer::Yes => return self.resume_if_paused(),
                SpokenAnswer::Unclear => {}
            }
        }
        // 4, 16. The room, or somebody following: it goes on.
        if self.is_only_the_room(&text, utterance) {
            self.resume_if_paused();
            return;
        }
        // 17. What is said while dictating is typed, or ends the dictation.
        if self.dictating() {
            self.on_dictation(text).await;
            return;
        }
        // 15. Once it is ending, manners do not take the goodbye back: only
        // something meant does.
        if self.ending && text::is_courtesy(&text) {
            self.resume_if_paused();
            return;
        }
        // 15. A plain goodbye ends it, without a model's say-so.
        if text::is_closing(&text) {
            self.close_by_voice().await;
            return;
        }
        if text::is_stop_word(&text) {
            self.interrupt(None).await;
        } else {
            let heard = utterance.heard;
            self.interrupt(Some(Said { text, clear: !utterance.over_audio, confidence, heard }))
                .await;
        }
    }

    fn is_echo(&mut self, heard: &str) -> bool {
        let spoken = self.recently_said(ECHO_WINDOW);
        text::sounds_like_echo(heard, &spoken)
    }

    /// (16) Whether `heard` is one or two words of what was said in the last
    /// [`FRAGMENT_WINDOW`], and no answer.
    fn is_fragment_of_what_was_said(&mut self, heard: &str) -> bool {
        let spoken = self.recently_said(FRAGMENT_WINDOW);
        text::is_echo_fragment(heard, &spoken)
    }

    /// Everything said in the last `window`, joined; anything older than
    /// [`ECHO_WINDOW`] is forgotten.
    fn recently_said(&mut self, window: Duration) -> String {
        let now = Instant::now();
        while self.said.front().is_some_and(|(at, _)| now.duration_since(*at) > ECHO_WINDOW) {
            self.said.pop_front();
        }
        self.said
            .iter()
            .filter(|(at, _)| now.duration_since(*at) <= window)
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Whether the end of what was last played may still be coming back.
    pub(super) fn tail_in_the_air(&self) -> bool {
        self.last_played.is_some_and(|at| at.elapsed() < ECHO_TAIL)
    }

    /// (15) They said they were done: stop whatever is running exactly as a
    /// stop word does -- the turn cancelled, what is queued cleared, a
    /// question dropped, the stored reply cut to what was heard -- and say
    /// goodbye, in the session's own words, as the model would have, and end
    /// once it has been heard (`said_goodbye`).
    ///
    /// No turn begins, so nothing is announced as theirs: the thread has no
    /// message for it, and the model is not asked. A turn that was running is
    /// cancelled, and so reports no goodbye of its own (10); `ending` is set
    /// here, after it was cancelled, and stays set when that turn is done. Only
    /// real words, which begin a turn, take it back.
    pub(super) async fn close_by_voice(&mut self) {
        self.interrupt(None).await;
        let goodbye = self.phrasebook.deal(Errand::Goodbye);
        self.say(goodbye.to_string());
        self.ending = true;
    }
}
