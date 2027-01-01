//! The few parts of llama.cpp a decision model, a recogniser and a voice
//! need, called straight through `llama-cpp-sys-2`: load a GGUF, read its
//! metadata, tokenize, read the logits at the last token of one prompt, and
//! -- with `speech` as well -- hear a clip through `mtmd` and write what the
//! model answers, or say something ([`Voicing`]). Feature `decisions`.
//!
//! # Graphics cards
//!
//! A build with a GPU backend -- Metal on Apple Silicon, Vulkan on Linux and
//! Windows -- lists the cards it can drive in [`gpus`], and [`Model::load`]
//! puts a model's layers on them or keeps it off them entirely. Which, and what to
//! do when a card runs out of room, is `local::decide`'s business, and
//! [`place`]'s for speech.
//!
//! # Why not `llama-cpp-2`
//!
//! The safe bindings switch on the sys crate's `common` feature whatever
//! their own features say, which links llama.cpp's `common` library. One of
//! its files builds a `std::regex` at load time, with this machine's C++
//! headers; sherpa-onnx's prebuilt library (feature `speech`) carries its
//! own, older copy of the same templates. The linker keeps one of each
//! function, the two halves disagree on the regex's layout, and the process
//! aborts (`std::bad_alloc`) before `main` -- the desktop app, which has
//! both, would not start. Without `common`, real speech and real decisions
//! were both run in one binary and gave what each gives alone.
//!
//! # Exceptions
//!
//! llama.cpp is C++, and its Vulkan backend throws when a card runs out of
//! room in the middle of reading a prompt, or fails the work it was given.
//! A C++ exception that reaches Rust ends the process, so the calls that
//! can let one out -- `llama_process`, `llama_memory_clear` and `_seq_rm`,
//! `mtmd_helper_eval_chunks`, `llama_synchronize`, and everything a voice
//! does to say something -- go through `guard.cpp`, which catches it, and
//! come back as an `Err` with what it said. A decode on the card returns
//! before the card has finished it:
//! reading the logits waits for it (submitting what was left queued, which
//! can throw too), and so does freeing a context, in a destructor, where a
//! throw ends the process whatever catches it. So both are preceded by a
//! guarded `llama_synchronize`, which leaves them nothing to wait for, and a
//! context whose wait fails even then is not freed at all. llama.cpp
//! promises nothing about a context a call threw out of: `local::decide`
//! makes a context for each prompt, and `speech::on_llama` lets go of a copy on
//! the card the first time a clip fails there. Loading a model and making a
//! context catch their own.
//!
//! # Safety
//!
//! A [`Model`] is read-only once loaded and llama.cpp shares one between
//! threads. A [`Context`] stays with the thread that made it (a raw pointer
//! makes it neither `Send` nor `Sync`), and `local::decide` makes one per
//! question under its lock, since making two from one model at once is not
//! safe. Every pointer below comes from llama.cpp, is checked for null where
//! llama.cpp can return one, and is freed exactly once by the value that
//! owns it.

use std::ffi::{CStr, CString, c_char, c_void};
use std::marker::PhantomData;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::{Mutex, MutexGuard, OnceLock};

use llama_cpp_sys_2 as sys;

#[cfg(feature = "speech")]
mod place;
#[cfg(feature = "speech")]
mod voicing;

#[cfg(feature = "speech")]
pub use place::{Placed, place};
#[cfg(feature = "speech")]
pub use voicing::{Sampling, Saying, Taking, Unsaid, Voicing};

/// llama.cpp's process-wide state, started once, its log sent to `tracing`
/// under the `llama.cpp` target.
fn init() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| unsafe {
        sys::llama_log_set(Some(log), std::ptr::null_mut());
        sys::llama_backend_init();
    });
}

/// ggml's log levels, as `ggml_log_level` numbers them.
const LOG_WARN: sys::ggml_log_level = 3;
const LOG_ERROR: sys::ggml_log_level = 4;

unsafe extern "C" fn log(level: sys::ggml_log_level, text: *const c_char, _: *mut c_void) {
    if text.is_null() {
        return;
    }
    // SAFETY: llama.cpp hands a NUL-terminated string valid for this call.
    let text = unsafe { CStr::from_ptr(text) }.to_string_lossy();
    let text = text.trim_end();
    if text.is_empty() {
        return;
    }
    match level {
        LOG_ERROR => tracing::error!(target: "llama.cpp", "{text}"),
        LOG_WARN => tracing::warn!(target: "llama.cpp", "{text}"),
        _ => tracing::debug!(target: "llama.cpp", "{text}"),
    }
}

