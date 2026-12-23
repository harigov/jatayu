//! Android: the Kotlin library in `android/`.

use tauri::{
    Runtime,
    plugin::{PluginApi, mobile::PluginInvokeError},
};

pub use super::plugin::Native;
use crate::Platform;

pub const THIS: Option<Platform> = Some(Platform::Android);
pub const APP_WORDS_ALL: bool = true;

const PLUGIN_IDENTIFIER: &str = "app.jatayu.phone";

pub fn register<R: Runtime>(api: PluginApi<R, ()>) -> Result<Native<R>, PluginInvokeError> {
    Ok(Native(api.register_android_plugin(PLUGIN_IDENTIFIER, "PhonePlugin")?))
}
