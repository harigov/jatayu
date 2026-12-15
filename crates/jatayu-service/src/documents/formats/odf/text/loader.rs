//! An OpenDocument text read back into blocks, for changing it.
//!
//! A file this app wrote is read exactly: its quotes and code blocks are the
//! sections [`super::writer`] named, its page breaks the paragraphs that
//! start a page, its task boxes the first character of an item. A file from
//! LibreOffice or Word is read as far as the blocks can hold it: headings by
//! their style, followed through its parents to `styles.xml` (a converter's
//! "Title" paragraph whose automatic style's parent is "Heading 1" is still a
//! heading -- the trap [`super::super::heading_styles`] knows), lists by
//! `text:list` and the list style's kind of level, tables by their first row,
//! pictures by the frame that holds them, quotations and preformatted
//! paragraphs by their paragraph style. What it cannot hold -- comments,
//! tracked changes, footnotes, text boxes, charts, merged cells, headers and
//! footers -- is noted in `left_out`, for the person to be told before it is
//! written again without them.
//!
//! Every loop over the file is bounded: by [`MAX_DEPTH`] for nesting, by a
//! budget of blocks for length, and by the `authoring` limits for tables.

use std::collections::HashMap;

use jatayu_core::authoring::{MAX_COLUMNS, MAX_ROWS, Paper, Picture, Pictures};
use roxmltree::Node;

use super::sheet::{Class, Sheet};
use crate::documents::formats::ParseError;
use crate::documents::formats::markdown::{Align, Block, Inline, Item, List, Style, Table};
use crate::documents::formats::odf::{self, heading_styles};
use crate::documents::formats::zipped::{Archive, MAX_DEPTH, attr, children, dom, is_named};

/// How many blocks, items and rows one file may give before the rest is left
/// out: far more than a person reads, far fewer than a hostile file can ask.
const BUDGET: usize = MAX_ROWS;

/// How deep blocks nest in a file before the rest is left out: lists in
/// lists in quotes in cells. A person's document is a handful deep; each
/// level is a few stack frames, and a file is not trusted with the stack.
const MAX_NEST: usize = 16;

/// The most pictures taken out of one file.
const MAX_PICTURES: usize = 500;

/// Spaces `text:s` may stand for at once.
const MAX_SPACES: usize = 10_000;

/// What the file says about itself, and what could be made of its words.
pub(super) struct Read {
    pub blocks: Vec<Block>,
    pub pictures: Pictures,
    pub title: String,
    pub paper: Paper,
    /// What it holds that blocks cannot.
    pub left_out: Vec<String>,
}

pub(super) fn read(bytes: &[u8]) -> Result<Read, ParseError> {
    let (mut zip, content) = odf::open(bytes, "text", "an OpenDocument text document")?;
    let doc = dom(&content)?;
    let named_text = zip.xml("styles.xml").ok().flatten().unwrap_or_default();
    let named = dom(&named_text).ok();
    let headings = heading_styles(&doc, named.as_ref());
    let sheet = Sheet::read(&doc, named.as_ref());
    let paper = named.as_ref().map_or(Paper::A4, paper_of);
    let mut left_out = Vec::new();
    if let Some(named) = &named
        && has_header_or_footer_text(named)
    {
        left_out.push("headers and footers".to_string());
    }
    let (blocks, pictures, noted) = {
        let mut loader = Loader {
            sheet: &sheet,
            headings: &headings,
            zip: &mut zip,
            pictures: Pictures::new(),
            picture_ids: HashMap::new(),
            noted: Vec::new(),
            budget: BUDGET,
            seen: false,
            list_style: None,
            list_depth: 0,
        };
        let blocks = match odf_body(&doc) {
            Some(text) => {
                let mut blocks = loader.blocks(text, Mode::default(), 0);
                if loader.budget == 0 {
                    loader.note("the rest of it, which is very long");
                }
                blocks.shrink_to_fit();
                blocks
            }
            None => Vec::new(),
        };
        (blocks, loader.pictures, loader.noted)
    };
    left_out.extend(noted);
    let title = odf::meta_of(&mut zip).title;
    Ok(Read { blocks, pictures, title, paper, left_out })
}

