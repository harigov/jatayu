//! Drawing an HTML page as a picture, and printing one as a PDF.
//!
//! What draws and prints differs by host -- a headless Chrome on a computer
//! ([`chromium`]), the phone's own web view on a phone (`PhoneRenderer` in
//! the app) -- and is a [`PageRenderer`] the host hands in once
//! ([`set_renderer`]); a host that hands in none gets [`default_renderer`].
//! What is the same everywhere is here, done once for every renderer:
//!
//! - the page is the model's writing, so it can reach nothing: its
//!   `http-equiv` refreshes are taken out ([`without_refresh`]) and it is put
//!   under the content policy ([`document`]) before a renderer sees it. An
//!   interactive page also loses the elements that reach past it
//!   ([`without_outside`]). A
//!   renderer adds its own locks -- no scripts, no network -- on top. The one
//!   page whose scripts run is an interactive infographic's still picture
//!   ([`draw_page`], [`Scripts::On`]), under a policy that still forbids
//!   every fetch, frame, worker and form ([`SCRIPT_POLICY`]);
//! - a page's own `@page` rule decides its paper and margin ([`sheet_for`]);
//! - what comes back is checked: a PDF that is a PDF and not too big, a
//!   picture with notes about what was cut off;
//! - pages are numbered here ([`number_pages`]) when the renderer cannot.
//!
//! See `docs/plans/phone-own-vault.md`.

pub mod chromium;

use jatayu_service_docs::PdfPrinter;
pub use jatayu_service_docs::Print;
use std::sync::{Arc, RwLock};

use futures::future::BoxFuture;

use crate::error::{CommandError, CommandResult, codes};
use crate::illustrate::{MAX_PIXELS, MAX_SIDE, Rendered};

/// How many device pixels to a CSS pixel, when the page is small enough to
/// draw that sharply. Text drawn at one to one looks soft on any screen made
/// this decade.
pub const SHARP: u32 = 2;

/// What a still page may load: only what is written into it.
pub(crate) const POLICY: &str = "default-src 'none'; style-src 'unsafe-inline' data:; img-src data:; \
                      font-src data:; media-src data:; script-src 'none'; frame-src 'none'; \
                      form-action 'none'; base-uri 'none'";

/// What an interactive page may do: run the scripts written into it, and
/// nothing that reaches out (`connect-src`, frames, workers and forms are
/// shut). The same policy the app serves such a page under, so what is drawn
/// here is what is shown there.
pub(crate) const SCRIPT_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; \
                      style-src 'unsafe-inline' data:; img-src data: blob:; font-src data:; \
                      media-src data: blob:; connect-src 'none'; frame-src 'none'; \
                      worker-src 'none'; form-action 'none'; base-uri 'none'";

/// Whether a page's own scripts run while it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scripts {
    /// A drawing: nothing runs, under [`POLICY`].
    #[default]
    Off,
    /// An interactive page: its inline scripts run, under [`SCRIPT_POLICY`],
    /// and are given a moment to settle (a chart that draws itself or counts
    /// up) before it is measured and captured.
    On,
}

impl Scripts {
    /// The policy a page drawn this way is put under.
    pub fn policy(self) -> &'static str {
        match self {
            Scripts::Off => POLICY,
            Scripts::On => SCRIPT_POLICY,
        }
    }
}

/// The most a printed PDF may be, as the renderer hands it over.
pub(crate) const MAX_PRINTED_BYTES: usize = 48 * 1024 * 1024;

pub(crate) const MM_PER_INCH: f64 = 25.4;

/// A page drawn by a renderer, before the shared checks.
#[derive(Debug, Clone)]
pub struct Drawn {
    pub png: Vec<u8>,
    /// The picture's size in pixels.
    pub width: u32,
    pub height: u32,
    /// Device pixels to a CSS pixel in this picture: [`SHARP`], or 1 when the
    /// page was too big for that (see [`fit`]).
    pub scale: u32,
    /// How big the page's content came out, in CSS pixels, at the width it
    /// was laid out at.
    pub content_width: u32,
    pub content_height: u32,
}

