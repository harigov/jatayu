//! The recognisers llama.cpp runs (`local::llama`) rather than sherpa-onnx:
//! an audio encoder feeding a language model that writes down what it heard.
//! [`crate::speech::local::Recogniser`] holds one as it holds Parakeet or
//! Whisper.
//!
//! This module cuts a long clip, places the model, hears clips one at a time
//! and several at once, and is the same for all of them. What is particular
//! to one -- how it is asked, how its answer is read -- is its [`Family`], a
//! constant in a file of its own: [`super::qwen`], [`super::cohere`].
//!
//! The rules are plain Rust and checked by plain `cargo test`. Running a
//! model needs llama.cpp, so [`OnLlama`] is there only with both the `speech`
//! and `decisions` features -- the desktop app, not the server.
//!
//! # Graphics cards
//!
//! A recogniser goes on the graphics cards llama.cpp can see when both its
//! files and room to hear a clip fit there, with `llama::LEAVE_FREE` to
//! spare for other programs, and on the processor otherwise -- the rule
//! `local::decide` uses for a decision model; room is checked by
//! hearing a full window of silence there. A clip that fails on the card
//! after all is heard on a copy loaded on the processor, which takes the
//! card copy's place, freeing it, for the clips after it; the card is tried
//! again once the recogniser is next loaded.
//!
//! # Several clips at once
//!
//! A card spends most of its time on one clip waiting: it writes the words a
//! token at a time, and a token for eight clips takes it about as long as a
//! token for one. So the clips of a recording nobody is talking into -- an
//! episode, a file -- are heard together ([`OnLlama::transcribe_together`]),
//! in a context of their own beside the one a person's words are heard in
//! ([`Crowd`]). It is there only while there are such clips, and only when
//! there is room for it; without it they are heard one after another, as
//! everything was before. So are the clips of a model that cannot share a
//! context between them ([`Family::together`]).
//!
//! A person comes first. Whoever is hearing the crowd stops after the token
//! it is on when somebody asks with [`OnLlama::transcribe`], and carries on
//! once that is answered. No thread is kept for the crowd: of those waiting
//! on their own clip, one at a time does the hearing for all of them
//! ([`Line`]).

// Without llama.cpp nothing runs them, but the plain parts are still built
// and tested.
#![cfg_attr(not(all(feature = "speech", feature = "decisions")), allow(dead_code))]

use jatayu_core::meeting::LocalModel;

/// The longest clip heard in one go. Qwen reads twenty minutes at once, but
/// llama.cpp's working memory grows with the clip, and Cohere reads 35
/// seconds at most; half a minute keeps it small and is longer than nearly
/// every turn the voice detector cuts.
const MAX_WINDOW_SECONDS: usize = 30;
/// How far back from a window's end a quiet place to cut it is looked for.
const CUT_SEARCH_SECONDS: usize = 5;
/// How much audio is measured at a time when looking for the quiet place.
const CUT_MEASURE_MS: usize = 100;
/// The shortest clip heard; a shorter one is padded with silence, as Qwen's
/// toolkit does.
const MIN_CLIP_MS: usize = 500;

/// How many clips are worth asking for at once of a model that hears them
/// together: as many as it does, and a few more to take the places of those
/// that finish.
const AT_ONCE: usize = 12;

/// All that differs between one family of these recognisers and another.
pub(super) struct Family {
    /// The prompt for one clip, `marker` where the audio goes: told the
    /// `language` when there is one it knows, and the words to expect.
    pub prompt: fn(marker: &str, language: Option<&str>, expected: &str) -> String,
    /// The words in what it wrote when it was asked with that `language`.
    pub words: fn(answer: &str, language: Option<&str>) -> String,
    /// How many tokens it may write for each second of `language`: more than
    /// anybody says in one.
    pub tokens_a_second: fn(language: Option<&str>) -> usize,
    /// How many bytes of words to expect it is told at most, 0 when it takes
    /// none.
    pub expects: usize,
    /// Whether several clips can be in one context: they can when the audio
    /// is part of the prompt, and not when the context holds one clip for the
    /// model to look at.
    pub together: bool,
}

impl Family {
    /// How many tokens it may write for a clip of `samples` at `rate`: a few
    /// for the heading of the shortest, and those of its length.
    fn budget(&self, samples: usize, rate: usize, language: Option<&str>) -> usize {
        48 + (self.tokens_a_second)(language) * samples.div_ceil(rate.max(1))
    }
}