// `guard.cpp`: the calls that can throw, caught -- see this module's doc.
// Each answers [`THREW`] when it did, and writes what the exception said
// into `why`, `len` bytes, ended with a NUL.
unsafe extern "C" {
    fn jatayu_llama_decode(
        ctx: *mut sys::llama_context,
        entries: *const Entry,
        n: usize,
        why: *mut c_char,
        len: usize,
    ) -> i32;
    fn jatayu_llama_synchronize(ctx: *mut sys::llama_context, why: *mut c_char, len: usize) -> i32;
    #[cfg(feature = "speech")]
    fn jatayu_llama_memory_clear(
        mem: sys::llama_memory_t,
        data: bool,
        why: *mut c_char,
        len: usize,
    ) -> i32;
    #[cfg(feature = "speech")]
    fn jatayu_llama_memory_seq_rm(
        mem: sys::llama_memory_t,
        seq_id: sys::llama_seq_id,
        why: *mut c_char,
        len: usize,
    ) -> i32;
    #[cfg(feature = "speech")]
    #[allow(clippy::too_many_arguments)]
    fn jatayu_mtmd_helper_eval_chunks(
        ctx: *mut sys::mtmd_context,
        lctx: *mut sys::llama_context,
        chunks: *const sys::mtmd_input_chunks,
        n_past: sys::llama_pos,
        seq_id: sys::llama_seq_id,
        n_batch: i32,
        logits_last: bool,
        new_n_past: *mut sys::llama_pos,
        why: *mut c_char,
        len: usize,
    ) -> i32;
}

/// One token of a batch, as `guard.cpp` takes them.
#[repr(C)]
struct Entry {
    token: sys::llama_token,
    pos: sys::llama_pos,
    lane: sys::llama_seq_id,
    /// Whether what is likeliest after it will be asked for.
    asked: bool,
}

/// What a `guard.cpp` call answers in place of its own result when the call
/// threw; none of them answers it for itself.
const THREW: i32 = i32::MIN;

/// Run `call`, one of `guard.cpp`'s, handing it room for what an exception
/// says: its own result, or -- when it threw -- what the exception said.
fn guarded(call: impl FnOnce(*mut c_char, usize) -> i32) -> Result<i32, String> {
    let mut why = [0 as c_char; 256];
    let result = call(why.as_mut_ptr(), why.len());
    if result != THREW {
        return Ok(result);
    }
    // SAFETY: `guard.cpp` ends what it writes with a NUL inside `why`, which
    // starts out all NULs besides.
    let said = unsafe { CStr::from_ptr(why.as_ptr()) }.to_string_lossy();
    Err(if said.is_empty() { "it threw an exception".into() } else { said.into_owned() })
}

/// A graphics card llama.cpp can put a model on.
#[derive(Debug, Clone)]
pub struct Gpu {
    /// What it calls itself: "NVIDIA GeForce RTX 3070".
    pub name: String,
    /// Bytes of its memory nothing is using yet, this process or another.
    pub free: u64,
}

/// The cards a model goes on when [`Model::load`] is asked to use them:
/// every separate card, or the built-in ones where there is none, as
/// llama.cpp picks them. Empty in a build without a GPU backend, and on a
/// computer without a card it can drive.
pub fn gpus() -> Vec<Gpu> {
    init();
    let (mut cards, mut built_in) = (Vec::new(), Vec::new());
    // SAFETY: llama.cpp's own device list, read after `init`. Its devices
    // live as long as the process, and the description is a NUL-terminated
    // string they own.
    unsafe {
        for i in 0..sys::ggml_backend_dev_count() {
            let dev = sys::ggml_backend_dev_get(i);
            if dev.is_null() {
                continue;
            }
            let list = match sys::ggml_backend_dev_type(dev) {
                sys::GGML_BACKEND_DEVICE_TYPE_GPU => &mut cards,
                sys::GGML_BACKEND_DEVICE_TYPE_IGPU => &mut built_in,
                _ => continue,
            };
            let (mut free, mut total) = (0usize, 0usize);
            sys::ggml_backend_dev_memory(dev, &mut free, &mut total);
            let name = sys::ggml_backend_dev_description(dev);
            let name = if name.is_null() {
                "a graphics card".to_string()
            } else {
                CStr::from_ptr(name).to_string_lossy().trim().to_string()
            };
            list.push(Gpu { name, free: free as u64 });
        }
    }
    if cards.is_empty() { built_in } else { cards }
}

/// What a model leaves free on the cards for every other program: the
/// desktop, browsers, a video call. The card is shared, and a model that
/// took it down to its last few megabytes left nothing for the next of
/// them to ask for -- on Dec 21 2026 a WebKit process and a chat app both
/// crashed inside the NVIDIA driver, quite likely for want of memory, while
/// Jatayu held 3.4 GB of an 8 GB card. About what a browser tab or a call
/// takes; more would send models to the processor, many times slower, on
/// cards with room enough.
pub const LEAVE_FREE: u64 = 512 << 20;

