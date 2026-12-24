//! Windows: every key is the plugin's, and written the way a PC keyboard
//! writes it. No portal.

use jatayu_service::error::{CommandError, CommandResult};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::Shortcut;

use super::{Binding, Inner, KeyStatus};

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

/// There is no portal to keep track of.
#[derive(Default)]
pub struct Portal;

pub fn status(_: &Inner, _: Binding) -> Option<KeyStatus> {
    None
}

/// Only a portal answers later than the call itself.
pub fn answer(_: &Portal) -> impl std::future::Future<Output = ()> + Send + 'static + use<> {
    std::future::ready(())
}

pub fn reports_releases(_: &Portal) -> bool {
    true
}

pub fn through_plugin(_: &Portal) -> bool {
    true
}

pub fn plan(_: &mut Inner) -> bool {
    false
}

/// No key here is the desktop's to change.
pub async fn choose(_: &AppHandle, _: Binding, _: &str) -> CommandResult<()> {
    Err(CommandError::new("unsupported", "this system keeps no shortcuts of its own"))
}

pub fn raise_main(app: &AppHandle, token: Option<String>) {
    let _ = token;
    crate::tray::raise_window(app);
}

pub fn install(
    _: &AppHandle,
    _: Option<Shortcut>,
    _: Option<Shortcut>,
    _: Option<Shortcut>,
) -> bool {
    false
}
