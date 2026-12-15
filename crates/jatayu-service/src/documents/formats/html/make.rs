//! Making web pages: a text document's Markdown as one whole page, a page
//! the model designed made safe to keep, and a page read back to be changed.
//!
//! # One head
//!
//! Every page this module makes opens the same way: `<!doctype html>`, the
//! character set, a viewport, `generator` set to the app's name, and a
//! content policy that lets the page load nothing -- no script, no frame, no
//! form, nothing from the network; styles and fonts and pictures only from
//! inside the page (`data:`). The policy is what a browser enforces if the
//! page is opened later; the sanitizer is what keeps anything the policy
//! would have to stop out of the file in the first place.
//!
//! # Pages the model designs
//!
//! [`sanitize`] reads a page the way a browser would (html5ever, through
//! `dom_query`) and writes it again from an allow-list: only the elements
//! and attributes a document needs, nothing from the page's own head but
//! its title and its styles, and every `url()` in a style that is not a
//! picture or a font inside the page taken out. The page may have been
//! written after reading a stranger's mail, so the list says what is kept,
//! not what is refused: a tag it does not know loses the tag and keeps the
//! words. What is written is read back as the same page, so sanitizing it
//! again changes nothing (the page is read and written until it settles, so
//! a quirk of the parser cannot break that).
//!
//! Pictures are named in the page as `src="files:<id>"` or
//! `src="picture:<n>"` and come out as `data:` pictures from the
//! [`Pictures`] the service made ready; one that is not there, and any
//! picture that is not already `data:`, is not kept.
//!
//! No newline is written between `<body>` and its first word or after the
//! last: a browser reads whitespace there as text, and the page would grow a
//! line each time it was written again.

use std::collections::BTreeSet;

use base64::Engine;
use dom_query::{Document, NodeRef};
use jatayu_core::authoring::{
    GENERATOR, Loaded, Paper, Picture, Pictures, Source, TextBody, TextDoc,
};

use crate::documents::formats::markdown::{self, Align, Block, Inline, Item, List, Style, Table};
use crate::documents::formats::{ParseError, WriteError, decode};

/// The most HTML a model's page may be.
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;

/// How deep the page is followed before the rest is taken as plain words.
const MAX_DEPTH: usize = 120;

/// How many times a page is read and written again to settle.
const SETTLE: usize = 6;

/// The most CSS one `<style>` or `style` attribute may hold.
const MAX_CSS_BYTES: usize = 1024 * 1024;

/// What the page may load: only what is written into it.
const POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:";

