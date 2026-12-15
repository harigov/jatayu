//! Blocks drawn as an OpenDocument text: `content.xml` with the automatic
//! styles it needs, and the package around it.
//!
//! What has no element of its own in the format is told apart again by what
//! it is wrapped in, so that [`super::loader`] can read this app's own files
//! back exactly: a quote and a block of code are each a `text:section`
//! named `Jatayu-Quote-N` and `Jatayu-Code-N[-lang]`; a page break is the
//! `fo:break-before` of the paragraph (or table) that follows it; a
//! picture's key is its place in `Pictures/` and a task's box the first
//! character of its item. A section draws nothing of its own, so a person
//! opening the file sees an ordinary quote or code block.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use jatayu_core::authoring::{Paper, Picture, Pictures, TextDoc};

use super::common::{self, cm};
use crate::documents::formats::WriteError;
use crate::documents::formats::markdown::{Align, Block, Inline, List, Style, Table, lone_picture};
use crate::documents::formats::package::{self, esc};
use crate::documents::formats::zipped::MAX_DEPTH;

const MIME: &str = "application/vnd.oasis.opendocument.text";

/// A task item's box, ticked and not.
pub(super) const TICKED: &str = "\u{2611} ";
pub(super) const UNTICKED: &str = "\u{2610} ";

/// 96 dots to the inch: how big a picture is on a screen, which is how big
/// it is in a document that says nothing more.
const CM_PER_PIXEL: f64 = 2.54 / 96.0;

/// Where a block is being written, which sets the style of its paragraphs.
#[derive(Clone, Copy)]
enum Place {
    Body,
    Item,
    Quote,
}

impl Place {
    fn style(self) -> &'static str {
        match self {
            Place::Body => "Text_20_body",
            Place::Item => "List_20_Contents",
            Place::Quote => "Quotations",
        }
    }
}

/// `doc`, whose Markdown is `blocks`, as an OpenDocument text.
pub(super) fn write(
    doc: &TextDoc,
    blocks: &[Block],
    pictures: &Pictures,
) -> Result<Vec<u8>, WriteError> {
    let mut writer = Writer::new(doc.paper, pictures);
    writer.blocks(blocks, Place::Body, 0);
    // A page break with nothing after it still starts a page.
    if writer.pending_break {
        let style = writer.para("Text_20_body");
        let _ = write!(writer.body, "<text:p text:style-name=\"{style}\"/>");
    }
    let content = writer.content_xml();

    // Each picture is a part of its own, listed in the manifest.
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut bytes: Vec<(String, &[u8])> = Vec::new();
    for (key, number) in &writer.images {
        if let Some(picture) = pictures.get(key) {
            let name = format!("Pictures/image{number}.{}", picture.extension());
            parts.push((name.clone(), picture.mime.clone()));
            bytes.push((name, &picture.bytes));
        }
    }
    let mut package = package::odf_package(MIME)?;
    package.deflated("META-INF/manifest.xml", package::odf_manifest(MIME, &parts).as_bytes())?;
    package.deflated("content.xml", content.as_bytes())?;
    package.deflated("styles.xml", common::styles_xml(doc.paper).as_bytes())?;
    package.deflated("meta.xml", package::odf_meta(&doc.title).as_bytes())?;
    for (name, data) in bytes {
        package.stored(&name, data)?;
    }
    package.finish()
}

struct Writer<'p> {
    pictures: &'p Pictures,
    /// The text area's width and height, in centimetres.
    text_w: f64,
    text_h: f64,
    /// The width a picture may have where it is being written: a column's,
    /// inside a table.
    max_w: f64,
    body: String,
    /// A page break has been met and the next paragraph (or table) starts
    /// the page.
    pending_break: bool,
    /// Automatic paragraph styles made so far, by name.
    paras: BTreeMap<String, String>,
    /// The combinations of bold, italic, strike and code used (see [`bits`]).
    texts: BTreeSet<u8>,
    /// The numbers of columns tables were written with.
    columns: BTreeSet<usize>,
    /// The pictures put in the package, by key, and their numbers.
    images: BTreeMap<String, usize>,
    sections: usize,
    tables: usize,
    frames: usize,
}