/// Whether `bytes` of model go on `gpus`: what they have free holds them
/// and still leaves [`LEAVE_FREE`]. Checked once, before loading; it is
/// not a reservation, and other programs can take the room afterwards.
pub fn room_for(gpus: &[Gpu], bytes: u64) -> bool {
    let free: u64 = gpus.iter().map(|g| g.free).sum();
    free >= bytes.saturating_add(LEAVE_FREE)
}

/// A model's turn to go on the [`gpus`], held from measuring their room until
/// the model is in it with all it works in. Two loading at once would measure
/// the same room, and each then find too little left beside the other. One
/// loading on the processor needs no turn.
pub fn turn_on_gpus() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Threads at most. Unlike the sherpa-onnx models, which stop gaining at about
/// four, llama.cpp on the processor keeps getting quicker; half the machine, up
/// to this, leaves the rest for the person using it.
#[cfg(feature = "speech")]
const MAX_THREADS: usize = 8;

/// The threads a model that hears or speaks works with.
#[cfg(feature = "speech")]
pub fn threads() -> i32 {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    (cores / 2).clamp(1, MAX_THREADS) as i32
}

/// A loaded GGUF.
pub struct Model(NonNull<sys::llama_model>);

// SAFETY: see this module's doc -- a model is not changed after it loads.
unsafe impl Send for Model {}
unsafe impl Sync for Model {}

impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: loaded by `load`, freed once, here.
        unsafe { sys::llama_model_free(self.0.as_ptr()) }
    }
}

impl Model {
    /// Load `path`, memory-mapped. With `on_gpu`, every layer goes on the
    /// [`gpus`] -- llama.cpp's own default. Without, the model has no card
    /// at all, not just no layers on one: llama.cpp would otherwise still
    /// send a long prompt's multiplications over to a card it can see, which
    /// needs the room on it that a model is kept off it for.
    pub fn load(path: &Path, on_gpu: bool) -> Result<Self, String> {
        init();
        let path = path.to_str().ok_or("the model’s path is not text")?;
        let path = CString::new(path).map_err(|e| e.to_string())?;
        // SAFETY: a valid C string and llama.cpp's own default parameters,
        // with the placement set.
        let ptr = unsafe {
            let mut params = sys::llama_model_default_params();
            if !on_gpu {
                params.n_gpu_layers = 0;
                // One device, and "main_gpu" none of them: no devices.
                params.split_mode = sys::LLAMA_SPLIT_MODE_NONE;
                params.main_gpu = -1;
            }
            sys::llama_model_load_from_file(path.as_ptr(), params)
        };
        NonNull::new(ptr).map(Self).ok_or_else(|| "llama.cpp could not load it".into())
    }

    fn vocab(&self) -> *const sys::llama_vocab {
        // SAFETY: a live model; the vocabulary lives as long as it does.
        unsafe { sys::llama_model_get_vocab(self.0.as_ptr()) }
    }

    /// The vocabulary's size: how many logits a token position has.
    pub fn n_vocab(&self) -> usize {
        // SAFETY: as `vocab`.
        unsafe { sys::llama_vocab_n_tokens(self.vocab()) }.max(0) as usize
    }

    /// The tokens its makers say it is never to pick, each made impossible. A
    /// voice lists all of its text there: what it writes is sound.
    #[cfg(feature = "speech")]
    fn never_picked(&self) -> Vec<sys::llama_logit_bias> {
        let mut n = 0;
        // SAFETY: a live vocabulary, which keeps the list; null and none of
        // them when the model has no such list.
        let tokens = unsafe {
            let tokens = sys::llama_vocab_get_suppress_tokens(self.vocab(), &mut n);
            if tokens.is_null() || n <= 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts(tokens, n as usize)
        };
        let never = |&token| sys::llama_logit_bias { token, bias: f32::NEG_INFINITY };
        tokens.iter().map(never).collect()
    }

    /// One metadata value, as text. `None` when the key is absent.
    pub fn meta(&self, key: &str) -> Option<String> {
        let key = CString::new(key).ok()?;
        read_string(|buf, len| unsafe {
            // SAFETY: a live model, a valid key, and a buffer of `len` bytes.
            sys::llama_model_meta_val_str(self.0.as_ptr(), key.as_ptr(), buf, len)
        })
    }

    /// Every metadata key and value, as text.
    pub fn meta_entries(&self) -> Vec<(String, String)> {
        // SAFETY: a live model.
        let n = unsafe { sys::llama_model_meta_count(self.0.as_ptr()) };
        (0..n)
            .filter_map(|i| {
                let key = read_string(|buf, len| unsafe {
                    // SAFETY: as `meta`, by index.
                    sys::llama_model_meta_key_by_index(self.0.as_ptr(), i, buf, len)
                })?;
                let value = read_string(|buf, len| unsafe {
                    // SAFETY: as `meta`, by index.
                    sys::llama_model_meta_val_str_by_index(self.0.as_ptr(), i, buf, len)
                })?;
                Some((key, value))
            })
            .collect()
    }