/// The family `model` is of; `None` when llama.cpp does not run it
/// ([`LocalModel::on_llama`]).
fn family(model: LocalModel) -> Option<&'static Family> {
    match model {
        LocalModel::Qwen3Asr17b | LocalModel::Qwen3Asr06b => Some(&super::qwen::FAMILY),
        LocalModel::CohereNano | LocalModel::CohereLarge => Some(&super::cohere::FAMILY),
        LocalModel::ParakeetV3 | LocalModel::WhisperTurbo | LocalModel::TinyAsr => None,
    }
}

/// How many clips are worth asking `model` for at once.
pub(crate) fn at_once(model: LocalModel) -> usize {
    if family(model).is_some_and(|f| f.together) { AT_ONCE } else { 1 }
}

/// `samples` cut into windows of at most [`MAX_WINDOW_SECONDS`] at `rate`,
/// each cut at the quietest [`CUT_MEASURE_MS`] in the
/// [`CUT_SEARCH_SECONDS`] before the limit, so a word is rarely cut in two.
/// Together they are `samples`, in order, with nothing left out or
/// repeated.
fn windows(samples: &[f32], rate: usize) -> Vec<&[f32]> {
    let max = MAX_WINDOW_SECONDS * rate;
    let search = CUT_SEARCH_SECONDS * rate;
    let measure = (CUT_MEASURE_MS * rate / 1000).max(1);
    let mut out = Vec::new();
    let mut rest = samples;
    while rest.len() > max {
        let from = max.saturating_sub(search);
        let cut = quietest(&rest[from..max], measure).map_or(max, |at| from + at).max(1);
        let (window, after) = rest.split_at(cut);
        out.push(window);
        rest = after;
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

/// Where in `samples` the quietest stretch of `measure` samples ends -- its
/// own quietest sample -- or `None` when there is not room for one.
fn quietest(samples: &[f32], measure: usize) -> Option<usize> {
    if samples.len() <= measure {
        return None;
    }
    let mut sum: f32 = samples[..measure].iter().map(|s| s.abs()).sum();
    let (mut best, mut best_sum) = (0, sum);
    for start in 1..=samples.len() - measure {
        sum += samples[start + measure - 1].abs() - samples[start - 1].abs();
        if sum < best_sum {
            (best, best_sum) = (start, sum);
        }
    }
    let stretch = &samples[best..best + measure];
    let inner = stretch
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map_or(0, |(i, _)| i);
    Some(best + inner)
}

/// Whether there is nothing at all in `clip`, as from a microphone that is
/// off. Cohere Nano makes words up for that, though not for the faintest
/// noise.
fn is_blank(clip: &[f32]) -> bool {
    clip.iter().all(|sample| *sample == 0.0)
}

/// `clip`, padded with silence to at least [`MIN_CLIP_MS`] at `rate`.
fn padded(clip: &[f32], rate: usize) -> std::borrow::Cow<'_, [f32]> {
    let min = MIN_CLIP_MS * rate / 1000;
    if clip.len() >= min {
        return std::borrow::Cow::Borrowed(clip);
    }
    let mut owned = clip.to_vec();
    owned.resize(min, 0.0);
    std::borrow::Cow::Owned(owned)
}

#[cfg(all(feature = "speech", feature = "decisions"))]
pub use run::OnLlama;

#[cfg(all(feature = "speech", feature = "decisions"))]
mod run {
    use super::*;
    use crate::error::{CommandError, CommandResult, codes};
    use crate::local::llama::{self, Context, Hearing, Model, Next, Placed};
    use jatayu_core::meeting::SAMPLE_RATE;
    use std::collections::{HashMap, VecDeque};
    use std::path::PathBuf;
    use std::sync::{Condvar, Mutex, MutexGuard};

    /// Room, in positions, for one clip and its words: a full window's audio
    /// tokens (Qwen's encoder gives about thirteen a second), the most words
    /// to expect ([`Family::expects`]) and the most [`Family::budget`] allows
    /// for it, with some over -- see the test on it.
    pub(super) const ROOM: u32 = 2048;
    /// Tokens read at a time.
    const BATCH: u32 = 512;
    /// Tokens a second of talking takes to write: about three, as
    /// measured on Qwen with a minute of the local voice (87 tokens for each
    /// 29 s window, the heading included).
    const TIMED_TOKENS_A_SECOND: usize = 3;
    /// How many clips are heard together at most. More were no quicker, on an
    /// RTX 3070 with five minutes of talk: four to sixteen took much the same,
    /// and more need more room.
    const LANES: usize = 8;
    /// Room, in positions, for the clips heard together, the most first: what
    /// there is no room for on the card is tried smaller. A position takes
    /// about 115 KB, so the first is about 470 MB -- eight or nine of the
    /// ten-second turns a conversation is made of.
    const CROWD_ROOMS: [u32; 2] = [4096, 2048];

    fn failed(what: &str, e: impl std::fmt::Display) -> CommandError {
        CommandError::new(codes::INTERNAL, format!("{what}: {e}"))
    }

    /// One copy of the two files, loaded, with the context every clip is
    /// heard in: made once, at [`ROOM`], and cleared between clips, so the
    /// room it takes on a card is set aside while the copy is held rather
    /// than found again for each clip. Fields drop in order: the context and
    /// the encoder before the model they were made for.
    struct Loaded {
        family: &'static Family,
        name: &'static str,
        /// The clips being heard together, while there are any.
        crowd: Option<Crowd>,
        context: Context<'static>,
        hearing: Hearing,
        model: Model,
    }

    impl Loaded {
        fn load(files: &Files, on_gpu: bool) -> Result<Self, String> {
            let model = Model::load(&files.model, on_gpu)?;
            let hearing = Hearing::load(&files.mmproj, &model, on_gpu, llama::threads())?;
            if hearing.sample_rate() != SAMPLE_RATE {
                return Err(format!(
                    "the encoder hears at {} Hz, not {SAMPLE_RATE}",
                    hearing.sample_rate()
                ));
            }
            let context = model.context_batched(ROOM, BATCH, llama::threads())?;
            // SAFETY: `context` is declared before `model`, so it is dropped
            // before the model it was made for.
            let context = unsafe { context.unborrowed() };
            Ok(Self {
                family: files.family,
                name: files.name,
                crowd: None,
                context,
                hearing,
                model,
            })
        }

        /// Hear one clip of at most [`MAX_WINDOW_SECONDS`]. With `exactly`,
        /// write that many tokens whatever the model would rather do -- see
        /// `llama::Context::write_after` -- for timing it.
        fn hear(
            &mut self,
            clip: &[f32],
            language: Option<&str>,
            expected: &str,
            exactly: Option<usize>,
        ) -> Result<String, String> {
            let clip = padded(clip, SAMPLE_RATE as usize);
            let prompt = (self.family.prompt)(Hearing::marker(), language, expected);
            let heard = self.hearing.tokenize(&prompt, &clip)?;
            let budget = self.family.budget(clip.len(), SAMPLE_RATE as usize, language);
            // Past where it would have stopped, a model repeats itself until
            // it is stopped: write the tokens asked for and no more.
            let (budget, at_least) = match exactly {
                Some(n) => (n.min(budget), n.min(budget)),
                None => (budget, 0),
            };
            let (answer, stopped) =
                self.context.write_after(&self.model, &self.hearing, &heard, budget, at_least)?;
            if stopped && exactly.is_none() {
                self.stopped_short();
            }
            Ok((self.family.words)(&answer, language))
        }

        fn stopped_short(&self) {
            tracing::warn!(
                model = self.name,
                "it was stopped at its budget; the end of this clip may be missing"
            );
        }
    }

    /// A clip to be heard together with others, as [`Line`] holds it.
    struct Clip {
        /// Whose it is: what its words are filed under.
        ticket: u64,
        samples: Vec<f32>,
        language: Option<String>,
        expected: String,
        /// The room it wants, once it has been prepared and there was not
        /// enough: it is not prepared again until there is.
        wants: Option<usize>,
    }

    /// One clip of a [`Crowd`], being written down.
    struct Lane {
        clip: Clip,
        next: Next,
        /// The room set aside for it, clip and words.
        room: usize,
        written: Vec<u8>,
        /// How many more tokens it may write.
        left: usize,
    }

    /// Clips heard together, each in a lane of one context.
    struct Crowd {
        context: Context<'static>,
        lanes: Vec<Option<Lane>>,
        room: usize,
    }

    impl Crowd {
        fn taken(&self) -> usize {
            self.lanes.iter().flatten().map(|l| l.room).sum()
        }

        fn is_empty(&self) -> bool {
            self.lanes.iter().all(Option::is_none)
        }
    }

    /// What became of a clip offered to the crowd.
    enum Joined {
        In,
        /// Not until one of those in it has finished.
        Full(Clip),
        /// Nothing to do with the others: it could not be read at all, or
        /// had nothing to say.
        Over(u64, Result<String, String>),
    }

    impl Loaded {
        /// Make room to hear clips together, beside the copy's own context.
        /// On a card, only what still leaves other programs theirs.
        fn gather(&mut self, on_gpu: bool) -> Result<(), String> {
            let mut why = String::new();
            for room in CROWD_ROOMS {
                match self.model.context_shared(room, BATCH, LANES as u32, llama::threads()) {
                    Ok(context) => {
                        // SAFETY: `crowd` is declared before `model`, so it is
                        // dropped before the model it was made for.
                        let context = unsafe { context.unborrowed() };
                        if on_gpu && !llama::room_for(&llama::gpus(), 0) {
                            why = "it would leave other programs too little".into();
                            continue;
                        }
                        self.crowd = Some(Crowd {
                            context,
                            lanes: (0..LANES).map(|_| None).collect(),
                            room: room as usize,
                        });
                        return Ok(());
                    }
                    Err(e) => why = e,
                }
            }
            Err(why)
        }

        /// Give `clip` a lane of the crowd and read it there. `Err` is the
        /// crowd's trouble, with the clip to be heard some other way.
        fn join(&mut self, mut clip: Clip) -> Result<Joined, (Clip, String)> {
            let Some(crowd) = self.crowd.as_mut() else { return Ok(Joined::Full(clip)) };
            let Some(lane) = crowd.lanes.iter().position(Option::is_none) else {
                return Ok(Joined::Full(clip));
            };
            if clip.wants.is_some_and(|room| crowd.taken() + room > crowd.room) {
                return Ok(Joined::Full(clip));
            }
            let samples = padded(&clip.samples, SAMPLE_RATE as usize);
            let language = clip.language.as_deref();
            let asked = (self.family.prompt)(Hearing::marker(), language, &clip.expected);
            let heard = match self.hearing.tokenize(&asked, &samples) {
                Ok(heard) => heard,
                Err(e) => return Ok(Joined::Over(clip.ticket, Err(e))),
            };
            let budget = self.family.budget(samples.len(), SAMPLE_RATE as usize, language);
            let room = heard.tokens().max(heard.positions()) + budget;
            if crowd.taken() + room > crowd.room {
                if crowd.is_empty() {
                    return Err((clip, format!("{room} positions are more than it has room for")));
                }
                clip.wants = Some(room);
                return Ok(Joined::Full(clip));
            }
            let id = lane as i32;
            let read = crowd
                .context
                .read(&self.hearing, &heard, id)
                .and_then(|past| Ok((past, crowd.context.likeliest(&self.model, -1, false)?)));
            match read {
                Err(e) => Err((clip, e)),
                Ok((_, None)) => match crowd.context.leave(id) {
                    Ok(()) => Ok(Joined::Over(clip.ticket, Ok(String::new()))),
                    Err(e) => Err((clip, e)),
                },
                Ok((past, Some(token))) => {
                    crowd.lanes[lane] = Some(Lane {
                        clip,
                        next: Next { lane: id, token, past },
                        room,
                        written: Vec::new(),
                        left: budget,
                    });
                    Ok(Joined::In)
                }
            }
        }

        /// Write one token for every clip in the crowd, and answer those that
        /// have ended with it, their lanes free again.
        fn write_on(&mut self) -> Result<Vec<(u64, String)>, String> {
            let Some(crowd) = self.crowd.as_mut() else { return Ok(Vec::new()) };
            let next: Vec<Next> = crowd.lanes.iter().flatten().map(|l| l.next).collect();
            if next.is_empty() {
                return Ok(Vec::new());
            }
            crowd.context.go_on(&next)?;
            let mut ended = Vec::new();
            let mut cut_short = false;
            for (i, next) in next.iter().enumerate() {
                let token = crowd.context.likeliest(&self.model, i as i32, false)?;
                let slot = &mut crowd.lanes[next.lane as usize];
                let Some(lane) = slot.as_mut() else { continue };
                lane.written.extend(self.model.piece(next.token));
                lane.left = lane.left.saturating_sub(1);
                match token {
                    Some(token) if lane.left > 0 => {
                        lane.next = Next { token, past: next.past + 1, ..*next };
                    }
                    stopped => {
                        let short = stopped.is_some();
                        if let Some(lane) = slot.take() {
                            crowd.context.leave(next.lane)?;
                            let answer = String::from_utf8_lossy(&lane.written);
                            let language = lane.clip.language.as_deref();
                            let text = (self.family.words)(&answer, language);
                            ended.push((lane.clip.ticket, text));
                        }
                        cut_short |= short;
                    }
                }
            }
            if cut_short {
                self.stopped_short();
            }
            Ok(ended)
        }

        /// Let go of the crowd and its room on the card: the clips that were
        /// in it, not finished.
        fn disperse(&mut self) -> Vec<Clip> {
            let crowd = self.crowd.take();
            crowd.into_iter().flat_map(|c| c.lanes).flatten().map(|lane| lane.clip).collect()
        }
    }

    /// The clips waiting to be heard together, what became of those that
    /// were, and who is doing the hearing.
    #[derive(Default)]
    struct Line {
        waiting: VecDeque<Clip>,
        answered: HashMap<u64, Result<String, CommandError>>,
        tickets: u64,
        /// Somebody waiting on a clip of theirs is hearing everybody's.
        leading: bool,
        /// How many people are being heard, or waiting to be: they go first.
        people: usize,
        /// How many calls have clips here. With the last of them the crowd's
        /// room goes back to the card.
        calls: usize,
        /// Not to be heard together: the model cannot, there was no room, or
        /// it failed. The last two are tried again once every call here has
        /// been answered.
        singly: bool,
    }

    /// The copy a recogniser is hearing with, and the cards it is on.
    type Copy = Placed<Loaded>;

    /// What a recogniser is loaded from.
    struct Files {
        family: &'static Family,
        name: &'static str,
        model: PathBuf,
        mmproj: PathBuf,
    }

    /// A recogniser, loaded -- see this module's doc.
    pub struct OnLlama {
        files: Files,
        /// Held while a clip is heard: one at a time. A copy on the cards is
        /// swapped for one on the processor the first time a clip fails
        /// there.
        copy: Mutex<Copy>,
        line: Mutex<Line>,
        /// Something in [`Self::line`] is not as it was.
        moved: Condvar,
    }

    /// Somebody being heard: the crowd waits until it is dropped.
    struct Person<'a>(&'a OnLlama);

    impl<'a> Person<'a> {
        fn new(owner: &'a OnLlama) -> Self {
            owner.line().people += 1;
            Self(owner)
        }
    }

    impl Drop for Person<'_> {
        fn drop(&mut self) {
            self.0.line().people -= 1;
            self.0.moved.notify_all();
        }
    }

    /// A call with clips in the line. The last to be dropped lets go of the
    /// room they were heard in, and whoever comes next may try for it again.
    struct Call<'a>(&'a OnLlama);

    impl<'a> Call<'a> {
        fn new(owner: &'a OnLlama) -> Self {
            owner.line().calls += 1;
            Self(owner)
        }
    }

    impl Drop for Call<'_> {
        fn drop(&mut self) {
            let last = {
                let mut line = self.0.line();
                line.calls -= 1;
                line.calls == 0
            };
            if !last {
                return;
            }
            let mut copy = self.0.copy();
            let mut line = self.0.line();
            // Looked at again with the copy held: another may have come.
            if line.calls == 0 {
                line.singly = !self.0.files.family.together;
                drop(line);
                copy.model.disperse();
            }
        }
    }

    /// Whoever hears the crowd for everybody, until it is dropped -- by a
    /// panic too, which would otherwise leave the rest waiting for ever.
    struct Leading<'a>(&'a OnLlama);

    impl Drop for Leading<'_> {
        fn drop(&mut self) {
            self.0.line().leading = false;
            self.0.moved.notify_all();
        }
    }

    impl OnLlama {
        /// Load `which` from its two files, on the cards when it fits there
        /// and the processor otherwise. Blocking.
        pub fn load(which: LocalModel, model: PathBuf, mmproj: PathBuf) -> CommandResult<Self> {
            let name = which.as_str();
            let family = family(which)
                .ok_or_else(|| failed(name, "it is not one of those llama.cpp runs"))?;
            let files = Files { family, name, model, mmproj };
            let copy = llama::place(name, &[&files.model, &files.mmproj], |on_gpu| {
                let mut loaded = Loaded::load(&files, on_gpu)?;
                if on_gpu {
                    // A full window of silence and the most words to expect,
                    // so the room they need is found here and not by the
                    // first long clip.
                    let silence = vec![0.0; MAX_WINDOW_SECONDS * SAMPLE_RATE as usize];
                    let longest = "x ".repeat(files.family.expects / 2);
                    loaded.hear(&silence, None, &longest, Some(1))?;
                }
                Ok(loaded)
            })
            .map_err(|e| failed(&format!("{name} would not load"), e))?;
            Ok(Self {
                files,
                copy: Mutex::new(copy),
                line: Mutex::new(Line { singly: !family.together, ..Line::default() }),
                moved: Condvar::new(),
            })
        }

        /// The graphics cards it is on, by name, or `None` on the processor.
        pub fn gpu(&self) -> Option<String> {
            // Asked as a person is, or it could wait on a whole crowd.
            let _person = Person::new(self);
            self.copy().gpu.clone()
        }

        fn copy(&self) -> MutexGuard<'_, Copy> {
            self.copy.lock().unwrap_or_else(|e| e.into_inner())
        }

        fn line(&self) -> MutexGuard<'_, Line> {
            self.line.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// What was said in `samples` (16 kHz mono, -1..1), in the language
        /// named when it knows it and whichever it hears otherwise, told to
        /// expect what `expected` says when it takes any. A long clip
        /// is heard in [`windows`] and their words joined. Blocking.
        pub fn transcribe(
            &self,
            samples: &[f32],
            language: Option<&str>,
            expected: &str,
        ) -> CommandResult<String> {
            self.transcribe_writing(samples, language, expected, None)
        }

        /// [`Self::transcribe`], writing as many tokens for each second as
        /// somebody talking would need -- [`TIMED_TOKENS_A_SECOND`] -- even
        /// for audio with nothing in it: what timing it on made-up audio
        /// needs, since most of its time goes on writing. Blocking.
        pub fn transcribe_timed(&self, samples: &[f32]) -> CommandResult<String> {
            self.transcribe_writing(samples, None, "", Some(TIMED_TOKENS_A_SECOND))
        }

        fn transcribe_writing(
            &self,
            samples: &[f32],
            language: Option<&str>,
            expected: &str,
            tokens_a_second: Option<usize>,
        ) -> CommandResult<String> {
            let _person = Person::new(self);
            let mut copy = self.copy();
            crate::infer::engine_entered();
            let mut said = Vec::new();
            for window in windows(samples, SAMPLE_RATE as usize) {
                let exactly = tokens_a_second.map(|n| n * window.len() / SAMPLE_RATE as usize);
                let text = self.hear_alone(&mut copy, window, language, expected, exactly)?;
                if !text.is_empty() {
                    said.push(text);
                }
            }
            Ok(said.join(" "))
        }

        /// Hear one window by itself, on the processor from then on if the
        /// card cannot.
        fn hear_alone(
            &self,
            copy: &mut Copy,
            window: &[f32],
            language: Option<&str>,
            expected: &str,
            exactly: Option<usize>,
        ) -> CommandResult<String> {
            if exactly.is_none() && is_blank(window) {
                return Ok(String::new());
            }
            match copy.model.hear(window, language, expected, exactly) {
                Err(e) if copy.gpu.is_some() => {
                    tracing::info!(
                        model = self.files.name,
                        "a clip failed on the graphics card ({e}); hearing on the processor \
                         from now on"
                    );
                    // The clips heard together were on the card too: they are
                    // heard again, ahead of those still waiting.
                    let left = copy.model.disperse();
                    let mut line = self.line();
                    for clip in left.into_iter().rev() {
                        line.waiting.push_front(clip);
                    }
                    drop(line);
                    let processor =
                        Loaded::load(&self.files, false).map_err(|e| failed(self.files.name, e))?;
                    // The copy on the cards is let go of here, and its memory
                    // with it. The processor copy is kept whatever this clip
                    // does on it, so a clip that fails for its own reasons
                    // does not load it again for every clip after. The cards
                    // are tried again on the next load.
                    *copy = Copy { model: processor, gpu: None };
                    copy.model.hear(window, language, expected, exactly)
                }
                other => other,
            }
            .map_err(|e| self.not_heard(e))
        }

        fn not_heard(&self, e: impl std::fmt::Display) -> CommandError {
            failed(&format!("{} could not hear it", self.files.name), e)
        }

        /// [`Self::transcribe`] for a clip nobody is waiting to have
        /// answered, one of many: heard together with whichever others there
        /// are, and after anybody who asks with [`Self::transcribe`]
        /// meanwhile. Blocking, so it is asked from several threads at once
        /// ([`AT_ONCE`]).
        pub fn transcribe_together(
            &self,
            samples: &[f32],
            language: Option<&str>,
            expected: &str,
        ) -> CommandResult<String> {
            let _call = Call::new(self);
            let tickets: Vec<u64> = {
                let mut line = self.line();
                windows(samples, SAMPLE_RATE as usize)
                    .into_iter()
                    .map(|window| {
                        line.tickets += 1;
                        let ticket = line.tickets;
                        line.waiting.push_back(Clip {
                            ticket,
                            samples: window.to_vec(),
                            language: language.map(str::to_string),
                            expected: expected.to_string(),
                            wants: None,
                        });
                        ticket
                    })
                    .collect()
            };
            // Every window is waited for, so that none is left behind in the
            // line, even when an earlier one failed.
            let answers: Vec<_> = tickets.into_iter().map(|t| self.wait_for(t)).collect();
            let mut said = Vec::new();
            for answer in answers {
                let text = answer?;
                if !text.is_empty() {
                    said.push(text);
                }
            }
            Ok(said.join(" "))
        }

        /// Wait for what `ticket`'s clip says, hearing the crowd meanwhile if
        /// nobody else is.
        fn wait_for(&self, ticket: u64) -> CommandResult<String> {
            let mut line = self.line();
            loop {
                if let Some(answer) = line.answered.remove(&ticket) {
                    return answer;
                }
                if line.leading || line.people > 0 {
                    line = self.moved.wait(line).unwrap_or_else(|e| e.into_inner());
                    continue;
                }
                line.leading = true;
                drop(line);
                let leading = Leading(self);
                self.lead(ticket);
                drop(leading);
                line = self.line();
            }
        }

        /// Hear the crowd until `ticket`'s clip is answered, a person wants
        /// to be heard, or there is nothing left to hear.
        fn lead(&self, ticket: u64) {
            let mut copy = self.copy();
            crate::infer::engine_entered();
            loop {
                let (clip, singly) = {
                    let mut line = self.line();
                    if line.people > 0 || line.answered.contains_key(&ticket) {
                        return;
                    }
                    (line.waiting.pop_front(), line.singly)
                };
                if clip.is_none() && copy.model.crowd.as_ref().is_none_or(Crowd::is_empty) {
                    // Neither waiting nor being heard, and not answered: it
                    // went with somebody who panicked while hearing it.
                    self.answer(ticket, Err(self.not_heard("it was lost")));
                    return;
                }
                if singly {
                    let Some(clip) = clip else { return };
                    let text = self.hear_alone(
                        &mut copy,
                        &clip.samples,
                        clip.language.as_deref(),
                        &clip.expected,
                        None,
                    );
                    self.answer(clip.ticket, text);
                    continue;
                }
                if let Some((left, e)) = self.hear_together(&mut copy, clip) {
                    tracing::info!(
                        model = self.files.name,
                        "clips are not heard together ({e}); hearing them one at a time"
                    );
                    let mut line = self.line();
                    line.singly = true;
                    for clip in left.into_iter().rev() {
                        line.waiting.push_front(clip);
                    }
                }
            }
        }

        /// Take `clip` into the crowd if it has room, then write everybody's
        /// next token. When the crowd cannot go on, the clips it had and why.
        fn hear_together(
            &self,
            copy: &mut Copy,
            clip: Option<Clip>,
        ) -> Option<(Vec<Clip>, String)> {
            let on_gpu = copy.gpu.is_some();
            let loaded = &mut copy.model;
            if let Some(clip) = clip {
                if loaded.crowd.is_none()
                    && let Err(e) = loaded.gather(on_gpu)
                {
                    return Some((vec![clip], e));
                }
                match loaded.join(clip) {
                    Ok(Joined::In) => {}
                    Ok(Joined::Full(clip)) => self.line().waiting.push_front(clip),
                    Ok(Joined::Over(ticket, answer)) => {
                        self.answer(ticket, answer.map_err(|e| self.not_heard(e)));
                    }
                    Err((clip, e)) => {
                        let mut left = loaded.disperse();
                        left.push(clip);
                        return Some((left, e));
                    }
                }
            }
            match loaded.write_on() {
                Ok(ended) => {
                    for (ticket, text) in ended {
                        self.answer(ticket, Ok(text));
                    }
                    None
                }
                Err(e) => Some((loaded.disperse(), e)),
            }
        }

        fn answer(&self, ticket: u64, answer: CommandResult<String>) {
            self.line().answered.insert(ticket, answer);
            self.moved.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recogniser_llama_cpp_runs_has_a_family_and_no_other_does() {
        for model in LocalModel::ALL {
            assert_eq!(family(model).is_some(), model.on_llama(), "{model:?}");
            let reads = family(model).is_some_and(|f| f.expects > 0);
            assert_eq!(reads, model.reads_prompt(), "{model:?}");
        }
    }

    #[test]
    fn a_short_clip_is_padded_and_a_long_one_left_alone() {
        let rate = 16_000;
        assert_eq!(padded(&[0.5; 100], rate).len(), 8_000);
        assert_eq!(padded(&[0.5; 100], rate)[..100], [0.5; 100]);
        assert_eq!(padded(&[0.5; 9_000], rate).len(), 9_000);
    }

    #[test]
    fn a_long_clip_is_cut_at_its_quietest_place_and_nothing_is_lost() {
        let rate = 100;
        // 70 "seconds" of sound with a silence at 27.5 s and one at 55 s.
        let mut samples = vec![0.8f32; 70 * rate];
        samples[2_740..2_760].fill(0.0);
        samples[5_490..5_510].fill(0.0);
        let cut = windows(&samples, rate);
        assert_eq!(cut.len(), 3);
        assert!(cut.iter().all(|w| w.len() <= MAX_WINDOW_SECONDS * rate));
        assert_eq!(cut.iter().map(|w| w.len()).sum::<usize>(), samples.len());
        assert!((2_740..2_760).contains(&cut[0].len()), "cut at {}", cut[0].len());
        assert_eq!(cut.concat(), samples);
    }

    #[test]
    fn a_clip_with_no_quiet_place_is_cut_at_the_limit() {
        let rate = 100;
        let samples = vec![0.8f32; 31 * rate];
        let cut = windows(&samples, rate);
        assert_eq!(cut.len(), 2);
        assert!(cut[0].len() <= MAX_WINDOW_SECONDS * rate);
        assert_eq!(cut.concat(), samples);
        assert_eq!(windows(&[], rate).len(), 0);
        assert_eq!(windows(&[0.1; 10], rate).len(), 1);
    }

    #[test]
    fn the_budget_grows_with_the_clip() {
        for family in LocalModel::ALL.into_iter().filter_map(family) {
            assert_eq!(family.budget(16_000, 16_000, Some("en")), 58);
            assert_eq!(family.budget(30 * 16_000, 16_000, Some("en")), 348);
            assert_eq!(family.budget(30 * 16_000, 16_000, None), 768);
        }
    }

    /// The densest full window fits the context it is heard in: about thirteen
    /// audio tokens a second, the prompt with the most words to expect (a
    /// token is at least a byte), and the answer.
    #[cfg(all(feature = "speech", feature = "decisions"))]
    #[test]
    fn a_full_window_and_its_words_fit_the_context() {
        for family in LocalModel::ALL.into_iter().filter_map(family) {
            let budget = family.budget(MAX_WINDOW_SECONDS * 16_000, 16_000, None);
            let room = budget + MAX_WINDOW_SECONDS * 13 + 64 + family.expects;
            assert!(room < run::ROOM as usize, "{room}");
        }
    }
}
