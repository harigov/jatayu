//! Keeping the app going while it makes or hears sound with the phone locked.

use serde::Deserialize;
use serde_json::Value;
use tauri::Runtime;

use crate::status::Platform;
use crate::{NO_ARGS, Phone, Result, native};

#[derive(Deserialize)]
struct Granted {
    granted: bool,
}

impl<R: Runtime> Phone<R> {
    /// Whether the page may record: an iPhone asks the person if it has not
    /// yet, and answers once they have. `true` elsewhere, where the webview
    /// asks for itself when the page reaches for the microphone.
    pub async fn microphone_permission(&self) -> Result<bool> {
        if native::THIS != Some(Platform::Ios) {
            return Ok(true);
        }
        let answer: Granted = self.run("askMicrophone", NO_ARGS).await?;
        Ok(answer.granted)
    }

    /// Android: say what the app is doing with sound, so that the system lets
    /// it go on with the screen off -- a foreground service of the right
    /// kind, with a quiet ongoing notification and a wake lock while it
    /// lasts. `microphone` is the app hearing the person (a conversation, a
    /// dictation), `speaker` is it playing (a conversation, a reading); both
    /// `false` ends it. Each call replaces the last, so the shell sends the
    /// state it wants and not the change. Answers [`Error::Unsupported`] on
    /// an iPhone, which keeps the app going for as long as its audio session
    /// is active (`UIBackgroundModes`), and on a computer.
    ///
    /// [`Error::Unsupported`]: crate::Error::Unsupported
    pub async fn audio_hold(&self, microphone: bool, speaker: bool) -> Result<()> {
        let _: Value = self
            .run_android(
                "audioHold",
                serde_json::json!({ "microphone": microphone, "speaker": speaker }),
            )
            .await?;
        Ok(())
    }
}
