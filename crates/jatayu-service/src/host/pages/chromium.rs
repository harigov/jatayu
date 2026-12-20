//! An HTML page drawn into pixels by a headless Chrome.
//!
//! For what an SVG is poor at: text that wraps, a table, a card laid out with
//! flexbox or grid. The browser is the one [`crate::browser`] finds and starts
//! -- the person's own Chrome or Chromium, a throwaway profile, driven over a
//! pipe -- but started differently, because what it does is different. It
//! visits nothing: the page is handed to it whole.
//!
//! # Nothing goes out
//!
//! The page is the model's writing, and a model that has read a stranger's
//! mail may have been told what to write -- an `<img>` whose address carries
//! what it read, say. So the page can reach nothing, by three locks:
//!
//! - **A door that is shut.** The browser's only way out is a proxy that
//!   accepts a connection and closes it at once ([`closed_door`]), with
//!   Chrome's own exception for `localhost` taken away, as the browser
//!   module's proxy has it.
//! - **A content policy** at the top of the page, before a word of the
//!   model's: styles and pictures only from inside the page (`data:`), no
//!   scripts, no frames, no forms.
//! - **No scripts** at all, by the same policy: a drawing is what the markup
//!   and its styles say, and nothing runs to change it. The one exception is
//!   an interactive infographic's still picture ([`Scripts::On`]): its own
//!   inline scripts run, under a policy that still forbids every fetch, a
//!   frame, a worker and a form (`SCRIPT_POLICY`), behind the same shut door.
//!
//! # Warm, briefly
//!
//! Starting Chrome is most of a second; drawing a page in one already started
//! is a tenth of that. A reply that draws three cards should pay the start
//! once, so the browser is kept for [`IDLE_CLOSE`] after the last drawing and
//! then ended. One drawing at a time: each is quick, and one browser is a few
//! hundred megabytes.

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::{Drawn, MAX_PRINTED_BYTES, MM_PER_INCH, PageRenderer, SHARP, Scripts, Sheet, fit};
use crate::browser::cdp::Cdp;
use crate::browser::launch;
use crate::error::{CommandError, CommandResult, codes};

/// How long a browser nobody has drawn with stays open.
const IDLE_CLOSE: Duration = Duration::from_secs(2 * 60);

/// How tall the page is laid out before it is measured, when no height was
/// asked for. Something a `100vh` can mean.
const FIRST_HEIGHT: u32 = 600;

/// Asked of a page whose scripts run, before it is measured: wait for the
/// load, two animation frames and a moment more, so a chart that draws
/// itself or counts up has done so. Capped, so a page that never settles is
/// drawn as it stands.
const SETTLE: &str = r"(async () => {
  const frame = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  await Promise.race([
    (async () => {
      if (document.readyState !== 'complete') {
        await new Promise((done) => addEventListener('load', done, { once: true }));
      }
      await frame();
      await new Promise((done) => setTimeout(done, 300));
    })(),
    new Promise((done) => setTimeout(done, 1500)),
  ]);
})()";

/// Asked of the page once it has been written: wait for its fonts and
/// pictures, then say how big it came out. Run by the browser for us, which
/// the page's own policy does not stop.
///
/// A lazy picture below the first screen would never load, and so never say
/// it had, so every picture is made eager first; and the waiting is capped,
/// so a page that never settles is drawn as it stands rather than holding
/// the browser until the protocol gives up.
const MEASURE: &str = r"(async () => {
  for (const i of document.images) i.loading = 'eager';
  const settled = (i) => i.complete ? null
    : new Promise((done) => { i.onload = i.onerror = done });
  await Promise.race([
    Promise.all([document.fonts.ready, ...[...document.images].map(settled)]),
    new Promise((done) => setTimeout(done, 3000)),
  ]);
  const root = document.documentElement;
  const tall = Math.max(root.getBoundingClientRect().height,
    root.scrollHeight > innerHeight ? root.scrollHeight : 0);
  return [Math.ceil(root.scrollWidth), Math.ceil(tall)];
})()";

/// Whether there is a browser to draw HTML with.
fn browser_available() -> bool {
    crate::browser::available()
}

/// The browser kept between drawings, if one is.
struct Warm {
    cdp: Arc<Cdp>,
    child: std::process::Child,
    profile: std::path::PathBuf,
    last_used: Instant,
}