/// The paper a page is printed on, settled: its own `@page` rule where it
/// has one, [`Print`] where it does not. See [`sheet_for`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet {
    pub paper_mm: (f64, f64),
    pub margin_mm: f64,
    /// "3 / 12" at the foot of each page. A renderer that cannot
    /// ([`PageRenderer::numbers_pages`]) leaves it to [`number_pages`].
    pub page_numbers: bool,
}

/// What draws and prints pages on this host. See the module doc.
///
/// `page` is always a whole document the shared code made ([`document`]):
/// the policy first, the model's markup after it. An implementation must
/// add its own locks: no script of the page's runs unless [`Scripts::On`]
/// says so, and nothing is fetched from anywhere -- `data:` addresses inside
/// the page are all it can load.
pub trait PageRenderer: Send + Sync + 'static {
    /// For logs: "chromium", "webkit", "android-webview", "none".
    fn name(&self) -> &'static str;

    /// Whether pages can be drawn and printed here at all.
    fn available(&self) -> bool;

    /// Whether [`print`](Self::print) numbers the pages itself when
    /// [`Sheet::page_numbers`] asks.
    fn numbers_pages(&self) -> bool;

    /// Draw `page` laid out `width` CSS pixels wide, `height` tall or as tall
    /// as its content, fitted by [`fit`]. With [`Scripts::On`], the page's
    /// own scripts run and are given a moment to settle first.
    fn draw(
        &self,
        page: String,
        width: u32,
        height: Option<u32>,
        scripts: Scripts,
    ) -> BoxFuture<'static, CommandResult<Drawn>>;

    /// Print `page` on `sheet` as a PDF.
    fn print(&self, page: String, sheet: Sheet) -> BoxFuture<'static, CommandResult<Vec<u8>>>;
}

/// A host with nothing to draw with.
pub struct NoRenderer;

impl PageRenderer for NoRenderer {
    fn name(&self) -> &'static str {
        "none"
    }

    fn available(&self) -> bool {
        false
    }

    fn numbers_pages(&self) -> bool {
        false
    }

    fn draw(
        &self,
        _page: String,
        _width: u32,
        _height: Option<u32>,
        _scripts: Scripts,
    ) -> BoxFuture<'static, CommandResult<Drawn>> {
        Box::pin(async { Err(unavailable()) })
    }

    fn print(&self, _page: String, _sheet: Sheet) -> BoxFuture<'static, CommandResult<Vec<u8>>> {
        Box::pin(async { Err(unavailable()) })
    }
}

fn unavailable() -> CommandError {
    CommandError::new(codes::UNSUPPORTED, "This device has nothing to draw or print pages with.")
}

static RENDERER: RwLock<Option<Arc<dyn PageRenderer>>> = RwLock::new(None);

/// Hand in this host's renderer. Called once by the host, at start.
pub fn set_renderer(renderer: Arc<dyn PageRenderer>) {
    *RENDERER.write().unwrap_or_else(|e| e.into_inner()) = Some(renderer);
}

/// This host's renderer: the one handed in, or [`default_renderer`].
pub fn renderer() -> Arc<dyn PageRenderer> {
    if let Some(chosen) = RENDERER.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return chosen;
    }
    default_renderer()
}

/// A computer's: the headless Chrome already on it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn default_renderer() -> Arc<dyn PageRenderer> {
    Arc::new(chromium::ChromiumRenderer)
}

/// A phone's, until its shell hands in its own: nothing.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn default_renderer() -> Arc<dyn PageRenderer> {
    Arc::new(NoRenderer)
}

/// Whether there is anything to draw HTML with.
pub fn available() -> bool {
    renderer().available()
}

/// Draw `markup` `width` CSS pixels wide, and `height` tall or as tall as it
/// comes out. Nothing in it runs.
pub async fn draw(markup: &str, width: u32, height: Option<u32>) -> CommandResult<Rendered> {
    draw_with(markup, width, height, Scripts::Off).await
}

/// Draw an interactive page the same way, with its inline scripts allowed to
/// run (see [`SCRIPT_POLICY`]) and given a moment to settle first: the still
/// picture of an infographic, for where only a picture can go. The door is
/// as shut as for a drawing, so what runs can reach nothing.
pub async fn draw_page(page: &str, width: u32, height: Option<u32>) -> CommandResult<Rendered> {
    draw_with(page, width, height, Scripts::On).await
}

