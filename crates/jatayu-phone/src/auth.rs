//! The phone's half of an OAuth sign-in: showing the provider's page where
//! the app is kept running while the person uses it.
//!
//! An app sent to the browser is suspended within seconds on an iPhone and
//! frozen soon after on Android, and then nobody is left to take the code
//! the provider sends to the app's own loopback address. So the page goes in
//! the system's in-app sign-in sheet (`ASWebAuthenticationSession`, a Custom
//! Tab), and on Android a short foreground notification keeps the process
//! alive. The code itself never passes through here: the sheet's browser
//! follows the provider's redirect to the loopback the shell listens on.

use serde::Deserialize;
use tauri::Runtime;

use crate::{Phone, Result};

#[derive(Deserialize)]
struct Opened {
    opened: bool,
}

impl<R: Runtime> Phone<R> {
    /// Show `url` (an https page) in the system's sign-in sheet and keep the
    /// app running while it is up. Whether it was shown; the sheet ending
    /// is not reported, the loopback hears the answer.
    pub async fn auth_session_open(&self, url: &str) -> Result<bool> {
        let answer: Opened = self.run("authSessionOpen", serde_json::json!({ "url": url })).await?;
        Ok(answer.opened)
    }

    /// Close the sheet if it is up, stop keeping the app running, and bring
    /// the app to the front. Harmless when nothing is open.
    pub async fn auth_session_close(&self) -> Result<()> {
        let _: serde_json::Value = self.run("authSessionClose", crate::NO_ARGS).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_reads_what_the_phone_sends() {
        let answer: Opened = serde_json::from_str(r#"{"opened":true}"#).unwrap();
        assert!(answer.opened);
    }
}