impl Warm {
    /// End the browser and remove its profile, on a thread of its own: both
    /// wait on the process.
    fn end(mut self) {
        let _ = std::thread::Builder::new()
            .name("illustrate-end".into())
            .spawn(move || launch::end(&mut self.child, &self.profile));
    }
}

static WARM: LazyLock<tokio::sync::Mutex<Option<Warm>>> = LazyLock::new(Default::default);

/// A computer's renderer: the headless Chrome or Chromium already on it,
/// kept warm between drawings. See the module doc.
pub struct ChromiumRenderer;

impl PageRenderer for ChromiumRenderer {
    fn name(&self) -> &'static str {
        "chromium"
    }

    fn available(&self) -> bool {
        browser_available()
    }

    /// Chrome writes the "3 / 12" itself, in its own footer.
    fn numbers_pages(&self) -> bool {
        true
    }

    fn draw(
        &self,
        page: String,
        width: u32,
        height: Option<u32>,
        scripts: Scripts,
    ) -> BoxFuture<'static, CommandResult<Drawn>> {
        Box::pin(async move { render(&page, width, height, scripts).await })
    }

    fn print(&self, page: String, sheet: Sheet) -> BoxFuture<'static, CommandResult<Vec<u8>>> {
        Box::pin(async move { print_pdf(&page, &sheet).await })
    }
}

/// Draw `page`, a whole document already under its policy, `width` CSS
/// pixels wide, and `height` tall or as tall as it comes out.
async fn render(
    page: &str,
    width: u32,
    height: Option<u32>,
    scripts: Scripts,
) -> CommandResult<Drawn> {
    let mut warm = WARM.lock().await;
    if warm.as_ref().is_none_or(|w| w.cdp.is_closed()) {
        if let Some(gone) = warm.take() {
            gone.end();
        }
        *warm = Some(start().await?);
        reap_when_idle();
    }
    let browser = warm.as_mut().expect("started above");
    let drawn = draw(&browser.cdp, page, width, height, scripts).await;
    browser.last_used = Instant::now();
    if drawn.is_err()
        && browser.cdp.is_closed()
        && let Some(gone) = warm.take()
    {
        gone.end();
    }
    // The browser's failure, not the markup's: said so, so that it is not
    // rewritten and sent again for a fault that is not in it.
    drawn.map_err(|e| {
        CommandError::new(codes::INTERNAL, format!("the browser could not draw that page: {e}"))
    })
}

/// `page`, a whole document already under the policy, printed as a PDF by
/// the warm browser, in a tab of its own that is closed afterwards. Its
/// `@page` rule, if it has one, still decides the size and margins inside
/// Chrome (`preferCSSPageSize`), as `sheet` already says it does. Headings
/// become the PDF's bookmarks.
async fn print_pdf(page: &str, sheet: &Sheet) -> CommandResult<Vec<u8>> {
    let mut warm = WARM.lock().await;
    if warm.as_ref().is_none_or(|w| w.cdp.is_closed()) {
        if let Some(gone) = warm.take() {
            gone.end();
        }
        *warm = Some(start().await?);
        reap_when_idle();
    }
    let browser = warm.as_mut().expect("started above");
    let printed = print_in_tab(&browser.cdp, page, sheet).await;
    browser.last_used = Instant::now();
    if printed.is_err()
        && browser.cdp.is_closed()
        && let Some(gone) = warm.take()
    {
        gone.end();
    }
    printed.map_err(|e| {
        CommandError::new(codes::INTERNAL, format!("the browser could not print that page: {e}"))
    })
}

/// The longest a browser is given to print one document.
const PRINT_TIMEOUT: Duration = Duration::from_secs(180);

/// The small centred "3 / 12" at the foot of a numbered page.
const FOOTER: &str = "<div style=\"font-size:8px;width:100%;text-align:center;color:#666;\
                      font-family:sans-serif\"><span class=\"pageNumber\"></span> / \
                      <span class=\"totalPages\"></span></div>";