    /// `text` as tokens, nothing added at either end. `special` reads
    /// spellings like `<|im_end|>` as the special tokens they name; without
    /// it they are plain text.
    pub fn tokenize(&self, text: &str, special: bool) -> Result<Vec<i32>, String> {
        let len = i32::try_from(text.len()).map_err(|_| "the text is too long".to_string())?;
        // A token is at least one byte, but a few tokenizers add some.
        let mut tokens = vec![0i32; text.len() + 8];
        for _ in 0..2 {
            // SAFETY: `text` is `len` bytes; `tokens` holds its own length.
            let n = unsafe {
                sys::llama_tokenize(
                    self.vocab(),
                    text.as_ptr().cast(),
                    len,
                    tokens.as_mut_ptr(),
                    tokens.len() as i32,
                    false,
                    special,
                )
            };
            if n >= 0 {
                tokens.truncate(n as usize);
                return Ok(tokens);
            }
            // Too small: `-n` is how many it needs.
            tokens.resize(n.unsigned_abs() as usize, 0);
        }
        Err("llama.cpp could not tokenize the text".into())
    }

    /// A context sized for one prompt of `size` tokens -- context, batch
    /// and micro-batch all `size`, since a prompt read both ways has to go
    /// through in one -- using `threads` threads.
    pub fn context(&self, size: u32, threads: i32) -> Result<Context<'_>, String> {
        self.context_batched(size, size, threads)
    }

    /// A context of `size` tokens read `batch` at a time, for a prompt read
    /// one way only -- a model that writes an answer after it -- which can
    /// go through in pieces.
    pub fn context_batched(
        &self,
        size: u32,
        batch: u32,
        threads: i32,
    ) -> Result<Context<'_>, String> {
        self.context_shared(size, batch, 1, threads)
    }

    /// [`Self::context_batched`] for up to `lanes` prompts at once, each
    /// followed by its own answer: the `size` tokens are one pool they all
    /// draw from, so a short clip leaves room for more of them. Whoever
    /// fills it keeps count, since a pool that overflows fails every lane.
    pub fn context_shared(
        &self,
        size: u32,
        batch: u32,
        lanes: u32,
        threads: i32,
    ) -> Result<Context<'_>, String> {
        self.context_with(size, batch, threads, |params| {
            params.n_seq_max = lanes.max(1);
            // One pool, not an equal share of it for each lane.
            params.kv_unified = lanes > 1;
        })
    }

    /// A context of `size` tokens read `batch` at a time, with whatever else
    /// `set` says of it.
    fn context_with(
        &self,
        size: u32,
        batch: u32,
        threads: i32,
        set: impl FnOnce(&mut sys::llama_context_params),
    ) -> Result<Context<'_>, String> {
        let batch = batch.clamp(1, size.max(1));
        // SAFETY: llama.cpp's own defaults, with the sizes and threads set.
        let ptr = unsafe {
            let mut params = sys::llama_context_default_params();
            params.n_ctx = size;
            params.n_batch = batch;
            params.n_ubatch = batch;
            params.n_threads = threads;
            params.n_threads_batch = threads;
            set(&mut params);
            sys::llama_init_from_model(self.0.as_ptr(), params)
        };
        let ptr = NonNull::new(ptr).ok_or("llama.cpp could not make room for the prompt")?;
        Ok(Context { ptr, size: size as usize, batch: batch as usize, model: PhantomData })
    }

    /// `token` as the text it stands for. Special tokens come out empty.
    pub fn piece(&self, token: i32) -> Vec<u8> {
        let mut buf = vec![0u8; 64];
        for _ in 0..2 {
            // SAFETY: a live vocabulary and a buffer of its own length.
            let n = unsafe {
                sys::llama_token_to_piece(
                    self.vocab(),
                    token,
                    buf.as_mut_ptr().cast(),
                    buf.len() as i32,
                    0,
                    false,
                )
            };
            if n >= 0 {
                buf.truncate(n as usize);
                return buf;
            }
            buf.resize(n.unsigned_abs() as usize, 0);
        }
        Vec::new()
    }

    /// Whether `token` ends what the model writes.
    fn ends(&self, token: i32) -> bool {
        // SAFETY: a live vocabulary.
        unsafe { sys::llama_vocab_is_eog(self.vocab(), token) }
    }
}

/// The half of a model that turns sound into what the language model reads, or
/// what the language model answers into sound: llama.cpp's multimodal
/// projector (`mtmd`), loaded beside the [`Model`] it goes with.
#[cfg(feature = "speech")]
struct Projector(NonNull<sys::mtmd_context>);

// SAFETY: as `Model` -- its weights are not changed after it loads. Running it
// is not safe from two threads at once; whoever holds one does one thing at a
// time with it (`speech::on_llama`, `speech::synth::on_llama`).
#[cfg(feature = "speech")]
unsafe impl Send for Projector {}
#[cfg(feature = "speech")]
unsafe impl Sync for Projector {}

