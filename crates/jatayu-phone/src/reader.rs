//! **Somebody else's page, opened out of sight and read** by the phone's own
//! web view, for the sites that refuse a plain request. The service's
//! `PageReader` (in the app shell) says what to open and what to ask of it;
//! the native side sends everything the page loads through the app's own
//! proxy, keeps nothing afterwards, and refuses (`unsupported`) on a phone
//! where it cannot promise that. See `docs/plans/phone-own-vault.md`, "Pages,
//! natively".

use serde::{Deserialize, Serialize};
use tauri::Runtime;

use crate::{Phone, Result};

/// A page to open and read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadPage {
    /// `http` or `https`.
    pub url: String,
    /// The port on `127.0.0.1` of the HTTP CONNECT proxy every request of
    /// the page goes through.
    pub proxy_port: u16,
    /// A JavaScript expression asked until it answers a non-empty string.
    pub ready: String,
    /// The one asked once when the time is up.
    pub last: String,
    /// How long the page has, in milliseconds.
    pub within_ms: u64,
}

/// A page the phone read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadAnswer {
    /// Where the web view says it ended up.
    pub url: String,
    /// What the expression answered.
    pub answer: String,
    /// The status the site answered with, where only the web view knows it.
    #[serde(default)]
    pub status: Option<u16>,
}

impl<R: Runtime> Phone<R> {
    /// Open `page` in a web view nobody sees, and read it.
    pub async fn read_page(&self, page: ReadPage) -> Result<ReadAnswer> {
        self.run("readPage", page).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_asked_for_and_read_in_the_shapes_the_native_side_uses() {
        let page = ReadPage {
            url: "https://example.com/".into(),
            proxy_port: 4100,
            ready: "''".into(),
            last: "document.title".into(),
            within_ms: 30_000,
        };
        assert_eq!(
            serde_json::to_value(&page).unwrap(),
            serde_json::json!({
                "url": "https://example.com/", "proxyPort": 4100, "ready": "''",
                "last": "document.title", "withinMs": 30_000
            })
        );
        let read: ReadAnswer =
            serde_json::from_str(r#"{"url":"https://example.com/a","answer":"Hello"}"#).unwrap();
        assert_eq!((read.url.as_str(), read.answer.as_str()), ("https://example.com/a", "Hello"));
        assert_eq!(read.status, None);
        let read: ReadAnswer =
            serde_json::from_str(r#"{"url":"https://example.com/a","answer":"No","status":403}"#)
                .unwrap();
        assert_eq!(read.status, Some(403));
    }
}
