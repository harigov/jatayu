//! Where a speech model goes: the graphics cards, or the processor.
//!
//! It goes on the cards when its files fit there with [`LEAVE_FREE`] to spare
//! for other programs, and still leaves that once it has done the most work it
//! will be asked for. Loading alone does not show that: llama.cpp sets the
//! room to work aside only when there is work, and does not say when it could
//! not. Otherwise it goes on the processor.
//!
//! The card is shared with Jatayu's own other models too. They take turns to go
//! on it ([`turn_on_gpus`]), and are kept for a quarter of an hour after their
//! last use. One that nobody has needed for [`NOT_NEEDED_FOR`] gives its room
//! up to one that is needed now.

use super::{LEAVE_FREE, gpus, room_for, turn_on_gpus};
use crate::local::resident;
use std::path::Path;
use std::time::Duration;

/// How long a loaded model has gone unused before another may have its room.
/// A conversation uses its recogniser, its voice and the decision model over
/// and over, many times inside this, so none of them is let go of for another
/// that is part of the same one.
pub const NOT_NEEDED_FOR: Duration = Duration::from_secs(120);

/// A loaded model, and the cards it is on.
pub struct Placed<T> {
    pub model: T,
    /// The cards' names, or `None` on the processor.
    pub gpu: Option<String>,
}

/// Load the model called `name`, whose files are `files`, where it belongs:
/// see this module's doc. `load` is told whether onto the cards, and there
/// also does the most work the model will be asked for. Blocking.
pub fn place<T>(
    name: &str,
    files: &[&Path],
    load: impl Fn(bool) -> Result<T, String>,
) -> Result<Placed<T>, String> {
    // A file that cannot be measured is taken to be too big.
    let size = |p: &&Path| std::fs::metadata(p).map_or(u64::MAX, |m| m.len());
    let bytes = files.iter().map(size).fold(0, u64::saturating_add);
    let turn = turn_on_gpus();
    let cards = gpus();
    if !cards.is_empty() {
        let names = cards.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(" and ");
        let put = on_cards(bytes, &load).or_else(|short| {
            if resident::let_go(NOT_NEEDED_FOR) { on_cards(bytes, &load) } else { Err(short) }
        });
        match put {
            Ok(model) => {
                tracing::info!(model = name, "loaded on {names}");
                return Ok(Placed { model, gpu: Some(names) });
            }
            Err(e) => tracing::info!(
                model = name,
                file_mb = bytes >> 20,
                "no room on {names} ({e}); loading on the processor"
            ),
        }
    }
    drop(turn);
    let model = load(false)?;
    tracing::info!(model = name, "loaded on the processor");
    Ok(Placed { model, gpu: None })
}

/// `load`ed onto the cards, or why it does not belong there.
fn on_cards<T>(bytes: u64, load: impl Fn(bool) -> Result<T, String>) -> Result<T, String> {
    let short_of = |bytes| {
        let cards = gpus();
        let free = cards.iter().map(|g| g.free).sum::<u64>();
        (!room_for(&cards, bytes)).then(|| {
            format!("{} MB free, and {} MB kept for other programs", free >> 20, LEAVE_FREE >> 20)
        })
    };
    if let Some(why) = short_of(bytes) {
        return Err(why);
    }
    let model = load(true)?;
    match short_of(0) {
        Some(why) => Err(format!("with it loaded, {why}")),
        None => Ok(model),
    }
}
