//! **The vault's key, kept by the phone** so a vault on the phone opens by
//! itself -- in the foreground and in background work. iOS keeps it in the
//! Keychain, readable after the first unlock since the phone started and
//! never leaving this device; Android wraps it with an AndroidKeyStore key
//! and keeps it in preferences that are not backed up. The app lock guards
//! the screen. See `docs/plans/phone-own-vault.md`, "The key".

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::Runtime;

use crate::{Phone, Result};

#[derive(Deserialize)]
struct Recalled {
    key: Option<String>,
}

impl<R: Runtime> Phone<R> {
    /// Keep `key` (standard base64) under `name`, replacing what was there.
    pub async fn vault_key_store(&self, name: &str, key: &str) -> Result<()> {
        let _: Value = self.run("vaultKeyStore", json!({ "name": name, "key": key })).await?;
        Ok(())
    }

    /// The key kept under `name`, if one is.
    pub async fn vault_key_recall(&self, name: &str) -> Result<Option<String>> {
        let recalled: Recalled = self.run("vaultKeyRecall", json!({ "name": name })).await?;
        Ok(recalled.key)
    }

    /// Forget the key kept under `name`. Nothing kept is not an error.
    pub async fn vault_key_forget(&self, name: &str) -> Result<()> {
        let _: Value = self.run("vaultKeyForget", json!({ "name": name })).await?;
        Ok(())
    }
}
