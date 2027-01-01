//! A model that speaks, as llama.cpp runs one: a language model that plans the
//! sound, and an audio half that makes it (`mtmd`'s audio generation).

use super::{Context, Model, Projector, guarded, sys};
use std::ffi::{CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr::NonNull;

// `guard.cpp`: the whole of saying something, any throw in it caught.
unsafe extern "C" {
    #[allow(clippy::too_many_arguments)]
    fn jatayu_mtmd_say(
        generator: *mut sys::mtmd_helper_gen_audio,
        ctx: *mut sys::llama_context,
        sampler: *mut sys::llama_sampler,
        inp: *const sys::mtmd_helper_gen_audio_inp,
        most: i32,
        piece: Option<unsafe extern "C" fn(*mut c_void, i32, *const c_char, usize) -> bool>,
        to: *mut c_void,
        rate: *mut i32,
        samples: *mut *const c_char,
        bytes: *mut usize,
        why: *mut c_char,
        len: usize,
    ) -> i32;
}

/// Something to say, and how.
pub struct Saying<'a> {
    /// The text in the model's own terms.
    pub text: &'a str,
    /// One of the voices that come in the model's file; `None` for a model
    /// that is told who speaks in the text.
    pub voice: Option<&'a str>,
    /// The language of the text, for a model that is told.
    pub language: Option<&'a str>,
    /// Which noise the sound is drawn from: the same text with the same seed
    /// is the same sound.
    pub seed: u32,
    /// How each moment's token is picked, for a model that leaves it to its
    /// caller.
    pub sampling: Option<Sampling>,
    /// The most moments of sound to make of it, for a model that loses its
    /// way and would go on.
    pub most: i32,
}

/// How a token is picked from what the model thinks of each: `temperature`
/// first, then the `top_k` likeliest, then as many of those as make up
/// `top_p`, and one already used made less likely by `repeat_penalty`.
#[derive(Debug, Clone, Copy)]
pub struct Sampling {
    pub temperature: f32,
    pub top_k: i32,
    pub top_p: f32,
    pub repeat_penalty: f32,
}

/// Why something was not said.
#[derive(Debug)]
pub enum Unsaid {
    /// The text is not one the model takes, wherever it runs.
    Text(String),
    /// It could not be done here: no room, or the card failed.
    Here(String),
    /// Whoever it was being said for wants no more of it.
    Stopped,
}

impl From<String> for Unsaid {
    fn from(why: String) -> Self {
        Unsaid::Here(why)
    }
}

impl std::fmt::Display for Unsaid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unsaid::Text(why) | Unsaid::Here(why) => f.write_str(why),
            Unsaid::Stopped => f.write_str("it was not wanted any more"),
        }
    }
}

/// Where a voice's sound goes as it is made: the samples, and how many a
/// second. `false` stops the making.
pub type Taking<'a> = &'a mut dyn FnMut(Vec<f32>, u32) -> bool;

