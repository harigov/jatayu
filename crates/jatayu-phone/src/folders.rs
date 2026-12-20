//! **A folder the person picked** through the system -- a document tree on
//! Android (Google Drive, a USB stick, the phone's storage) -- as a place to
//! keep backups. Android only; an iPhone answers [`Error::Unsupported`].
//! Bytes cross as standard base64. See `docs/plans/phone-own-vault.md`, "A
//! folder on the phone as a backup target".

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::Runtime;

use crate::{NO_ARGS, Phone, Result};

/// The folder the person picked, if they picked one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedFolder {
    /// The tree's address, whose permission the app keeps.
    pub uri: Option<String>,
    /// What to call it: "Drive › Backups".
    pub label: Option<String>,
}

#[derive(Deserialize)]
struct Got {
    data: Option<String>,
}

#[derive(Deserialize)]
struct Names {
    names: Vec<String>,
}

impl<R: Runtime> Phone<R> {
    /// Show the system's folder picker.
    pub async fn folder_pick(&self) -> Result<PickedFolder> {
        self.run_android("folderPick", NO_ARGS).await
    }

    /// Write `data` (standard base64) as `name` in the folder at `uri`.
    pub async fn folder_put(&self, uri: &str, name: &str, data: &str) -> Result<()> {
        let _: Value = self
            .run_android("folderPut", json!({ "uri": uri, "name": name, "data": data }))
            .await?;
        Ok(())
    }

    /// The file `name` in the folder, standard base64, if it is there.
    pub async fn folder_get(&self, uri: &str, name: &str) -> Result<Option<String>> {
        let got: Got = self.run_android("folderGet", json!({ "uri": uri, "name": name })).await?;
        Ok(got.data)
    }

    /// The names in the folder that start with `prefix`.
    pub async fn folder_list(&self, uri: &str, prefix: &str) -> Result<Vec<String>> {
        let names: Names =
            self.run_android("folderList", json!({ "uri": uri, "prefix": prefix })).await?;
        Ok(names.names)
    }

    /// Delete `name` from the folder. Not there is not an error.
    pub async fn folder_delete(&self, uri: &str, name: &str) -> Result<()> {
        let _: Value =
            self.run_android("folderDelete", json!({ "uri": uri, "name": name })).await?;
        Ok(())
    }
}
