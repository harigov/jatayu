//! **Scanning a code** with the phone's camera: the QR code another
//! computer shows for pairing, so the link need not be carried over by hand.
//!
//! An iPhone shows its own camera view (AVFoundation) with the prompt over
//! it; Android hands the whole thing to Google Play services' code scanner,
//! which needs no camera permission and ignores the prompt. Only what the
//! code says comes back. Nothing is decided here about what it means: the
//! page checks that it is a pairing link like any pasted one.

use serde::Deserialize;
use tauri::Runtime;

use crate::{Phone, Result};

#[derive(Deserialize)]
struct Scanned {
    text: Option<String>,
}

impl<R: Runtime> Phone<R> {
    /// Show the camera with `prompt`, and answer the text of the first QR
    /// code it reads. `None` when the person backed out; an error when the
    /// camera was refused or the phone has no scanner.
    pub async fn scan_code(&self, prompt: &str) -> Result<Option<String>> {
        let answer: Scanned = self.run("scanCode", serde_json::json!({ "prompt": prompt })).await?;
        Ok(answer.text.filter(|t| !t.trim().is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanned_reads_a_code_and_a_cancel() {
        let read: Scanned = serde_json::from_str(r#"{"text":"jatayu://pair?host=a"}"#).unwrap();
        assert_eq!(read.text.as_deref(), Some("jatayu://pair?host=a"));
        let cancelled: Scanned = serde_json::from_str(r#"{"text":null}"#).unwrap();
        assert_eq!(cancelled.text, None);
        let bare: Scanned = serde_json::from_str("{}").unwrap();
        assert_eq!(bare.text, None);
    }
}