impl<'p> Writer<'p> {
    fn new(paper: Paper, pictures: &'p Pictures) -> Self {
        let (text_w, text_h) = common::text_area(paper);
        Self {
            pictures,
            text_w,
            text_h,
            max_w: text_w,
            body: String::new(),
            pending_break: false,
            paras: BTreeMap::new(),
            texts: BTreeSet::new(),
            columns: BTreeSet::new(),
            images: BTreeMap::new(),
            sections: 0,
            tables: 0,
            frames: 0,
        }
    }

    /// The style a paragraph based on the named style `base` is written in:
    /// itself, or, if a page break is waiting, a copy of it that starts a page.
    fn para(&mut self, base: &str) -> String {
        if !std::mem::take(&mut self.pending_break) {
            return base.to_string();
        }
        let name = format!("{base}_pb");
        self.paras.entry(name.clone()).or_insert_with(|| {
            format!(
                "<style:style style:name=\"{name}\" style:family=\"paragraph\" \
                 style:parent-style-name=\"{base}\">\
                 <style:paragraph-properties fo:break-before=\"page\"/></style:style>"
            )
        });
        name
    }

    fn blocks(&mut self, blocks: &[Block], place: Place, depth: usize) {
        for block in blocks {
            self.block(block, place, depth);
        }
    }

    fn block(&mut self, block: &Block, place: Place, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match block {
            Block::Heading { level, text } => {
                let level = (*level).clamp(1, 6);
                let inner = self.inlines(text, 0);
                let style = self.para(&format!("Heading_20_{level}"));
                let _ = write!(
                    self.body,
                    "<text:h text:style-name=\"{style}\" text:outline-level=\"{level}\">{inner}</text:h>"
                );
            }
            Block::Paragraph(inlines) => self.paragraph(inlines, place, None),
            Block::List(list) => self.list(list, depth),
            Block::Table(table) => self.table(table),
            Block::Code { lang, text } => self.code(lang, text),
            Block::Quote(inner) => {
                if inner.is_empty() {
                    return;
                }
                self.sections += 1;
                let _ = write!(
                    self.body,
                    "<text:section text:name=\"Jatayu-Quote-{}\">",
                    self.sections
                );
                self.blocks(inner, Place::Quote, depth + 1);
                self.body.push_str("</text:section>");
            }
            Block::Rule => {
                let style = self.para("Horizontal_20_Line");
                let _ = write!(self.body, "<text:p text:style-name=\"{style}\"/>");
            }
            Block::PageBreak => {
                if self.pending_break {
                    // Two breaks in a row: the first leaves a blank page.
                    let style = self.para("Text_20_body");
                    let _ = write!(self.body, "<text:p text:style-name=\"{style}\"/>");
                }
                self.pending_break = true;
            }
        }
    }

    /// A paragraph, with `mark` -- a task's box -- in front of its words.
    fn paragraph(&mut self, inlines: &[Inline], place: Place, mark: Option<&str>) {
        if mark.is_none()
            && let Some((key, alt)) = lone_picture(inlines)
        {
            let frame = self.frame(key, alt, true);
            if frame.is_empty() {
                return;
            }
            let style = self.para("Picture_20_Centered");
            let _ = write!(self.body, "<text:p text:style-name=\"{style}\">{frame}</text:p>");
            return;
        }
        let mut inner = String::new();
        if let Some(mark) = mark {
            inner.push_str(&text_xml(mark));
        }
        inner.push_str(&self.inlines(inlines, 0));
        if inner.is_empty() {
            return;
        }
        let style = self.para(place.style());
        let _ = write!(self.body, "<text:p text:style-name=\"{style}\">{inner}</text:p>");
    }