fn odf_body<'a, 'i>(doc: &'a roxmltree::Document<'i>) -> Option<Node<'a, 'i>> {
    doc.root_element()
        .children()
        .find(|n| is_named(n, "body"))
        .and_then(|b| b.children().find(|n| is_named(n, "text")))
}

/// The paper of the first page layout: Letter if its short side is nearer
/// Letter's than A4's.
fn paper_of(styles: &roxmltree::Document<'_>) -> Paper {
    let sides = styles
        .descendants()
        .find(|n| is_named(n, "page-layout-properties") && attr(n, "page-width").is_some())
        .and_then(|n| {
            Some((length_mm(attr(&n, "page-width")?)?, length_mm(attr(&n, "page-height")?)?))
        });
    match sides {
        Some((width, height))
            if (width.min(height) - 215.9).abs() < (width.min(height) - 210.0).abs() =>
        {
            Paper::Letter
        }
        _ => Paper::A4,
    }
}

/// A length such as `21.000cm`, `210mm`, `8.5in` or `595pt`, in millimetres.
fn length_mm(text: &str) -> Option<f64> {
    let text = text.trim();
    let at = text.find(|c: char| c.is_ascii_alphabetic())?;
    let value: f64 = text[..at].parse().ok()?;
    match &text[at..] {
        "cm" => Some(value * 10.0),
        "mm" => Some(value),
        "in" => Some(value * 25.4),
        "pt" => Some(value * 25.4 / 72.0),
        _ => None,
    }
}

/// Whether a header or a footer holds anything but a page number.
fn has_header_or_footer_text(styles: &roxmltree::Document<'_>) -> bool {
    styles
        .descendants()
        .filter(|n| {
            matches!(
                n.tag_name().name(),
                "header"
                    | "footer"
                    | "header-left"
                    | "footer-left"
                    | "header-first"
                    | "footer-first"
            )
        })
        .any(|part| {
            part.descendants().filter(|n| n.is_text()).any(|text| {
                let in_field = text
                    .ancestors()
                    .any(|a| matches!(a.tag_name().name(), "page-number" | "page-count"));
                !in_field && !text.text().unwrap_or("").trim().is_empty()
            })
        })
}

/// Where in the text blocks are being read.
#[derive(Clone, Copy, Default)]
struct Mode {
    /// Inside a list item, where a paragraph is never a heading or a quote.
    list: bool,
    /// Inside one of this app's quote sections.
    quote: bool,
}

/// Paragraphs that a style makes a quotation or code, gathered until
/// something else comes, to be one block.
enum Gather {
    Nothing,
    Quote(Vec<Block>),
    Code(Vec<String>),
}

impl Gather {
    fn flush(&mut self, out: &mut Vec<Block>) {
        match std::mem::replace(self, Gather::Nothing) {
            Gather::Nothing => {}
            Gather::Quote(blocks) => out.push(Block::Quote(blocks)),
            Gather::Code(lines) => {
                out.push(Block::Code { lang: String::new(), text: lines.join("\n") });
            }
        }
    }
}

struct Loader<'s, 'z> {
    sheet: &'s Sheet,
    headings: &'s HashMap<String, u8>,
    zip: &'s mut Archive<'z>,
    pictures: Pictures,
    /// A picture's part, as the file names it, and its number.
    picture_ids: HashMap<String, usize>,
    noted: Vec<String>,
    budget: usize,
    /// Something has been read, so a page break now is not the first page's.
    seen: bool,
    list_style: Option<String>,
    list_depth: usize,
}

impl Loader<'_, '_> {
    fn note(&mut self, what: &str) {
        if !self.noted.iter().any(|n| n == what) {
            self.noted.push(what.to_string());
        }
    }

