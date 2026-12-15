//! A slide's words, both ways: Markdown blocks into OpenDocument text
//! (paragraphs, lists nested by level, spans, links, native tables) and
//! OpenDocument text back into blocks.
//!
//! Going out, a style is a character style named for its bits (`T3` is bold
//! and italic) written once into the automatic styles; a link is a
//! `text:a`; a table is a native Impress table in a frame of its own, so
//! this file's [`Writer::table`] only builds the table and its styles. Coming
//! back, styles are read by their properties (bold, italic, struck, a
//! fixed-width font), not by their names, so a presentation from LibreOffice
//! or PowerPoint is read the same way as one written here; only the few
//! paragraph styles this writer uses for a rule, a quote and a code block
//! are known by name.
//!
//! Whitespace follows OpenDocument: runs collapse unless written as
//! `text:s`, so a space that would be lost is always written that way.

use std::collections::{BTreeSet, HashMap, HashSet};

use roxmltree::{Document, Node};

use crate::documents::formats::markdown::{
    Align, Block, Inline, Item, List, Style, Table, plain_text,
};
use crate::documents::formats::package::esc;
use crate::documents::formats::zipped::{MAX_DEPTH, attr, children, is_named};

use super::Rect;

/// What an unticked and a ticked task's box are drawn as, since an
/// OpenDocument list item has no check box of its own.
const TASK_OPEN: &str = "\u{2610} ";
const TASK_DONE: &str = "\u{2611} ";

/// The most columns and rows of one table, and nodes of one presentation,
/// read back.
const MAX_COLUMNS: usize = 100;
const MAX_ROWS: usize = 1000;
const NODE_BUDGET: usize = 400_000;

const BOLD: u8 = 1;
const ITALIC: u8 = 2;
const STRIKE: u8 = 4;
const CODE: u8 = 8;

fn bits_of(style: &Style) -> u8 {
    (u8::from(style.bold) * BOLD)
        | (u8::from(style.italic) * ITALIC)
        | (u8::from(style.strike) * STRIKE)
        | (u8::from(style.code) * CODE)
}

fn style_of(bits: u8) -> Style {
    Style {
        bold: bits & BOLD != 0,
        italic: bits & ITALIC != 0,
        strike: bits & STRIKE != 0,
        code: bits & CODE != 0,
    }
}