    fn list(&mut self, list: &List, depth: usize) {
        if list.items.is_empty() {
            return;
        }
        let style = if list.start.is_some() { "LN" } else { "LB" };
        let _ = write!(self.body, "<text:list text:style-name=\"{style}\">");
        for (at, item) in list.items.iter().enumerate() {
            match list.start {
                Some(start) if at == 0 && start != 1 => {
                    let _ = write!(self.body, "<text:list-item text:start-value=\"{start}\">");
                }
                _ => self.body.push_str("<text:list-item>"),
            }
            let mark = item.task.map(|done| if done { TICKED } else { UNTICKED });
            let mut rest: &[Block] = &item.blocks;
            if let Some(mark) = mark {
                match rest.split_first() {
                    Some((Block::Paragraph(first), others)) => {
                        self.paragraph(first, Place::Item, Some(mark));
                        rest = others;
                    }
                    _ => self.paragraph(&[], Place::Item, Some(mark)),
                }
            }
            self.blocks(rest, Place::Item, depth + 1);
            self.body.push_str("</text:list-item>");
        }
        self.body.push_str("</text:list>");
    }

    fn table(&mut self, table: &Table) {
        let columns = table.rows.iter().map(Vec::len).fold(table.head.len(), usize::max);
        if columns == 0 {
            return;
        }
        self.tables += 1;
        self.columns.insert(columns);
        let style = if std::mem::take(&mut self.pending_break) { "Tbl_pb" } else { "Tbl" };
        let _ = write!(
            self.body,
            "<table:table table:name=\"Table{}\" table:style-name=\"{style}\">\
             <table:table-column table:style-name=\"Tcol{columns}\" \
             table:number-columns-repeated=\"{columns}\"/>",
            self.tables
        );
        let saved =
            std::mem::replace(&mut self.max_w, (self.text_w / columns as f64 - 0.4).max(1.0));
        self.body.push_str("<table:table-header-rows>");
        self.row(&table.head, &table.align, columns, true);
        self.body.push_str("</table:table-header-rows>");
        for row in &table.rows {
            self.row(row, &table.align, columns, false);
        }
        self.max_w = saved;
        self.body.push_str("</table:table>");
    }

    fn row(&mut self, cells: &[Vec<Inline>], align: &[Align], columns: usize, head: bool) {
        self.body.push_str("<table:table-row>");
        let (cell, base, prefix) =
            if head { ("Th", "Table_20_Heading", "TH") } else { ("Tc", "Table_20_Contents", "TC") };
        for at in 0..columns {
            let style = self.cell_para(base, prefix, align.get(at).copied().unwrap_or_default());
            let inner = cells.get(at).map(|c| self.inlines(c, 0)).unwrap_or_default();
            let _ = write!(
                self.body,
                "<table:table-cell table:style-name=\"{cell}\" office:value-type=\"string\">\
                 <text:p text:style-name=\"{style}\">{inner}</text:p></table:table-cell>"
            );
        }
        self.body.push_str("</table:table-row>");
    }

    /// The paragraph style of a table cell: the table's own, or one with the
    /// column's alignment on it.
    fn cell_para(&mut self, base: &str, prefix: &str, align: Align) -> String {
        let value = match align {
            Align::None => return base.to_string(),
            Align::Left => "start",
            Align::Center => "center",
            Align::Right => "end",
        };
        let name = format!("{prefix}{}", align as u8);
        self.paras.entry(name.clone()).or_insert_with(|| {
            format!(
                "<style:style style:name=\"{name}\" style:family=\"paragraph\" \
                 style:parent-style-name=\"{base}\">\
                 <style:paragraph-properties fo:text-align=\"{value}\"/></style:style>"
            )
        });
        name
    }