async fn draw_with(
    markup: &str,
    width: u32,
    height: Option<u32>,
    scripts: Scripts,
) -> CommandResult<Rendered> {
    let markup = without_refresh(markup)?;
    let page = document(&markup, scripts.policy());
    let drawn = renderer().draw(page, width, height, scripts).await?;
    let mut notes = Vec::new();
    if drawn.content_width > width + 1 {
        notes.push(format!(
            "The page’s content is {}px wide, wider than the {width}px it was drawn at; \
             what is past the right edge is cut off.",
            drawn.content_width
        ));
    }
    let drawn_css_height = drawn.height / drawn.scale.max(1);
    if height.is_none() && drawn_css_height < drawn.content_height {
        notes.push(format!(
            "The page came out {}px tall; only the first {drawn_css_height}px were drawn.",
            drawn.content_height
        ));
    }
    if !drawn.png.starts_with(b"\x89PNG") {
        return Err(CommandError::new(codes::INTERNAL, "what came back was not a picture"));
    }
    Ok(Rendered { png: drawn.png, width: drawn.width, height: drawn.height, notes })
}

/// `page`, a whole HTML document, printed as a PDF under the same locks as a
/// drawing: nothing fetched, nothing run. Its `@page` rule, if it has one,
/// decides the size and margins (a slide deck is one page a slide that way);
/// `print` is what a page that has none is printed on.
pub async fn print(page: &str, print: &Print) -> CommandResult<Vec<u8>> {
    let markup = without_refresh(page)?;
    let renderer = renderer();
    let sheet = sheet_for(&markup, print);
    let pdf = renderer.print(document(&markup, POLICY), sheet).await?;
    if pdf.len() > MAX_PRINTED_BYTES {
        return Err(CommandError::new(codes::INTERNAL, "the printed PDF came out too large"));
    }
    if !pdf.starts_with(b"%PDF") {
        return Err(CommandError::new(codes::INTERNAL, "what came back was not a PDF"));
    }
    if sheet.page_numbers && !renderer.numbers_pages() {
        return number_pages(pdf).map_err(|e| {
            CommandError::new(codes::INTERNAL, format!("the pages could not be numbered: {e}"))
        });
    }
    Ok(pdf)
}

/// [`print`], as the document writers are handed it: they are below this
/// crate (`jatayu-service-docs`) and cannot name it.
pub struct HostPrinter;

impl PdfPrinter for HostPrinter {
    fn print<'a>(
        &'a self,
        page: &'a str,
        print: &'a Print,
    ) -> futures::future::BoxFuture<'a, Result<Vec<u8>, String>> {
        Box::pin(async move { crate::host::pages::print(page, print).await.map_err(|e| e.message) })
    }
}

/// The CSS size to draw at and the scale to draw it at: sharp when that
/// fits within [`MAX_SIDE`] and [`MAX_PIXELS`], one to one when only that
/// does, and cut at the bottom when even that does not. A phone's renderer
/// does the same with the limits it is handed.
pub(crate) fn fit(width: u32, height: u32) -> (u32, u32, u32) {
    let fits = |w: u32, h: u32, s: u32| {
        w * s <= MAX_SIDE && h * s <= MAX_SIDE && u64::from(w * s) * u64::from(h * s) <= MAX_PIXELS
    };
    if fits(width, height, SHARP) {
        return (width, height, SHARP);
    }
    let by_area = (MAX_PIXELS / u64::from(width.max(1))).min(u64::from(MAX_SIDE)) as u32;
    (width, height.min(by_area).max(1), 1)
}

/// `markup` as a whole page, under `policy`. A whole document the model
/// wrote itself is fine inside this one: a second `<html>` or `<body>` only
/// adds its attributes to the first, and its `<style>`s apply wherever they
/// are.
pub(crate) fn document(markup: &str, policy: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{policy}\">\
         </head><body>{markup}</body></html>"
    )
}

