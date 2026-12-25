//! **The phone's page reader**: WebKit on an iPhone, Android's WebView,
//! through the `jatayu-phone` plugin, as `jatayu_service::host::reader` asks
//! for it. The service has already checked the address and started the proxy
//! that is the page's only way out; the native side holds the web view to it,
//! or refuses.

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use futures_util::future::BoxFuture;
use jatayu_phone::{PhoneExt, ReadPage};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::host::reader::{Opened, Opening, PageReader};
use tauri::AppHandle;
use tokio::sync::Mutex;

use super::native::ask;

/// What is allowed on top of a page's own time: making the web view, pointing
/// it at the proxy, asking the last question and taking it down again.
const MARGIN: Duration = Duration::from_secs(20);

/// The native side reads one page at a time. Waiting for the turn here means
/// a page's limit does not run while another page is being read.
static TURN: Mutex<()> = Mutex::const_new(());

/// See the module doc.
pub(crate) struct PhoneReader {
    app: AppHandle,
}

impl PhoneReader {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

/// A native failure, said of reading: the site may be fine.
fn failed(error: jatayu_phone::Error) -> CommandError {
    match error {
        jatayu_phone::Error::Unsupported(message) => CommandError::new(codes::UNSUPPORTED, message),
        jatayu_phone::Error::Native(message) | jatayu_phone::Error::Locked(message) => {
            CommandError::new(
                codes::INTERNAL,
                format!("the phone couldn’t read that page: {message}"),
            )
        }
    }
}

impl PageReader for PhoneReader {
    fn name(&self) -> &'static str {
        super::platform::RENDERER
    }

    fn available(&self) -> bool {
        true
    }

    fn open(&self, page: Opening) -> BoxFuture<'static, CommandResult<Opened>> {
        let app = self.app.clone();
        Box::pin(async move {
            // The native side is given a port alone and takes it to be on
            // 127.0.0.1, so a proxy anywhere else must not get that far.
            if page.proxy.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) {
                return Err(CommandError::new(
                    codes::UNSUPPORTED,
                    "This phone can only read pages through its own proxy",
                ));
            }
            let limit = page.within + MARGIN;
            let asked = ReadPage {
                url: page.url,
                proxy_port: page.proxy.port(),
                ready: page.ready,
                last: page.last,
                within_ms: u64::try_from(page.within.as_millis()).unwrap_or(u64::MAX),
            };
            let _turn = TURN.lock().await;
            let read =
                ask(
                    &app,
                    Some(limit),
                    move |app| async move { app.phone().read_page(asked).await },
                )
                .await
                .map_err(failed)?;
            Ok(Opened { url: read.url, answer: read.answer, status: read.status })
        })
    }
}
