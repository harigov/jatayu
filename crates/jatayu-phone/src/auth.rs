//! The phone's half of an OAuth sign-in: showing the provider's page where
//! the app is kept running while the person uses it.
//!
//! An app sent to the browser is suspended within seconds on an iPhone and
//! frozen soon after on Android, and then nobody is left to take the code
//! the provider sends to the app's own loopback address. So the page goes in
//! the system's in-app sign-in sheet (`ASWebAuthenticationSession`, a Custom
//! Tab), and on Android a short foreground notification keeps the process
//! alive. The code itself never passes through here: the sheet's browser
//! follows the provider's redirect to the loopback the shell listens on. What
//! an iPhone does report is the person closing the sheet, so that the shell
//! stops waiting for an answer that will not come.

use serde::Deserialize;
use serde_json::Value;
use tauri::{Runtime, ipc::Channel};

use crate::{Phone, Result};

#[derive(Deserialize)]
struct Opened {
    opened: bool,
}

impl<R: Runtime> Phone<R> {
    /// Show `url` (an https page) in the system's sign-in sheet and keep the
    /// app running while it is up. Whether it was shown. `on_closed` is
    /// called if the person closes the sheet; only an iPhone can tell, since
    /// an Android Custom Tab says nothing about being closed.
    pub async fn auth_session_open(
        &self,
        url: &str,
        on_closed: impl Fn() + Send + Sync + 'static,
    ) -> Result<bool> {
        let channel = Channel::<Value>::new(move |_| {
            on_closed();
            Ok(())
        });
        let args = serde_json::json!({ "url": url, "onClosed": channel });
        let answer: Opened = self.run("authSessionOpen", args).await?;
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