/// `markup` with `http-equiv` taken off every `<meta>`, read by an HTML
/// parser as the browser reads it -- so `&#114;efresh`, odd case and odd
/// quoting are all found. A refresh is the one way a page with no scripts
/// can leave itself: no policy stops it, and a page that has gone somewhere
/// else -- even nowhere, through the closed door -- cannot be drawn. Every
/// other `http-equiv` the model could write would only narrow the policy
/// that comes before its markup, so losing them loses nothing.
pub(crate) fn without_refresh(markup: &str) -> CommandResult<String> {
    use lol_html::{RewriteStrSettings, element, rewrite_str};
    let settings =
        RewriteStrSettings::new().append_element_content_handler(element!("meta", |el| {
            el.remove_attribute("http-equiv");
            Ok(())
        }));
    rewrite_str(markup, settings)
        .map_err(|e| CommandError::new(codes::INVALID, format!("that page could not be read: {e}")))
}

/// `markup` without the elements that reach past the page written there,
/// read by an HTML parser as [`without_refresh`] reads it. A `<link>` can open
/// a connection no content policy covers, a `<base>` moves where addresses
/// point, and a frame or a plugin brings a document of its own. What an
/// interactive page is put through when it is made and each time it is served,
/// so a page kept in Files is held to it too. Its scripts stay as written.
pub fn without_outside(markup: &str) -> CommandResult<String> {
    use lol_html::{RewriteStrSettings, element, rewrite_str};
    let settings = RewriteStrSettings::new()
        // Gone with what is inside them, which a browser would not show.
        .append_element_content_handler(element!("link, base, embed, iframe", |el| {
            el.remove();
            Ok(())
        }))
        // The start tag alone: what an `<object>` holds is what shows when it
        // does not load, and a `<frame>` has no end tag to stop at. An end tag
        // with no start means nothing to a browser.
        .append_element_content_handler(element!("object, frame", |el| {
            el.start_tag().remove();
            Ok(())
        }));
    rewrite_str(markup, settings)
        .map_err(|e| CommandError::new(codes::INVALID, format!("that page could not be read: {e}")))
}

/// The paper `markup` is printed on: the size and margin its first `@page`
/// rule names, each where it names one, and `print`'s otherwise.
///
/// Understood: `size` as a name (`A3`, `A4`, `A5`, `B5`, `letter`, `legal`,
/// `ledger`) optionally with `portrait` or `landscape`, as `landscape` or
/// `portrait` alone (the default paper turned), or as one or two lengths;
/// `margin` as one length (the first of several is taken). Lengths in `mm`,
/// `cm`, `in`, `px` (1/96 in) and `pt` (1/72 in). Anything else is ignored.
pub(crate) fn sheet_for(markup: &str, print: &Print) -> Sheet {
    let mut sheet = Sheet {
        paper_mm: print.paper_mm,
        margin_mm: print.margin_mm,
        page_numbers: print.page_numbers,
    };
    let Some(rule) = page_rule(markup) else { return sheet };
    if let Some(size) = declaration(&rule, "size")
        && let Some(paper) = paper(&size, print.paper_mm)
    {
        sheet.paper_mm = paper;
    }
    if let Some(margin) = declaration(&rule, "margin")
        && let Some(first) = margin.split_whitespace().next()
        && let Some(mm) = length_mm(first)
    {
        sheet.margin_mm = mm;
    }
    sheet
}

/// The body of the first `@page` rule, lowercased.
fn page_rule(markup: &str) -> Option<String> {
    let lower = markup.to_ascii_lowercase();
    let at = lower.find("@page")?;
    let rest = &lower[at + "@page".len()..];
    let open = rest.find('{')?;
    let close = rest[open..].find('}')?;
    Some(rest[open + 1..open + close].to_string())
}

/// The value of `property` in a rule's body, if it is there.
fn declaration(rule: &str, property: &str) -> Option<String> {
    rule.split(';').find_map(|part| {
        let (name, value) = part.split_once(':')?;
        (name.trim() == property).then(|| value.trim().to_string())
    })
}

