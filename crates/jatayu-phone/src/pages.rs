//! **Pages, drawn and printed by the phone's own web view**: WebKit on an
//! iPhone, Android's WebView. The service's `PhoneRenderer` (in the app
//! shell) hands the page here whole, already under its content policy; the
//! native side adds its own locks -- no network, and no page scripts unless
//! a drawing asks for them -- and answers with a picture or a PDF. See `docs/plans/phone-own-vault.md`,
//! "Pages, natively".

use serde::{Deserialize, Serialize};
use tauri::Runtime;

use crate::{Phone, Result};

/// A page to draw as a PNG.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawPage {
    /// The whole document.
    pub html: String,
    /// CSS pixels wide.
    pub width: u32,
    /// CSS pixels tall, or as tall as the content when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Device pixels to a CSS pixel to try first (2).
    pub scale: u32,
    /// The longest side the picture may have, in device pixels.
    pub max_side: u32,
    /// The most pixels the picture may have.
    pub max_pixels: u64,
    /// Let the page's own inline scripts run, and give them a moment to
    /// settle, before it is measured and captured: an interactive
    /// infographic's still picture. The page's policy still forbids every
    /// fetch; off, nothing runs at all.
    #[serde(default)]
    pub scripts: bool,
}

/// A page the phone drew.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawnPage {
    /// Standard base64 of the PNG.
    pub png: String,
    /// The picture's size in pixels.
    pub width: u32,
    pub height: u32,
    /// How big the content came out, in CSS pixels.
    pub content_width: u32,
    pub content_height: u32,
}

/// A page to print as a PDF.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintPage {
    pub html: String,
    pub paper_width_mm: f64,
    pub paper_height_mm: f64,
    pub margin_mm: f64,
}

#[derive(Deserialize)]
struct Printed {
    pdf: String,
}

impl<R: Runtime> Phone<R> {
    /// Draw `page` in a web view that runs none of its scripts and loads
    /// nothing from anywhere.
    pub async fn draw_page(&self, page: DrawPage) -> Result<DrawnPage> {
        self.run("drawPage", page).await
    }

    /// Print `page` as a PDF, under the same locks; the PDF as standard
    /// base64.
    pub async fn print_page(&self, page: PrintPage) -> Result<String> {
        let printed: Printed = self.run("printPage", page).await?;
        Ok(printed.pdf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_sent_and_read_in_the_shapes_the_native_side_uses() {
        let page = DrawPage {
            html: "<p>".into(),
            width: 400,
            height: None,
            scale: 2,
            max_side: 4096,
            max_pixels: 16_777_216,
            scripts: true,
        };
        assert_eq!(
            serde_json::to_value(&page).unwrap(),
            serde_json::json!({
                "html": "<p>", "width": 400, "scale": 2, "maxSide": 4096,
                "maxPixels": 16_777_216u64, "scripts": true
            })
        );
        let drawn: DrawnPage = serde_json::from_str(
            r#"{"png":"iVBO","width":800,"height":600,"contentWidth":400,"contentHeight":300}"#,
        )
        .unwrap();
        assert_eq!((drawn.width, drawn.content_height), (800, 300));
        let print = PrintPage {
            html: "<p>".into(),
            paper_width_mm: 210.0,
            paper_height_mm: 297.0,
            margin_mm: 15.0,
        };
        assert_eq!(
            serde_json::to_value(&print).unwrap(),
            serde_json::json!({
                "html": "<p>", "paperWidthMm": 210.0, "paperHeightMm": 297.0, "marginMm": 15.0
            })
        );
    }
}