/// Print one page in a tab of its own, and close the tab whatever happened.
async fn print_in_tab(cdp: &Cdp, page: &str, sheet: &Sheet) -> Result<Vec<u8>, String> {
    let target = cdp.call(None, "Target.createTarget", json!({ "url": "about:blank" })).await?;
    let target_id = target.get("targetId").and_then(Value::as_str).ok_or("no tab")?.to_string();
    let printed = async {
        let attached = cdp
            .call(None, "Target.attachToTarget", json!({ "targetId": target_id, "flatten": true }))
            .await?;
        let tab = attached.get("sessionId").and_then(Value::as_str).ok_or("no tab")?;
        print_loaded(cdp, tab, page, sheet).await
    }
    .await;
    let _ = cdp.call(None, "Target.closeTarget", json!({ "targetId": target_id })).await;
    printed
}

async fn print_loaded(cdp: &Cdp, tab: &str, page: &str, sheet: &Sheet) -> Result<Vec<u8>, String> {
    let tab = Some(tab);
    cdp.call(tab, "Page.enable", json!({})).await?;
    let tree = cdp.call(tab, "Page.getFrameTree", json!({})).await?;
    let frame = tree.pointer("/frameTree/frame/id").and_then(Value::as_str).ok_or("no frame")?;
    cdp.call(tab, "Page.setDocumentContent", json!({ "frameId": frame, "html": page })).await?;
    // Wait for fonts and pictures, as a drawing does; the size it answers
    // with is not wanted.
    cdp.call(
        tab,
        "Runtime.evaluate",
        json!({ "expression": MEASURE, "awaitPromise": true, "returnByValue": true }),
    )
    .await?;
    let inches = |mm: f64| (mm.max(0.0) / MM_PER_INCH * 1000.0).round() / 1000.0;
    let (width, height) = sheet.paper_mm;
    let margin = inches(sheet.margin_mm);
    // A long document or a deck of many slides takes a browser more than
    // the usual half minute to lay out and print.
    let result = cdp
        .call_within(
            tab,
            "Page.printToPDF",
            json!({
                "printBackground": true,
                "preferCSSPageSize": true,
                "paperWidth": inches(width),
                "paperHeight": inches(height),
                "marginTop": margin,
                "marginBottom": margin,
                "marginLeft": margin,
                "marginRight": margin,
                "displayHeaderFooter": sheet.page_numbers,
                "headerTemplate": "<span></span>",
                "footerTemplate": FOOTER,
                "generateDocumentOutline": true,
                "transferMode": "ReturnAsBase64",
            }),
            PRINT_TIMEOUT,
        )
        .await?;
    let data = result.get("data").and_then(Value::as_str).ok_or("no PDF came back")?;
    if data.len() / 4 * 3 > MAX_PRINTED_BYTES {
        return Err("the printed PDF came out too large".into());
    }
    let pdf = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())?;
    if !pdf.starts_with(b"%PDF") {
        return Err("what came back was not a PDF".into());
    }
    Ok(pdf)
}