/// A `size` value as millimetres, turned from `default` for a bare
/// orientation.
fn paper(size: &str, default: (f64, f64)) -> Option<(f64, f64)> {
    let words: Vec<&str> = size.split_whitespace().collect();
    let orient = |(w, h): (f64, f64), word: Option<&&str>| match word.copied() {
        Some("landscape") => (w.max(h), w.min(h)),
        Some("portrait") => (w.min(h), w.max(h)),
        _ => (w, h),
    };
    match words.as_slice() {
        [] => None,
        [one] if *one == "landscape" || *one == "portrait" => Some(orient(default, Some(one))),
        [first, rest @ ..] => {
            if let Some(named) = named_paper(first) {
                return Some(orient(named, rest.first()));
            }
            let width = length_mm(first)?;
            let height = match rest.first() {
                Some(second) => length_mm(second)?,
                None => width,
            };
            Some((width, height))
        }
    }
}

fn named_paper(name: &str) -> Option<(f64, f64)> {
    Some(match name {
        "a3" => (297.0, 420.0),
        "a4" => (210.0, 297.0),
        "a5" => (148.0, 210.0),
        "b5" => (176.0, 250.0),
        "letter" => (215.9, 279.4),
        "legal" => (215.9, 355.6),
        "ledger" => (279.4, 431.8),
        _ => return None,
    })
}

/// A CSS length as millimetres. Zero may go without a unit.
fn length_mm(value: &str) -> Option<f64> {
    let value = value.trim();
    let split =
        value.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number: f64 = number.parse().ok()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let mm = match unit {
        "mm" => number,
        "cm" => number * 10.0,
        "in" => number * MM_PER_INCH,
        "px" => number * MM_PER_INCH / 96.0,
        "pt" => number * MM_PER_INCH / 72.0,
        "" if number == 0.0 => 0.0,
        _ => return None,
    };
    Some(mm)
}

/// `pdf` with "3 / 12" written small and grey, centred at the foot of every
/// page, for a renderer that cannot number pages itself
/// ([`PageRenderer::numbers_pages`]).
///
/// Written with `lopdf` into each page's content: a Helvetica (one of the
/// fourteen standard fonts, so nothing is embedded) at 8 points, grey 0.4,
/// centred on the page's `MediaBox` width, 18 points above its bottom edge.
/// The page's existing content is left as it is; the number is a stream
/// appended after it, wrapped in `q`/`Q` so nothing it sets leaks (and a `q`
/// stream goes in front of the page's own content, so a page that leaves its
/// graphics state unbalanced cannot move the number).
pub(crate) fn number_pages(pdf: Vec<u8>) -> Result<Vec<u8>, String> {
    // `lopdf` is not trusted not to panic on what a renderer made.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| stamp_numbers(&pdf)))
        .unwrap_or_else(|_| Err("the PDF could not be read".to_string()))
}

/// The name the number's font goes under in a page's resources, which
/// nothing a renderer writes would use.
const NUMBER_FONT: &str = "JatayuPageNo";

/// How wide `text` is in Helvetica at `size` points: the digits are 0.556
/// em, the space and the slash 0.278 em, and anything else is taken as 0.5.
fn number_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| match c {
            '0'..='9' => 0.556,
            ' ' | '/' => 0.278,
            _ => 0.5,
        })
        .sum::<f32>()
        * size
}

/// A page's `MediaBox` as `[left, bottom, right, top]`, from the page or the
/// nearest `Pages` node above it that has one; Letter when none does.
fn media_box(doc: &lopdf::Document, page: lopdf::ObjectId) -> [f32; 4] {
    let read = |object: &lopdf::Object| -> Option<[f32; 4]> {
        let (_, object) = doc.dereference(object).ok()?;
        let array = object.as_array().ok()?;
        if array.len() != 4 {
            return None;
        }
        let mut b = [0.0f32; 4];
        for (slot, item) in b.iter_mut().zip(array) {
            let (_, item) = doc.dereference(item).ok()?;
            *slot = item.as_float().ok()?;
        }
        Some([b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])])
    };
    let mut at = page;
    // Bounded, so a loop of `Parent`s in a damaged file ends.
    for _ in 0..32 {
        let Ok(dict) = doc.get_dictionary(at) else { break };
        if let Some(found) = dict.get(b"MediaBox").ok().and_then(read) {
            return found;
        }
        match dict.get(b"Parent").and_then(lopdf::Object::as_reference) {
            Ok(parent) => at = parent,
            Err(_) => break,
        }
    }
    [0.0, 0.0, 612.0, 792.0]
}