#[cfg(feature = "speech")]
impl Drop for Projector {
    fn drop(&mut self) {
        // SAFETY: made by `load`, freed once, here.
        unsafe { sys::mtmd_free(self.0.as_ptr()) }
    }
}

#[cfg(feature = "speech")]
impl Projector {
    /// Load the one at `path` for `model`, on the [`gpus`] or off them as
    /// `model` was. `model` must outlive it: whoever holds both drops this
    /// first.
    fn load(path: &Path, model: &Model, on_gpu: bool, threads: i32) -> Result<Self, String> {
        init();
        let path = path.to_str().ok_or("the model’s path is not text")?;
        let path = CString::new(path).map_err(|e| e.to_string())?;
        // SAFETY: a valid C string, a live model, and mtmd's own default
        // parameters with the placement and threads set.
        let ptr = unsafe {
            sys::mtmd_log_set(Some(log), std::ptr::null_mut());
            sys::mtmd_helper_log_set(Some(log), std::ptr::null_mut());
            let mut params = sys::mtmd_context_params_default();
            params.use_gpu = on_gpu;
            params.print_timings = false;
            params.n_threads = threads;
            params.warmup = false;
            sys::mtmd_init_from_file(path.as_ptr(), model.0.as_ptr(), params)
        };
        NonNull::new(ptr).map(Self).ok_or_else(|| "llama.cpp could not load its audio half".into())
    }
}

/// llama.cpp's encoder for what a model hears. Feature `speech` as well as
/// `decisions`: only a recogniser asks for one.
#[cfg(feature = "speech")]
pub struct Hearing(Projector);

#[cfg(feature = "speech")]
impl Hearing {
    /// Load the encoder at `path` for `model`, on the [`gpus`] or off them
    /// as `model` was. Refuses one that cannot hear. `model` must outlive
    /// it: whoever holds both drops this first.
    pub fn load(path: &Path, model: &Model, on_gpu: bool, threads: i32) -> Result<Self, String> {
        let hearing = Self(Projector::load(path, model, on_gpu, threads)?);
        // SAFETY: a live context.
        if !unsafe { sys::mtmd_support_audio(hearing.ptr()) } {
            return Err("the encoder does not take audio".into());
        }
        Ok(hearing)
    }

    fn ptr(&self) -> *mut sys::mtmd_context {
        self.0.0.as_ptr()
    }

    /// The rate, in samples a second, the audio it is given must be at.
    pub fn sample_rate(&self) -> u32 {
        // SAFETY: a live context.
        u32::try_from(unsafe { sys::mtmd_get_audio_sample_rate(self.ptr()) }).unwrap_or(0)
    }

    /// The text that stands for the clip in a prompt, where it goes.
    pub fn marker() -> &'static str {
        // SAFETY: a static, NUL-terminated string mtmd owns.
        unsafe { CStr::from_ptr(sys::mtmd_default_marker()) }.to_str().unwrap_or("<__media__>")
    }

    /// `prompt`, its [`Self::marker`] read as `audio` (mono samples in
    /// -1..1 at [`Self::sample_rate`]), as llama.cpp's pieces, and how many
    /// positions they take in a context.
    pub fn tokenize(&self, prompt: &str, audio: &[f32]) -> Result<Heard, String> {
        if audio.len() < 2 {
            // mtmd asserts -- aborting the process -- on an empty clip.
            return Err("there is no audio to hear".into());
        }
        let text = CString::new(prompt).map_err(|e| e.to_string())?;
        // SAFETY: the bitmap copies `audio`; the chunks are freed by `Heard`
        // and the bitmap here, once each. The prompt is a valid C string of
        // the length given, read with special tokens on: it is ours, and
        // spells `<|im_start|>` and the like on purpose.
        unsafe {
            let bitmap = sys::mtmd_bitmap_init_from_audio(audio.len(), audio.as_ptr());
            let bitmap = NonNull::new(bitmap).ok_or("llama.cpp could not take the audio")?;
            let chunks = NonNull::new(sys::mtmd_input_chunks_init());
            let Some(chunks) = chunks else {
                sys::mtmd_bitmap_free(bitmap.as_ptr());
                return Err("llama.cpp could not make room for the prompt".into());
            };
            let heard = Heard(chunks);
            let input = sys::mtmd_input_text {
                text: text.as_ptr(),
                text_len: prompt.len(),
                add_special: false,
                parse_special: true,
            };
            let bitmaps = [bitmap.as_ptr() as *const sys::mtmd_bitmap];
            let result =
                sys::mtmd_tokenize(self.ptr(), heard.0.as_ptr(), &input, bitmaps.as_ptr(), 1);
            sys::mtmd_bitmap_free(bitmap.as_ptr());
            match result {
                0 => Ok(heard),
                1 => Err("the prompt has no place for the audio".into()),
                n => Err(format!("llama.cpp could not read the audio ({n})")),
            }
        }
    }
}