    /// The blocks inside `node`, in order.
    fn blocks(&mut self, node: Node<'_, '_>, mode: Mode, depth: usize) -> Vec<Block> {
        let mut out = Vec::new();
        if depth > MAX_NEST {
            self.note("what is nested deeper than it can be read");
            return out;
        }
        let mut gather = Gather::Nothing;
        for child in children(node) {
            if self.budget == 0 {
                break;
            }
            self.budget -= 1;
            match child.tag_name().name() {
                "h" => self.text_block(child, true, mode, &mut gather, &mut out),
                "p" => self.text_block(child, false, mode, &mut gather, &mut out),
                "list" => {
                    gather.flush(&mut out);
                    if let Some(list) = self.list(child, mode, depth) {
                        self.push_hoisting(&mut out, Block::List(list));
                    }
                }
                "table" => {
                    gather.flush(&mut out);
                    let breaks = attr(&child, "style-name")
                        .is_some_and(|name| self.sheet.breaks("table", name));
                    if let Some(table) = self.table(child, depth) {
                        if breaks && self.seen {
                            out.push(Block::PageBreak);
                        }
                        self.seen = true;
                        out.push(Block::Table(table));
                    }
                }
                "section" => {
                    gather.flush(&mut out);
                    self.section(child, mode, depth, &mut out);
                }
                "frame" => {
                    gather.flush(&mut out);
                    if let Some(picture) = self.frame(child) {
                        self.seen = true;
                        out.push(Block::Paragraph(vec![picture]));
                    }
                }
                "numbered-paragraph" => {
                    gather.flush(&mut out);
                    let inner = self.blocks(child, Mode { list: true, ..mode }, depth + 1);
                    out.extend(inner);
                }
                "tracked-changes" => self.note("tracked changes"),
                "table-of-content" | "illustration-index" | "table-index" | "object-index"
                | "user-index" | "alphabetical-index" | "bibliography" => {
                    self.note("a table of contents or an index");
                }
                "g" | "custom-shape" | "line" | "rect" | "ellipse" | "polygon" | "path" => {
                    self.note("drawings");
                }
                _ => {}
            }
        }
        gather.flush(&mut out);
        out
    }

    /// `block`, after the page break that starts it if it begins with one:
    /// the break belongs before a list or a quote, not inside its first item.
    fn push_hoisting(&mut self, out: &mut Vec<Block>, block: Block) {
        let mut one = vec![block];
        if take_break(&mut one) {
            out.push(Block::PageBreak);
        }
        self.seen = true;
        out.extend(one);
    }

    /// A `text:h` or `text:p`.
    fn text_block(
        &mut self,
        node: Node<'_, '_>,
        is_heading: bool,
        mode: Mode,
        gather: &mut Gather,
        out: &mut Vec<Block>,
    ) {
        let style = attr(&node, "style-name").unwrap_or("");
        let inlines = self.inline_content(node);
        let blank = is_blank(&inlines);
        let heading = if is_heading {
            let level = attr(&node, "outline-level").and_then(|v| v.parse::<u8>().ok());
            Some(level.unwrap_or(1).clamp(1, 6))
        } else if mode.list {
            None
        } else {
            self.headings.get(style).copied()
        };
        let class = if mode.list || mode.quote || heading.is_some() {
            Class::Normal
        } else {
            self.sheet.class(style)
        };
        let breaks = self.sheet.breaks("paragraph", style);
        // A paragraph that starts a page is a page break first, and a blank
        // one that does is only that.
        if breaks && self.seen {
            gather.flush(out);
            out.push(Block::PageBreak);
        }
        if let Some(level) = heading.filter(|_| !blank) {
            gather.flush(out);
            self.seen = true;
            out.push(Block::Heading { level, text: inlines });
            return;
        }
        match class {
            Class::Rule if blank => {
                gather.flush(out);
                self.seen = true;
                out.push(Block::Rule);
            }
            Class::Quote if !blank => {
                self.seen = true;
                match gather {
                    Gather::Quote(blocks) => blocks.push(Block::Paragraph(inlines)),
                    other => {
                        other.flush(out);
                        *other = Gather::Quote(vec![Block::Paragraph(inlines)]);
                    }
                }
            }
            Class::Code => {
                // A blank line is part of code that goes on, and nothing
                // where there is none.
                if blank && !matches!(gather, Gather::Code(_)) {
                    return;
                }
                self.seen = true;
                let line = code_text(&inlines);
                match gather {
                    Gather::Code(lines) => lines.push(line),
                    other => {
                        other.flush(out);
                        *other = Gather::Code(vec![line]);
                    }
                }
            }
            _ if !blank => {
                gather.flush(out);
                self.seen = true;
                out.push(Block::Paragraph(inlines));
            }
            _ => {}
        }
    }