/// Whether a link is one that goes somewhere outside the app.
fn is_web(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    ["http:", "https:", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
}

// ---- writing ----------------------------------------------------------------

/// Blocks being written as text, and the styles they asked for.
pub(super) struct Writer {
    /// The paragraph style of plain paragraphs: the body's, or a picture
    /// caption's.
    pub body: &'static str,
    used: BTreeSet<u8>,
    /// Automatic styles of the tables written so far.
    table_styles: String,
    tables: usize,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    pub fn new() -> Self {
        Self { body: "JBody", used: BTreeSet::new(), table_styles: String::new(), tables: 0 }
    }

    /// The automatic styles everything written so far needs.
    pub fn automatic_styles(&self) -> String {
        let mut out = String::new();
        for bits in &self.used {
            out.push_str(&format!(
                "<style:style style:name=\"T{bits}\" style:family=\"text\">\
                 <style:text-properties"
            ));
            if bits & BOLD != 0 {
                out.push_str(
                    " fo:font-weight=\"bold\" style:font-weight-asian=\"bold\" \
                     style:font-weight-complex=\"bold\"",
                );
            }
            if bits & ITALIC != 0 {
                out.push_str(
                    " fo:font-style=\"italic\" style:font-style-asian=\"italic\" \
                     style:font-style-complex=\"italic\"",
                );
            }
            if bits & STRIKE != 0 {
                out.push_str(
                    " style:text-line-through-style=\"solid\" \
                     style:text-line-through-type=\"single\"",
                );
            }
            if bits & CODE != 0 {
                out.push_str(" fo:font-family=\"Consolas\"");
            }
            out.push_str("/></style:style>");
        }
        out.push_str(&self.table_styles);
        out
    }

    /// `blocks` as the content of a text box. Tables are left to
    /// [`Writer::table`]: a slide's table is a frame of its own.
    pub fn blocks(&mut self, blocks: &[Block], out: &mut String) {
        for block in blocks {
            match block {
                Block::Heading { level, text } => {
                    out.push_str(&format!(
                        "<text:h text:style-name=\"JHeading\" text:outline-level=\"{}\">",
                        (*level).clamp(1, 6)
                    ));
                    self.inlines(text, out, false);
                    out.push_str("</text:h>");
                }
                Block::Paragraph(text) => self.paragraph(self.body, text, out),
                Block::List(list) => self.list(list, out),
                Block::Table(_) | Block::PageBreak => {}
                Block::Code { text, .. } => {
                    out.push_str("<text:p text:style-name=\"JCodeBlock\">");
                    spaced(text, out);
                    out.push_str("</text:p>");
                }
                Block::Quote(inner) => self.quote(inner, out),
                Block::Rule => out.push_str("<text:p text:style-name=\"JRule\"/>"),
            }
        }
    }

    /// A quote is a paragraph a block of it, set in the quote style.
    fn quote(&mut self, blocks: &[Block], out: &mut String) {
        for block in blocks {
            match block {
                Block::Paragraph(text) | Block::Heading { text, .. } => {
                    self.paragraph("JQuote", text, out)
                }
                Block::List(list) => {
                    for item in &list.items {
                        if let Some(Block::Paragraph(text)) = item.blocks.first() {
                            self.paragraph("JQuote", text, out);
                        }
                    }
                }
                Block::Quote(inner) => self.quote(inner, out),
                Block::Code { text, .. } => {
                    out.push_str("<text:p text:style-name=\"JQuote\">");
                    spaced(text, out);
                    out.push_str("</text:p>");
                }
                Block::Table(_) | Block::Rule | Block::PageBreak => {}
            }
        }
    }

    fn paragraph(&mut self, style: &str, text: &[Inline], out: &mut String) {
        out.push_str(&format!("<text:p text:style-name=\"{style}\">"));
        self.inlines(text, out, false);
        out.push_str("</text:p>");
    }

    fn list(&mut self, list: &List, out: &mut String) {
        let style = if list.start.is_some() { "JNumbers" } else { "JBullets" };
        out.push_str(&format!("<text:list text:style-name=\"{style}\">"));
        for (at, item) in list.items.iter().enumerate() {
            let start = match list.start {
                Some(n) if at == 0 && n != 1 => format!(" text:start-value=\"{n}\""),
                _ => String::new(),
            };
            out.push_str(&format!("<text:list-item{start}>"));
            self.item(item, out);
            out.push_str("</text:list-item>");
        }
        out.push_str("</text:list>");
    }

    fn item(&mut self, item: &Item, out: &mut String) {
        let mark = match item.task {
            Some(true) => TASK_DONE,
            Some(false) => TASK_OPEN,
            None => "",
        };
        let mut first = true;
        for block in &item.blocks {
            match block {
                Block::Paragraph(text) | Block::Heading { text, .. } => {
                    out.push_str(&format!("<text:p text:style-name=\"{}\">", self.body));
                    if first {
                        out.push_str(mark);
                    }
                    self.inlines(text, out, false);
                    out.push_str("</text:p>");
                }
                Block::List(list) => {
                    if first && !mark.is_empty() {
                        out.push_str(&format!(
                            "<text:p text:style-name=\"{}\">{mark}</text:p>",
                            self.body
                        ));
                    }
                    self.list(list, out);
                }
                other => {
                    if first && !mark.is_empty() {
                        out.push_str(&format!(
                            "<text:p text:style-name=\"{}\">{mark}</text:p>",
                            self.body
                        ));
                    }
                    self.blocks(std::slice::from_ref(other), out);
                }
            }
            first = false;
        }
        if first {
            out.push_str(&format!("<text:p text:style-name=\"{}\">{mark}</text:p>", self.body));
        }
    }

    /// Runs of text, each in its style. Inside a link there is no link.
    fn inlines(&mut self, inlines: &[Inline], out: &mut String, in_link: bool) {
        for inline in inlines {
            match inline {
                Inline::Text { text, style } => self.run(text, bits_of(style), out),
                Inline::Link { href, text } => {
                    if is_web(href) && !in_link {
                        // As Impress writes its own: the span outside, coloured,
                        // and the link inside it.
                        out.push_str(&format!(
                            "<text:span text:style-name=\"JLink\"><text:a \
                             xlink:type=\"simple\" xlink:href=\"{}\">",
                            esc(href.trim())
                        ));
                        self.inlines(text, out, true);
                        out.push_str("</text:a></text:span>");
                    } else {
                        self.inlines(text, out, in_link);
                    }
                }
                Inline::Picture { alt, .. } => self.run(alt, 0, out),
                Inline::Break => out.push_str("<text:line-break/>"),
            }
        }
    }

    fn run(&mut self, text: &str, bits: u8, out: &mut String) {
        if text.is_empty() {
            return;
        }
        if bits == 0 {
            spaced(text, out);
            return;
        }
        self.used.insert(bits);
        out.push_str(&format!("<text:span text:style-name=\"T{bits}\">"));
        spaced(text, out);
        out.push_str("</text:span>");
    }

    /// A native table, in a frame of its own at `area`.
    pub fn table(&mut self, table: &Table, area: Rect, out: &mut String) {
        self.tables += 1;
        let id = self.tables;
        let columns = table
            .rows
            .iter()
            .map(Vec::len)
            .chain([table.head.len()])
            .max()
            .unwrap_or(1)
            .clamp(1, MAX_COLUMNS);
        let width = area.w;
        self.table_styles.push_str(&format!(
            "<style:style style:name=\"JTbl{id}\" style:family=\"table\">\
             <style:table-properties style:width=\"{width:.2}cm\" table:align=\"left\"/>\
             </style:style>\
             <style:style style:name=\"JTblCol{id}\" style:family=\"table-column\">\
             <style:table-column-properties style:column-width=\"{:.2}cm\"/></style:style>",
            width / columns as f64
        ));
        out.push_str(&format!(
            "<draw:frame draw:name=\"Table {id}\" draw:style-name=\"JPlain\" {}>\
             <table:table table:name=\"Table{id}\" table:style-name=\"JTbl{id}\">\
             <table:table-column table:style-name=\"JTblCol{id}\" \
             table:number-columns-repeated=\"{columns}\"/>",
            area.attrs()
        ));
        // Impress draws no `table-header-rows`, so the heading is a row like
        // the others, known by its cells' style.
        if !table.head.is_empty() {
            self.row(&table.head, &table.align, columns, true, out);
        }
        for row in table.rows.iter().take(MAX_ROWS) {
            self.row(row, &table.align, columns, false, out);
        }
        out.push_str("</table:table></draw:frame>");
    }

    fn row(
        &mut self,
        cells: &[Vec<Inline>],
        align: &[Align],
        columns: usize,
        head: bool,
        out: &mut String,
    ) {
        out.push_str("<table:table-row>");
        let empty = Vec::new();
        for column in 0..columns {
            let suffix = match align.get(column).copied().unwrap_or_default() {
                Align::None => "",
                Align::Left => "L",
                Align::Center => "C",
                Align::Right => "R",
            };
            let (boxed, style) = if head {
                ("JCellHeadBox", format!("JCellHead{suffix}"))
            } else {
                ("JCellBox", format!("JCell{suffix}"))
            };
            out.push_str(&format!(
                "<table:table-cell table:style-name=\"{boxed}\" office:value-type=\"string\">"
            ));
            self.paragraph(&style, cells.get(column).unwrap_or(&empty), out);
            out.push_str("</table:table-cell>");
        }
        out.push_str("</table:table-row>");
    }
}

/// `text` as the content of a paragraph or span: tabs and line breaks as
/// their elements, and every space that XML's whitespace rules would lose
/// as `text:s`.
pub(super) fn spaced(text: &str, out: &mut String) {
    let chars: Vec<char> = text.chars().collect();
    let mut plain = String::new();
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '\n' => {
                out.push_str(&esc(&std::mem::take(&mut plain)));
                out.push_str("<text:line-break/>");
                at += 1;
            }
            '\t' => {
                out.push_str(&esc(&std::mem::take(&mut plain)));
                out.push_str("<text:tab/>");
                at += 1;
            }
            ' ' => {
                let run = chars[at..].iter().take_while(|c| **c == ' ').count();
                let between = at > 0
                    && at + run < chars.len()
                    && !matches!(chars[at - 1], '\n' | '\t')
                    && !matches!(chars[at + run], '\n' | '\t');
                if run == 1 && between {
                    plain.push(' ');
                } else {
                    out.push_str(&esc(&std::mem::take(&mut plain)));
                    out.push_str(&format!("<text:s text:c=\"{run}\"/>"));
                }
                at += run;
            }
            c => {
                plain.push(c);
                at += 1;
            }
        }
    }
    out.push_str(&esc(&plain));
}

