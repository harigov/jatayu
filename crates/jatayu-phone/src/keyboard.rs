//! The keyboard's connection details, kept where the keyboard process can
//! reach them: the App Group and shared keychain on an iPhone, an app-private
//! file on Android. The keyboard never sees the phone's own vault token -- the
//! shell asks the computer for a keyboard-only child token ([`KeyboardConfig`])
//! and hands that to the native side here.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::Runtime;

use crate::{NO_ARGS, Phone, Result};

/// What the keyboard needs to reach the vault: where it is, the certificate
/// pin, and the keyboard-scoped token. On an iPhone the token goes in the
/// shared keychain rather than App Group defaults; both are written by the
/// native side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardConfig {
    pub host: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub user: String,
    pub token: String,
    #[serde(default)]
    pub device_id: String,
    /// The phone's own pairing connection (not the keyboard child) this
    /// keyboard belongs to, so the shell knows when to revoke it on a forget
    /// or a switch to another computer.
    #[serde(default)]
    pub connection_id: String,
}

#[derive(Serialize)]
struct StoreArgs<'a> {
    config: &'a KeyboardConfig,
}

impl<R: Runtime> Phone<R> {
    /// Save the keyboard's connection details for the native keyboard.
    pub async fn keyboard_store(&self, config: &KeyboardConfig) -> Result<()> {
        let _: Value = self.run("keyboardStore", StoreArgs { config }).await?;
        Ok(())
    }

    /// Forget them, and the keyboard token with them.
    pub async fn keyboard_clear(&self) -> Result<()> {
        let _: Value = self.run("keyboardClear", NO_ARGS).await?;
        Ok(())
    }

    /// Which paired connection the stored keyboard belongs to, if any.
    pub async fn keyboard_connection_id(&self) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            connection_id: String,
        }
        let answer: Answer = self.run("keyboardConnection", NO_ARGS).await?;
        Ok((!answer.connection_id.is_empty()).then_some(answer.connection_id))
    }

    /// Open this app's page in the system's settings, where the keyboard and
    /// Full Access are enabled.
    pub async fn keyboard_open_settings(&self) -> Result<()> {
        let _: Value = self.run("keyboardOpenSettings", NO_ARGS).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_is_camel_case_on_the_wire() {
        let config = KeyboardConfig {
            host: "computer:7397".into(),
            fingerprint: "abc".into(),
            name: "Vault".into(),
            user: "hari".into(),
            token: "tok".into(),
            device_id: "id".into(),
            connection_id: "conn".into(),
        };
        assert_eq!(
            serde_json::to_value(StoreArgs { config: &config }).unwrap(),
            serde_json::json!({
                "config": {
                    "host": "computer:7397",
                    "fingerprint": "abc",
                    "name": "Vault",
                    "user": "hari",
                    "token": "tok",
                    "deviceId": "id",
                    "connectionId": "conn"
                }
            })
        );
    }
}