/// A prompt with a clip in it, read into llama.cpp's pieces by
/// [`Hearing::tokenize`].
#[cfg(feature = "speech")]
pub struct Heard(NonNull<sys::mtmd_input_chunks>);

#[cfg(feature = "speech")]
impl Drop for Heard {
    fn drop(&mut self) {
        // SAFETY: made by `Hearing::tokenize`, freed once, here.
        unsafe { sys::mtmd_input_chunks_free(self.0.as_ptr()) }
    }
}

#[cfg(feature = "speech")]
impl Heard {
    /// How many positions it takes in a context.
    pub fn positions(&self) -> usize {
        // SAFETY: live chunks.
        unsafe { sys::mtmd_helper_get_n_pos(self.0.as_ptr()) }.max(0) as usize
    }

    /// How much of a context's room it takes, in tokens.
    pub fn tokens(&self) -> usize {
        // SAFETY: live chunks.
        unsafe { sys::mtmd_helper_get_n_tokens(self.0.as_ptr()) }
    }
}

/// Read a string llama.cpp writes snprintf-style: it answers the length it
/// needed, so a short buffer is tried once more at that length.
fn read_string(call: impl Fn(*mut c_char, usize) -> i32) -> Option<String> {
    let mut buf = vec![0u8; 256];
    for _ in 0..2 {
        let n = call(buf.as_mut_ptr().cast(), buf.len());
        let n = usize::try_from(n).ok()?;
        if n < buf.len() {
            buf.truncate(n);
            return String::from_utf8(buf).ok();
        }
        buf = vec![0u8; n + 1];
    }
    None
}

/// One prompt's worth of llama.cpp's working memory.
pub struct Context<'m> {
    ptr: NonNull<sys::llama_context>,
    size: usize,
    /// How many tokens go through in one piece.
    batch: usize,
    model: PhantomData<&'m Model>,
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        // Freeing a context first waits for the card to finish what it was
        // given, and a card that cannot throws -- out of a destructor, which
        // ends the process whatever catches it. So that wait goes first,
        // here, where a throw is caught; it leaves the free nothing to do.
        // A context whose wait still fails is left as it is, its memory not
        // given back: better than the app ending.
        if let Err(said) = self.synchronize() {
            tracing::warn!("llama.cpp could not finish with a context ({said}); leaving it");
            return;
        }
        // SAFETY: made by `Model::context`, freed once, here.
        unsafe { sys::llama_free(self.ptr.as_ptr()) }
    }
}

// SAFETY: a llama.cpp context may be used from any thread, one at a time;
// every method that touches it takes `&mut self`. It is not `Sync`.
unsafe impl Send for Context<'_> {}

/// A token to go on with: whose answer it belongs to, and where in it.
#[cfg(feature = "speech")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Next {
    pub lane: i32,
    pub token: i32,
    pub past: i32,
}

#[cfg(feature = "speech")]
impl Context<'_> {
    /// This context, no longer borrowing its model.
    ///
    /// # Safety
    ///
    /// A context borrows its model only in name -- it holds llama.cpp's own
    /// pointer, which moving the [`Model`] does not move -- so whoever holds
    /// both must only drop the context first.
    pub unsafe fn unborrowed(self) -> Context<'static> {
        // SAFETY: only the lifetime differs, and the caller answers for it.
        unsafe { std::mem::transmute::<Context<'_>, Context<'static>>(self) }
    }
}

