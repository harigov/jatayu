//! **The phone's page renderer**: WebKit on an iPhone, Android's WebView,
//! through the `jatayu-phone` plugin, as `jatayu_service::host::pages` asks
//! for it. The service has already put the page under its content policy;
//! the native side adds its own locks (no page scripts, no network) and only
//! turns the finished document into a picture or a PDF. Page numbers are the
//! shared code's, since neither web view writes them.

use base64::Engine;
use futures_util::future::BoxFuture;
use jatayu_phone::{DrawPage, PhoneExt, PrintPage};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::host::pages::{Drawn, PageRenderer, SHARP, Scripts, Sheet};
use jatayu_service::illustrate::{MAX_PIXELS, MAX_SIDE};
use tauri::AppHandle;

use super::native::ask;

/// The longest a page may take to draw or print: a long document laid out
/// and printed by a phone is slow, and a web view that never answers must
/// not hold the caller for ever.
const PAGE_LIMIT: std::time::Duration = std::time::Duration::from_secs(180);

/// See the module doc.
pub(crate) struct PhoneRenderer {
    app: AppHandle,
}

impl PhoneRenderer {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

/// A native failure, said as the browser's are: the page itself may be fine.
fn failed(what: &str, error: jatayu_phone::Error) -> CommandError {
    match error {
        jatayu_phone::Error::Unsupported(message) => CommandError::new(codes::UNSUPPORTED, message),
        jatayu_phone::Error::Native(message) | jatayu_phone::Error::Locked(message) => {
            CommandError::new(
                codes::INTERNAL,
                format!("the phone could not {what} that page: {message}"),
            )
        }
    }
}

fn decoded(what: &str, text: &str) -> CommandResult<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| {
        CommandError::new(codes::INTERNAL, format!("the phone's {what} was garbled: {e}"))
    })
}

impl PageRenderer for PhoneRenderer {
    fn name(&self) -> &'static str {
        if cfg!(target_os = "ios") { "webkit" } else { "android-webview" }
    }

    fn available(&self) -> bool {
        true
    }

    fn numbers_pages(&self) -> bool {
        false
    }

    fn draw(
        &self,
        page: String,
        width: u32,
        height: Option<u32>,
        scripts: Scripts,
    ) -> BoxFuture<'static, CommandResult<Drawn>> {
        let app = self.app.clone();
        Box::pin(async move {
            let asked = DrawPage {
                html: page,
                width,
                height,
                scale: SHARP,
                max_side: MAX_SIDE,
                max_pixels: MAX_PIXELS,
                scripts: scripts == Scripts::On,
            };
            let drawn = ask(&app, Some(PAGE_LIMIT), move |app| async move {
                app.phone().draw_page(asked).await
            })
            .await
            .map_err(|e| failed("draw", e))?;
            Ok(Drawn {
                png: decoded("picture", &drawn.png)?,
                width: drawn.width,
                height: drawn.height,
                // What the phone drew at: sharp, or one to one when the page
                // was too big for that.
                scale: (drawn.width / width.max(1)).max(1),
                content_width: drawn.content_width,
                content_height: drawn.content_height,
            })
        })
    }

    fn print(&self, page: String, sheet: Sheet) -> BoxFuture<'static, CommandResult<Vec<u8>>> {
        let app = self.app.clone();
        Box::pin(async move {
            let asked = PrintPage {
                html: page,
                paper_width_mm: sheet.paper_mm.0,
                paper_height_mm: sheet.paper_mm.1,
                margin_mm: sheet.margin_mm,
            };
            let pdf = ask(&app, Some(PAGE_LIMIT), move |app| async move {
                app.phone().print_page(asked).await
            })
            .await
            .map_err(|e| failed("print", e))?;
            decoded("PDF", &pdf)
        })
    }
}