    fn code(&mut self, lang: &str, text: &str) {
        self.sections += 1;
        let lang: String = lang
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '.' | '_' | '-'))
            .collect();
        let name = if lang.is_empty() {
            format!("Jatayu-Code-{}", self.sections)
        } else {
            format!("Jatayu-Code-{}-{lang}", self.sections)
        };
        let _ = write!(self.body, "<text:section text:name=\"{}\">", esc(&name));
        let lines: Vec<&str> = text.split('\n').collect();
        for (at, line) in lines.iter().enumerate() {
            let base = if at + 1 == lines.len() { "Code_Last" } else { "Preformatted_20_Text" };
            let style = self.para(base);
            let _ = write!(
                self.body,
                "<text:p text:style-name=\"{style}\">{}</text:p>",
                text_xml(line)
            );
        }
        self.body.push_str("</text:section>");
    }

    fn inlines(&mut self, inlines: &[Inline], depth: usize) -> String {
        let mut out = String::new();
        if depth > MAX_DEPTH {
            return out;
        }
        for inline in inlines {
            match inline {
                Inline::Text { text, style } => {
                    if text.is_empty() {
                        continue;
                    }
                    let inner = text_xml(text);
                    match bits(style) {
                        0 => out.push_str(&inner),
                        bits => {
                            self.texts.insert(bits);
                            let _ = write!(
                                out,
                                "<text:span text:style-name=\"T{bits}\">{inner}</text:span>"
                            );
                        }
                    }
                }
                Inline::Link { href, text } => {
                    let inner = self.inlines(text, depth + 1);
                    if is_real_link(href) {
                        let _ = write!(
                            out,
                            "<text:a xlink:type=\"simple\" xlink:href=\"{}\" \
                             text:style-name=\"Internet_20_link\" \
                             text:visited-style-name=\"Visited_Internet_Link\">{inner}</text:a>",
                            esc(href)
                        );
                    } else {
                        out.push_str(&inner);
                    }
                }
                Inline::Picture { key, alt } => out.push_str(&self.frame(key, alt, false)),
                Inline::Break => out.push_str("<text:line-break/>"),
            }
        }
        out
    }

    /// A picture in the text, as a frame anchored like a character. Nothing
    /// if there is no such picture.
    fn frame(&mut self, key: &str, alt: &str, alone: bool) -> String {
        let Some(picture) = self.pictures.get(key) else { return String::new() };
        let (width, height) = self.size_of(picture, alone);
        let next = self.images.len() + 1;
        let number = *self.images.entry(key.to_string()).or_insert(next);
        self.frames += 1;
        let title = if alt.is_empty() {
            String::new()
        } else {
            format!("<svg:title>{}</svg:title>", esc(alt))
        };
        format!(
            "<draw:frame draw:style-name=\"fr1\" draw:name=\"Image{}\" \
             text:anchor-type=\"as-char\" svg:width=\"{}\" svg:height=\"{}\" draw:z-index=\"0\">\
             <draw:image xlink:href=\"Pictures/image{number}.{}\" xlink:type=\"simple\" \
             xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>{title}</draw:frame>",
            self.frames,
            cm(width),
            cm(height),
            picture.extension()
        )
    }

    /// A picture's size on the page, in centimetres: as big as it is on a
    /// screen, no bigger than the text (or the column) is wide, and a
    /// picture alone no more than two thirds as tall as the text.
    fn size_of(&self, picture: &Picture, alone: bool) -> (f64, f64) {
        let (mut width, mut height) = if picture.width == 0 || picture.height == 0 {
            (10.0, 7.5)
        } else {
            (f64::from(picture.width) * CM_PER_PIXEL, f64::from(picture.height) * CM_PER_PIXEL)
        };
        let tall = if alone { self.text_h * 2.0 / 3.0 } else { self.text_h };
        let scale = (self.max_w / width).min(tall / height).min(1.0);
        width = (width * scale).max(0.1);
        height = (height * scale).max(0.1);
        (width, height)
    }

    fn content_xml(&self) -> String {
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <office:document-content {} office:version=\"1.3\">\
             <office:automatic-styles>",
            common::NAMESPACES
        );
        for &bits in &self.texts {
            out.push_str(&text_style(bits));
        }
        for xml in self.paras.values() {
            out.push_str(xml);
        }
        out.push_str(&common::list_styles());
        let width = cm(self.text_w);
        for (name, extra) in [("Tbl", ""), ("Tbl_pb", " fo:break-before=\"page\"")] {
            let _ = write!(
                out,
                "<style:style style:name=\"{name}\" style:family=\"table\">\
                 <style:table-properties style:width=\"{width}\" table:align=\"margins\" \
                 fo:margin-top=\"0.1cm\" fo:margin-bottom=\"0.3cm\"{extra}/></style:style>"
            );
        }
        for &columns in &self.columns {
            let _ = write!(
                out,
                "<style:style style:name=\"Tcol{columns}\" style:family=\"table-column\">\
                 <style:table-column-properties style:column-width=\"{}\"/></style:style>",
                cm(self.text_w / columns as f64)
            );
        }
        out.push_str(
            "<style:style style:name=\"Tc\" style:family=\"table-cell\">\
             <style:table-cell-properties fo:padding=\"0.1cm\" fo:border=\"0.5pt solid #9ca3af\"/>\
             </style:style>\
             <style:style style:name=\"Th\" style:family=\"table-cell\">\
             <style:table-cell-properties fo:padding=\"0.1cm\" fo:border=\"0.5pt solid #9ca3af\" \
             fo:background-color=\"#e5e7eb\"/></style:style>\
             <style:style style:name=\"fr1\" style:family=\"graphic\" \
             style:parent-style-name=\"Graphics\">\
             <style:graphic-properties style:vertical-pos=\"top\" style:vertical-rel=\"baseline\" \
             fo:padding=\"0cm\" fo:border=\"none\" style:wrap=\"none\"/></style:style>\
             </office:automatic-styles><office:body><office:text>",
        );
        out.push_str(&self.body);
        out.push_str("</office:text></office:body></office:document-content>");
        out
    }
}

