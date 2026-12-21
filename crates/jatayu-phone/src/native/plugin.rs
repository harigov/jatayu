//! A command sent to the Kotlin or the Swift, and what its refusal means.

use serde::{Serialize, de::DeserializeOwned};
use tauri::{Runtime, plugin::PluginHandle};

use crate::{Error, Result};

pub struct Native<R: Runtime>(pub(super) PluginHandle<R>);

impl<R: Runtime> Native<R> {
    pub async fn run<T: DeserializeOwned>(
        &self,
        command: &str,
        payload: impl Serialize,
    ) -> Result<T> {
        Ok(self.0.run_mobile_plugin_async(command, payload).await?)
    }
}

impl From<tauri::plugin::mobile::PluginInvokeError> for Error {
    fn from(error: tauri::plugin::mobile::PluginInvokeError) -> Self {
        use tauri::plugin::mobile::PluginInvokeError as E;
        match error {
            E::InvokeRejected(rejected) => {
                let message = rejected.message.unwrap_or_else(|| "the phone said no".to_string());
                match rejected.code.as_deref() {
                    Some("unsupported") => Error::Unsupported(message),
                    Some("locked") => Error::Locked(message),
                    _ => Error::Native(message),
                }
            }
            other => Error::Native(other.to_string()),
        }
    }
}
