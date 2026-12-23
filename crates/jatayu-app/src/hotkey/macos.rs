//! macOS: every key is the plugin's but Fn, which is [`fn_key`]'s, and written
//! with the Mac's glyphs. No portal.

pub use super::no_portal::{
    Portal, answer, choose, install, plan, raise_main, reports_releases, status, through_plugin,
};

mod fn_key;
pub use fn_key::{claim as claim_fn, problem as fn_problem, release as release_fn};

/// Whether Fn on its own can be a shortcut.
pub const HEARS_FN: bool = true;

pub const CONTROL: &str = "\u{2303}";
pub const ALT: &str = "\u{2325}";
pub const SHIFT: &str = "\u{21e7}";
pub const SUPER: &str = "\u{2318}";
pub const JOIN: &str = "";
/// On macOS the palette is `Cmd` rather than `Ctrl` -- the plugin maps
/// `CONTROL` to it there.
pub const PALETTE: &str = "\u{2318} \u{21e7} Space";
