//! The number on the app's icon.

use serde_json::Value;
use tauri::Runtime;

use crate::{Error, Phone, Platform, Result, native};

impl<R: Runtime> Phone<R> {
    /// iOS: the number on the app's icon on the Home Screen, 0 for none. The
    /// person is asked to let the app badge the first time there is a
    /// number; refused, nothing shows and nothing fails. Android answers
    /// [`Error::Unsupported`]: its launchers count notifications themselves.
    pub async fn set_badge(&self, count: u64) -> Result<()> {
        if native::THIS == Some(Platform::Android) {
            return Err(Error::Unsupported(
                "an Android launcher counts notifications itself".into(),
            ));
        }
        let count = i64::try_from(count).unwrap_or(i64::MAX);
        let _: Value = self.run("setBadge", serde_json::json!({ "count": count })).await?;
        Ok(())
    }
}