/// How the page looks when it was made from Markdown, and when it is
/// printed. The same sheet prints as the PDF.
const STYLE: &str = r#"
:root { color-scheme: light dark; }
body { font: 16px/1.6 system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", sans-serif; margin: 0; padding: 2rem 1rem 4rem; color: #1b1b1f; background: #fff; }
main { max-width: 46rem; margin: 0 auto; }
h1, h2, h3, h4, h5, h6 { line-height: 1.25; margin: 1.6em 0 0.5em; }
h1 { font-size: 2rem; } h2 { font-size: 1.5rem; } h3 { font-size: 1.25rem; }
p, ul, ol, pre, table, blockquote, figure { margin: 0 0 1em; }
a { color: #1d4ed8; }
img { max-width: 100%; height: auto; }
ul, ol { padding-left: 1.6em; }
li.task { list-style: none; margin-left: -1.4em; }
li.task .box { display: inline-block; width: 1.4em; }
table { border-collapse: collapse; max-width: 100%; }
th, td { border: 1px solid #c9ccd3; padding: 0.35em 0.7em; vertical-align: top; }
th { background: #f1f2f5; text-align: left; }
code { font: 0.9em ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; background: #f1f2f5; padding: 0.1em 0.3em; border-radius: 3px; }
pre { background: #f1f2f5; padding: 0.8em 1em; overflow-x: auto; border-radius: 6px; }
pre code { background: none; padding: 0; }
blockquote { border-left: 3px solid #c9ccd3; margin-left: 0; padding-left: 1em; color: #4a4d57; }
hr { border: 0; border-top: 1px solid #c9ccd3; margin: 2em 0; }
.page-break { break-after: page; }
@media (prefers-color-scheme: dark) {
  body { color: #e6e6ea; background: #17171a; }
  a { color: #8ab4ff; }
  th, code, pre { background: #26262b; }
  th, td, blockquote, hr { border-color: #44444c; }
  blockquote { color: #b4b4bc; }
}
@media print {
  body { color: #000; background: #fff; padding: 0; font-size: 11pt; }
  a { color: #000; }
  th, code, pre { background: #fff; border: 1px solid #c9ccd3; }
  pre { white-space: pre-wrap; }
  tr, img, pre, blockquote { break-inside: avoid; }
  h1, h2, h3, h4, h5, h6 { break-after: avoid; }
}
"#;

// ---- making a page from Markdown ------------------------------------------

/// `doc`, whose Markdown is `blocks`, as a whole web page: styled, with its
/// pictures in it, and nothing in it that runs or fetches.
pub fn write(doc: &TextDoc, blocks: &[Block], pictures: &Pictures) -> Result<String, WriteError> {
    let title =
        if doc.title.trim().is_empty() { first_heading(blocks) } else { collapse(&doc.title) };
    let sheet = match doc.paper {
        Paper::A4 => "A4",
        Paper::Letter => "letter",
    };
    let style = format!("{STYLE}@page {{ size: {sheet}; margin: 20mm }}\n");
    let mut page = Page::new(&title, "");
    page.head.push_str(&format!("<style>{style}</style>\n"));
    let mut body = String::from("<main>\n");
    Printer { pictures, out: &mut body }.blocks(blocks);
    body.push_str("</main>\n");
    page.body = body;
    Ok(page.finish())
}

/// The words of the first heading, for a page given no title.
fn first_heading(blocks: &[Block]) -> String {
    blocks
        .iter()
        .find_map(|block| match block {
            Block::Heading { text, .. } => {
                let words = collapse(&markdown::plain_text(text));
                (!words.is_empty()).then_some(words)
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// A page being put together: its head and its body.
struct Page {
    html_attrs: String,
    head: String,
    body_attrs: String,
    body: String,
}

impl Page {
    /// A page with our head: the title, when there is one.
    fn new(title: &str, html_attrs: &str) -> Page {
        let mut head = String::new();
        head.push_str("<meta charset=\"utf-8\">\n");
        head.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
        head.push_str(&format!("<meta name=\"generator\" content=\"{GENERATOR}\">\n"));
        head.push_str(&format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\">\n"
        ));
        if !title.is_empty() {
            head.push_str(&format!("<title>{}</title>\n", esc(title)));
        }
        Page {
            html_attrs: html_attrs.to_owned(),
            head,
            body_attrs: String::new(),
            body: String::new(),
        }
    }

    fn finish(self) -> String {
        format!(
            "<!doctype html>\n<html{}>\n<head>\n{}</head>\n<body{}>{}</body></html>",
            self.html_attrs, self.head, self.body_attrs, self.body
        )
    }
}

struct Printer<'a> {
    pictures: &'a Pictures,
    out: &'a mut String,
}

impl Printer<'_> {
    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Heading { level, text } => {
                let level = (*level).clamp(1, 6);
                self.out.push_str(&format!("<h{level}>"));
                self.inlines(text);
                self.out.push_str(&format!("</h{level}>\n"));
            }
            Block::Paragraph(words) => {
                self.out.push_str("<p>");
                self.inlines(words);
                self.out.push_str("</p>\n");
            }
            Block::List(list) => self.list(list),
            Block::Table(table) => self.table(table),
            Block::Code { lang, text } => {
                let class = lang
                    .split_whitespace()
                    .next()
                    .filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || "+-_#.".contains(c)))
                    .map(|l| format!(" class=\"language-{}\"", esc_attr(l)))
                    .unwrap_or_default();
                // A newline right after `<pre>` is dropped by a browser, so a
                // code that begins with one needs a second.
                let lead = if text.starts_with('\n') { "\n" } else { "" };
                self.out.push_str(&format!("<pre><code{class}>{lead}{}</code></pre>\n", esc(text)));
            }
            Block::Quote(blocks) => {
                self.out.push_str("<blockquote>\n");
                self.blocks(blocks);
                self.out.push_str("</blockquote>\n");
            }
            Block::Rule => self.out.push_str("<hr>\n"),
            Block::PageBreak => self.out.push_str("<div class=\"page-break\"></div>\n"),
        }
    }

    fn list(&mut self, list: &List) {
        match list.start {
            None => self.out.push_str("<ul>\n"),
            Some(1) => self.out.push_str("<ol>\n"),
            Some(n) => self.out.push_str(&format!("<ol start=\"{n}\">\n")),
        }
        for item in &list.items {
            self.item(item);
        }
        self.out.push_str(if list.start.is_some() { "</ol>\n" } else { "</ul>\n" });
    }

    fn item(&mut self, item: &Item) {
        match item.task {
            None => self.out.push_str("<li>"),
            Some(done) => {
                // A glyph, not a form field: a page here has no forms.
                let (class, glyph) =
                    if done { ("task done", "\u{2611}") } else { ("task", "\u{2610}") };
                self.out
                    .push_str(&format!("<li class=\"{class}\"><span class=\"box\">{glyph}</span>"));
            }
        }
        // A first paragraph is the item's own words; anything else keeps
        // its blocks.
        match item.blocks.as_slice() {
            [Block::Paragraph(words), rest @ ..] => {
                self.inlines(words);
                if !rest.is_empty() {
                    self.out.push('\n');
                    self.blocks(rest);
                }
            }
            blocks => {
                self.out.push('\n');
                self.blocks(blocks);
            }
        }
        self.out.push_str("</li>\n");
    }

    fn table(&mut self, table: &Table) {
        let columns = table.align.len().max(table.head.len());
        let cell = |this: &mut Self, tag: &str, column: usize, words: Option<&Vec<Inline>>| {
            let style = match table.align.get(column).copied().unwrap_or_default() {
                Align::None => "",
                Align::Left => " style=\"text-align:left\"",
                Align::Center => " style=\"text-align:center\"",
                Align::Right => " style=\"text-align:right\"",
            };
            this.out.push_str(&format!("<{tag}{style}>"));
            if let Some(words) = words {
                this.inlines(words);
            }
            this.out.push_str(&format!("</{tag}>"));
        };
        self.out.push_str("<table>\n<thead>\n<tr>");
        for column in 0..columns {
            cell(self, "th", column, table.head.get(column));
        }
        self.out.push_str("</tr>\n</thead>\n");
        if !table.rows.is_empty() {
            self.out.push_str("<tbody>\n");
            for row in &table.rows {
                self.out.push_str("<tr>");
                for column in 0..columns {
                    cell(self, "td", column, row.get(column));
                }
                self.out.push_str("</tr>\n");
            }
            self.out.push_str("</tbody>\n");
        }
        self.out.push_str("</table>\n");
    }

    fn inlines(&mut self, words: &[Inline]) {
        for word in words {
            self.inline(word);
        }
    }

    fn inline(&mut self, word: &Inline) {
        match word {
            Inline::Text { text, style } => self.text(text, *style),
            Inline::Link { href, text } => match safe_link(href) {
                Some(href) => {
                    self.out.push_str(&format!("<a href=\"{}\">", esc_attr(&href)));
                    self.inlines(text);
                    self.out.push_str("</a>");
                }
                // A link into Files, or to nowhere a page can go, is just
                // its words.
                None => self.inlines(text),
            },
            Inline::Picture { key, alt } => {
                if let Some(picture) = self.pictures.get(key) {
                    self.out.push_str(&format!(
                        "<img src=\"{}\" alt=\"{}\">",
                        data_uri(picture),
                        esc_attr(alt)
                    ));
                }
            }
            Inline::Break => self.out.push_str("<br>"),
        }
    }

    fn text(&mut self, text: &str, style: Style) {
        let mut open: Vec<&str> = Vec::new();
        for (on, tag) in [(style.bold, "strong"), (style.italic, "em"), (style.strike, "del")] {
            if on {
                open.push(tag);
            }
        }
        if style.code {
            open.push("code");
        }
        for tag in &open {
            self.out.push_str(&format!("<{tag}>"));
        }
        self.out.push_str(&esc(text));
        for tag in open.iter().rev() {
            self.out.push_str(&format!("</{tag}>"));
        }
    }
}

/// `href` if it is somewhere a page may link to: the web, a mail address, or
/// a place in the page itself. A browser ignores tabs and newlines inside
/// an address, so they are taken out before it is judged.
fn safe_link(href: &str) -> Option<String> {
    let flat: String = href.chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect();
    if flat.starts_with('#') && flat.len() > 1 {
        return Some(flat);
    }
    let scheme = flat.split_once(':')?.0.to_ascii_lowercase();
    matches!(scheme.as_str(), "http" | "https" | "mailto").then_some(flat)
}

fn data_uri(picture: &Picture) -> String {
    let mime = if picture.mime == "image/png" { "image/png" } else { "image/jpeg" };
    let data = base64::engine::general_purpose::STANDARD.encode(&picture.bytes);
    format!("data:{mime};base64,{data}")
}

/// Text as it goes between tags.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Text as it goes between quotes in an attribute.
fn esc_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Whitespace as single spaces, the ends trimmed.
fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---- making a designed page safe -------------------------------------------

/// What was taken out of a page, in words for a person, and whether anything
/// at all was (some changes, like an attribute no page here needs, are not
/// worth a sentence).
#[derive(Debug, Default)]
struct Removed {
    named: BTreeSet<&'static str>,
    changed: bool,
}

impl Removed {
    fn say(&mut self, what: &'static str) {
        self.named.insert(what);
        self.changed = true;
    }

    fn quietly(&mut self) {
        self.changed = true;
    }
}

/// What becomes of a picture named by its key.
#[derive(Clone, Copy)]
enum Keys<'a> {
    /// The page is being made: a key becomes its picture, or the `<img>` goes.
    Resolve(&'a Pictures),
    /// The page is only being looked at: keys are left as they are.
    Keep,
}

/// What came of reading one page.
struct Cleaned {
    html: String,
    title: String,
    generator: bool,
    removed: Removed,
}

/// A page of HTML the model designed, made safe to keep and to print: see
/// the module doc. `title` fills an empty `<title>`.
pub fn sanitize(html: &str, title: &str, pictures: &Pictures) -> Result<String, WriteError> {
    if html.len() > MAX_PAGE_BYTES {
        return Err(WriteError("that page is too large to keep.".into()));
    }
    Ok(settle(html, title, Keys::Resolve(pictures)).html)
}

/// Read and write `html` until it stops changing. What was removed is what
/// the first reading found: later ones only see the page already clean.
fn settle(html: &str, title: &str, keys: Keys<'_>) -> Cleaned {
    let mut cleaned = clean(html, title, keys, false);
    let mut settled = false;
    for _ in 0..SETTLE {
        let again = clean(&cleaned.html, title, keys, false);
        if again.html == cleaned.html {
            settled = true;
            break;
        }
        cleaned.html = again.html;
    }
    if !settled {
        // A page that keeps changing is not trusted with any style.
        let mut bare = clean(&cleaned.html, title, keys, true);
        for _ in 0..SETTLE {
            let again = clean(&bare.html, title, keys, true);
            if again.html == bare.html {
                break;
            }
            bare.html = again.html;
        }
        cleaned.html = bare.html;
    }
    cleaned
}

fn clean(html: &str, fallback_title: &str, keys: Keys<'_>, strip_css: bool) -> Cleaned {
    let doc = Document::from(html);
    let mut cleaner = Cleaner { keys, strip_css, removed: Removed::default() };
    let mut head_styles = String::new();
    let mut title = String::new();
    let mut generator = false;
    if let Some(head) = doc.head() {
        for child in head.children() {
            if child.is_comment() {
                cleaner.removed.quietly();
            }
            if !child.is_element() {
                continue;
            }
            match name_of(&child).as_str() {
                "title" => {
                    if title.is_empty() {
                        title = collapse(&child.text());
                    }
                }
                "style" => {
                    cleaner.style(&child, &mut head_styles);
                    head_styles.push('\n');
                }
                "meta" => generator |= cleaner.meta(&child),
                _ => {
                    let mut ignored = String::new();
                    cleaner.element(&child, &mut ignored, 0);
                }
            }
        }
    }
    if title.is_empty() {
        title = collapse(fallback_title);
    }
    let mut body = String::new();
    let mut body_attrs = String::new();
    if let Some(node) = doc.body() {
        body_attrs = cleaner.attributes(&node, "body");
        cleaner.children(&node, &mut body, 0);
    }
    let html_attrs = cleaner.attributes(&doc.html_root(), "html");
    let mut page = Page::new(&title, &html_attrs);
    page.head.push_str(&head_styles);
    page.body_attrs = body_attrs;
    page.body = body;
    Cleaned { html: page.finish(), title, generator, removed: cleaner.removed }
}

fn name_of(node: &NodeRef<'_>) -> String {
    node.node_name().map(|n| n.to_ascii_lowercase()).unwrap_or_default()
}

struct Cleaner<'a> {
    keys: Keys<'a>,
    /// Every style is dropped: the page would not settle with them.
    strip_css: bool,
    removed: Removed,
}

/// Elements kept, with their words.
const KEPT: &[&str] = &[
    "a",
    "abbr",
    "address",
    "article",
    "aside",
    "b",
    "bdi",
    "bdo",
    "blockquote",
    "br",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "details",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "i",
    "ins",
    "kbd",
    "li",
    "main",
    "mark",
    "nav",
    "ol",
    "p",
    "pre",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "section",
    "small",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "u",
    "ul",
    "var",
    "wbr",
];

const VOID: &[&str] = &["br", "col", "hr", "wbr"];

/// What an element that is dropped with everything in it is called, for a
/// person to be told what was lost.
fn dropped(name: &str) -> Option<&'static str> {
    Some(match name {
        "script" => "scripts",
        "iframe" | "frame" | "frameset" | "object" | "embed" | "applet" | "portal"
        | "fencedframe" => "embedded frames and objects",
        "input" | "button" | "select" | "textarea" | "option" | "optgroup" | "datalist"
        | "output" | "keygen" => "forms",
        "svg" => "SVG drawings",
        "math" => "formulas",
        "canvas" => "canvas drawings",
        "audio" | "video" | "source" | "track" | "map" | "area" => "audio, video and picture maps",
        "base" => "a base address",
        _ => return None,
    })
}

impl Cleaner<'_> {
    fn children(&mut self, node: &NodeRef<'_>, out: &mut String, depth: usize) {
        for child in node.children() {
            if child.is_text() {
                out.push_str(&esc(&child.text()));
            } else if child.is_element() {
                self.element(&child, out, depth);
            } else if child.is_comment() {
                self.removed.quietly();
            }
        }
    }

    fn element(&mut self, node: &NodeRef<'_>, out: &mut String, depth: usize) {
        let name = name_of(node);
        if depth >= MAX_DEPTH {
            // Too deep to follow: what is left is its words.
            out.push_str(&esc(&node.text()));
            self.removed.quietly();
            return;
        }
        if let Some(what) = dropped(&name) {
            self.removed.say(what);
            return;
        }
        match name.as_str() {
            "style" => self.style(node, out),
            "link" => {
                let rel = node.attr("rel").map(|r| r.to_ascii_lowercase()).unwrap_or_default();
                self.removed.say(if rel.contains("stylesheet") {
                    "links to outside style sheets"
                } else {
                    "links to other files"
                });
            }
            "meta" => {
                self.meta(node);
            }
            "template" | "title" | "head" => self.removed.quietly(),
            "form" => {
                self.removed.say("forms");
                self.children(node, out, depth + 1);
            }
            "img" => self.image(node, out),
            _ if KEPT.contains(&name.as_str()) => {
                let attrs = self.attributes(node, &name);
                out.push_str(&format!("<{name}{attrs}>"));
                if VOID.contains(&name.as_str()) {
                    return;
                }
                if name == "pre" {
                    // A browser drops the first newline in a `<pre>`.
                    let first = node.first_child();
                    if first.is_some_and(|c| c.is_text() && c.text().starts_with('\n')) {
                        out.push('\n');
                    }
                }
                self.children(node, out, depth + 1);
                out.push_str(&format!("</{name}>"));
            }
            // An element a page here has no use for: its words stay.
            _ => {
                if !matches!(name.as_str(), "html" | "body" | "noscript" | "picture") {
                    self.removed.quietly();
                }
                self.children(node, out, depth + 1);
            }
        }
    }

    /// A `<style>`: its sheet, cleaned, written into `out`.
    fn style(&mut self, node: &NodeRef<'_>, out: &mut String) {
        let sheet = self.css(&node.text());
        let media = node
            .attr("media")
            .map(|m| m.trim().to_owned())
            .filter(|m| {
                !m.is_empty()
                    && m.chars().all(|c| c.is_ascii_alphanumeric() || " ,()-:.".contains(c))
            })
            .map(|m| format!(" media=\"{}\"", esc_attr(&m)))
            .unwrap_or_default();
        if node.attrs().iter().any(|a| !matches!(&*a.name.local, "media" | "type")) {
            self.removed.quietly();
        }
        out.push_str(&format!("<style{media}>{sheet}</style>"));
    }

    /// A `<meta>`: whether it is our generator. All are dropped; ours are put
    /// back, and the others are named only if they mean something.
    fn meta(&mut self, node: &NodeRef<'_>) -> bool {
        let name = node.attr("name").map(|n| n.to_ascii_lowercase()).unwrap_or_default();
        let equiv = node.attr("http-equiv").map(|n| n.to_ascii_lowercase()).unwrap_or_default();
        if name == "generator" {
            return node.attr("content").is_some_and(|c| c.trim() == GENERATOR);
        }
        let ours = node.has_attr("charset")
            || name == "viewport"
            || equiv == "content-security-policy"
            || equiv == "content-type";
        if !ours {
            self.removed.say(if equiv == "refresh" { "a redirect" } else { "meta tags" });
        }
        false
    }

    fn image(&mut self, node: &NodeRef<'_>, out: &mut String) {
        let src = node.attr("src").map(|s| s.trim().to_owned()).unwrap_or_default();
        let key = src.starts_with("files:") || src.starts_with("picture:");
        let kept = if key {
            match self.keys {
                Keys::Keep => Some(src.clone()),
                Keys::Resolve(pictures) => pictures.get(&src).map(data_uri),
            }
        } else if is_data_picture(&src) {
            Some(src.clone())
        } else {
            None
        };
        let Some(src) = kept else {
            self.removed.say(if key {
                "pictures that were not found"
            } else {
                "pictures from the web"
            });
            return;
        };
        let attrs = self.attributes_except(node, "img", &["src"]);
        out.push_str(&format!("<img src=\"{}\"{attrs}>", esc_attr(&src)));
    }

    fn attributes(&mut self, node: &NodeRef<'_>, tag: &str) -> String {
        self.attributes_except(node, tag, &[])
    }

    /// The attributes of `node` that a page here keeps, as ` name="value"`.
    fn attributes_except(&mut self, node: &NodeRef<'_>, tag: &str, skip: &[&str]) -> String {
        let mut out = String::new();
        for attr in node.attrs() {
            let name: &str = &attr.name.local;
            if skip.contains(&name) {
                continue;
            }
            let value: &str = &attr.value;
            match self.attribute(tag, name, value) {
                Some(value) => out.push_str(&format!(" {name}=\"{}\"", esc_attr(&value))),
                None if name.starts_with("on") => self.removed.say("scripts"),
                None => self.removed.quietly(),
            }
        }
        out
    }

    fn attribute(&mut self, tag: &str, name: &str, value: &str) -> Option<String> {
        if matches!(
            name,
            "class"
                | "id"
                | "title"
                | "lang"
                | "dir"
                | "role"
                | "aria-label"
                | "aria-hidden"
                | "hidden"
        ) {
            return Some(value.to_owned());
        }
        match (tag, name) {
            (_, "style") => {
                let sheet = self.css(value);
                let sheet = sheet.trim();
                (!sheet.is_empty()).then(|| sheet.to_owned())
            }
            ("a", "href") => {
                let link = safe_link(value);
                if link.is_none() {
                    self.removed.say("links that go outside the page");
                }
                link
            }
            ("img", "alt" | "width" | "height")
            | (
                "td" | "th",
                "colspan" | "rowspan" | "scope" | "width" | "height" | "align" | "valign"
                | "bgcolor",
            )
            | ("col" | "colgroup", "span" | "width")
            | ("table", "border" | "cellpadding" | "cellspacing" | "width" | "align")
            | ("ol", "start" | "type" | "reversed")
            | ("li", "value")
            | ("time" | "del" | "ins", "datetime")
            | ("details", "open") => Some(value.to_owned()),
            _ => None,
        }
    }

    /// `css` with nothing in it that fetches or runs. What is written is
    /// always what was scanned, never the original; a sheet that cannot be
    /// scanned with confidence is dropped whole.
    fn css(&mut self, css: &str) -> String {
        if self.strip_css {
            if !css.trim().is_empty() {
                self.removed.quietly();
            }
            return String::new();
        }
        match clean_css(css) {
            Cleaning::Same => css.to_owned(),
            Cleaning::Changed(clean, what) => {
                match what {
                    Some(what) => self.removed.say(what),
                    None => self.removed.quietly(),
                }
                clean
            }
            Cleaning::Dropped => {
                self.removed.quietly();
                String::new()
            }
        }
    }
}

/// Whether `src` is a raster picture written into the page.
fn is_data_picture(src: &str) -> bool {
    const PREFIXES: [&str; 4] = [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/gif;base64,",
        "data:image/webp;base64,",
    ];
    let head: String = src.chars().take(24).collect::<String>().to_ascii_lowercase();
    PREFIXES.iter().any(|p| head.starts_with(p))
        && src.split_once(',').is_some_and(|(_, data)| {
            data.chars().all(|c| c.is_ascii_alphanumeric() || "+/=\r\n ".contains(c))
        })
}

enum Cleaning {
    Same,
    /// The sheet as it must be written, and what the change should be called.
    Changed(String, Option<&'static str>),
    /// The sheet could not be read with confidence (it is too long, or ends
    /// inside a string or a comment), so none of it is kept.
    Dropped,
}

/// The functions in a style that fetch a picture or run something.
const FUNCTIONS: [&str; 10] = [
    "url(",
    "image-set(",
    "-webkit-image-set(",
    "image(",
    "src(",
    "cross-fade(",
    "-webkit-cross-fade(",
    "element(",
    "paint(",
    "expression(",
];

/// The most times a sheet is cleaned again before it is given up on.
const CSS_PASSES: usize = 8;

/// Take out of a style sheet (or a `style` attribute) what fetches: `@import`
/// and every `url()` or picture function that is not a picture or font
/// written into the page, whatever escapes or comments it hides behind.
///
/// What comes back is always text this function has scanned, and it is
/// cleaned again until it no longer changes, because taking something out
/// can join what was either side of it into something new.
fn clean_css(css: &str) -> Cleaning {
    if css.len() > MAX_CSS_BYTES {
        return Cleaning::Dropped;
    }
    let mut what = None;
    let mut current = css.to_owned();
    for _ in 0..CSS_PASSES {
        let Some((next, said)) = clean_css_once(&current) else { return Cleaning::Dropped };
        what = what.or(said);
        if next == current {
            return if current == css { Cleaning::Same } else { Cleaning::Changed(current, what) };
        }
        current = next;
        if current.len() > MAX_CSS_BYTES {
            return Cleaning::Dropped;
        }
    }
    Cleaning::Dropped
}

/// Whether `chars` has `pattern` (lower case) at `at`, in any case.
fn has_at(chars: &[char], at: usize, pattern: &str) -> bool {
    let mut i = at;
    for p in pattern.chars() {
        match chars.get(i) {
            Some(c) if c.to_ascii_lowercase() == p => i += 1,
            _ => return false,
        }
    }
    true
}

/// One pass: comments become a space and escapes are spelled out (see
/// [`unescape_css`]), then what fetches is replaced. `None` when a string or
/// a comment is not closed.
fn clean_css_once(css: &str) -> Option<(String, Option<&'static str>)> {
    let plain: Vec<char> = unescape_css(&strip_comments(css)?).chars().collect();
    let mut what = None;
    let mut out = String::with_capacity(plain.len());
    let mut i = 0;
    while i < plain.len() {
        let c = plain[i];
        if c == '"' || c == '\'' {
            // A string is copied as it is; what it holds is not a function.
            let end = string_end(&plain, i)?;
            out.extend(&plain[i..=end]);
            i = end + 1;
        } else if has_at(&plain, i, "@import") {
            what = Some("links to outside style sheets");
            // Up to the end of the statement, which is not left joined to
            // what came before it.
            while i < plain.len() && plain[i] != ';' {
                if plain[i] == '"' || plain[i] == '\'' {
                    i = string_end(&plain, i)?;
                }
                i += 1;
            }
            i += 1;
            out.push(' ');
        } else if let Some(name) = FUNCTIONS.iter().find(|f| has_at(&plain, i, f)) {
            let open = i + name.len();
            let end = close_paren(&plain, open)?;
            let argument: String = plain[open..end].iter().collect();
            let argument = argument.trim().trim_matches(['"', '\'']).trim().to_ascii_lowercase();
            let inside = *name == "url(" && (is_raster_data(&argument) || is_font_data(&argument));
            if inside {
                out.extend(&plain[i..=end]);
            } else {
                what = Some("pictures from the web");
                out.push_str(" none ");
            }
            i = end + 1;
        } else if has_at(&plain, i, "-moz-binding") {
            out.push_str(" -removed- ");
            i += "-moz-binding".len();
        } else if has_at(&plain, i, "behavior") {
            out.push_str(" -removed- ");
            i += "behavior".len();
        } else {
            out.push(c);
            i += 1;
        }
    }
    // Nothing left in a style can end the element it is in or be a script
    // address.
    Some((out.replace("</", "<\\/").replace("javascript:", "removed:"), what))
}

/// The index of the quote that closes the string opening at `at`; `None` if
/// the text ends first, or a raw newline does (a bad string, which a
/// browser reads differently from a good one).
fn string_end(chars: &[char], at: usize) -> Option<usize> {
    let quote = chars[at];
    let mut i = at + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '\n' | '\r' | '\u{c}' => return None,
            c if c == quote => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn is_raster_data(argument: &str) -> bool {
    ["data:image/png", "data:image/jpeg", "data:image/gif", "data:image/webp"]
        .iter()
        .any(|p| argument.starts_with(p))
}

fn is_font_data(argument: &str) -> bool {
    [
        "data:font/",
        "data:application/font",
        "data:application/x-font",
        "data:application/vnd.ms-fontobject",
    ]
    .iter()
    .any(|p| argument.starts_with(p))
}

/// The index of the `)` that closes a function whose arguments begin at
/// `from`, skipping strings; `None` if it never closes.
fn close_paren(chars: &[char], from: usize) -> Option<usize> {
    let mut depth = 1;
    let mut i = from;
    while i < chars.len() {
        match chars[i] {
            '"' | '\'' => i = string_end(chars, i)?,
            '\\' => i += 1,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// `css` with each comment made a space, as a browser reads it. Strings are
/// walked past, so a `/*` inside one is not a comment. `None` if a comment
/// or a string is not closed.
fn strip_comments(css: &str) -> Option<String> {
    let chars: Vec<char> = css.chars().collect();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' | '\'' => {
                let end = string_end(&chars, i)?;
                out.extend(&chars[i..=end]);
                i = end + 1;
            }
            '\\' => {
                // An escape takes the next character with it.
                out.push('\\');
                if let Some(&next) = chars.get(i + 1) {
                    out.push(next);
                }
                i += 2;
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                let mut j = i + 2;
                loop {
                    if j + 1 >= chars.len() {
                        return None;
                    }
                    if chars[j] == '*' && chars[j + 1] == '/' {
                        break;
                    }
                    j += 1;
                }
                out.push(' ');
                i = j + 2;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    Some(out)
}

/// A style sheet with the escapes that spell ordinary ASCII letters written
/// as those letters, so that `\75rl(` and `u\rl(` are found as `url(`.
/// Escapes for anything else, quotes and brackets above all, stay as they
/// are.
fn unescape_css(css: &str) -> String {
    let chars: Vec<char> = css.chars().collect();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\\' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let digits: String =
            chars[i + 1..].iter().take(6).take_while(|c| c.is_ascii_hexdigit()).collect();
        if !digits.is_empty() {
            let code = u32::from_str_radix(&digits, 16).unwrap_or(0xFFFF);
            let mut next = i + 1 + digits.len();
            if chars.get(next).is_some_and(|c| c.is_whitespace()) {
                next += 1;
            }
            match char::from_u32(code) {
                Some(c) if c.is_ascii_graphic() && !"\"'\\<>&".contains(c) => out.push(c),
                _ => out.extend(&chars[i..next]),
            }
            i = next;
        } else if let Some(&c) = chars.get(i + 1)
            && c.is_ascii_alphabetic()
        {
            out.push(c);
            i += 2;
        } else {
            out.push('\\');
            i += 1;
        }
    }
    out
}

// ---- reading a page back -----------------------------------------------------

/// A web page read back as the HTML it is changed as.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let html = decode(bytes, true);
    let cleaned = settle(&html, "", Keys::Keep);
    let made_here = cleaned.generator && !cleaned.removed.changed && cleaned.html == html;
    let left_out = if made_here {
        Vec::new()
    } else {
        cleaned.removed.named.iter().map(|s| (*s).to_owned()).collect()
    };
    let paper = paper_of(&html);
    let (body, pictures) = pictures_taken_out(&html);
    Ok(Loaded {
        source: Source::Text(TextDoc { title: cleaned.title, body: TextBody::Html(body), paper }),
        pictures,
        made_here,
        left_out,
    })
}

/// A page's own PNG and JPEG pictures (`<img src="data:...">`, as this
/// module writes them) taken out as `picture:<n>` keys: the page is changed
/// as its words, not megabytes of base64, and writing it again puts each
/// back where it was. Any other stays in the page as it is.
fn pictures_taken_out(html: &str) -> (String, Pictures) {
    const OPEN: &str = "<img src=\"";
    let mut out = String::with_capacity(html.len().min(1024 * 1024));
    let mut pictures = Pictures::new();
    let mut n = 0;
    let mut rest = html;
    while let Some(at) = rest.find(OPEN) {
        let src_at = at + OPEN.len();
        out.push_str(&rest[..src_at]);
        rest = &rest[src_at..];
        let end = rest.find('"').unwrap_or(rest.len());
        let src = &rest[..end];
        match picture_in(src) {
            Some(picture) => {
                // A key the page does not already name.
                let key = loop {
                    n += 1;
                    let key = format!("picture:{n}");
                    if !html.contains(&format!("\"{key}\"")) {
                        break key;
                    }
                };
                out.push_str(&key);
                pictures.insert(key, picture);
            }
            None => out.push_str(src),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    (out, pictures)
}

/// The PNG or JPEG a `data:` address carries, with its size.
fn picture_in(src: &str) -> Option<Picture> {
    let (mime, data) = src.strip_prefix("data:")?.split_once(";base64,")?;
    let mime = match mime.to_ascii_lowercase().as_str() {
        "image/png" => "image/png",
        "image/jpeg" => "image/jpeg",
        _ => return None,
    };
    let data: String = data.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    Some(Picture { mime: mime.to_string(), bytes, width, height })
}

/// Whether writing this page again through [`sanitize`] loses nothing.
pub fn made_here(bytes: &[u8]) -> bool {
    // A page made here says so in plain bytes; any other is quickly a no.
    if !bytes.windows(GENERATOR.len()).any(|w| w == GENERATOR.as_bytes()) {
        return false;
    }
    let html = decode(bytes, true);
    let cleaned = settle(&html, "", Keys::Keep);
    cleaned.generator && !cleaned.removed.changed && cleaned.html == html
}

/// The paper a page's own `@page` rule names: Letter if it says so.
fn paper_of(html: &str) -> Paper {
    let lower = html.to_ascii_lowercase();
    let Some(at) = lower.find("@page") else { return Paper::A4 };
    let rule: String = lower[at..].chars().take(200).collect();
    match rule.split_once("size:") {
        Some((_, after)) if after.trim_start().starts_with("letter") => Paper::Letter,
        _ => Paper::A4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pictures() -> Pictures {
        let mut map = Pictures::new();
        map.insert(
            "files:cat".into(),
            Picture { mime: "image/png".into(), bytes: vec![1, 2, 3, 4], width: 2, height: 2 },
        );
        map.insert(
            "picture:1".into(),
            Picture { mime: "image/jpeg".into(), bytes: vec![9, 9], width: 1, height: 1 },
        );
        map
    }

    fn doc(title: &str, paper: Paper) -> TextDoc {
        TextDoc { title: title.into(), body: TextBody::Markdown(String::new()), paper }
    }

    fn made(md: &str, title: &str) -> String {
        write(&doc(title, Paper::A4), &markdown::parse(md), &pictures()).unwrap()
    }

    fn clean_page(html: &str) -> String {
        sanitize(html, "", &pictures()).unwrap()
    }

    #[test]
    fn a_written_page_has_its_head_and_its_words() {
        let page = made(
            "# Report\n\nSome **bold** and *it* and `code` & <tags>.\n\n- [x] done\n- [ ] todo\n\n\
             | a | b |\n|:-:|--:|\n| 1 | 2 |\n\n```rust\nlet x = 1 < 2;\n```\n\n> quote\n\n---\n\n\
             <!-- page break -->\n\n[web](https://x.test/?a=1&b=2) [file](files:abc) \
             ![cat](files:cat) ![gone](files:nope)\n",
            "",
        );
        assert!(
            page.starts_with("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">"),
            "{page}"
        );
        assert!(page.contains("name=\"viewport\""));
        assert!(page.contains("<meta name=\"generator\" content=\"Jatayu\">"));
        assert!(page.contains(
            "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:"
        ));
        assert!(page.contains("<title>Report</title>"), "title from the first heading");
        assert!(page.contains("@page { size: A4; margin: 20mm }"));
        assert!(page.contains("<main>\n<h1>Report</h1>"));
        assert!(page.contains("<strong>bold</strong>"));
        assert!(page.contains("<code>code</code> &amp; &lt;tags&gt;."));
        assert!(page.contains("class=\"task done\""));
        assert!(page.contains("<th style=\"text-align:center\">a</th>"));
        assert!(page.contains("<td style=\"text-align:right\">2</td>"));
        assert!(page.contains("class=\"language-rust\">let x = 1 &lt; 2;"));
        assert!(page.contains("<div class=\"page-break\"></div>"));
        assert!(page.contains("<a href=\"https://x.test/?a=1&amp;b=2\">web</a>"));
        assert!(!page.contains("files:abc"), "a link into Files is its words only");
        assert!(page.contains("<img src=\"data:image/png;base64,AQIDBA==\" alt=\"cat\">"));
        assert!(!page.contains("gone"), "a missing picture is left out");
        assert!(!page.contains("<script"));
    }

    #[test]
    fn the_title_wins_and_paper_follows_the_document() {
        let page =
            write(&doc("My <title>", Paper::Letter), &markdown::parse("# Other\n"), &pictures())
                .unwrap();
        assert!(page.contains("<title>My &lt;title&gt;</title>"));
        assert!(page.contains("size: letter"));
        assert_eq!(paper_of(&page), Paper::Letter);
        assert!(!made("just words\n", "").contains("<title>"));
    }

    #[test]
    fn a_written_page_is_made_here_and_survives_sanitizing() {
        let page = made(
            "# Hi\n\nwords ![cat](files:cat)\n\n1. a\n2. b\n\n- [ ] t\n\n| a |\n|---|\n| b |\n",
            "T",
        );
        assert!(made_here(page.as_bytes()));
        let loaded = load(page.as_bytes()).unwrap();
        assert!(loaded.made_here, "{:?}", loaded.left_out);
        assert!(loaded.left_out.is_empty());
        let Source::Text(text) = &loaded.source else { panic!() };
        assert_eq!(text.title, "T");
        assert!(matches!(&text.body, TextBody::Html(h) if *h == page));
        // Written again, it is the same page.
        assert_eq!(sanitize(&page, "", &Pictures::new()).unwrap(), page);
    }

    #[test]
    fn a_page_s_pictures_come_out_as_keys_and_go_back_in() {
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(3, 2))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let mut given = Pictures::new();
        given.insert(
            "files:cat".into(),
            Picture { mime: "image/png".into(), bytes: png.clone(), width: 3, height: 2 },
        );
        let page = write(
            &doc("T", Paper::A4),
            &markdown::parse("# Hi\n\n![cat](files:cat) and ![again](files:cat)\n"),
            &given,
        )
        .unwrap();
        assert!(page.contains("base64,"));
        let loaded = load(page.as_bytes()).unwrap();
        assert!(loaded.made_here);
        let Source::Text(text) = &loaded.source else { panic!() };
        let TextBody::Html(body) = &text.body else { panic!() };
        assert!(!body.contains("base64,"), "{body}");
        assert!(body.contains("<img src=\"picture:1\" alt=\"cat\">"), "{body}");
        assert!(body.contains("<img src=\"picture:2\" alt=\"again\">"), "{body}");
        assert_eq!(loaded.pictures["picture:1"].bytes, png);
        assert_eq!(
            (loaded.pictures["picture:2"].width, loaded.pictures["picture:2"].height),
            (3, 2)
        );
        // Written again with them, it is the same page.
        assert_eq!(sanitize(body, "", &loaded.pictures).unwrap(), page);
        // A key the page already names is not used again.
        let named = page.replacen("<h1>", "<img src=\"picture:1\"><h1>", 1);
        let (body, pictures) = pictures_taken_out(&named);
        assert!(body.contains("\"picture:2\"") && body.contains("\"picture:3\""));
        assert_eq!(pictures.keys().collect::<Vec<_>>(), ["picture:2", "picture:3"]);
    }

    fn assert_safe(page: &str) {
        let lower = page.to_ascii_lowercase();
        for bad in [
            "<script",
            "onclick",
            "onerror",
            "onload",
            "javascript:",
            "<iframe",
            "<form",
            "<object",
            "<embed",
            "<base",
            "<link",
            "<input",
            "<svg",
            "url(http",
            "@import",
        ] {
            assert!(!lower.contains(bad), "{bad} in\n{page}");
        }
    }

    #[test]
    fn a_hostile_page_is_made_safe() {
        let page = clean_page(
            r##"<!doctype html><html lang="en" onload="x()"><head>
<meta http-equiv="refresh" content="0;url=https://evil.test">
<meta http-equiv="Content-Security-Policy" content="default-src *">
<base href="https://evil.test/"><link rel="stylesheet" href="https://evil.test/a.css">
<title>Mine</title>
<style>@import url(https://evil.test/x.css); p { color: red; background: url("https://evil.test/p.png") }
h1 { background: u\72l(//evil.test/h.png); } .ok { background: url(data:image/png;base64,AAAA) }</style>
<script>steal()</script></head>
<body class="a" onclick="x()" style="background:url(http://evil.test/b);color:blue">
<h1 onmouseover="x()" id="top" class="big" style="color:green">Hi</h1>
<script>alert(1)</script>
<a href="javascript:alert(1)">bad</a> <a href=" JaVa&#x09;Script:alert(1)">worse</a>
<a href="https://ok.test/" target="_blank" onclick="y()">ok</a> <a href="/relative">rel</a> <a href="#top">in</a>
<img src="https://evil.test/p.png?d=secret" alt="remote"><img src="data:image/svg+xml;base64,AAAA"><img src="files:cat" alt="cat" onerror="x()">
<img src="files:missing"><img src="data:image/png;base64,iVBOR" alt="inline">
<iframe src="https://evil.test"></iframe><object data="x"></object><embed src="x">
<form action="https://evil.test"><input name="a"><button>Go</button>words in form</form>
<svg onload="x()"><script>1</script></svg><math></math><video src="x"></video>
<custom-thing>kept words</custom-thing><div style="expression(alert(1))">e</div>
<noscript>shown</noscript>
</body></html>"##,
        );
        assert_safe(&page);
        assert!(page.contains("<title>Mine</title>"), "{page}");
        assert!(
            page.contains("<h1 id=\"top\" class=\"big\" style=\"color:green\">Hi</h1>"),
            "{page}"
        );
        assert!(page.contains("class=\"a\""));
        assert!(page.contains("lang=\"en\""));
        assert!(page.contains("<a href=\"https://ok.test/\">ok</a>"));
        assert!(page.contains("<a href=\"#top\">in</a>"));
        assert!(page.contains("rel</a>"));
        assert!(page.contains("data:image/png;base64,AQIDBA=="), "a key becomes its picture");
        assert!(page.contains("alt=\"inline\""));
        assert!(!page.contains("evil.test"), "{page}");
        assert!(page.contains("words in form"));
        assert!(page.contains("kept words"));
        assert!(page.contains("shown"));
        assert!(page.contains("color: red"));
        assert!(page.contains("url(data:image/png;base64,AAAA)"));
        assert!(!page.contains("remote"), "a picture from the web is not kept");
        assert_eq!(page.matches("<img").count(), 2, "{page}");
        // Ours replaced theirs.
        assert_eq!(page.matches("Content-Security-Policy").count(), 1);
        assert!(page.contains("default-src 'none'"));
        assert!(!page.contains("http-equiv=\"refresh\""));
    }

    #[test]
    fn sanitizing_twice_changes_nothing() {
        for html in [
            "<p>plain",
            "<title>T</title><p>x",
            "<table><tr><td>a<td>b</table><form><table><tr><td>x</table></form>",
            "<pre>\n\nlead</pre><pre>x</pre>",
            "<ul><li>a<li>b<ul><li>c</ul></ul><p>para<p>another",
            "<style>a{b:c}</style><body><style>d{e:f}</style><p>x",
            "text before <b>bold <i>both</b> italic</i> after",
            "<div><p>unclosed <span>deep<div>block</div></span></p></div>",
            "<body class=x style='a:url(http://a)'><p>é &amp; &lt; &nbsp; \u{a0}x</p>",
            "<!-- comment --><p>a<!-- b -->c</p><select><option>x</select>",
            "<a href='https://a.test/?x=1&y=2'>l</a><img src=files:cat><img src=picture:1 alt='q\"uote'>",
            "<h1>  spaced   title </h1><title>  two   words </title>",
            "\n\n<p>leading newlines\n\n",
            "<math><mi>x</mi></math><svg><circle/></svg><p>after",
            "<table><caption>c</caption><colgroup><col span=2></colgroup><tr><th scope=col>h</table>",
            "<p style=\"background:\\75rl(http://x)\">x</p><p style=\"color: red\">y</p>",
        ] {
            let once = clean_page(html);
            let twice = sanitize(&once, "", &pictures()).unwrap();
            assert_eq!(once, twice, "not idempotent for {html:?}");
            assert_safe(&once);
        }
    }

    #[test]
    fn a_title_fills_an_empty_one() {
        let page = sanitize("<p>x</p>", "From the call", &pictures()).unwrap();
        assert!(page.contains("<title>From the call</title>"));
        let theirs = sanitize("<title>Theirs</title><p>x", "From the call", &pictures()).unwrap();
        assert!(theirs.contains("<title>Theirs</title>") && !theirs.contains("From the call"));
        assert!(!clean_page("<p>x</p>").contains("<title>"));
    }

    #[test]
    fn style_hiding_behind_escapes_is_found() {
        for css in [
            "a { background: \\75 rl(http://evil.test/x) }",
            "a { background: u\\rl(http://evil.test/x) }",
            "a { background: UrL( 'http://evil.test/x' ) }",
            "a { background: /* c */ url(http://evil.test/x) }",
            "a { background: image-set(\"http://evil.test/x\" 1x) }",
            "@import 'http://evil.test/x.css'; a { b: c }",
            "@IMPORT url(http://evil.test/x.css);",
            "a { -moz-binding: url(http://evil.test/x) }",
        ] {
            let page = clean_page(&format!("<style>{css}</style><p>x"));
            assert!(!page.contains("evil.test"), "{css}\n{page}");
            assert_eq!(page, clean_page(&page), "{css}");
        }
        assert_safe(&clean_page("<style>a { content: \"x\" }</style><p style=\"x:y\">x"));
    }

    #[test]
    fn a_comment_marker_in_a_string_hides_nothing() {
        for html in [
            "<style>body{content:\"/*\";background:url(http://evil.test/x)}</style><p>x",
            "<p style=\"content:'/*';background:url(http://evil.test/x)\">x",
            "<style>a{b:c} /* never closed url(http://evil.test/x)</style><p>x",
            "<style>a{content:\"never closed;background:url(http://evil.test/x)}</style><p>x",
        ] {
            let page = clean_page(html);
            assert!(!page.contains("evil.test"), "{html}\n{page}");
            assert_eq!(page, clean_page(&page));
        }
    }

    #[test]
    fn removing_a_piece_cannot_join_the_rest_into_one() {
        let mut layered = String::from("@import \"http://evil.test/x\";");
        for _ in 0..12 {
            layered = format!("@imp{layered}ort \"http://evil.test/x\";");
        }
        for css in [
            "@imp@import a;ort \"http://evil.test/x\";".to_owned(),
            "a{background:u@import a;rl(http://evil.test/x)}".to_owned(),
            layered,
        ] {
            let page = clean_page(&format!(
                "<style>{css}</style><p style=\"{}\">x",
                css.replace('"', "&quot;")
            ));
            let lower = page.to_ascii_lowercase();
            assert!(!lower.contains("@import") && !lower.contains("url(http"), "{css}\n{page}");
            assert_eq!(page, clean_page(&page));
        }
    }

    #[test]
    fn a_huge_sheet_is_dropped_and_a_borrowed_mark_is_not_made_here() {
        let big = format!("<style>a{{b:{}}}</style><p>x", "c".repeat(MAX_CSS_BYTES + 1));
        assert!(!clean_page(&big).contains("cccc"));
        let page = made("hello\n", "T");
        let altered = page.replace("</main>", "<p onclick=\"x()\">z</p></main>");
        assert!(!made_here(altered.as_bytes()));
        assert!(!load(altered.as_bytes()).unwrap().made_here);
        assert!(made_here(page.as_bytes()));
    }

    #[test]
    fn pictures_must_be_in_the_map() {
        let page = sanitize(
            "<img src=\"files:cat\"><img src=\"picture:1\"><img src=\"files:no\">",
            "",
            &pictures(),
        )
        .unwrap();
        assert_eq!(page.matches("<img").count(), 2);
        assert!(
            !sanitize("<img src=\"files:cat\">", "", &Pictures::new()).unwrap().contains("<img")
        );
    }

    #[test]
    fn a_page_from_elsewhere_says_what_it_loses() {
        let html = "<html><head><title>Elsewhere</title><link rel=stylesheet href=x.css>\
                    <script>a()</script></head><body><form><input></form><iframe src=x></iframe>\
                    <img src=\"https://x.test/a.png\"><p onclick=x()>hi</p></body></html>";
        let loaded = load(html.as_bytes()).unwrap();
        assert!(!loaded.made_here);
        for what in [
            "scripts",
            "forms",
            "embedded frames and objects",
            "pictures from the web",
            "links to outside style sheets",
        ] {
            assert!(
                loaded.left_out.iter().any(|l| l == what),
                "{what} not in {:?}",
                loaded.left_out
            );
        }
        let Source::Text(text) = &loaded.source else { panic!() };
        assert_eq!(text.title, "Elsewhere");
        assert!(matches!(&text.body, TextBody::Html(h) if h == html));
        assert!(!made_here(html.as_bytes()));
    }

    #[test]
    fn a_clean_page_without_our_mark_is_not_made_here() {
        let html = "<!doctype html><html><head><title>t</title></head><body><p>x</p></body></html>";
        let loaded = load(html.as_bytes()).unwrap();
        assert!(!loaded.made_here);
        assert!(loaded.left_out.is_empty());
    }

    #[test]
    fn a_page_in_another_encoding_is_read() {
        let mut bytes = b"<html><head><meta charset=\"iso-8859-1\"><title>caf".to_vec();
        bytes.push(0xE9);
        bytes.extend_from_slice(b"</title></head><body><p>na");
        bytes.push(0xEF);
        bytes.extend_from_slice(b"ve</p></body></html>");
        let loaded = load(&bytes).unwrap();
        let Source::Text(text) = &loaded.source else { panic!() };
        assert_eq!(text.title, "caf\u{e9}");
        assert!(text.body.text().contains("na\u{ef}ve"));
    }

    #[test]
    fn a_very_deep_page_is_kept_shallow() {
        let html = format!("{}x{}", "<div>".repeat(5000), "</div>".repeat(5000));
        let page = clean_page(&html);
        assert!(page.contains('x'));
        assert_eq!(page, clean_page(&page));
    }

    #[test]
    fn a_huge_page_is_refused() {
        let html = "a".repeat(MAX_PAGE_BYTES + 1);
        assert!(sanitize(&html, "", &Pictures::new()).is_err());
    }

    #[test]
    fn text_styles_nest_in_the_page() {
        let blocks = vec![Block::Paragraph(vec![Inline::Text {
            text: "x".into(),
            style: Style { bold: true, italic: true, strike: true, code: true },
        }])];
        let page = write(&doc("", Paper::A4), &blocks, &Pictures::new()).unwrap();
        assert!(page.contains("<strong><em><del><code>x</code></del></em></strong>"));
    }
}
