//! Nothing watches the microphone here; see "Other platforms" in the module
//! docs of [`super`].

use std::sync::Arc;

use tauri::AppHandle;

use super::Shared;

pub(crate) const SUPPORTED: bool = false;

pub(super) fn watch(_app: &AppHandle, _shared: Arc<Shared>) -> bool {
    false
}