/// Words of `text` (title, subtitle, a note's line) as the content of a
/// paragraph.
pub(super) fn plain_paragraph(style: &str, text: &str, out: &mut String) {
    out.push_str(&format!("<text:p text:style-name=\"{style}\">"));
    spaced(text, out);
    out.push_str("</text:p>");
}

/// A rough height in centimetres of `blocks` set in `width` centimetres, to
/// leave room for a table under the words above it.
pub(super) fn height_of(blocks: &[Block], width: f64) -> f64 {
    let per_line = (width * 3.6).max(10.0);
    let lines = |chars: usize, indent: f64| -> f64 {
        let room = (per_line - indent * 3.6).max(8.0);
        (chars as f64 / room).ceil().max(1.0)
    };
    let mut height = 0.0;
    for block in blocks {
        height += match block {
            Block::Heading { text, .. } => 1.2 * lines(plain_text(text).chars().count(), 0.0),
            Block::Paragraph(text) => 0.95 * lines(plain_text(text).chars().count(), 0.0),
            Block::List(list) => list_height(list, 1.0, per_line),
            Block::Code { text, .. } => 0.8 * text.lines().count().max(1) as f64,
            Block::Quote(inner) => height_of(inner, width - 0.8),
            Block::Rule => 0.5,
            Block::Table(_) | Block::PageBreak => 0.0,
        };
    }
    height
}

