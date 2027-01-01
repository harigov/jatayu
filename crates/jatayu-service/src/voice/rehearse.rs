//! The session's own few words, made into a voice before they are wanted.
//!
//! A phrase said while the assistant works ([`super::phrases`]) is worth
//! saying only at once: "Let me see" a second late, just ahead of the answer,
//! is worse than nothing. A voice takes from a tenth of a second (Phonon) to
//! most of one (a voice over the network) to make a phrase, so the session
//! has those it may say made while it is only listening, and [`Rehearsed`]
//! hands one back at once when it is asked for. Anything else goes straight to
//! the voice. Whether a phrase is [ready](Rehearsed::is_ready) is for the
//! session to look at before it says one that can as well be left unsaid.
//!
//! Phrases [wanted](Rehearsed::want) are made one at a time, and only while the
//! session says that it is a good time ([`Rehearsed::go`], [`Rehearsed::rest`]).
//! They give way to anything that is really to be said: one being made is let
//! go of when the voice is asked for something else, and made again later.
//!
//! Asked for while its rehearsal is still under way, a phrase waits for that
//! one making of it rather than starting another.
//!
//! What is made is kept for the whole process ([`KEPT`]) where the voice can say
//! what makes a clip its own ([`Synthesiser::kept_as`]), so that a second
//! conversation starts with all of them ready. Nothing is written down.
//!
//! Nothing is rehearsed, or kept, while another voice stands in for the one
//! chosen ([`Synthesiser::standing_in`]): kept, "Let me check" would go on in
//! that voice in front of every answer in the chosen one once it is back.

use crate::error::CommandResult;
use crate::speech::synth::{HandOver, Speech, Synthesiser};
use crate::speech::transcribe::BoxFuture;
use jatayu_core::speech::Cue;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio::task::AbortHandle;

/// The most phrases kept between conversations: every phrase there is in two
/// voices, or in one at two speeds. The oldest goes first.
const MOST_KEPT: usize = 256;

/// Phrases made by any session of this process, by
/// [`Synthesiser::kept_as`].
static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Kept {
    clips: HashMap<String, Speech>,
    oldest_first: VecDeque<String>,
}

