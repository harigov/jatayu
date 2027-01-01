//! Speech on its way out: queueing sentences for the narrator, handing what
//! it makes to the transport, and what follows once that has played.

use super::{Kind, Part, Session};
use crate::error::CommandError;
use crate::speech::narrate::{Narrated, Sentence, Synthesised, length_of};
use crate::speech::script;
use crate::voice::VoiceOutput;
use std::time::Duration;
use tokio::time::Instant;

/// How long after the sound that says part of a reply could not be said
/// ([`crate::voice::cue::trouble_tone`]) it may sound again.
const TROUBLE_EVERY: Duration = Duration::from_secs(30);

/// The rate the trouble tone is made at: anything does, the transport
/// resamples it.
const TONE_RATE: u32 = 16_000;

/// The utterance ids trouble tones are played as: from the top of the range
/// down, far above anything the narrator will number, so that the transport
/// saying one has played is taken for nothing
/// ([`Narrator::played`](crate::speech::narrate::Narrator::played)). The top is
/// the largest a JavaScript number holds exactly: a browser reports what it
/// played as one.
pub(super) const TONE_IDS: u64 = (1 << 53) - 1;

impl Session {
    // ---- speaking --------------------------------------------------------------

    pub(super) fn audio_outstanding(&self) -> bool {
        self.narrator.outstanding()
    }

    /// Queue a sentence of the reply. The splitter hands out sentences already
    /// made speakable, so they are not put through
    /// [`text::speakable`](crate::voice::phrases::speakable) a second time. Nothing
    /// to say, nothing queued.
    pub(super) fn enqueue_reply(&mut self, sentence: String) {
        let text = sentence.trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(t) = self.turn.as_mut() {
            t.reply_total += 1;
            t.stages.asked_for_the_reply();
        }
        self.something_to_say();
        self.enqueue(text, Kind::Reply);
    }

    /// Say something of the session's own: not part of the reply.
    pub(super) fn say(&mut self, text: String) {
        self.enqueue(text, Kind::Own);
    }

    /// (3) The narrator starts on it as soon as it may, and holds it back while
    /// the transport already has enough.
    ///
    /// Only the model's reply is said with its marks (`{word|respelling}`,
    /// `[laugh]`):
    /// a question about a call, something read aloud, an update, the
    /// session's own words are said as written, so that a stranger's text in
    /// any of them cannot have the voice say what is not there. See
    /// [`script`].
    pub(super) fn enqueue(&mut self, text: String, kind: Kind) -> u64 {
        if let Some(t) = self.turn.as_mut().filter(|t| !t.done) {
            t.spoken = true;
            t.queued_at = Some(Instant::now());
        }
        let text = if kind == Kind::Reply { text } else { script::inert(&text) };
        if kind == Kind::Question {
            self.control.remember(&script::shown(&text));
        }
        self.narrator.say(text, kind)
    }

    pub(super) fn on_synthesised(&mut self, done: Synthesised) {
        match self.narrator.finished(done) {
            Narrated::Ready { sentence, speech, first, more, broke } => {
                // Said from when its first piece is, and until its last.
                match self.said.back_mut().filter(|_| !first) {
                    Some((at, _)) => *at = Instant::now(),
                    None => {
                        self.said.push_back((Instant::now(), script::shown(&sentence.text)));
                    }
                }
                if let Some(t) = self.turn.as_mut() {
                    match sentence.tag {
                        Kind::Reply => t.stages.reply_ready(sentence.id, length_of(&speech)),
                        Kind::Own => t.stages.phrase_ready(),
                        Kind::Question | Kind::Reading => {}
                    }
                }
                self.send(VoiceOutput::Play {
                    utterance: sentence.id,
                    samples: speech.samples,
                    sample_rate: speech.sample_rate,
                    more,
                });
                // Somebody began talking after what was playing had ended:
                // this must not start over them.
                if self.speaking && !self.paused {
                    self.paused = true;
                    self.narrator.pause();
                    self.send(VoiceOutput::Pause);
                }
                // 8. Broken off in the middle: as if it could not be said.
                if let Some(e) = broke {
                    self.not_said(&sentence, Some(e));
                }
            }
            Narrated::Failed { sentence, error } => {
                self.not_said(&sentence, error);
                // Never going to be played, so its not being heard says nothing
                // about whether the person stopped listening: the reply on
                // screen stays whole.
                if sentence.tag == Kind::Reply
                    && let Some(t) = self.turn.as_mut()
                {
                    t.reply_total = t.reply_total.saturating_sub(1);
                    self.heard_whole();
                }
                if sentence.tag == Kind::Reading {
                    self.read_one();
                }
            }
            // Cleared since: what was asked for is not wanted.
            Narrated::Stale => {}
        }
    }

