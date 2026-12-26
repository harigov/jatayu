//! The keyboard's connection details, kept where the keyboard process can
//! reach them: the App Group and its keychain on an iPhone, an app-private
//! file on Android. The keyboard never sees the phone's own vault token -- the
//! shell asks the computer for a keyboard-only child token ([`KeyboardConfig`])
//! and hands that to the native side here.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::Runtime;

use crate::{NO_ARGS, Phone, Result};

/// What the keyboard needs to reach the vault: where it is, the certificate
/// pin, and the keyboard-scoped token. On an iPhone the token goes in the
/// App Group's keychain rather than its defaults; both are written by the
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

/// How the phone's keyboard stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KeyboardState {
    /// The pairing the stored connection and token belong to; empty when
    /// either is missing.
    pub connection_id: String,
    /// Turned on among the phone's keyboards.
    pub enabled: bool,
    /// The app's microphone permission: `granted`, `denied`, or `ask`.
    pub microphone: String,
}

impl KeyboardState {
    /// The pairing the keyboard is connected through, if it is.
    pub fn connection(&self) -> Option<&str> {
        Some(self.connection_id.as_str()).filter(|id| !id.is_empty())
    }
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

    /// Whether the keyboard is on, whose connection it holds, and whether
    /// the app may use the microphone.
    pub async fn keyboard_state(&self) -> Result<KeyboardState> {
        self.run("keyboardConnection", NO_ARGS).await
    }

    /// Ask for the microphone, which the keyboard uses under the app's
    /// permission and cannot ask for itself. Answers once the person has;
    /// says nothing when they were asked before.
    pub async fn keyboard_microphone(&self) -> Result<()> {
        let _: Value = self.run("keyboardMicrophone", NO_ARGS).await?;
        Ok(())
    }

    /// Open this app's page in the system's settings, where the keyboard and
    /// Full Access are enabled.
    pub async fn keyboard_open_settings(&self) -> Result<()> {
        let _: Value = self.run("keyboardOpenSettings", NO_ARGS).await?;
        Ok(())
    }

    /// Open this app's own page in the system's settings, where a permission
    /// that was refused is allowed.
    pub async fn open_app_settings(&self) -> Result<()> {
        let _: Value = self.run("openAppSettings", NO_ARGS).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The native sides write `connectionId`. Read as `connection_id` it was
    /// silently absent, and a keyboard was never told apart from none.
    #[test]
    fn the_state_is_read_as_the_phone_writes_it() {
        let state: KeyboardState = serde_json::from_value(serde_json::json!({
            "connectionId": "conn", "enabled": true, "microphone": "ask",
        }))
        .unwrap();
        assert_eq!(state.connection(), Some("conn"));
        assert!(state.enabled);
        assert_eq!(state.microphone, "ask");
        let none: KeyboardState = serde_json::from_str(r#"{"connectionId":""}"#).unwrap();
        assert_eq!(none.connection(), None);
    }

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
