//! Windows: every key is the plugin's, and written the way a PC keyboard
//! writes it. No portal.

use tauri::AppHandle;

use super::Binding;
pub use super::no_portal::{
    Portal, answer, choose, install, plan, raise_main, reports_releases, status, through_plugin,
};

/// Whether Fn on its own can be a shortcut. Most PC keyboards
/// keep it to themselves, and Windows has no key code for it.
pub const HEARS_FN: bool = false;

pub fn claim_fn(_: &AppHandle, _: Binding) {}

pub fn release_fn(_: &AppHandle) {}

/// Nor can it be recorded.
pub fn record_fn(_: &AppHandle, _: bool) {}

pub fn fn_problem() -> Option<String> {
    Some(super::NO_FN.into())
}

pub const CONTROL: &str = "Ctrl";
pub const ALT: &str = "Alt";
pub const SHIFT: &str = "Shift";
pub const SUPER: &str = "Super";
pub const JOIN: &str = "+";