    /// A section: this app's own quote or code, or else only a holder.
    fn section(&mut self, node: Node<'_, '_>, mode: Mode, depth: usize, out: &mut Vec<Block>) {
        let name = attr(&node, "name").unwrap_or("");
        if name.starts_with("Jatayu-Quote-") {
            let inner = self.blocks(node, Mode { quote: true, ..mode }, depth + 1);
            if !inner.is_empty() {
                self.push_hoisting(out, Block::Quote(inner));
            }
        } else if let Some(rest) = name.strip_prefix("Jatayu-Code-") {
            let lang = rest.split_once('-').map_or("", |(_, lang)| lang).to_string();
            let mut lines = Vec::new();
            let mut breaks = false;
            for line in children(node).into_iter().filter(|n| is_named(n, "p")) {
                breaks |= lines.is_empty()
                    && attr(&line, "style-name").is_some_and(|s| self.sheet.breaks("paragraph", s));
                lines.push(code_text(&self.inline_content(line)));
            }
            if breaks && self.seen {
                out.push(Block::PageBreak);
            }
            self.seen = true;
            out.push(Block::Code { lang, text: lines.join("\n") });
        } else {
            let inner = self.blocks(node, mode, depth + 1);
            out.extend(inner);
        }
    }

    fn list(&mut self, node: Node<'_, '_>, mode: Mode, depth: usize) -> Option<List> {
        let own = attr(&node, "style-name").map(str::to_string);
        let style = own.or_else(|| self.list_style.clone());
        self.list_depth += 1;
        let (numbered, level_start) =
            style.as_deref().map_or((false, 1), |s| self.sheet.list_level(s, self.list_depth));
        let saved = std::mem::replace(&mut self.list_style, style);
        let mut start = None;
        let mut items = Vec::new();
        for item in
            node.children().filter(|n| is_named(n, "list-item") || is_named(n, "list-header"))
        {
            if self.budget == 0 {
                break;
            }
            self.budget -= 1;
            if items.is_empty() {
                start = attr(&item, "start-value").and_then(|v| v.parse::<u64>().ok());
            }
            let mut blocks = self.blocks(item, Mode { list: true, ..mode }, depth + 1);
            let task = take_task(&mut blocks);
            if !blocks.is_empty() || task.is_some() {
                items.push(Item { task, blocks });
            }
        }
        self.list_style = saved;
        self.list_depth -= 1;
        (!items.is_empty())
            .then(|| List { start: numbered.then_some(start.unwrap_or(level_start)), items })
    }

    fn table(&mut self, node: Node<'_, '_>, depth: usize) -> Option<Table> {
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        self.rows(node, &mut rows, depth);
        while rows.last().is_some_and(|row| row.iter().all(|c| c.inlines.is_empty())) {
            rows.pop();
        }
        let width = rows.iter().map(Vec::len).max()?;
        if width == 0 {
            return None;
        }
        let mut cells: Vec<Vec<Cell>> = rows
            .into_iter()
            .map(|mut row| {
                row.resize_with(width, Cell::default);
                row
            })
            .collect();
        let head = cells.remove(0);
        // A column's alignment is the first row's under the head, which is
        // plain where the head is centred by the program's own style.
        let align = (0..width)
            .map(|at| cells.first().map_or(head[at].align, |row| row[at].align))
            .collect();
        Some(Table {
            align,
            head: head.into_iter().map(|c| c.inlines).collect(),
            rows: cells.into_iter().map(|r| r.into_iter().map(|c| c.inlines).collect()).collect(),
        })
    }

