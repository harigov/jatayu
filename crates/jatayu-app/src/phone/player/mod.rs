//! The phone's own audio player: what the page asks of it, what it says, the
//! bytes it plays and the progress it makes. See `docs/plans/native-player.md`.
//!
//! [`deck`] is the rules. `shell` is the rest, on the phone alone: one task
//! that holds the [`deck::Deck`] and does what it says.

pub(crate) mod deck;

// Seen from outside only for its commands: `generate_handler!` needs what the
// attribute writes beside them, which a re-export does not carry.
#[cfg(mobile)]
pub(crate) mod shell;
#[cfg(mobile)]
pub(crate) use shell::{Quiet, came_to_front, start};