/// Hands a piece of sound from C++ to a [`Taking`], which is what `to` points
/// at.
unsafe extern "C" fn take(
    to: *mut c_void,
    rate: i32,
    samples: *const c_char,
    bytes: usize,
) -> bool {
    // SAFETY: `say` passes a pointer to its own `Taking`, which outlives the
    // call, and nothing else reads it meanwhile.
    let take = unsafe { &mut *to.cast::<Taking<'_>>() };
    // SAFETY: `bytes` of samples, good until this returns.
    let samples = unsafe { floats(samples, bytes) };
    // A panic must not cross C++: it stops the making, as `false` does.
    catch_unwind(AssertUnwindSafe(|| take(samples, u32::try_from(rate).unwrap_or(0))))
        .unwrap_or(false)
}

/// The samples at `at`.
///
/// # Safety
///
/// `at` is null or points at `bytes` bytes that may be read.
unsafe fn floats(at: *const c_char, bytes: usize) -> Vec<f32> {
    if at.is_null() || bytes == 0 {
        return Vec::new();
    }
    // SAFETY: the caller's promise. Read as bytes: nothing promises they are
    // aligned for a float.
    let bytes = unsafe { std::slice::from_raw_parts(at.cast::<u8>(), bytes) };
    bytes.as_chunks().0.iter().map(|b| f32::from_ne_bytes(*b)).collect()
}

/// How many tokens back [`Sampling::repeat_penalty`] looks: past the longest
/// thing said in one go, so all of it.
const REPEATS_WITHIN: i32 = 2048;

struct Sampler(NonNull<sys::llama_sampler>);

impl Drop for Sampler {
    fn drop(&mut self) {
        // SAFETY: made by `new`, freed once, here, and the chain frees its
        // links.
        unsafe { sys::llama_sampler_free(self.0.as_ptr()) }
    }
}

impl Sampler {
    fn new(how: Sampling, model: &Model, seed: u32) -> Result<Self, String> {
        let n_vocab = model.n_vocab() as i32;
        let never = model.never_picked();
        // SAFETY: llama.cpp's own constructors; the first copies `never`, and
        // the chain takes ownership of each link it is given.
        unsafe {
            let chain = sys::llama_sampler_chain_init(sys::llama_sampler_chain_default_params());
            let sampler = Self(NonNull::new(chain).ok_or("llama.cpp could not make a sampler")?);
            for link in [
                sys::llama_sampler_init_logit_bias(n_vocab, never.len() as i32, never.as_ptr()),
                sys::llama_sampler_init_temp(how.temperature),
                sys::llama_sampler_init_top_k(how.top_k),
                sys::llama_sampler_init_top_p(how.top_p, 1),
                sys::llama_sampler_init_penalties(
                    n_vocab,
                    REPEATS_WITHIN,
                    how.repeat_penalty,
                    0.0,
                    0.0,
                ),
                sys::llama_sampler_init_dist(seed),
            ] {
                sys::llama_sampler_chain_add(chain, link);
            }
            Ok(sampler)
        }
    }
}

struct Generator(NonNull<sys::mtmd_helper_gen_audio>);

impl Drop for Generator {
    fn drop(&mut self) {
        // SAFETY: made by `Voicing::load`, freed once, here.
        unsafe { sys::mtmd_helper_gen_audio_free(self.0.as_ptr()) }
    }
}

/// A model that speaks, loaded. Fields drop in order, each before those it was
/// made from.
pub struct Voicing {
    generator: Generator,
    context: Context<'static>,
    projector: Projector,
    model: Model,
}

// SAFETY: the generator is memory of its own and pointers to the other three
// fields, all of which may move between threads; what runs it takes
// `&mut self`.
unsafe impl Send for Voicing {}

impl Voicing {
    /// Load the two halves of a voice, on the cards or off them, with room to
    /// say what `size` tokens come to, text and sound together.
    pub fn load(
        model: &Path,
        projector: &Path,
        on_gpu: bool,
        size: u32,
        threads: i32,
    ) -> Result<Self, String> {
        let model = Model::load(model, on_gpu)?;
        let projector = Projector::load(projector, &model, on_gpu, threads)?;
        // The sound is made from what the language model makes of each token
        // rather than from its words, which is what llama.cpp calls its
        // embeddings, and a prompt it wants them of goes through in one piece.
        let context = model.context_with(size, BATCH, threads, |params| {
            params.embeddings = true;
        })?;
        // SAFETY: `context` is declared before `model`, so it is dropped first.
        let context = unsafe { context.unborrowed() };
        // SAFETY: a live context of each half; what comes back is freed by
        // `Generator`, declared before both, and is null for a model that does
        // not speak or a context it cannot use.
        let generator =
            unsafe { sys::mtmd_helper_gen_audio_init(context.ptr.as_ptr(), projector.0.as_ptr()) };
        let generator =
            NonNull::new(generator).map(Generator).ok_or("llama.cpp cannot speak with it")?;
        Ok(Self { generator, context, projector, model })
    }

    /// Say it: the samples, mono, in -1..1, and how many a second. Blocking.
    ///
    /// With `taking`, the sound goes there as it is made and what comes back is
    /// only the end of it, which may be nothing; for a model that makes its
    /// sound in order.
    pub fn say(
        &mut self,
        what: &Saying<'_>,
        mut taking: Option<Taking<'_>>,
    ) -> Result<(Vec<f32>, u32), Unsaid> {
        let language = what.language.map(CString::new).transpose().map_err(|e| e.to_string())?;
        let voice = what.voice.map(|name| self.voice(name)).transpose()?;
        let sampler =
            what.sampling.map(|how| Sampler::new(how, &self.model, what.seed)).transpose()?;
        // SAFETY: mtmd's own defaults.
        let mut inp = unsafe { sys::mtmd_helper_gen_audio_inp_default() };
        inp.prompt = what.text.as_ptr().cast();
        inp.prompt_len = what.text.len();
        inp.speaker_ref = voice.as_ref().map_or(std::ptr::null_mut(), |v| v.0.as_ptr());
        inp.lang = language.as_ref().map_or(std::ptr::null(), |l| l.as_ptr());
        inp.seed = what.seed;
        inp.out_type = sys::MTMD_HELPER_GEN_AUDIO_OUTTYPE_PCM;

        let (mut rate, mut samples, mut bytes) = (0i32, std::ptr::null(), 0usize);
        let in_pieces = taking.is_some();
        let (piece, to) = match taking.as_mut() {
            Some(taking) => (Some(take as _), std::ptr::from_mut(taking).cast::<c_void>()),
            None => (None, std::ptr::null_mut()),
        };
        // SAFETY: the generator and the context it was made with; `inp` and
        // all it points at outlive the call, as does `taking`, which is what
        // `take` is handed.
        let result = guarded(|why, len| unsafe {
            jatayu_mtmd_say(
                self.generator.0.as_ptr(),
                self.context.ptr.as_ptr(),
                sampler.as_ref().map_or(std::ptr::null_mut(), |s| s.0.as_ptr()),
                &inp,
                what.most,
                piece,
                to,
                &mut rate,
                &mut samples,
                &mut bytes,
                why,
                len,
            )
        })?;
        match result {
            0 => {}
            1 => return Err(Unsaid::Text("the text is not one it takes".into())),
            2 => return Err(Unsaid::Here("it could not read the text".into())),
            4 => return Err(Unsaid::Stopped),
            _ => return Err(Unsaid::Here("it could not make the sound".into())),
        }
        let rate = u32::try_from(rate).unwrap_or(0);
        // SAFETY: `bytes` of samples the generator owns until it is next used,
        // which needs `&mut self`.
        let samples = unsafe { floats(samples, bytes) };
        if rate == 0 || (samples.is_empty() && !in_pieces) {
            return Err(Unsaid::Text("it made no sound".into()));
        }
        Ok((samples, rate))
    }

    /// The voice called `name` in the model's own file.
    fn voice(&self, name: &str) -> Result<Voice, String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        // SAFETY: a live context and a valid C string; `Voice` frees it.
        let voice =
            unsafe { sys::mtmd_gen_audio_get_voice(self.projector.0.as_ptr(), c_name.as_ptr()) };
        NonNull::new(voice).map(Voice).ok_or_else(|| format!("it has no voice called {name}"))
    }
}

struct Voice(NonNull<sys::mtmd_bitmap>);

impl Drop for Voice {
    fn drop(&mut self) {
        // SAFETY: made by `Voicing::voice`, freed once, here.
        unsafe { sys::mtmd_bitmap_free(self.0.as_ptr()) }
    }
}

/// Tokens read at a time.
const BATCH: u32 = 512;
