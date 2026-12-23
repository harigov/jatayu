//! iOS: the Swift package in `ios/`.

use tauri::{
    Runtime,
    plugin::{PluginApi, mobile::PluginInvokeError},
};

pub use super::plugin::Native;
use crate::Platform;

pub const THIS: Option<Platform> = Some(Platform::Ios);
pub const APP_WORDS_ALL: bool = false;

tauri::ios_plugin_binding!(init_plugin_jatayu_phone);

pub fn register<R: Runtime>(api: PluginApi<R, ()>) -> Result<Native<R>, PluginInvokeError> {
    Ok(Native(api.register_ios_plugin(init_plugin_jatayu_phone)?))
}