    fn rows(&mut self, node: Node<'_, '_>, rows: &mut Vec<Vec<Cell>>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in node.children().filter(|n| n.is_element()) {
            if self.budget == 0 {
                return;
            }
            match child.tag_name().name() {
                "table-row" => {
                    self.budget -= 1;
                    let row = self.row(child, depth);
                    let repeat = repeats(&child, "number-rows-repeated", 1_000);
                    for _ in 0..repeat {
                        if rows.len() >= MAX_ROWS || self.budget == 0 {
                            break;
                        }
                        self.budget -= 1;
                        rows.push(row.clone());
                    }
                }
                "table-header-rows" | "table-rows" | "table-row-group" => {
                    self.rows(child, rows, depth + 1);
                }
                _ => {}
            }
        }
    }

    fn row(&mut self, node: Node<'_, '_>, depth: usize) -> Vec<Cell> {
        let mut cells: Vec<Cell> = Vec::new();
        for child in node
            .children()
            .filter(|n| is_named(n, "table-cell") || is_named(n, "covered-table-cell"))
        {
            let covered = is_named(&child, "covered-table-cell");
            if covered
                || attr(&child, "number-columns-spanned").is_some_and(|v| v != "1")
                || attr(&child, "number-rows-spanned").is_some_and(|v| v != "1")
            {
                self.note("merged cells");
            }
            let cell = if covered { Cell::default() } else { self.cell(child, depth) };
            let repeat = repeats(&child, "number-columns-repeated", MAX_COLUMNS);
            // A long run of empty cells is the program filling out the row.
            if cell.inlines.is_empty() && repeat > 64 {
                continue;
            }
            for _ in 0..repeat {
                if cells.len() >= MAX_COLUMNS {
                    return cells;
                }
                cells.push(cell.clone());
            }
        }
        cells
    }

    /// A cell's words, its paragraphs joined by line breaks.
    fn cell(&mut self, node: Node<'_, '_>, depth: usize) -> Cell {
        let mut paragraphs: Vec<(Vec<Inline>, Align)> = Vec::new();
        self.cell_paragraphs(node, &mut paragraphs, depth);
        let align = paragraphs.first().map_or(Align::None, |p| p.1);
        let mut inlines = Vec::new();
        for (at, (paragraph, _)) in paragraphs.into_iter().enumerate() {
            if at > 0 {
                inlines.push(Inline::Break);
            }
            inlines.extend(paragraph);
        }
        Cell { inlines, align }
    }

    fn cell_paragraphs(
        &mut self,
        node: Node<'_, '_>,
        out: &mut Vec<(Vec<Inline>, Align)>,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in children(node) {
            match child.tag_name().name() {
                "p" | "h" => {
                    let inlines = self.inline_content(child);
                    if !is_blank(&inlines) {
                        let align =
                            attr(&child, "style-name").map_or(Align::None, |s| self.sheet.align(s));
                        out.push((inlines, align));
                    }
                }
                "list" | "list-item" | "list-header" | "section" => {
                    self.cell_paragraphs(child, out, depth + 1);
                }
                "table" => self.note("tables inside tables"),
                _ => {}
            }
        }
    }

    // ---- inline content ---------------------------------------------------

    fn inline_content(&mut self, node: Node<'_, '_>) -> Vec<Inline> {
        let mut runs = Runs::new();
        self.inlines(node, Style::default(), &mut runs, 0);
        runs.finish()
    }