/// Which of bold (1), italic (2), strike (4) and code (8) a run has.
fn bits(style: &Style) -> u8 {
    u8::from(style.bold)
        | u8::from(style.italic) << 1
        | u8::from(style.strike) << 2
        | u8::from(style.code) << 3
}

/// The automatic text style for a combination of [`bits`].
fn text_style(bits: u8) -> String {
    let parent = if bits & 8 != 0 { " style:parent-style-name=\"Source_20_Text\"" } else { "" };
    let mut props = String::new();
    if bits & 1 != 0 {
        props.push_str(
            " fo:font-weight=\"bold\" style:font-weight-asian=\"bold\" \
             style:font-weight-complex=\"bold\"",
        );
    }
    if bits & 2 != 0 {
        props.push_str(
            " fo:font-style=\"italic\" style:font-style-asian=\"italic\" \
             style:font-style-complex=\"italic\"",
        );
    }
    if bits & 4 != 0 {
        props.push_str(
            " style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\"",
        );
    }
    let props =
        if props.is_empty() { String::new() } else { format!("<style:text-properties{props}/>") };
    format!(
        "<style:style style:name=\"T{bits}\" style:family=\"text\"{parent}>{props}</style:style>"
    )
}

/// Whether a link goes anywhere outside the app.
fn is_real_link(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    ["http:", "https:", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
}

/// `text` as the content of a paragraph or a span. The format folds runs of
/// white space into one space, and drops it at the ends of a paragraph, so
/// every space but a single one between two words is written as `text:s`;
/// tabs and line breaks are elements.
pub(super) fn text_xml(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut plain = String::new();
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            ' ' => {
                let start = at;
                while at < chars.len() && chars[at] == ' ' {
                    at += 1;
                }
                let mut count = at - start;
                let between = start > 0
                    && at < chars.len()
                    && !matches!(chars[start - 1], '\t' | '\n' | '\r')
                    && !matches!(chars[at], '\t' | '\n' | '\r');
                if between {
                    plain.push(' ');
                    count -= 1;
                }
                if count > 0 {
                    out.push_str(&esc(&std::mem::take(&mut plain)));
                    if count == 1 {
                        out.push_str("<text:s/>");
                    } else {
                        let _ = write!(out, "<text:s text:c=\"{count}\"/>");
                    }
                }
                continue;
            }
            '\t' => {
                out.push_str(&esc(&std::mem::take(&mut plain)));
                out.push_str("<text:tab/>");
            }
            '\n' => {
                out.push_str(&esc(&std::mem::take(&mut plain)));
                out.push_str("<text:line-break/>");
            }
            '\r' => {}
            other => plain.push(other),
        }
        at += 1;
    }
    out.push_str(&esc(&plain));
    out
}