/// The resources a page draws with as a dictionary of its own: its own
/// `Resources`, inline or by reference, or the nearest ones it inherits.
fn page_resources(doc: &lopdf::Document, page: lopdf::ObjectId) -> lopdf::Dictionary {
    let mut at = page;
    for _ in 0..32 {
        let Ok(dict) = doc.get_dictionary(at) else { break };
        if let Ok(found) = dict.get(b"Resources")
            && let Ok((_, found)) = doc.dereference(found)
            && let Ok(resources) = found.as_dict()
        {
            return resources.clone();
        }
        match dict.get(b"Parent").and_then(lopdf::Object::as_reference) {
            Ok(parent) => at = parent,
            Err(_) => break,
        }
    }
    lopdf::Dictionary::new()
}

fn stamp_numbers(pdf: &[u8]) -> Result<Vec<u8>, String> {
    use lopdf::{Dictionary, Document, Object, Stream};
    const SIZE: f32 = 8.0;
    const ABOVE_BOTTOM: f32 = 18.0;

    let mut doc = Document::load_mem(pdf).map_err(|e| format!("not a PDF: {e}"))?;
    let pages: Vec<lopdf::ObjectId> = doc.get_pages().into_values().collect();
    if pages.is_empty() {
        return Err("the PDF has no pages".to_string());
    }
    let total = pages.len();

    let mut font = Dictionary::new();
    font.set("Type", "Font");
    font.set("Subtype", "Type1");
    font.set("BaseFont", "Helvetica");
    font.set("Encoding", "WinAnsiEncoding");
    let font_id = doc.add_object(font);
    // Opens a saved state ahead of the page's own content, so whatever it
    // leaves unbalanced cannot move or tint the number.
    let open_id = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));

    for (index, page) in pages.into_iter().enumerate() {
        let text = format!("{} / {total}", index + 1);
        let [left, bottom, right, _] = media_box(&doc, page);
        let x = left + ((right - left) - number_width(&text, SIZE)) / 2.0;
        let y = bottom + ABOVE_BOTTOM;
        let stamp = format!(
            "Q\nq\n0.4 g\nBT\n/{NUMBER_FONT} {SIZE} Tf\n{x:.2} {y:.2} Td\n({text}) Tj\nET\nQ\n"
        );
        let stamp_id = doc.add_object(Stream::new(Dictionary::new(), stamp.into_bytes()));

        let mut resources = page_resources(&doc, page);
        let mut fonts = match resources.get(b"Font") {
            Ok(Object::Dictionary(inline)) => inline.clone(),
            Ok(Object::Reference(id)) => {
                doc.get_dictionary(*id).cloned().unwrap_or_else(|_| Dictionary::new())
            }
            _ => Dictionary::new(),
        };
        fonts.set(NUMBER_FONT, Object::Reference(font_id));
        resources.set("Font", Object::Dictionary(fonts));

        // The page's content as a list, whether it was one stream, a
        // reference to a list, or a list.
        let mut contents = vec![Object::Reference(open_id)];
        let own = doc.get_dictionary(page).map_err(|e| format!("a page could not be read: {e}"))?;
        match own.get(b"Contents") {
            Ok(Object::Array(list)) => contents.extend(list.iter().cloned()),
            Ok(Object::Reference(id)) => match doc.get_object(*id) {
                Ok(Object::Array(list)) => contents.extend(list.iter().cloned()),
                _ => contents.push(Object::Reference(*id)),
            },
            _ => {}
        }
        contents.push(Object::Reference(stamp_id));

        let own = doc
            .get_dictionary_mut(page)
            .map_err(|e| format!("a page could not be written: {e}"))?;
        own.set("Resources", Object::Dictionary(resources));
        own.set("Contents", Object::Array(contents));
    }

    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| format!("the PDF could not be written: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: Print = Print { paper_mm: (210.0, 297.0), margin_mm: 20.0, page_numbers: true };

    #[test]
    fn a_page_is_drawn_sharp_until_that_would_be_too_big() {
        assert_eq!(fit(800, 600), (800, 600, 2));
        assert_eq!(fit(800, 2048), (800, 2048, 2));
        // Past the side at two to one: drawn one to one instead.
        assert_eq!(fit(800, 3000), (800, 3000, 1));
        // Past even that: cut at the bottom.
        assert_eq!(fit(800, 9000), (800, MAX_SIDE, 1));
    }

    #[test]
    fn the_policy_comes_before_anything_the_model_wrote() {
        let page = document("<img src=\"https://example.com/x.png\">", POLICY);
        let policy = page.find("Content-Security-Policy").unwrap();
        let theirs = page.find("<img").unwrap();
        assert!(policy < theirs);
        assert!(POLICY.contains("script-src 'none'"));
        assert!(POLICY.contains("img-src data:"));
    }

    #[test]
    fn an_interactive_page_may_run_its_own_scripts_and_nothing_more() {
        let page = document("<script>1</script>", SCRIPT_POLICY);
        assert!(page.find(SCRIPT_POLICY).unwrap() < page.find("<script>").unwrap());
        assert_eq!(Scripts::On.policy(), SCRIPT_POLICY);
        assert_eq!(Scripts::default().policy(), POLICY);
        assert!(SCRIPT_POLICY.contains("script-src 'unsafe-inline'"));
        for shut in
            ["connect-src 'none'", "frame-src 'none'", "worker-src 'none'", "form-action 'none'"]
        {
            assert!(SCRIPT_POLICY.contains(shut), "{shut}");
        }
        assert!(!SCRIPT_POLICY.contains("http"));
    }

    #[test]
    fn a_page_cannot_send_itself_elsewhere() {
        for written in [
            "<META HTTP-EQUIV = 'Refresh' content=\"0;url=x\"><p>",
            "<meta http-equiv=refresh content=0>",
            // A character reference is the same word to the browser.
            "<meta http-equiv=\"&#114;efresh\" content=\"0;url=x\">",
            "<meta http-equiv=\"&#x72;efresh\" content=\"0\">",
        ] {
            let out = without_refresh(written).unwrap();
            assert!(!out.to_ascii_lowercase().contains("http-equiv"), "{out}");
        }
        assert_eq!(
            without_refresh("<p>plain http-equiv words</p>").unwrap(),
            "<p>plain http-equiv words</p>"
        );
    }

    #[test]
    fn a_page_is_kept_to_what_is_written_in_it() {
        let written = "<link rel=preconnect href=//x.example><LINK REL=stylesheet href=a.css>\
                       <base href=\"https://x.example/\"><iframe srcdoc=\"<p>in</p>\">in</iframe>\
                       <object data=a.swf><p>instead</p></object><embed src=a.swf>\
                       <frame src=a.html><p>after</p>\
                       <script>var s = '<link rel=preconnect>';</script>";
        assert_eq!(
            without_outside(written).unwrap(),
            "<p>instead</p></object><p>after</p><script>var s = '<link rel=preconnect>';</script>"
        );
        let ordinary = "<style>p{margin:0}</style><svg viewBox=\"0 0 1 1\"><path d=\"M0 0\"/></svg>\
                        <img src=\"data:image/png;base64,AA==\"><p>Sales</p>";
        assert_eq!(without_outside(ordinary).unwrap(), ordinary);
    }

    #[test]
    fn a_page_with_no_rule_is_printed_as_asked() {
        let sheet = sheet_for("<p>hello</p>", &A4);
        assert_eq!(sheet, Sheet { paper_mm: (210.0, 297.0), margin_mm: 20.0, page_numbers: true });
    }

    #[test]
    fn a_deck_names_its_own_paper_and_no_margin() {
        let deck = "<style>@page { size: 13.333in 7.5in; margin: 0 }</style>";
        let sheet = sheet_for(deck, &A4);
        assert!((sheet.paper_mm.0 - 338.66).abs() < 0.01, "{sheet:?}");
        assert!((sheet.paper_mm.1 - 190.5).abs() < 0.01, "{sheet:?}");
        assert_eq!(sheet.margin_mm, 0.0);
    }

    #[test]
    fn named_papers_turn() {
        let sheet = sheet_for("<style>@PAGE{size:Letter landscape;margin:1cm 2cm}</style>", &A4);
        assert_eq!(sheet.paper_mm, (279.4, 215.9));
        assert_eq!(sheet.margin_mm, 10.0);
        let turned = sheet_for("<style>@page { size: landscape }</style>", &A4);
        assert_eq!(turned.paper_mm, (297.0, 210.0));
    }

    #[test]
    fn what_is_not_understood_is_left_alone() {
        let sheet = sheet_for("<style>@page { size: auto; margin: auto }</style>", &A4);
        assert_eq!(sheet.paper_mm, A4.paper_mm);
        assert_eq!(sheet.margin_mm, A4.margin_mm);
        assert_eq!(length_mm("12furlongs"), None);
        assert_eq!(length_mm("-3mm"), None);
        assert_eq!(length_mm("72pt").map(|m| (m * 100.0).round()), Some(2540.0));
    }

    /// A PDF of `count` pages made with `lopdf`: the first page has a stream
    /// of its own and a `Resources` of its own, the rest inherit both the
    /// `MediaBox` and the (empty) resources from the `Pages` node.
    fn pdf_of(count: usize) -> Vec<u8> {
        use lopdf::{Dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for n in 0..count {
            let mut page = Dictionary::new();
            page.set("Type", "Page");
            page.set("Parent", pages_id);
            if n == 0 {
                let body =
                    doc.add_object(Stream::new(Dictionary::new(), b"0 0 m 10 10 l S".to_vec()));
                page.set("Contents", body);
                let mut res = Dictionary::new();
                res.set("ProcSet", vec![Object::Name(b"PDF".to_vec())]);
                page.set("Resources", Object::Dictionary(res));
            }
            kids.push(Object::Reference(doc.add_object(page)));
        }
        let mut pages = Dictionary::new();
        pages.set("Type", "Pages");
        pages.set("Kids", kids);
        pages.set("Count", count as i64);
        pages.set("MediaBox", vec![0.into(), 0.into(), 600.into(), 800.into()]);
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let mut catalog = Dictionary::new();
        catalog.set("Type", "Catalog");
        catalog.set("Pages", pages_id);
        let catalog_id = doc.add_object(catalog);
        doc.trailer.set("Root", catalog_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn every_page_is_numbered_at_its_foot() {
        let numbered = number_pages(pdf_of(2)).unwrap();
        let doc = lopdf::Document::load_mem(&numbered).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 2);
        for (n, id) in pages.values().enumerate() {
            let page = doc.get_dictionary(*id).unwrap();
            let contents = page.get(b"Contents").unwrap().as_array().unwrap();
            // `q`, the page's own content if it had any, then the number.
            let last = contents.last().unwrap().as_reference().unwrap();
            let lopdf::Object::Stream(stamp) = doc.get_object(last).unwrap() else {
                panic!("not a stream")
            };
            let text = String::from_utf8_lossy(&stamp.content).into_owned();
            assert!(text.contains(&format!("({} / 2)", n + 1)), "{text}");
            assert!(text.contains("0.4 g") && text.contains("/JatayuPageNo 8 Tf"), "{text}");
            // Centred on the 600-wide box inherited from the Pages node, 18 up.
            assert!(text.contains("18.00 Td"), "{text}");
            let first = contents.first().unwrap().as_reference().unwrap();
            let lopdf::Object::Stream(open) = doc.get_object(first).unwrap() else {
                panic!("not a stream")
            };
            assert_eq!(open.content, b"q\n");
            let fonts = page.get(b"Resources").unwrap().as_dict().unwrap().get(b"Font").unwrap();
            let font =
                fonts.as_dict().unwrap().get(b"JatayuPageNo").unwrap().as_reference().unwrap();
            let font = doc.get_dictionary(font).unwrap();
            assert_eq!(font.get(b"BaseFont").unwrap().as_name().unwrap(), b"Helvetica");
        }
        // The first page keeps its own content between the two.
        let first = *pages.values().next().unwrap();
        let contents =
            doc.get_dictionary(first).unwrap().get(b"Contents").unwrap().as_array().unwrap();
        assert_eq!(contents.len(), 3);
    }

    #[test]
    fn what_is_not_a_pdf_cannot_be_numbered() {
        assert!(number_pages(b"hello".to_vec()).is_err());
        assert!(number_pages(Vec::new()).is_err());
    }
}