impl Kept {
    fn keep(&mut self, name: String, clip: Speech) {
        if self.clips.insert(name.clone(), clip).is_none() {
            self.oldest_first.push_back(name);
        }
        while self.oldest_first.len() > MOST_KEPT {
            if let Some(oldest) = self.oldest_first.pop_front() {
                self.clips.remove(&oldest);
            }
        }
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// A voice that keeps the phrases it was asked to rehearse.
pub struct Rehearsed {
    voice: Arc<dyn Synthesiser>,
    /// Every phrase rehearsed, made or being made. A session's phrases are a
    /// few dozen short ones at most, so nothing is ever let go.
    made: Mutex<HashMap<String, Arc<OnceCell<Speech>>>>,
    wanted: Mutex<Wanted>,
}

/// The phrases to make when there is time.
#[derive(Default)]
struct Wanted {
    phrases: VecDeque<String>,
    /// Makes them, one after another, while there is.
    making: Option<AbortHandle>,
}

impl Rehearsed {
    pub fn new(voice: Arc<dyn Synthesiser>) -> Arc<Self> {
        Arc::new(Self { voice, made: Mutex::default(), wanted: Mutex::default() })
    }

    /// Have `text` made now, on a task of its own, so that asking for it is
    /// instant. Must be called on a Tokio runtime. A rehearsal that fails is
    /// forgotten: the phrase is made again when it is said, and that one
    /// reports what went wrong.
    pub fn rehearse(self: &Arc<Self>, text: String) {
        if self.is_ready(&text) || self.voice.standing_in() {
            return;
        }
        // There to be waited for from now on, not from when the task begins.
        lock(&self.made).entry(text.clone()).or_default();
        let this = self.clone();
        tokio::spawn(async move { this.make_ready(&text).await });
    }

    /// Have `text` made when there is time: after those already wanted, while
    /// [`Rehearsed::go`] says so.
    pub fn want(&self, text: &str) {
        if self.is_ready(text) {
            return;
        }
        let mut wanted = lock(&self.wanted);
        if !wanted.phrases.iter().any(|phrase| phrase == text) {
            wanted.phrases.push_back(text.to_string());
        }
    }

    /// Now is a good time to make those wanted. Must be called on a Tokio
    /// runtime.
    pub fn go(self: &Arc<Self>) {
        let mut wanted = lock(&self.wanted);
        if wanted.phrases.is_empty()
            || self.voice.standing_in()
            || wanted.making.as_ref().is_some_and(|making| !making.is_finished())
        {
            return;
        }
        // Held only while a phrase is made: the work must not be what keeps the
        // voice, and itself, going once the conversation has let go of it.
        let this = Arc::downgrade(self);
        let making = tokio::spawn(async move {
            // A phrase stays wanted until it has been made, or could not be:
            // this may be stopped anywhere.
            while let Some(this) = this.upgrade() {
                let Some(phrase) = this.next_wanted() else { return };
                this.make_ready(&phrase).await;
                lock(&this.wanted).phrases.retain(|wanted| *wanted != phrase);
            }
        });
        wanted.making = Some(making.abort_handle());
    }

    /// Now is not: the one being made is let go of, and wanted still.
    pub fn rest(&self) {
        if let Some(making) = lock(&self.wanted).making.take() {
            making.abort();
        }
    }

    fn next_wanted(&self) -> Option<String> {
        lock(&self.wanted).phrases.front().filter(|_| !self.voice.standing_in()).cloned()
    }

    /// Whether `text` would be handed back at once.
    pub fn is_ready(&self, text: &str) -> bool {
        self.rehearsed(text).is_some_and(|cell| cell.initialized())
    }

    /// Have `text` made and kept, unless it is already. A failure is only
    /// written down: nobody is waiting for it.
    async fn make_ready(&self, text: &str) {
        let cell = lock(&self.made).entry(text.to_string()).or_default().clone();
        if let Err(e) = cell.get_or_try_init(|| self.make(text)).await {
            tracing::debug!(error = %e, "a phrase could not be made ahead of time");
        }
        self.keep_if_chosen(text, &cell);
    }

    /// Have the voice make `text`, in a way that stops as soon as nobody waits
    /// for it any more, where the voice can.
    async fn make(&self, text: &str) -> CommandResult<Speech> {
        let so_far = Mutex::new(Vec::new());
        let hand_over = |piece: Speech| lock(&so_far).extend(piece.samples);
        let last = self.voice.synthesise_in_pieces(text, &hand_over).await?;
        let mut samples = so_far.into_inner().unwrap_or_else(|e| e.into_inner());
        samples.extend(last.samples);
        Ok(Speech { samples, sample_rate: last.sample_rate })
    }

    /// The making of `text`, here or in an earlier conversation.
    fn rehearsed(&self, text: &str) -> Option<Arc<OnceCell<Speech>>> {
        let mut made = lock(&self.made);
        if let Some(cell) = made.get(text)
            && cell.initialized()
        {
            return Some(cell.clone());
        }
        let kept = self.voice.kept_as(text).and_then(|name| lock(&KEPT).clips.get(&name).cloned());
        match kept {
            Some(clip) => {
                let cell = Arc::new(OnceCell::new_with(Some(clip)));
                made.insert(text.to_string(), cell.clone());
                Some(cell)
            }
            None => made.get(text).cloned(),
        }
    }

    /// Keep `text`'s making, `cell`, for other conversations -- or forget it, if
    /// the voice standing in made it: the phrase is made again the next time it
    /// is said, and kept then.
    fn keep_if_chosen(&self, text: &str, cell: &Arc<OnceCell<Speech>>) {
        if !self.voice.standing_in() {
            if let Some((name, clip)) = self.voice.kept_as(text).zip(cell.get()) {
                let mut kept = lock(&KEPT);
                if !kept.clips.contains_key(&name) {
                    kept.keep(name, clip.clone());
                }
            }
            return;
        }
        let mut made = lock(&self.made);
        if let Some(kept) = made.get_mut(text)
            && Arc::ptr_eq(kept, cell)
        {
            *kept = Arc::default();
        }
    }

    /// `text` as it was rehearsed, or as it is being; `None` when it never was.
    async fn as_rehearsed(&self, text: &str) -> Option<CommandResult<Speech>> {
        let Some(cell) = self.rehearsed(text) else {
            // Something is to be said that was not rehearsed: the voice is for
            // that now.
            self.rest();
            return None;
        };
        let spoken = cell.get_or_try_init(|| self.make(text)).await.cloned();
        self.keep_if_chosen(text, &cell);
        Some(spoken)
    }
}

impl Drop for Rehearsed {
    fn drop(&mut self) {
        self.rest();
    }
}

impl Synthesiser for Rehearsed {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(async move {
            match self.as_rehearsed(text).await {
                Some(spoken) => spoken,
                None => self.voice.synthesise(text).await,
            }
        })
    }

    fn synthesise_in_pieces<'a>(
        &'a self,
        text: &'a str,
        hand_over: HandOver<'a>,
    ) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(async move {
            match self.as_rehearsed(text).await {
                Some(spoken) => spoken,
                None => self.voice.synthesise_in_pieces(text, hand_over).await,
            }
        })
    }

    /// The voice's: a phrase handed back from rehearsal took no time, which
    /// says nothing about how fast the voice is.
    fn rate(&self) -> Option<f64> {
        self.voice.rate()
    }

    fn in_pieces(&self) -> bool {
        self.voice.in_pieces()
    }

    fn first_sound(&self) -> Option<Duration> {
        self.voice.first_sound()
    }

    fn made_here(&self) -> bool {
        self.voice.made_here()
    }

    fn kept_as(&self, text: &str) -> Option<String> {
        self.voice.kept_as(text)
    }

    fn standing_in(&self) -> bool {
        self.voice.standing_in()
    }

    fn cues(&self) -> &'static [Cue] {
        self.voice.cues()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{CommandError, codes};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    /// Counts what it is asked to make, and takes a while over each.
    #[derive(Default)]
    struct Slow {
        name: Option<&'static str>,
        made: AtomicUsize,
        fails: AtomicBool,
        standing_in: AtomicBool,
    }

    impl Synthesiser for Slow {
        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            self.made.fetch_add(1, Ordering::SeqCst);
            let fails = self.fails.load(Ordering::SeqCst);
            let len = text.len();
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if fails {
                    return Err(CommandError::new(codes::INVALID, "no voice"));
                }
                Ok(Speech { samples: vec![1; len], sample_rate: 16_000 })
            })
        }

        fn rate(&self) -> Option<f64> {
            Some(42.0)
        }

        fn kept_as(&self, text: &str) -> Option<String> {
            self.name.map(|name| format!("{name}: {text}"))
        }

        fn standing_in(&self) -> bool {
            self.standing_in.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn how_fast_the_voice_is_is_the_voice_s() {
        assert_eq!(Rehearsed::new(Arc::new(Slow::default())).rate(), Some(42.0));
    }

    #[tokio::test]
    async fn a_rehearsed_phrase_is_made_once_however_often_it_is_said() {
        let voice = Arc::new(Slow::default());
        let rehearsed = Rehearsed::new(voice.clone());
        rehearsed.rehearse("Let me see.".into());
        // Asked for while still being made: it waits for that making.
        let first = rehearsed.synthesise("Let me see.").await.unwrap();
        let again = rehearsed.synthesise("Let me see.").await.unwrap();
        rehearsed.rehearse("Let me see.".into());
        assert_eq!(first.samples, again.samples);
        assert_eq!(voice.made.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn anything_else_goes_to_the_voice_every_time() {
        let voice = Arc::new(Slow::default());
        let rehearsed = Rehearsed::new(voice.clone());
        rehearsed.synthesise("The weather is fine.").await.unwrap();
        rehearsed.synthesise("The weather is fine.").await.unwrap();
        assert_eq!(voice.made.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_rehearsal_that_fails_is_tried_again_when_it_is_said() {
        let voice = Arc::new(Slow::default());
        voice.fails.store(true, Ordering::SeqCst);
        let rehearsed = Rehearsed::new(voice.clone());
        rehearsed.rehearse("One sec.".into());
        tokio::time::sleep(Duration::from_millis(120)).await;
        voice.fails.store(false, Ordering::SeqCst);
        assert!(rehearsed.synthesise("One sec.").await.is_ok());
        assert_eq!(voice.made.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_phrase_made_by_a_voice_standing_in_is_not_kept() {
        let voice = Arc::new(Slow::default());
        voice.standing_in.store(true, Ordering::SeqCst);
        let rehearsed = Rehearsed::new(voice.clone());
        rehearsed.rehearse("One sec.".into());
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(voice.made.load(Ordering::SeqCst), 0, "not rehearsed while standing in");

        // Rehearsed before the chosen voice failed, made after.
        voice.standing_in.store(false, Ordering::SeqCst);
        rehearsed.rehearse("Let me see.".into());
        voice.standing_in.store(true, Ordering::SeqCst);
        rehearsed.synthesise("Let me see.").await.unwrap();
        voice.standing_in.store(false, Ordering::SeqCst);
        rehearsed.synthesise("Let me see.").await.unwrap();
        rehearsed.synthesise("Let me see.").await.unwrap();
        assert_eq!(voice.made.load(Ordering::SeqCst), 2, "made again by the chosen voice, once");
    }

    #[tokio::test(start_paused = true)]
    async fn wanted_phrases_are_made_one_at_a_time_and_only_when_there_is_time() {
        let voice = Arc::new(Slow::default());
        let rehearsed = Rehearsed::new(voice.clone());
        for phrase in ["One.", "Two.", "One.", "Three."] {
            rehearsed.want(phrase);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(voice.made.load(Ordering::SeqCst), 0, "nobody has said there is time");

        rehearsed.go();
        rehearsed.go();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(rehearsed.is_ready("One.") && !rehearsed.is_ready("Two."));
        // Let go of half way, and made when there is time again.
        rehearsed.rest();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!rehearsed.is_ready("Two."));
        rehearsed.go();
        tokio::time::sleep(Duration::from_millis(110)).await;
        assert!(rehearsed.is_ready("Two.") && rehearsed.is_ready("Three."));
        assert_eq!(voice.made.load(Ordering::SeqCst), 4, "the one let go of, twice");
    }

    #[tokio::test(start_paused = true)]
    async fn no_more_are_made_once_nobody_has_the_voice() {
        let voice = Arc::new(Slow::default());
        let rehearsed = Rehearsed::new(voice.clone());
        for phrase in ["One.", "Two.", "Three."] {
            rehearsed.want(phrase);
        }
        rehearsed.go();
        tokio::time::sleep(Duration::from_millis(10)).await;
        drop(rehearsed);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(voice.made.load(Ordering::SeqCst), 1);
        assert_eq!(Arc::strong_count(&voice), 1, "and the voice is let go of");
    }

    #[tokio::test(start_paused = true)]
    async fn phrases_give_way_to_something_to_say() {
        let voice = Arc::new(Slow::default());
        let rehearsed = Rehearsed::new(voice.clone());
        rehearsed.want("One.");
        rehearsed.go();
        tokio::time::sleep(Duration::from_millis(10)).await;
        rehearsed.synthesise("The weather is fine.").await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!rehearsed.is_ready("One."), "let go of, for the answer");
        rehearsed.go();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(rehearsed.is_ready("One."), "and wanted still");
    }

    #[tokio::test]
    async fn a_phrase_made_in_one_conversation_is_ready_in_the_next() {
        let voice = |name| Arc::new(Slow { name: Some(name), ..Slow::default() });
        let first = Rehearsed::new(voice("a voice of this test"));
        first.synthesise("Never rehearsed.").await.unwrap();
        first.rehearse("One sec.".into());
        first.synthesise("One sec.").await.unwrap();

        let again = voice("a voice of this test");
        let second = Rehearsed::new(again.clone());
        assert!(second.is_ready("One sec."));
        second.synthesise("One sec.").await.unwrap();
        assert_eq!(again.made.load(Ordering::SeqCst), 0);
        assert!(!second.is_ready("Never rehearsed."), "only phrases are kept");
        let other = Rehearsed::new(voice("another voice of this test"));
        assert!(!other.is_ready("One sec."));
    }

    #[test]
    fn only_so_many_phrases_are_kept() {
        let mut kept = Kept::default();
        let clip = Speech { samples: vec![1], sample_rate: 16_000 };
        for n in 0..MOST_KEPT + 3 {
            kept.keep(format!("{n}"), clip.clone());
        }
        kept.keep(format!("{}", MOST_KEPT), clip.clone());
        assert_eq!(kept.clips.len(), MOST_KEPT);
        assert!(!kept.clips.contains_key("2") && kept.clips.contains_key("3"));
    }
}