async fn start() -> CommandResult<Warm> {
    let unavailable = |why: String| CommandError::new(codes::UNSUPPORTED, why);
    let executable = launch::executable()
        .ok_or_else(|| unavailable("no Chrome or Chromium was found on this computer".into()))?;
    let door = closed_door().map_err(unavailable)?;
    let launched = tokio::task::spawn_blocking(move || launch::launch(&executable, door))
        .await
        .map_err(|e| unavailable(e.to_string()))?
        .map_err(unavailable)?;
    let cdp = Cdp::over(launched.reader, launched.writer);
    let warm =
        Warm { cdp, child: launched.child, profile: launched.profile, last_used: Instant::now() };
    // The browser takes a moment to be ready to answer at all.
    let mut ready = Err(String::new());
    for _ in 0..50 {
        ready = warm.cdp.call(None, "Browser.getVersion", json!({})).await;
        if ready.is_ok() || warm.cdp.is_closed() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if let Err(e) = ready {
        warm.end();
        return Err(unavailable(format!("the browser did not start: {e}")));
    }
    Ok(warm)
}

/// End the warm browser once nobody has drawn with it for [`IDLE_CLOSE`].
/// One watcher, on the browser module's own runtime, for as long as there
/// is a browser to watch.
fn reap_when_idle() {
    static WATCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if WATCHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    crate::browser::background().spawn(async {
        loop {
            tokio::time::sleep(IDLE_CLOSE / 4).await;
            // Not while one is drawing: that is the opposite of idle.
            let Ok(mut warm) = WARM.try_lock() else { continue };
            match warm.as_ref() {
                Some(w) if w.last_used.elapsed() < IDLE_CLOSE && !w.cdp.is_closed() => {}
                Some(_) => {
                    if let Some(gone) = warm.take() {
                        gone.end();
                    }
                    WATCHING.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                None => {
                    WATCHING.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
            }
        }
    });
}

/// Draw one page in a tab of its own, and close the tab whatever happened.
async fn draw(
    cdp: &Cdp,
    page: &str,
    width: u32,
    height: Option<u32>,
    scripts: Scripts,
) -> Result<Drawn, String> {
    let target = cdp.call(None, "Target.createTarget", json!({ "url": "about:blank" })).await?;
    let target_id = target.get("targetId").and_then(Value::as_str).ok_or("no tab")?.to_string();
    let drawn = async {
        let attached = cdp
            .call(None, "Target.attachToTarget", json!({ "targetId": target_id, "flatten": true }))
            .await?;
        let tab = attached.get("sessionId").and_then(Value::as_str).ok_or("no tab")?;
        draw_in(cdp, tab, page, width, height, scripts).await
    }
    .await;
    let _ = cdp.call(None, "Target.closeTarget", json!({ "targetId": target_id })).await;
    drawn
}

async fn draw_in(
    cdp: &Cdp,
    tab: &str,
    page: &str,
    width: u32,
    height: Option<u32>,
    scripts: Scripts,
) -> Result<Drawn, String> {
    let tab = Some(tab);
    let viewport = |w: u32, h: u32, scale: u32| json!({ "width": w, "height": h, "deviceScaleFactor": scale, "mobile": false });
    cdp.call(tab, "Page.enable", json!({})).await?;
    cdp.call(
        tab,
        "Emulation.setDeviceMetricsOverride",
        viewport(width, height.unwrap_or(FIRST_HEIGHT), SHARP),
    )
    .await?;
    let tree = cdp.call(tab, "Page.getFrameTree", json!({})).await?;
    let frame = tree.pointer("/frameTree/frame/id").and_then(Value::as_str).ok_or("no frame")?;
    cdp.call(tab, "Page.setDocumentContent", json!({ "frameId": frame, "html": page })).await?;
    if scripts == Scripts::On {
        cdp.call(
            tab,
            "Runtime.evaluate",
            json!({ "expression": SETTLE, "awaitPromise": true, "returnByValue": true }),
        )
        .await?;
    }
    let measured = cdp
        .call(
            tab,
            "Runtime.evaluate",
            json!({ "expression": MEASURE, "awaitPromise": true, "returnByValue": true }),
        )
        .await?;
    let size = measured.pointer("/result/value").and_then(Value::as_array);
    let dimension = |i: usize| {
        size.and_then(|s| s.get(i))
            .and_then(Value::as_u64)
            .map(|n| n.min(u64::from(u32::MAX)) as u32)
    };
    let (Some(content_w), Some(content_h)) = (dimension(0), dimension(1)) else {
        return Err("the page could not be measured".into());
    };

    let (w, h, scale) = fit(width, height.unwrap_or(content_h).max(1));
    cdp.call(tab, "Emulation.setDeviceMetricsOverride", viewport(w, h, scale)).await?;
    let shot = cdp
        .call(
            tab,
            "Page.captureScreenshot",
            json!({ "format": "png", "fromSurface": true, "captureBeyondViewport": false }),
        )
        .await?;
    let data = shot.get("data").and_then(Value::as_str).ok_or("no picture")?;
    let png = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())?;
    Ok(Drawn {
        png,
        width: w * scale,
        height: h * scale,
        scale,
        content_width: content_w,
        content_height: content_h,
    })
}

/// A proxy address that goes nowhere: a listener on this machine's loopback
/// that closes every connection the moment it is made. Bound once, kept for
/// the life of the process. See the module doc.
fn closed_door() -> Result<SocketAddr, String> {
    static DOOR: OnceLock<Result<SocketAddr, String>> = OnceLock::new();
    DOOR.get_or_init(|| {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        std::thread::Builder::new()
            .name("illustrate-door".into())
            .spawn(move || {
                for connection in listener.incoming() {
                    drop(connection);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(address)
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_closes_every_connection() {
        use std::io::Read;
        let door = closed_door().unwrap();
        let mut stream = std::net::TcpStream::connect(door).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut buf = [0u8; 16];
        // Closed from the far side: end of stream, or a reset.
        assert!(matches!(stream.read(&mut buf), Ok(0) | Err(_)));
    }

    /// A real page in a real browser, when this computer has one: drawn, at
    /// twice the size, the colour it was painted, and with a picture from the
    /// web left undrawn.
    #[tokio::test]
    async fn a_page_comes_out_as_written_and_reaches_nothing() {
        if !super::super::available() {
            eprintln!("no Chrome or Chromium here; skipping");
            return;
        }
        let page = "<style>body{margin:0;background:#00ff00}</style>\
                    <div style=\"height:150px\"></div>\
                    <img src=\"https://example.com/never.png\" width=\"10\" height=\"10\">";
        let out = super::super::draw(page, 300, None).await.unwrap();
        let img = image::load_from_memory(&out.png).unwrap().to_rgba8();
        assert_eq!((out.width, out.height), (img.width(), img.height()));
        assert_eq!(img.width(), 600);
        assert!(img.height() >= 300, "{}", img.height());
        assert_eq!(img.get_pixel(10, 10).0, [0, 255, 0, 255]);
    }

    /// An interactive page's script runs before it is drawn, and a fetch it
    /// tries reaches nothing.
    #[tokio::test]
    async fn a_page_with_a_script_is_drawn_after_it_has_run() {
        if !super::super::available() {
            eprintln!("no Chrome or Chromium here; skipping");
            return;
        }
        let page = "<style>body{margin:0}div{height:100px}</style><div id=\"d\"></div>\
                    <script>document.getElementById('d').style.background='#00ff00';</script>";
        let out = super::super::draw_page(page, 200, Some(100)).await.unwrap();
        let img = image::load_from_memory(&out.png).unwrap().to_rgba8();
        assert_eq!(img.get_pixel(10, 10).0, [0, 255, 0, 255]);
        // The same page drawn as a still has no script run.
        let still = super::super::draw(page, 200, Some(100)).await.unwrap();
        let img = image::load_from_memory(&still.png).unwrap().to_rgba8();
        assert_ne!(img.get_pixel(10, 10).0, [0, 255, 0, 255]);
    }

    /// A lazy picture far below the first screen is loaded, not waited on
    /// until the protocol gives up.
    #[tokio::test]
    async fn a_lazy_picture_below_the_fold_does_not_stall_the_drawing() {
        if !super::super::available() {
            eprintln!("no Chrome or Chromium here; skipping");
            return;
        }
        let dot = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let page = format!(
            "<div style=\"height:1500px\"></div>\
             <img loading=\"lazy\" src=\"data:image/png;base64,{dot}\" width=\"40\" height=\"40\">"
        );
        let started = std::time::Instant::now();
        let out = super::super::draw(&page, 300, None).await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
        assert!(out.height >= 1500, "{}", out.height);
    }

    /// Everything a page could use to reach out -- a picture, a stylesheet,
    /// a font, a frame, a script, a redirect -- aimed at a server on this
    /// machine, which must hear nothing.
    #[tokio::test]
    async fn a_page_cannot_reach_a_server_on_this_computer() {
        if !super::super::available() {
            eprintln!("no Chrome or Chromium here; skipping");
            return;
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let page = format!(
            "<link rel=\"stylesheet\" href=\"{at}/s.css\">\
             <style>@font-face{{font-family:x;src:url({at}/f.woff2)}}\
             body{{font-family:x;background:url({at}/bg.png)}}</style>\
             <img src=\"{at}/i.png\"><iframe src=\"{at}/frame\"></iframe>\
             <script src=\"{at}/s.js\"></script>\
             <meta http-equiv=\"refresh\" content=\"0;url={at}/away\">\
             <meta http-equiv=\"&#114;efresh\" content=\"0;url={at}/sly\">\
             <p>hello</p>"
        );
        super::super::draw(&page, 400, Some(300)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
            "the page reached the server"
        );
    }
}
