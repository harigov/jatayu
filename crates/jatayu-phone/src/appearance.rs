//! **Light or dark**, for what the system draws around the page: on an iPhone
//! or an iPad the status bar follows the window's interface style, not the
//! page's colours. Android's bars are set by the page itself
//! (`ui/src/lib/phone`), so there is nothing to ask there.

use serde_json::Value;
use tauri::Runtime;

use crate::{Phone, Platform, Result, native};

impl<R: Runtime> Phone<R> {
    /// iOS: draw the system's parts `"light"` or `"dark"`, or as the system is
    /// set (`None`). On an Android phone nothing is done and nothing fails.
    pub async fn set_appearance(&self, scheme: Option<&str>) -> Result<()> {
        if native::THIS == Some(Platform::Android) {
            return Ok(());
        }
        let _: Value = self.run("setAppearance", serde_json::json!({ "scheme": scheme })).await?;
        Ok(())
    }
}