fn list_height(list: &List, depth: f64, per_line: f64) -> f64 {
    let mut height = 0.0;
    for item in &list.items {
        for block in &item.blocks {
            height += match block {
                Block::Paragraph(text) | Block::Heading { text, .. } => {
                    let room = (per_line - depth * 3.2).max(8.0);
                    0.95 * (plain_text(text).chars().count() as f64 / room).ceil().max(1.0)
                }
                Block::List(inner) => list_height(inner, depth + 1.0, per_line),
                _ => 0.95,
            };
        }
    }
    height
}

// ---- reading ------------------------------------------------------------------

/// Reads text out of a presentation: the styles it declares, and how much of
/// it has been read, so that a hostile file cannot go on forever.
pub(super) struct Reader {
    /// A character style's bits, by name.
    text: HashMap<String, u8>,
    /// Paragraph styles' alignment, by name.
    align: HashMap<String, Align>,
    /// The list styles whose first level is numbered.
    numbered: HashSet<String>,
    budget: usize,
}

impl Reader {
    /// The styles declared by `content` and, when there is one, `styles`.
    pub fn new(content: &Document<'_>, styles: Option<&Document<'_>>) -> Self {
        let mut own: HashMap<String, (u8, Option<String>)> = HashMap::new();
        let mut align = HashMap::new();
        let mut numbered = HashSet::new();
        for doc in std::iter::once(content).chain(styles) {
            for node in doc.descendants().filter(|n| n.is_element()) {
                match node.tag_name().name() {
                    "style" => {
                        let Some(name) = attr(&node, "name") else { continue };
                        let mut bits = 0;
                        for props in node.children().filter(|n| is_named(n, "text-properties")) {
                            bits |= property_bits(&props);
                        }
                        let parent = attr(&node, "parent-style-name").map(str::to_string);
                        own.entry(name.to_string()).or_insert((bits, parent));
                        let found = node
                            .children()
                            .find(|n| is_named(n, "paragraph-properties"))
                            .and_then(|p| attr(&p, "text-align"));
                        match found {
                            Some("start" | "left") => {
                                align.insert(name.to_string(), Align::Left);
                            }
                            Some("center") => {
                                align.insert(name.to_string(), Align::Center);
                            }
                            Some("end" | "right") => {
                                align.insert(name.to_string(), Align::Right);
                            }
                            _ => {}
                        }
                    }
                    "list-style" => {
                        let Some(name) = attr(&node, "name") else { continue };
                        let first = node.children().find(|n| n.is_element());
                        if first.is_some_and(|n| is_named(&n, "list-level-style-number")) {
                            numbered.insert(name.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        // A style is what it says and what its parents say; a chain is short
        // and a loop in a hostile file is cut off.
        let mut text = HashMap::new();
        for name in own.keys() {
            let mut bits = 0;
            let mut at = Some(name.as_str());
            for _ in 0..8 {
                let Some(current) = at else { break };
                let Some((own_bits, parent)) = own.get(current) else { break };
                bits |= own_bits;
                at = parent.as_deref();
            }
            if bits != 0 {
                text.insert(name.clone(), bits);
            }
        }
        Self { text, align, numbered, budget: NODE_BUDGET }
    }

    fn spend(&mut self) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        true
    }

    /// The blocks of the text inside `node`: its paragraphs, headings, lists
    /// and tables, looking into a frame and its text box.
    pub fn blocks(&mut self, node: Node<'_, '_>, depth: usize) -> Vec<Block> {
        let mut out = Vec::new();
        self.collect(node, &mut out, depth);
        out
    }

    fn collect(&mut self, node: Node<'_, '_>, out: &mut Vec<Block>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in children(node) {
            if !self.spend() {
                return;
            }
            match child.tag_name().name() {
                "p" => self.paragraph(child, out),
                "h" => {
                    let level = attr(&child, "outline-level")
                        .and_then(|v| v.parse::<u8>().ok())
                        .unwrap_or(1)
                        .clamp(1, 6);
                    let text = self.inlines_of(child);
                    if !text.is_empty() {
                        out.push(Block::Heading { level, text });
                    }
                }
                "list" => {
                    if let Some(list) = self.list(child, depth + 1) {
                        out.push(Block::List(list));
                    }
                }
                "frame" | "text-box" | "section" => self.collect(child, out, depth + 1),
                "table" => {
                    if let Some(table) = self.table(child) {
                        out.push(Block::Table(table));
                    }
                }
                _ => {}
            }
        }
    }

    fn paragraph(&mut self, node: Node<'_, '_>, out: &mut Vec<Block>) {
        match attr(&node, "style-name") {
            Some("JRule") => out.push(Block::Rule),
            Some("JCodeBlock") => {
                out.push(Block::Code { lang: String::new(), text: self.flat(node) });
            }
            Some("JQuote") => {
                let text = self.inlines_of(node);
                let paragraph = Block::Paragraph(text);
                match out.last_mut() {
                    Some(Block::Quote(inner)) => inner.push(paragraph),
                    _ => out.push(Block::Quote(vec![paragraph])),
                }
            }
            _ => {
                let text = self.inlines_of(node);
                if !text.is_empty() {
                    out.push(Block::Paragraph(text));
                }
            }
        }
    }

    fn list(&mut self, node: Node<'_, '_>, depth: usize) -> Option<List> {
        if depth > MAX_DEPTH {
            return None;
        }
        let numbered = attr(&node, "style-name").is_some_and(|s| self.numbered.contains(s));
        let mut start = numbered.then_some(1);
        let mut items = Vec::new();
        for (at, item) in node
            .children()
            .filter(|n| is_named(n, "list-item") || is_named(n, "list-header"))
            .enumerate()
        {
            if !self.spend() {
                break;
            }
            if at == 0
                && numbered
                && let Some(n) = attr(&item, "start-value").and_then(|v| v.parse::<u64>().ok())
            {
                start = Some(n);
            }
            let mut blocks = Vec::new();
            for child in children(item) {
                match child.tag_name().name() {
                    "list" => {
                        if let Some(list) = self.list(child, depth + 1) {
                            blocks.push(Block::List(list));
                        }
                    }
                    "p" | "h" => {
                        let text = self.inlines_of(child);
                        if !text.is_empty() {
                            blocks.push(Block::Paragraph(text));
                        }
                    }
                    _ => {}
                }
            }
            let task = take_task(&mut blocks);
            items.push(Item { task, blocks });
        }
        (!items.is_empty()).then_some(List { start, items })
    }

    /// A table's rows: the header rows' first row (or, without any, the first
    /// row) as the heading.
    pub fn table(&mut self, node: Node<'_, '_>) -> Option<Table> {
        let mut rows: Vec<Node<'_, '_>> = Vec::new();
        for child in node.children().filter(|n| n.is_element()) {
            match child.tag_name().name() {
                "table-header-rows" => {
                    rows.extend(child.children().filter(|n| is_named(n, "table-row")));
                }
                "table-rows" => rows.extend(child.children().filter(|n| is_named(n, "table-row"))),
                "table-row" => rows.push(child),
                _ => {}
            }
            if rows.len() > MAX_ROWS {
                break;
            }
        }
        let mut grid: Vec<Vec<Vec<Inline>>> = Vec::new();
        // A table written here without a heading starts with a body cell.
        let mut headless = false;
        let mut align: Vec<Align> = Vec::new();
        for (at, row) in rows.into_iter().take(MAX_ROWS).enumerate() {
            let mut cells = Vec::new();
            for cell in row
                .children()
                .filter(|n| is_named(n, "table-cell") || is_named(n, "covered-table-cell"))
            {
                if !self.spend() {
                    break;
                }
                if at == 0 && cells.is_empty() {
                    headless = attr(&cell, "style-name") == Some("JCellBox");
                }
                let times = attr(&cell, "number-columns-repeated")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, MAX_COLUMNS);
                let mut text: Vec<Inline> = Vec::new();
                let mut first_style = None;
                for p in children(cell).into_iter().filter(|n| is_named(n, "p")) {
                    let line = self.inlines_of(p);
                    first_style = first_style.or(attr(&p, "style-name"));
                    if line.is_empty() {
                        continue;
                    }
                    if !text.is_empty() {
                        text.push(Inline::Break);
                    }
                    text.extend(line);
                }
                for _ in 0..times {
                    if cells.len() >= MAX_COLUMNS {
                        break;
                    }
                    if at == 0 {
                        align.push(
                            first_style
                                .and_then(|s| self.align.get(s).copied())
                                .unwrap_or_default(),
                        );
                    }
                    cells.push(text.clone());
                }
            }
            grid.push(cells);
        }
        let width = grid.iter().map(Vec::len).max()?;
        for row in &mut grid {
            row.resize(width, Vec::new());
        }
        align.resize(width, Align::None);
        let mut rows = grid.into_iter();
        let head = if headless { Vec::new() } else { rows.next()? };
        Some(Table { align, head, rows: rows.collect() })
    }

    /// The inline runs of a paragraph, adjacent runs in one style joined.
    fn inlines_of(&mut self, node: Node<'_, '_>) -> Vec<Inline> {
        let mut out = Vec::new();
        self.inlines(node, 0, &mut out, 0);
        out
    }

    fn inlines(&mut self, node: Node<'_, '_>, bits: u8, out: &mut Vec<Inline>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in node.children() {
            if !self.spend() {
                return;
            }
            if child.is_text() {
                push_text(out, &collapse(child.text().unwrap_or_default()), bits);
                continue;
            }
            if !child.is_element() {
                continue;
            }
            match child.tag_name().name() {
                "s" => {
                    let count = attr(&child, "c")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 1000);
                    push_text(out, &" ".repeat(count), bits);
                }
                "tab" => push_text(out, "\t", bits),
                "line-break" => out.push(Inline::Break),
                "span" => {
                    let more = attr(&child, "style-name")
                        .and_then(|s| self.text.get(s))
                        .copied()
                        .unwrap_or(0);
                    self.inlines(child, bits | more, out, depth + 1);
                }
                "a" => {
                    let mut inner = Vec::new();
                    self.inlines(child, bits, &mut inner, depth + 1);
                    match attr(&child, "href") {
                        Some(href) if is_web(href) && !inner.is_empty() => {
                            out.push(Inline::Link { href: href.trim().to_string(), text: inner });
                        }
                        _ => {
                            for inline in inner {
                                push_inline(out, inline);
                            }
                        }
                    }
                }
                "note" | "annotation" | "annotation-end" | "tracked-changes" | "bookmark"
                | "bookmark-start" | "bookmark-end" => {}
                _ => self.inlines(child, bits, out, depth + 1),
            }
        }
    }

    /// The words of a paragraph (or of every paragraph under `node`), one
    /// line each, as the text they are: a line break is a new line.
    pub fn plain(&mut self, node: Node<'_, '_>) -> String {
        let mut lines = Vec::new();
        self.lines(node, &mut lines, 0);
        lines.join("\n")
    }

    fn lines(&mut self, node: Node<'_, '_>, out: &mut Vec<String>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in children(node) {
            if !self.spend() {
                return;
            }
            match child.tag_name().name() {
                "p" | "h" => out.push(self.flat(child)),
                "frame" | "text-box" | "list" | "list-item" | "list-header" | "section" => {
                    self.lines(child, out, depth + 1)
                }
                _ => {}
            }
        }
    }

    /// One paragraph's words without styles.
    fn flat(&mut self, node: Node<'_, '_>) -> String {
        let mut out = String::new();
        self.flat_into(node, &mut out, 0);
        out
    }

    fn flat_into(&mut self, node: Node<'_, '_>, out: &mut String, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in node.children() {
            if !self.spend() {
                return;
            }
            if child.is_text() {
                out.push_str(&collapse(child.text().unwrap_or_default()));
            } else if child.is_element() {
                match child.tag_name().name() {
                    "s" => {
                        let count = attr(&child, "c")
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 1000);
                        out.push_str(&" ".repeat(count));
                    }
                    "tab" => out.push('\t'),
                    "line-break" => out.push('\n'),
                    "note" | "annotation" | "annotation-end" => {}
                    _ => self.flat_into(child, out, depth + 1),
                }
            }
        }
    }
}

/// Bold, italic, struck and fixed-width, from a style's text properties.
fn property_bits(props: &Node<'_, '_>) -> u8 {
    let mut bits = 0;
    if attr(props, "font-weight")
        .is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600))
    {
        bits |= BOLD;
    }
    if attr(props, "font-style").is_some_and(|s| matches!(s, "italic" | "oblique")) {
        bits |= ITALIC;
    }
    if attr(props, "text-line-through-style").is_some_and(|s| s != "none") {
        bits |= STRIKE;
    }
    let font = attr(props, "font-family").or_else(|| attr(props, "font-name")).unwrap_or_default();
    let font = font.to_ascii_lowercase();
    if ["consolas", "courier", "mono"].iter().any(|f| font.contains(f)) {
        bits |= CODE;
    }
    bits
}