    fn inlines(&mut self, node: Node<'_, '_>, style: Style, runs: &mut Runs, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in node.children() {
            if child.is_text() {
                runs.raw(child.text().unwrap_or(""), style);
                continue;
            }
            if !child.is_element() {
                continue;
            }
            match child.tag_name().name() {
                "s" => {
                    let count =
                        attr(&child, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
                    runs.explicit(&" ".repeat(count.min(MAX_SPACES)), style);
                }
                "tab" => runs.explicit("\t", style),
                "line-break" => runs.line_break(),
                "span" => {
                    let inner = self.sheet.text(attr(&child, "style-name"), style);
                    self.inlines(child, inner, runs, depth + 1);
                }
                "a" => {
                    let href = attr(&child, "href").unwrap_or("").trim().to_string();
                    let start = runs.out.len();
                    let floor = std::mem::replace(&mut runs.floor, start);
                    self.inlines(child, style, runs, depth + 1);
                    runs.floor = floor;
                    let inner = runs.out.split_off(start);
                    if is_real_link(&href) && !inner.is_empty() {
                        runs.out.push(Inline::Link { href, text: inner });
                    } else {
                        for inline in inner {
                            runs.push(inline);
                        }
                    }
                }
                "frame" => {
                    if let Some(picture) = self.frame(child) {
                        runs.push(picture);
                    }
                }
                "note" => self.note("footnotes and endnotes"),
                "annotation" => self.note("comments"),
                "object" | "object-ole" => self.note("charts and embedded objects"),
                "g" | "custom-shape" | "line" | "rect" | "ellipse" | "polygon" | "path" => {
                    self.note("drawings");
                }
                // Not words: marks, numbers and fields that count pages.
                "annotation-end"
                | "bookmark"
                | "bookmark-start"
                | "bookmark-end"
                | "reference-mark"
                | "reference-mark-start"
                | "reference-mark-end"
                | "soft-page-break"
                | "number"
                | "page-number"
                | "page-count"
                | "ruby-text"
                | "change"
                | "change-start"
                | "change-end"
                | "tracked-changes" => {}
                _ => self.inlines(child, style, runs, depth + 1),
            }
        }
    }

    /// A frame holding a picture, as the picture; nothing for any other
    /// frame (and a note of what it was).
    fn frame(&mut self, node: Node<'_, '_>) -> Option<Inline> {
        let parts: Vec<Node<'_, '_>> = node.children().filter(|n| n.is_element()).collect();
        if parts.iter().any(|n| is_named(n, "text-box")) {
            self.note("text boxes");
            return None;
        }
        if parts.iter().any(|n| is_named(n, "object") || is_named(n, "object-ole")) {
            self.note("charts and embedded objects");
            return None;
        }
        let href = attr(parts.iter().find(|n| is_named(n, "image"))?, "href")?.trim().to_string();
        if href.is_empty() || href.contains("://") {
            return None;
        }
        let name = href.trim_start_matches("./").to_ascii_lowercase();
        let number = match self.picture_ids.get(&name) {
            Some(number) => *number,
            None => {
                if self.picture_ids.len() >= MAX_PICTURES {
                    return None;
                }
                let bytes = self.zip.read(&href).ok().flatten()?;
                let number = self.picture_ids.len() + 1;
                self.picture_ids.insert(name.clone(), number);
                self.pictures.insert(
                    format!("picture:{number}"),
                    Picture { mime: mime_of(&name).to_string(), bytes, width: 0, height: 0 },
                );
                number
            }
        };
        let words = |tag: &str| {
            parts
                .iter()
                .find(|n| is_named(n, tag))
                .map(|n| {
                    n.descendants()
                        .filter(|t| t.is_text())
                        .filter_map(|t| t.text())
                        .collect::<String>()
                })
                .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|t| !t.is_empty())
        };
        let alt = words("title").or_else(|| words("desc")).unwrap_or_default();
        Some(Inline::Picture { key: format!("picture:{number}"), alt })
    }
}

#[derive(Clone, Default)]
struct Cell {
    inlines: Vec<Inline>,
    align: Align,
}

/// A repeat count in the file, at least one and no more than `most`.
fn repeats(node: &Node<'_, '_>, name: &str, most: usize) -> usize {
    attr(node, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, most)
}

fn mime_of(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        "emf" => "image/emf",
        "wmf" => "image/wmf",
        _ => "application/octet-stream",
    }
}

