//! **A folder on the phone**, as `jatayu_service::host::folders` asks for it:
//! the document tree the person picked in Settings → Backup (Android), through
//! the `jatayu-phone` plugin. Bytes cross as base64. An iPhone has no such
//! folder (its own iCloud backup covers the app's data) and is never handed
//! this.

use base64::Engine;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use jatayu_phone::PhoneExt;
use jatayu_service::host::folders::{FolderAccess, FolderError};
use tauri::AppHandle;

use super::native::{NATIVE_LIMIT, ask};

/// See the module doc.
pub(crate) struct PhoneFolders {
    app: AppHandle,
}

impl PhoneFolders {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

/// The native side's failure as the backup target reads it. Losing the
/// folder's permission is the one the person can fix, and the native side
/// says so in the words to show.
fn failed(error: jatayu_phone::Error) -> FolderError {
    match error {
        jatayu_phone::Error::Unsupported(message) => FolderError::Unreachable(message),
        jatayu_phone::Error::Native(message) if message.contains("Choose the folder again") => {
            FolderError::Denied(message)
        }
        jatayu_phone::Error::Native(message) | jatayu_phone::Error::Locked(message) => {
            FolderError::Other(message)
        }
    }
}

impl FolderAccess for PhoneFolders {
    fn put(
        &self,
        uri: String,
        name: String,
        body: Bytes,
    ) -> BoxFuture<'static, Result<(), FolderError>> {
        let app = self.app.clone();
        Box::pin(async move {
            let data = base64::engine::general_purpose::STANDARD.encode(&body);
            ask(&app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().folder_put(&uri, &name, &data).await
            })
            .await
            .map_err(failed)
        })
    }

    fn get(
        &self,
        uri: String,
        name: String,
    ) -> BoxFuture<'static, Result<Option<Bytes>, FolderError>> {
        let app = self.app.clone();
        Box::pin(async move {
            let got = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().folder_get(&uri, &name).await
            })
            .await
            .map_err(failed)?;
            got.map(|text| {
                base64::engine::general_purpose::STANDARD
                    .decode(text)
                    .map(Bytes::from)
                    .map_err(|e| FolderError::Other(format!("the phone’s file was garbled: {e}")))
            })
            .transpose()
        })
    }

    fn list(
        &self,
        uri: String,
        prefix: String,
    ) -> BoxFuture<'static, Result<Vec<(String, Option<u64>)>, FolderError>> {
        let app = self.app.clone();
        Box::pin(async move {
            ask(&app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().folder_list(&uri, &prefix).await
            })
            .await
            .map_err(failed)
        })
    }

    fn delete(&self, uri: String, name: String) -> BoxFuture<'static, Result<(), FolderError>> {
        let app = self.app.clone();
        Box::pin(async move {
            ask(&app, Some(NATIVE_LIMIT), move |app| async move {
                app.phone().folder_delete(&uri, &name).await
            })
            .await
            .map_err(failed)
        })
    }
}
