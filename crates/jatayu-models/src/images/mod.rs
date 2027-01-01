//! The picture models, run by stable-diffusion.cpp ([`local`]) or by a model server.

pub mod local;

use crate::error::{CommandError, CommandResult, codes};
use crate::local::files;
use crate::place::{self, Place};
use jatayu_core::imagegen::LocalImageModel;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};

/// Held while a picture is made on this computer. Each run loads gigabytes
/// of weights -- a 4B text encoder, the diffusion model, the VAE -- and two
/// at once, on the eight-gigabyte machines these quantized models are for,
/// would swap or wake the OOM killer. A second asks again rather than
/// queueing behind minutes of the first.
///
/// Taken on the blocking thread that runs the engine, not in the request: a
/// request that is dropped -- a client gone away -- stops the engine, and
/// the lock goes once it has stopped.
static PAINTING: Mutex<()> = Mutex::new(());

/// Stops the engine when whoever asked for the picture has gone.
struct Wanted(Arc<AtomicBool>);

impl Drop for Wanted {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// The picture `model` makes of `prompt`, a PNG of `size` pixels wide and tall. The
/// engine's own files are made in `scratch`: a person's own scratch directory on a
/// server holding several people (memory-backed, owner-only), or the temporary
/// directory when `None`.
pub async fn paint(
    model: LocalImageModel,
    prompt: String,
    size: (u32, u32),
    scratch: Option<PathBuf>,
) -> CommandResult<Vec<u8>> {
    if let Place::Server(server) = place::large() {
        return server.paint(model.id(), &prompt, size).await;
    }
    let Some(weights) = files::image_paths(model) else {
        return Err(CommandError::new(
            codes::INVALID,
            format!(
                "The image model, {}, has not been downloaded yet. Download it in Settings → \
                 Models.",
                model.name()
            ),
        ));
    };
    let stop = Wanted(Arc::default());
    let stopped = stop.0.clone();
    crate::blocking(move || {
        let _painting = match PAINTING.try_lock() {
            Ok(turn) => turn,
            // A run that panicked has still finished.
            Err(TryLockError::Poisoned(turn)) => turn.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(CommandError::new(
                    codes::BUSY,
                    "A picture is already being made on this computer. Try again once it is done.",
                ));
            }
        };
        let bin = local::engine()?;
        make_room(&weights);
        local::paint_in(&bin, model, &weights, &prompt, size, scratch.as_deref(), &stopped)
    })
    .await
}

/// Have a graphics card free for the engine, which is a program of its own and
/// cannot ask for it: models nobody has needed for a while give theirs up, as they
/// do for one another (`local::llama::place`). Not held for the picture, which
/// takes minutes that a conversation would spend waiting.
#[cfg(feature = "decisions")]
fn make_room(weights: &files::ImageWeightPaths) {
    use crate::local::llama;
    // One at a time goes on the card: see `--offload-to-cpu`.
    let size = |p: &PathBuf| std::fs::metadata(p).map_or(0, |m| m.len());
    let largest = [&weights.diffusion, &weights.text_encoder, &weights.vae].map(size);
    let largest = largest.into_iter().max().unwrap_or(0);
    let _turn = llama::turn_on_gpus();
    let cards = llama::gpus();
    if !cards.is_empty() && !llama::room_for(&cards, largest) {
        crate::local::resident::let_go(llama::NOT_NEEDED_FOR);
    }
}

#[cfg(not(feature = "decisions"))]
fn make_room(_: &files::ImageWeightPaths) {}