fn is_real_link(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    ["http:", "https:", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
}

/// Nothing to read: no picture and nothing but white space.
fn is_blank(inlines: &[Inline]) -> bool {
    inlines.iter().all(|inline| match inline {
        Inline::Text { text, .. } => text.trim().is_empty(),
        Inline::Link { text, .. } => is_blank(text),
        Inline::Picture { .. } => false,
        Inline::Break => true,
    })
}

/// A line of code: its text, with a line break as a new line.
fn code_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::Link { text, .. } => out.push_str(&code_text(text)),
            Inline::Break => out.push('\n'),
            Inline::Picture { .. } => {}
        }
    }
    out
}

/// Take a page break that opens `blocks` out of them, however deep in the
/// first quote or the first item it is.
fn take_break(blocks: &mut Vec<Block>) -> bool {
    if matches!(blocks.first(), Some(Block::PageBreak)) {
        blocks.remove(0);
        return true;
    }
    match blocks.first_mut() {
        Some(Block::Quote(inner)) => take_break(inner),
        Some(Block::List(list)) => {
            list.items.first_mut().is_some_and(|item| take_break(&mut item.blocks))
        }
        _ => false,
    }
}

/// An item that starts with a task's box: the box taken off its text, and
/// whether it was ticked.
fn take_task(blocks: &mut Vec<Block>) -> Option<bool> {
    let Some(Block::Paragraph(inlines)) = blocks.first_mut() else { return None };
    let Some(Inline::Text { text, .. }) = inlines.first_mut() else { return None };
    let done = if text.starts_with(super::writer::TICKED) {
        true
    } else if text.starts_with(super::writer::UNTICKED) {
        false
    } else {
        return None;
    };
    // Both boxes are three bytes and a space.
    let mark = super::writer::TICKED.len();
    text.drain(..mark);
    if text.is_empty() {
        inlines.remove(0);
    }
    if inlines.is_empty() {
        blocks.remove(0);
    }
    Some(done)
}

/// The runs of a paragraph being gathered, folding white space as the format
/// says: a run of it is one space, and none at the start or the end.
struct Runs {
    out: Vec<Inline>,
    /// The first run that may be joined to the last: a link's words are not
    /// joined to the words before it.
    floor: usize,
    /// The last character is white space (or nothing has come yet).
    space: bool,
    /// The last character is a space folded out of the file's own white
    /// space, which the end of the paragraph drops.
    folded: bool,
}

impl Runs {
    fn new() -> Self {
        Self { out: Vec::new(), floor: 0, space: true, folded: false }
    }

    fn push(&mut self, inline: Inline) {
        match inline {
            Inline::Text { text, style } => self.append(&text, style),
            other => {
                self.out.push(other);
                self.space = false;
                self.folded = false;
            }
        }
    }

    fn append(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        if self.out.len() > self.floor
            && let Some(Inline::Text { text: last, style: before }) = self.out.last_mut()
            && *before == style
        {
            last.push_str(text);
            return;
        }
        self.out.push(Inline::Text { text: text.to_string(), style });
    }

    /// Text from the file as it is written in the XML.
    fn raw(&mut self, text: &str, style: Style) {
        let mut buf = String::new();
        for ch in text.chars() {
            if matches!(ch, ' ' | '\t' | '\n' | '\r') {
                if !self.space {
                    buf.push(' ');
                    self.space = true;
                    self.folded = true;
                }
            } else {
                buf.push(ch);
                self.space = false;
                self.folded = false;
            }
        }
        self.append(&buf, style);
    }

    /// Spaces and tabs the file says outright.
    fn explicit(&mut self, text: &str, style: Style) {
        self.append(text, style);
        if !text.is_empty() {
            self.space = true;
            self.folded = false;
        }
    }

    fn line_break(&mut self) {
        self.trim_folded();
        self.out.push(Inline::Break);
        self.space = true;
    }

    fn trim_folded(&mut self) {
        if std::mem::take(&mut self.folded)
            && let Some(Inline::Text { text, .. }) = self.out.last_mut()
        {
            text.pop();
            if text.is_empty() {
                self.out.pop();
            }
        }
    }

    fn finish(mut self) -> Vec<Inline> {
        self.trim_folded();
        self.out
    }
}