impl Context<'_> {
    /// Run `tokens` through the model in one batch and answer the logits at
    /// the last of them, one per vocabulary entry. Refuses a prompt larger
    /// than the context, which llama.cpp would otherwise abort the process
    /// over.
    pub fn last_logits(&mut self, tokens: &[i32], n_vocab: usize) -> Result<&[f32], String> {
        self.last_logits_after(&[], tokens, n_vocab)
    }

    /// [`Self::last_logits`] for a prompt read in two batches: `first`, then
    /// `tokens` after it. For a model that reads both ways, the second batch
    /// sees the first and itself, and the first never sees the second -- it
    /// was read before the second was there. That is a Decision 3.1 model's
    /// `prefix_bidir` attention, its state then its question, which
    /// llama.cpp has no mask of its own for. An empty `first` is one batch.
    pub fn last_logits_after(
        &mut self,
        first: &[i32],
        tokens: &[i32],
        n_vocab: usize,
    ) -> Result<&[f32], String> {
        let total = first.len() + tokens.len();
        if tokens.is_empty() || total > self.size {
            return Err(format!("{total} tokens do not fit a context of {}", self.size));
        }
        if !first.is_empty() {
            self.decode(first, 0, false)?;
        }
        self.decode(tokens, first.len(), true)?;
        let logits = self
            .logits(tokens.len() as i32 - 1)
            .map_err(|said| format!("llama.cpp could not finish the prompt ({said})"))?
            .ok_or("llama.cpp gave no answer for the prompt")?;
        // SAFETY: one logit per vocabulary entry, valid until the next
        // decode or the context is freed -- both need `&mut self`.
        Ok(unsafe { std::slice::from_raw_parts(logits.as_ptr(), n_vocab) })
    }

    /// Wait for the card to finish what it was given, a throw caught -- see
    /// this module's doc. Nothing to wait for on the processor.
    fn synchronize(&mut self) -> Result<(), String> {
        // SAFETY: a live context.
        guarded(|why, len| unsafe { jatayu_llama_synchronize(self.ptr.as_ptr(), why, len) })
            .map(drop)
    }

    /// The logits of the `i`th token of the last batch decoded (-1, its
    /// last), `None` when they were not asked for. Waits for the card first,
    /// as llama.cpp's own read would, but where a throw is caught, so that
    /// read has nothing left to wait for.
    fn logits(&mut self, i: i32) -> Result<Option<NonNull<f32>>, String> {
        self.synchronize()?;
        // SAFETY: a live context, its last decode finished.
        Ok(NonNull::new(unsafe { sys::llama_get_logits_ith(self.ptr.as_ptr(), i) }))
    }

    /// Run `tokens`, the first of them at position `from`, through the model
    /// in one batch of sequence 0, asking for the logits of the last of them
    /// when `logits`.
    fn decode(&mut self, tokens: &[i32], from: usize, logits: bool) -> Result<(), String> {
        let last = tokens.len().saturating_sub(1);
        let entries: Vec<Entry> = tokens
            .iter()
            .enumerate()
            .map(|(i, &token)| Entry {
                token,
                pos: (from + i) as i32,
                lane: 0,
                asked: logits && i == last,
            })
            .collect();
        self.run(&entries).map_err(|said| format!("llama.cpp could not read the prompt ({said})"))
    }

    /// Run `entries` through the model in one batch.
    fn run(&mut self, entries: &[Entry]) -> Result<(), String> {
        // SAFETY: a live context, and as many entries as said, which are only
        // read during the call.
        let result = guarded(|why, len| unsafe {
            jatayu_llama_decode(self.ptr.as_ptr(), entries.as_ptr(), entries.len(), why, len)
        })?;
        if result == 0 { Ok(()) } else { Err(result.to_string()) }
    }

    /// Read `heard` -- a prompt with a clip in it -- and write what the
    /// model answers after it, the likeliest token each time, until it ends
    /// or has written `max_tokens`. Refuses a prompt and answer that would
    /// not fit the context, which llama.cpp would otherwise abort over.
    /// Whatever an earlier call left in the context is cleared first, so one
    /// context serves clip after clip. The answer comes back with whether it
    /// was stopped at `max_tokens` rather than ending by itself.
    ///
    /// `at_least` tokens are written whether the model would end sooner or
    /// not, the likeliest token that does not end it standing in -- for
    /// timing a model on audio it has nothing to say about.
    #[cfg(feature = "speech")]
    pub fn write_after(
        &mut self,
        model: &Model,
        hearing: &Hearing,
        heard: &Heard,
        max_tokens: usize,
        at_least: usize,
    ) -> Result<(String, bool), String> {
        let positions = heard.positions();
        if positions + max_tokens > self.size {
            return Err(format!(
                "{positions} positions and {max_tokens} more do not fit a context of {}",
                self.size
            ));
        }
        self.clear()?;
        let read = self.read(hearing, heard, 0)?;
        let mut written = Vec::new();
        let mut ended = false;
        for (n, past) in (0..max_tokens).zip(read..) {
            let Some(token) = self.likeliest(model, -1, n < at_least)? else {
                ended = true;
                break;
            };
            written.extend(model.piece(token));
            self.go_on(&[Next { lane: 0, token, past }])?;
        }
        Ok((String::from_utf8_lossy(&written).into_owned(), !ended && max_tokens > 0))
    }

    /// Forget everything read and written in it, by every lane.
    #[cfg(feature = "speech")]
    fn clear(&mut self) -> Result<(), String> {
        guarded(|why, len| unsafe {
            // SAFETY: a live context; its memory is ours to clear.
            jatayu_llama_memory_clear(sys::llama_get_memory(self.ptr.as_ptr()), true, why, len)
        })
        .map(drop)
        .map_err(|said| format!("llama.cpp could not clear the context ({said})"))
    }

    /// Forget what `lane` read and wrote, giving its room back to the pool.
    #[cfg(feature = "speech")]
    pub fn leave(&mut self, lane: i32) -> Result<(), String> {
        guarded(|why, len| unsafe {
            // SAFETY: a live context, and one of the lanes it was made with.
            jatayu_llama_memory_seq_rm(sys::llama_get_memory(self.ptr.as_ptr()), lane, why, len)
        })
        .map(drop)
        .map_err(|said| format!("llama.cpp could not clear the context ({said})"))
    }

    /// Read `heard` into `lane`, which holds nothing yet, and answer the
    /// position after it. What is likeliest next is then
    /// [`Self::likeliest`] of `-1`, until something else is read.
    #[cfg(feature = "speech")]
    pub fn read(&mut self, hearing: &Hearing, heard: &Heard, lane: i32) -> Result<i32, String> {
        let mut past: sys::llama_pos = 0;
        let read = guarded(|why, len| unsafe {
            // SAFETY: live contexts, chunks made by `hearing` for this
            // model, and a batch size above zero (`context_shared` clamps
            // it).
            jatayu_mtmd_helper_eval_chunks(
                hearing.ptr(),
                self.ptr.as_ptr(),
                heard.0.as_ptr(),
                0,
                lane,
                self.batch as i32,
                true,
                &mut past,
                why,
                len,
            )
        })
        .map_err(|said| format!("llama.cpp could not hear the audio ({said})"))?;
        if read != 0 {
            return Err(format!("llama.cpp could not hear the audio ({read})"));
        }
        Ok(past)
    }

    /// Give every one of `next` its token, all in one go: what a card does
    /// for eight answers in about the time it takes for one. What is
    /// likeliest after `next[i]` is then [`Self::likeliest`] of `i`.
    #[cfg(feature = "speech")]
    pub fn go_on(&mut self, next: &[Next]) -> Result<(), String> {
        let entries: Vec<Entry> = next
            .iter()
            .map(|n| Entry { token: n.token, pos: n.past, lane: n.lane, asked: true })
            .collect();
        self.run(&entries).map_err(|said| format!("llama.cpp could not go on ({said})"))
    }

    /// The likeliest token after the `i`th of the last batch (-1, its last),
    /// or `None` when that ends the answer. With `on`, the likeliest that
    /// does not end it.
    #[cfg(feature = "speech")]
    pub fn likeliest(&mut self, model: &Model, i: i32, on: bool) -> Result<Option<i32>, String> {
        let logits = self
            .logits(i)
            .map_err(|said| format!("llama.cpp could not go on ({said})"))?
            .ok_or("llama.cpp gave no answer")?;
        // SAFETY: the logits of a token of the last batch, one per
        // vocabulary entry, read before the next decode.
        let logits = unsafe { std::slice::from_raw_parts(logits.as_ptr(), model.n_vocab()) };
        let token = argmax(logits, |_| true);
        if !model.ends(token) {
            return Ok(Some(token));
        }
        Ok(on.then(|| argmax(logits, |t| !model.ends(t))))
    }
}