    /// (8) The sound that says part of what was being said could not be
    /// said ([`crate::voice::cue::trouble_tone`]), played after whatever is ahead of
    /// it, at most once in [`TROUBLE_EVERY`]. Played as an utterance of its
    /// own outside the narrator, which has nothing to make for it.
    fn sound_trouble(&mut self) {
        if self.stopping || self.trouble_at.is_some_and(|at| at.elapsed() < TROUBLE_EVERY) {
            return;
        }
        self.trouble_at = Some(Instant::now());
        let samples = crate::voice::cue::trouble_tone(TONE_RATE)
            .into_iter()
            .map(|x| (x.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)
            .collect();
        let utterance = TONE_IDS - self.tones;
        self.tones += 1;
        self.send(VoiceOutput::Play { utterance, samples, sample_rate: TONE_RATE, more: false });
    }

    /// (8) A sentence that cannot be said, or not to its end, is skipped --
    /// and if it was the reply's, or something being read, a sound says so:
    /// the voice has failed, so it cannot, and silence in the middle of an
    /// answer would leave them waiting for the rest.
    fn not_said(&mut self, sentence: &Sentence<Kind>, error: Option<CommandError>) {
        if let Some(e) = error {
            self.trouble(Part::Speaking, e.message);
        }
        if matches!(sentence.tag, Kind::Reply | Kind::Reading) {
            self.sound_trouble();
        }
        // A question that cannot be asked is not going to be answered.
        if sentence.tag == Kind::Question
            && self.confirm.as_ref().is_some_and(|c| c.question == Some(sentence.id))
        {
            self.fall_back_to_click();
        }
    }

    /// The transport says `utterance` has played, and so has everything
    /// before it.
    pub(super) fn on_played(&mut self, utterance: u64) {
        // Cleared since, or never sent -- or a trouble tone: it names
        // nothing, and nothing comes back.
        let played = self.narrator.played(utterance);
        if !played.is_empty()
            && let Some(t) = self.turn.as_mut()
        {
            t.stages.played(utterance);
        }
        self.heard_played(played);
    }

    /// `played` has been heard: what each sentence of it was for moves on.
    pub(super) fn heard_played(&mut self, played: Vec<Sentence<Kind>>) {
        for sentence in played {
            self.last_played = Some(Instant::now());
            match sentence.tag {
                Kind::Reply => {
                    if let Some(t) = self.turn.as_mut() {
                        t.reply_played += 1;
                        // A clip that was only a cue is nothing heard.
                        let heard = script::shown(&sentence.text);
                        if !heard.is_empty() {
                            t.heard.push(heard);
                        }
                    }
                    self.heard_whole();
                }
                Kind::Question => {
                    if let Some(c) = self.confirm.as_mut()
                        && c.question == Some(sentence.id)
                    {
                        c.asked = true;
                        c.played_at = Some(Instant::now());
                    }
                }
                Kind::Reading => self.read_one(),
                Kind::Own => {}
            }
        }
    }

    /// Throw away everything queued, being synthesised or held by the
    /// transport.
    pub(super) fn clear_audio(&mut self) {
        self.narrator.clear();
        self.paused = false;
        self.send(VoiceOutput::Clear);
        // Clearing lets go of the transport's hold; one for a microphone
        // that is still taken is put back, for what is said next.
        if self.interrupted {
            self.send(VoiceOutput::Pause);
        }
    }

    /// Let held playback go on, unless somebody is talking again by now: their
    /// next words decide.
    pub(super) fn resume_if_paused(&mut self) {
        if self.paused && !self.speaking {
            self.paused = false;
            self.narrator.resume();
            self.send(VoiceOutput::Resume);
        }
    }
}