/// Runs of white space as one space: what OpenDocument means by them.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\r') {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

fn push_text(out: &mut Vec<Inline>, text: &str, bits: u8) {
    if text.is_empty() {
        return;
    }
    let style = style_of(bits);
    if let Some(Inline::Text { text: last, style: before }) = out.last_mut()
        && *before == style
    {
        last.push_str(text);
        return;
    }
    out.push(Inline::Text { text: text.to_string(), style });
}

fn push_inline(out: &mut Vec<Inline>, inline: Inline) {
    match inline {
        Inline::Text { text, style } => push_text(out, &text, bits_of(&style)),
        other => out.push(other),
    }
}

/// If the first paragraph of an item starts with a task's box, take it off
/// and say which it was.
fn take_task(blocks: &mut Vec<Block>) -> Option<bool> {
    let Some(Block::Paragraph(text)) = blocks.first_mut() else { return None };
    let Some(Inline::Text { text: first, .. }) = text.first_mut() else { return None };
    let done = if first.starts_with(TASK_DONE) {
        true
    } else if first.starts_with(TASK_OPEN) {
        false
    } else {
        return None;
    };
    first.drain(..TASK_DONE.len());
    if first.is_empty() {
        text.remove(0);
    }
    if text.is_empty() {
        blocks.remove(0);
    }
    Some(done)
}