/// The index of the largest of `values` that `allowed` lets through; the
/// first, when several tie, and 0 when none is let through.
#[cfg(feature = "speech")]
fn argmax(values: &[f32], allowed: impl Fn(i32) -> bool) -> i32 {
    let mut best: Option<usize> = None;
    for (i, v) in values.iter().enumerate() {
        if best.is_none_or(|b| *v > values[b]) && allowed(i as i32) {
            best = Some(i);
        }
    }
    best.unwrap_or(0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" {
        /// `guard.cpp`'s stand-in for a call that throws -- see there.
        fn jatayu_guard_check(kind: i32, why: *mut c_char, len: usize) -> i32;
    }

    fn check(kind: i32) -> Result<i32, String> {
        // SAFETY: room of the length given, as every guarded call is handed.
        guarded(|why, len| unsafe { jatayu_guard_check(kind, why, len) })
    }

    #[test]
    fn what_llama_cpp_throws_comes_back_as_an_error_with_what_it_said() {
        let said = check(1).unwrap_err();
        assert!(said.contains("ErrorOutOfDeviceMemory"), "{said}");
    }

    #[test]
    fn a_throw_that_is_not_an_exception_comes_back_as_an_error_too() {
        assert!(!check(2).unwrap_err().is_empty());
    }

    #[test]
    fn a_call_that_does_not_throw_answers_for_itself() {
        assert_eq!(check(0), Ok(0));
        assert_eq!(check(-3), Ok(-3));
    }

    #[test]
    fn a_model_goes_on_the_cards_only_with_room_to_spare_for_other_programs() {
        const GB: u64 = 1 << 30;
        let card = |free| Gpu { name: "a card".into(), free };
        let model = 3 * GB / 2;
        assert!(room_for(&[card(model + LEAVE_FREE)], model));
        assert!(!room_for(&[card(model + LEAVE_FREE - 1)], model), "it fits, with too little left");
        assert!(!room_for(&[card(model)], model), "it fits, with nothing left");
        // Two cards' free memory together, as llama.cpp splits a model.
        assert!(room_for(&[card(GB), card(GB)], model));
        assert!(!room_for(&[], model));
        assert!(!room_for(&[card(96 * GB)], u64::MAX), "a file that cannot be measured");
    }
}
