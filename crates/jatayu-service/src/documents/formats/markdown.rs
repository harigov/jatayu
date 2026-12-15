//! A text document's Markdown as a tree of blocks: what every writer of a
//! text format draws from, and what every loader builds before printing it
//! back as Markdown.
//!
//! [`parse`] reads CommonMark with GitHub's tables, strikethrough and task
//! lists (through `pulldown-cmark`), plus two things of this app's own: a
//! picture is `![words](files:<id>)` or `![words](picture:<n>)` (see
//! [`jatayu_core::authoring`]), and a line holding only
//! [`jatayu_core::authoring::PAGE_BREAK`] starts a new page. Raw HTML in the
//! Markdown becomes text, shown as written and never run; footnotes,
//! headings' ids and math are not read.
//!
//! [`print`] writes blocks back as Markdown in one canonical spelling:
//! `#` headings, `**bold**`, `*italic*`, `~~struck~~`, `` `code` ``, `-`
//! bullets and `1.` numbers indented by four spaces a level, pipe tables,
//! fenced code. `print(&parse(print(&blocks)))` is `print(&blocks)`: what a
//! loader prints is what the next edit finds again.

use jatayu_core::authoring::PAGE_BREAK;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// One block of a document.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// `level` from 1 to 6.
    Heading {
        level: u8,
        text: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    List(List),
    Table(Table),
    /// A fenced or indented code block: its text without the final newline,
    /// and the language named after the fence, if any.
    Code {
        lang: String,
        text: String,
    },
    Quote(Vec<Block>),
    /// A horizontal rule (`---`).
    Rule,
    /// [`PAGE_BREAK`]: what follows starts a new page.
    PageBreak,
}

/// A bulleted or numbered list.
#[derive(Debug, Clone, PartialEq)]
pub struct List {
    /// The first item's number for a numbered list; `None` for bullets.
    pub start: Option<u64>,
    pub items: Vec<Item>,
}

/// One item of a list: its blocks (most often one paragraph, then perhaps a
/// list nested under it), and whether it is a task's box, ticked or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

/// A table: one row of headings and the rows under it, each row a cell a
/// column (short rows are padded with empty cells), and each column's
/// alignment.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub align: Vec<Align>,
    pub head: Vec<Vec<Inline>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

/// A run of a block's text.
#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    /// Words in one style. Adjacent runs of the same style are joined.
    Text { text: String, style: Style },
    /// A link: where it goes and what it says. A `files:` link (to a file
    /// in Files, which means nothing outside the app) is kept as a link
    /// here; each writer decides what it becomes.
    Link { href: String, text: Vec<Inline> },
    /// A picture: its key (`files:<id>` or `picture:<n>`) and its words.
    /// A paragraph holding only a picture is how a picture stands alone.
    Picture { key: String, alt: String },
    /// A hard line break inside the block.
    Break,
}

/// How a run of text is set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    /// Inline code: set in a fixed-width font.
    pub code: bool,
}

impl Inline {
    /// Plain words in the plain style.
    pub fn plain(text: impl Into<String>) -> Inline {
        Inline::Text { text: text.into(), style: Style::default() }
    }
}

/// The words of `inlines`, without their styles: a link's text, a picture's
/// words, a break as a space.
pub fn plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::Link { text, .. } => out.push_str(&plain_text(text)),
            Inline::Picture { alt, .. } => out.push_str(alt),
            Inline::Break => out.push(' '),
        }
    }
    out
}

/// If `inlines` is a picture standing alone (whitespace aside), its key and
/// words.
pub fn lone_picture(inlines: &[Inline]) -> Option<(&str, &str)> {
    let mut found = None;
    for inline in inlines {
        match inline {
            Inline::Picture { key, alt } if found.is_none() => {
                found = Some((key.as_str(), alt.as_str()))
            }
            Inline::Text { text, .. } if text.trim().is_empty() => {}
            Inline::Break => {}
            _ => return None,
        }
    }
    found
}

// ---- reading ---------------------------------------------------------------

/// How many quotes and lists may nest before what is inside is read as if it
/// were not nested. A stranger's file can nest as deep as it likes, and both
/// the walk that prints and the writers that draw the tree recurse.
const MAX_NEST: usize = 32;

/// Read `markdown` into blocks. Never fails: what is not understood is text.
pub fn parse(markdown: &str) -> Vec<Block> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut reader = Reader::default();
    reader.frames.push(Frame::Root(Vec::new()));
    for event in Parser::new_ext(markdown, options) {
        reader.event(event);
    }
    reader.finish()
}

/// A container that is being filled.
enum Frame {
    Root(Vec<Block>),
    Quote(Vec<Block>),
    List { start: Option<u64>, items: Vec<Item> },
    Item { task: Option<bool>, blocks: Vec<Block> },
}

/// A table as it is read.
struct TableRead {
    align: Vec<Align>,
    head: Vec<Vec<Inline>>,
    rows: Vec<Vec<Vec<Inline>>>,
    row: Vec<Vec<Inline>>,
}

/// A code block as it is read.
struct CodeRead {
    lang: String,
    text: String,
}

#[derive(Default)]
struct Reader {
    frames: Vec<Frame>,
    /// The words of the text block being read (a paragraph, a heading, a
    /// table cell, or an item that holds its words with no paragraph).
    inline: Vec<Inline>,
    /// How many of bold, italic and strike are open.
    open: [u32; 3],
    /// Links open: where each goes, and the words before it.
    links: Vec<(String, Vec<Inline>)>,
    /// Pictures open (they can nest in their words): key and words so far.
    images: Vec<(String, String)>,
    heading: Option<u8>,
    code: Option<CodeRead>,
    html: Option<String>,
    table: Option<TableRead>,
    in_head: bool,
    /// For each list, quote and item opened: whether a frame was made.
    made: Vec<bool>,
}

impl Reader {
    fn style(&self) -> Style {
        Style {
            bold: self.open[0] > 0,
            italic: self.open[1] > 0,
            strike: self.open[2] > 0,
            code: false,
        }
    }

    fn event(&mut self, event: Event<'_>) {
        if !self.images.is_empty() {
            return self.in_image(event);
        }
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(end) => self.end(end),
            Event::Text(text) => {
                if let Some(code) = &mut self.code {
                    code.text.push_str(&text);
                } else if let Some(html) = &mut self.html {
                    html.push_str(&text);
                } else {
                    self.push_text(&text, self.style());
                }
            }
            Event::Code(text) => {
                let style = Style { code: true, ..self.style() };
                self.push_text(&text, style);
            }
            Event::Html(text) => match &mut self.html {
                Some(html) => html.push_str(&text),
                None => self.push_text(&text, self.style()),
            },
            Event::InlineHtml(text) => self.push_text(&text, self.style()),
            Event::SoftBreak => self.push_text(" ", self.style()),
            Event::HardBreak => self.inline.push(Inline::Break),
            Event::Rule => {
                self.flush();
                self.push_block(Block::Rule);
            }
            Event::TaskListMarker(done) => {
                if let Some(Frame::Item { task, .. }) = self.frames.last_mut() {
                    *task = Some(done);
                }
            }
            // Footnotes, math and the rest are not asked for; their words, if
            // any, arrive as text.
            _ => {}
        }
    }

    /// Inside a picture's words only the words count.
    fn in_image(&mut self, event: Event<'_>) {
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                self.images.push((dest_url.to_string(), String::new()));
            }
            Event::End(TagEnd::Image) => {
                let Some((key, alt)) = self.images.pop() else { return };
                match self.images.last_mut() {
                    Some((_, outer)) => outer.push_str(&alt),
                    None => self.inline.push(Inline::Picture { key, alt }),
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, alt)) = self.images.last_mut() {
                    alt.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, alt)) = self.images.last_mut() {
                    alt.push(' ');
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {}
            Tag::Heading { level, .. } => {
                self.flush();
                self.heading = Some(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                });
            }
            Tag::BlockQuote(_) => {
                self.flush();
                let made = self.frames.len() < MAX_NEST;
                self.made.push(made);
                if made {
                    self.frames.push(Frame::Quote(Vec::new()));
                }
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info.trim().to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some(CodeRead { lang, text: String::new() });
            }
            Tag::HtmlBlock => {
                self.flush();
                self.html = Some(String::new());
            }
            Tag::List(start) => {
                self.flush();
                let made = self.frames.len() < MAX_NEST;
                self.made.push(made);
                if made {
                    self.frames.push(Frame::List { start, items: Vec::new() });
                }
            }
            Tag::Item => {
                self.flush();
                // An item of a list that was not made is not made either:
                // what is in it joins the container around it.
                let made = self.made.last().copied().unwrap_or(false);
                self.made.push(made);
                if made {
                    self.frames.push(Frame::Item { task: None, blocks: Vec::new() });
                }
            }
            Tag::Table(aligns) => {
                self.flush();
                let align = aligns
                    .iter()
                    .map(|a| match a {
                        Alignment::None => Align::None,
                        Alignment::Left => Align::Left,
                        Alignment::Center => Align::Center,
                        Alignment::Right => Align::Right,
                    })
                    .collect();
                self.table =
                    Some(TableRead { align, head: Vec::new(), rows: Vec::new(), row: Vec::new() });
            }
            Tag::TableHead => self.in_head = true,
            Tag::TableRow => {}
            Tag::TableCell => self.inline.clear(),
            Tag::Emphasis => self.open[1] += 1,
            Tag::Strong => self.open[0] += 1,
            Tag::Strikethrough => self.open[2] += 1,
            Tag::Link { dest_url, .. } => {
                let outer = std::mem::take(&mut self.inline);
                self.links.push((dest_url.to_string(), outer));
            }
            Tag::Image { dest_url, .. } => {
                self.images.push((dest_url.to_string(), String::new()));
            }
            _ => {}
        }
    }

    fn end(&mut self, end: TagEnd) {
        match end {
            TagEnd::Paragraph => {
                let words = self.take_words();
                if !words.is_empty() {
                    self.push_block(Block::Paragraph(words));
                }
            }
            TagEnd::Heading(_) => {
                let text = self.take_words();
                let level = self.heading.take().unwrap_or(1);
                self.push_block(Block::Heading { level, text });
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                if self.made.pop().unwrap_or(false)
                    && let Some(Frame::Quote(blocks)) = self.frames.pop()
                {
                    self.push_block(Block::Quote(blocks));
                }
            }
            TagEnd::CodeBlock => {
                if let Some(CodeRead { lang, mut text }) = self.code.take() {
                    if text.ends_with('\n') {
                        text.pop();
                    }
                    self.push_block(Block::Code { lang, text });
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(html) = self.html.take() {
                    self.html_block(&html);
                }
            }
            TagEnd::List(_) => {
                self.flush();
                if self.made.pop().unwrap_or(false)
                    && let Some(Frame::List { start, items }) = self.frames.pop()
                    && !items.is_empty()
                {
                    self.push_block(Block::List(List { start, items }));
                }
            }
            TagEnd::Item => {
                self.flush();
                if self.made.pop().unwrap_or(false)
                    && let Some(Frame::Item { task, blocks }) = self.frames.pop()
                    && let Some(Frame::List { items, .. }) = self.frames.last_mut()
                {
                    items.push(Item { task, blocks });
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.push_block(Block::Table(table.finish()));
                }
            }
            TagEnd::TableHead => {
                self.in_head = false;
                if let Some(table) = &mut self.table {
                    table.head = std::mem::take(&mut table.row);
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = &mut self.table {
                    let row = std::mem::take(&mut table.row);
                    table.rows.push(row);
                }
            }
            TagEnd::TableCell => {
                let words = self.take_words();
                if let Some(table) = &mut self.table {
                    table.row.push(words);
                }
            }
            TagEnd::Emphasis => self.open[1] = self.open[1].saturating_sub(1),
            TagEnd::Strong => self.open[0] = self.open[0].saturating_sub(1),
            TagEnd::Strikethrough => self.open[2] = self.open[2].saturating_sub(1),
            TagEnd::Link => {
                if let Some((href, outer)) = self.links.pop() {
                    let text = std::mem::replace(&mut self.inline, outer);
                    self.inline.push(Inline::Link { href, text });
                }
            }
            _ => {}
        }
    }

    /// A raw HTML block: the page break if that is all it is, else its
    /// words as written (never as markup), a line to a line.
    fn html_block(&mut self, html: &str) {
        if html.trim() == PAGE_BREAK {
            self.push_block(Block::PageBreak);
            return;
        }
        let mut words = Vec::new();
        for line in html.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if !words.is_empty() {
                words.push(Inline::Break);
            }
            words.push(Inline::plain(line));
        }
        if !words.is_empty() {
            self.push_block(Block::Paragraph(words));
        }
    }

    fn push_text(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        if let Some(Inline::Text { text: last, style: s }) = self.inline.last_mut()
            && *s == style
        {
            last.push_str(text);
            return;
        }
        self.inline.push(Inline::Text { text: text.to_owned(), style });
    }

    /// The words gathered so far, trimmed at both ends.
    fn take_words(&mut self) -> Vec<Inline> {
        let mut words = std::mem::take(&mut self.inline);
        trim_ends(&mut words);
        words
    }

    /// Words that were gathered with no paragraph around them (a tight list
    /// item's) become a paragraph before the next block goes in.
    fn flush(&mut self) {
        if self.table.is_some() || !self.links.is_empty() {
            return;
        }
        let words = self.take_words();
        if !words.is_empty() {
            self.push_block(Block::Paragraph(words));
        }
    }

    fn push_block(&mut self, block: Block) {
        match self.frames.last_mut() {
            Some(Frame::Root(blocks) | Frame::Quote(blocks) | Frame::Item { blocks, .. }) => {
                blocks.push(block);
            }
            // A block straight inside a list cannot happen; keep it anyway.
            Some(Frame::List { items, .. }) => items.push(Item { task: None, blocks: vec![block] }),
            None => {}
        }
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush();
        while self.frames.len() > 1 {
            // Containers left open by a stream that ended early.
            match self.frames.pop() {
                Some(Frame::Quote(blocks)) => self.push_block(Block::Quote(blocks)),
                Some(Frame::List { start, items }) if !items.is_empty() => {
                    self.push_block(Block::List(List { start, items }));
                }
                Some(Frame::Item { task, blocks }) => {
                    if let Some(Frame::List { items, .. }) = self.frames.last_mut() {
                        items.push(Item { task, blocks });
                    }
                }
                _ => {}
            }
        }
        match self.frames.pop() {
            Some(Frame::Root(blocks)) => blocks,
            _ => Vec::new(),
        }
    }
}

impl TableRead {
    /// Every row as wide as the table: short ones padded, long ones cut.
    fn finish(self) -> Table {
        let columns = self.align.len().max(self.head.len());
        let fit = |mut row: Vec<Vec<Inline>>| {
            row.resize_with(columns, Vec::new);
            row
        };
        let mut align = self.align;
        align.resize(columns, Align::None);
        Table { align, head: fit(self.head), rows: self.rows.into_iter().map(fit).collect() }
    }
}

/// Take whitespace and breaks off both ends of a run of words.
fn trim_ends(words: &mut Vec<Inline>) {
    loop {
        match words.last_mut() {
            Some(Inline::Break) => {
                words.pop();
            }
            Some(Inline::Text { text, .. }) => {
                let kept = text.trim_end().len();
                text.truncate(kept);
                if text.is_empty() {
                    words.pop();
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
    loop {
        match words.first_mut() {
            Some(Inline::Break) => {
                words.remove(0);
            }
            Some(Inline::Text { text, .. }) => {
                let rest = text.trim_start();
                if rest.len() != text.len() {
                    *text = rest.to_owned();
                }
                if text.is_empty() {
                    words.remove(0);
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
}

// ---- writing ---------------------------------------------------------------

/// Write `blocks` as Markdown, in the canonical spelling the module doc
/// describes, ending with one newline.
pub fn print(blocks: &[Block]) -> String {
    let lines = block_lines(blocks, false);
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The lines of `blocks`, one blank line between blocks. In an item, a list
/// straight under its paragraph is not set apart, so a tight list stays one.
fn block_lines(blocks: &[Block], in_item: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // Two lists side by side would be read as one, so the second uses the
    // other bullet (or the other bracket on its numbers).
    let mut flip = false;
    let mut previous: Option<&Block> = None;
    for block in blocks {
        let list_kind = match block {
            Block::List(list) => Some(list.start.is_some()),
            _ => None,
        };
        flip = match (previous, list_kind) {
            (Some(Block::List(before)), Some(kind)) if before.start.is_some() == kind => !flip,
            _ => false,
        };
        let lines = one_block(block, flip);
        if lines.is_empty() {
            continue;
        }
        if let Some(before) = previous
            && !out.is_empty()
        {
            // Only a bullet, or a number that starts at 1, can begin
            // straight under a paragraph.
            let tight = in_item
                && matches!(before, Block::Paragraph(_) | Block::Heading { .. })
                && matches!(block, Block::List(list) if list.start.is_none_or(|n| n == 1));
            if !tight {
                out.push(String::new());
            }
        }
        out.extend(lines);
        previous = Some(block);
    }
    out
}

fn one_block(block: &Block, flip: bool) -> Vec<String> {
    match block {
        Block::Heading { level, text } => {
            let level = usize::from((*level).clamp(1, 6));
            let words = inline_text(text, Where::Heading);
            let marks = "#".repeat(level);
            vec![if words.is_empty() { marks } else { format!("{marks} {words}") }]
        }
        Block::Paragraph(words) => {
            let text = inline_text(words, Where::Paragraph);
            if text.trim().is_empty() {
                Vec::new()
            } else {
                text.split('\n').map(str::to_owned).collect()
            }
        }
        Block::List(list) => list_lines(list, flip),
        Block::Table(table) => table_lines(table),
        Block::Code { lang, text } => code_lines(lang, text),
        Block::Quote(blocks) => {
            let inner = block_lines(blocks, false);
            if inner.is_empty() {
                return vec![">".to_owned()];
            }
            inner
                .into_iter()
                .map(|line| if line.is_empty() { ">".to_owned() } else { format!("> {line}") })
                .collect()
        }
        Block::Rule => vec!["---".to_owned()],
        Block::PageBreak => vec![PAGE_BREAK.to_owned()],
    }
}

fn list_lines(list: &List, flip: bool) -> Vec<String> {
    let mut out = Vec::new();
    for (n, item) in list.items.iter().enumerate() {
        let marker = match list.start {
            None => (if flip { "*" } else { "-" }).to_owned(),
            Some(start) => {
                let number = start.saturating_add(n as u64);
                format!("{number}{}", if flip { ")" } else { "." })
            }
        };
        let indent = " ".repeat(marker.len().max(3) + 1);
        let mut inner = block_lines(&item.blocks, true);
        let mut box_text = String::new();
        if let Some(done) = item.task {
            box_text = format!("[{}]", if done { "x" } else { " " });
        }
        // The first line shares the marker's line when it is words, a
        // heading, a table, a quote or a rule; a list or a code block starts
        // on the line below, where its own indentation is exact.
        let on_marker = matches!(
            item.blocks.first(),
            Some(
                Block::Paragraph(_)
                    | Block::Heading { .. }
                    | Block::Table(_)
                    | Block::Quote(_)
                    | Block::Rule
            )
        );
        let mut first = marker.clone();
        if !box_text.is_empty() {
            first.push(' ');
            first.push_str(&box_text);
        }
        if on_marker && !inner.is_empty() {
            let mut line = std::mem::take(&mut inner[0]);
            // `- ---` is a rule, not an item holding one.
            if line == "---" && marker == "-" {
                line = "***".to_owned();
            }
            first.push(' ');
            first.push_str(&line);
            out.push(first);
            inner.remove(0);
        } else {
            out.push(first);
        }
        for line in inner {
            out.push(if line.is_empty() { line } else { format!("{indent}{line}") });
        }
    }
    out
}

fn code_lines(lang: &str, text: &str) -> Vec<String> {
    // A fence longer than any run of its own character inside the code. A
    // name with a backtick in it cannot follow backticks, so those use tildes.
    let lang = lang.replace(['\n', '\r'], " ");
    let lang = lang.trim();
    let fence_char = if lang.contains('`') { '~' } else { '`' };
    let longest = text
        .lines()
        .map(|line| {
            let line = line.trim_start();
            line.chars().take_while(|c| *c == fence_char).count()
        })
        .max()
        .unwrap_or(0);
    let fence = fence_char.to_string().repeat(longest.max(2) + 1);
    let mut out = vec![format!("{fence}{lang}")];
    if !text.is_empty() || lang.is_empty() {
        out.extend(text.split('\n').map(|l| l.trim_end_matches('\r').to_owned()));
    }
    out.push(fence);
    out
}

fn table_lines(table: &Table) -> Vec<String> {
    let columns = table.align.len().max(table.head.len());
    if columns == 0 {
        return Vec::new();
    }
    let row = |cells: &[Vec<Inline>]| {
        let mut line = String::from("|");
        for column in 0..columns {
            let words = cells.get(column).map(|c| inline_text(c, Where::Cell)).unwrap_or_default();
            line.push(' ');
            line.push_str(&words);
            line.push_str(" |");
        }
        line
    };
    let mut out = vec![row(&table.head)];
    let mut rule = String::from("|");
    for column in 0..columns {
        rule.push_str(match table.align.get(column).copied().unwrap_or_default() {
            Align::None => " --- |",
            Align::Left => " :--- |",
            Align::Center => " :---: |",
            Align::Right => " ---: |",
        });
    }
    out.push(rule);
    out.extend(table.rows.iter().map(|cells| row(cells)));
    out
}

/// Where words are set, which decides what must be escaped.
#[derive(Clone, Copy, PartialEq)]
enum Where {
    Paragraph,
    Heading,
    Cell,
}

const BOLD: u8 = 1;
const ITALIC: u8 = 2;
const STRIKE: u8 = 4;

fn marks_of(style: Style) -> u8 {
    (u8::from(style.bold) * BOLD)
        | (u8::from(style.italic) * ITALIC)
        | (u8::from(style.strike) * STRIKE)
}

fn mark_text(mark: u8) -> &'static str {
    match mark {
        BOLD => "**",
        ITALIC => "*",
        _ => "~~",
    }
}

/// One piece of a block's words, ready to print.
enum Piece<'a> {
    Text { text: String, marks: u8, code: bool },
    Link { href: &'a str, text: Vec<Inline> },
    Picture { key: &'a str, alt: &'a str },
    Break,
}

impl Piece<'_> {
    /// The marks the piece keeps open around it, for deciding whose spaces
    /// may stay inside them.
    fn marks(&self) -> u8 {
        match self {
            Piece::Text { marks, .. } => *marks,
            _ => 0,
        }
    }
}

/// `words` as one string, lines parted by `\n`.
///
/// Marks open and close where the style changes. A space at the edge of a
/// styled run goes outside the marks unless the neighbour keeps them open
/// too, because `**a **b` does not close.
fn inline_text(words: &[Inline], place: Where) -> String {
    let mut trimmed = words.to_vec();
    trim_ends(&mut trimmed);
    let mut raw: Vec<Piece> = Vec::new();
    for word in &trimmed {
        match word {
            Inline::Text { text, style } => {
                let text = text.replace(['\n', '\r'], " ");
                let marks = marks_of(*style);
                match raw.last_mut() {
                    // Runs in one style are one run, or two code spans in a
                    // row would be read as one with a backtick between.
                    Some(Piece::Text { text: last, marks: m, code })
                        if *m == marks && *code == style.code =>
                    {
                        last.push_str(&text);
                    }
                    _ if text.is_empty() => {}
                    _ => raw.push(Piece::Text { text, marks, code: style.code }),
                }
            }
            Inline::Link { href, text } => {
                // The spaces at the ends of a link's words are not part of
                // them. Its styles stay inside the brackets, where a mark
                // is read as opening or closing whatever stands outside.
                let mut text = text.clone();
                trim_ends(&mut text);
                raw.push(Piece::Link { href, text });
            }
            Inline::Picture { key, alt } => raw.push(Piece::Picture { key, alt }),
            Inline::Break if place == Where::Paragraph => raw.push(Piece::Break),
            Inline::Break => raw.push(Piece::Text { text: " ".into(), marks: 0, code: false }),
        }
    }
    let pieces = split_edges(raw);
    let mut out = Out { text: String::new(), stack: Vec::new(), line_empty: true, place };
    for piece in &pieces {
        out.piece(piece);
    }
    out.close_all();
    out.text
}

/// Move the spaces at the edges of styled text out of the marks, except
/// where the next or the last piece keeps the same marks open.
fn split_edges(raw: Vec<Piece<'_>>) -> Vec<Piece<'_>> {
    let marks: Vec<u8> = raw.iter().map(Piece::marks).collect();
    let mut out = Vec::with_capacity(raw.len() + 2);
    for (i, piece) in raw.into_iter().enumerate() {
        let before = if i == 0 { 0 } else { marks[i - 1] };
        let after = marks.get(i + 1).copied().unwrap_or(0);
        match piece {
            Piece::Text { text, marks, code: false } => {
                let core = text.trim();
                if core.is_empty() {
                    out.push(Piece::Text { text, marks: marks & before & after, code: false });
                    continue;
                }
                let lead = text.len() - text.trim_start().len();
                let trail = text.len() - text.trim_end().len();
                if lead > 0 {
                    out.push(Piece::Text {
                        text: text[..lead].to_owned(),
                        marks: marks & before,
                        code: false,
                    });
                }
                out.push(Piece::Text { text: core.to_owned(), marks, code: false });
                if trail > 0 {
                    out.push(Piece::Text {
                        text: text[text.len() - trail..].to_owned(),
                        marks: marks & after,
                        code: false,
                    });
                }
            }
            other => out.push(other),
        }
    }
    // A space beside a break is at the edge of a line, where it is lost.
    let breaks: Vec<bool> = out.iter().map(|p| matches!(p, Piece::Break)).collect();
    let mut kept = Vec::with_capacity(out.len());
    for (i, piece) in out.into_iter().enumerate() {
        let space =
            matches!(&piece, Piece::Text { text, code: false, .. } if text.trim().is_empty());
        let edge = (i > 0 && breaks[i - 1]) || breaks.get(i + 1).copied().unwrap_or(false);
        if !(space && edge) {
            kept.push(piece);
        }
    }
    kept
}

struct Out {
    text: String,
    /// Marks open now, in the order they were opened.
    stack: Vec<u8>,
    /// Nothing but marks has been written on this line yet.
    line_empty: bool,
    place: Where,
}

impl Out {
    fn piece(&mut self, piece: &Piece<'_>) {
        match piece {
            Piece::Text { text, marks, code } => {
                self.set_marks(*marks);
                if *code {
                    self.code(text);
                } else {
                    self.words(text);
                }
            }
            Piece::Link { href, text } => {
                self.set_marks(0);
                let label = inline_text(text, self.place);
                self.text.push('[');
                self.text.push_str(&label.replace('\n', " "));
                self.text.push_str("](");
                self.text.push_str(&destination(href));
                self.text.push(')');
                self.line_empty = false;
            }
            Piece::Picture { key, alt } => {
                self.set_marks(0);
                let alt = inline_text(&[Inline::plain(*alt)], Where::Cell);
                self.text.push_str("![");
                self.text.push_str(&alt);
                self.text.push_str("](");
                self.text.push_str(&destination(key));
                self.text.push(')');
                self.line_empty = false;
            }
            Piece::Break => {
                // Marks end with the line: one that began before the break
                // could not close at the start of the next.
                self.close_all();
                self.text.push_str("\\\n");
                self.line_empty = true;
            }
        }
    }

    /// Close and open marks until exactly `want` are open.
    fn set_marks(&mut self, want: u8) {
        if let Some(wrong) = self.stack.iter().position(|m| want & m == 0) {
            while self.stack.len() > wrong {
                if let Some(mark) = self.stack.pop() {
                    self.text.push_str(mark_text(mark));
                }
            }
        }
        for mark in [BOLD, ITALIC, STRIKE] {
            if want & mark != 0 && !self.stack.contains(&mark) {
                self.stack.push(mark);
                self.text.push_str(mark_text(mark));
                self.line_empty = false;
            }
        }
    }

    fn close_all(&mut self) {
        self.set_marks(0);
    }

    fn code(&mut self, text: &str) {
        let text =
            if self.place == Where::Cell { text.replace('|', "\\|") } else { text.to_owned() };
        let longest = longest_run(&text, '`');
        let fence = "`".repeat(longest + 1);
        // One space inside each end is dropped by the reader, so a code
        // that begins and ends with one, or touches a backtick, gets another.
        let pad = text.starts_with('`')
            || text.ends_with('`')
            || (text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty());
        self.text.push_str(&fence);
        if pad {
            self.text.push(' ');
        }
        self.text.push_str(&text);
        if pad {
            self.text.push(' ');
        }
        self.text.push_str(&fence);
        self.line_empty = false;
    }

    /// Plain words, with every character that would otherwise mean
    /// something put behind a backslash.
    fn words(&mut self, text: &str) {
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let start = self.line_empty;
            match c {
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '~' | '|' => {
                    self.text.push('\\');
                    self.text.push(c);
                }
                '#' if start || self.place == Where::Heading => {
                    self.text.push('\\');
                    self.text.push(c);
                }
                '-' | '+' | '=' if start => {
                    self.text.push('\\');
                    self.text.push(c);
                }
                '0'..='9' if start => {
                    // `1.` and `1)` begin a list.
                    let digits = chars[i..].iter().take_while(|d| d.is_ascii_digit()).count();
                    for d in &chars[i..i + digits] {
                        self.text.push(*d);
                    }
                    i += digits;
                    self.line_empty = false;
                    if let Some(&d) = chars.get(i)
                        && (d == '.' || d == ')')
                    {
                        self.text.push('\\');
                        self.text.push(d);
                        i += 1;
                    }
                    continue;
                }
                _ => self.text.push(c),
            }
            if !c.is_whitespace() {
                self.line_empty = false;
            }
            i += 1;
        }
    }
}

fn longest_run(text: &str, of: char) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == of { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    longest
}

/// A link's address (or a picture's key) as it is written between
/// parentheses: bare when it can be, in angle brackets when it has spaces or
/// brackets, and with an `&` that would read as an entity kept literal.
fn destination(href: &str) -> String {
    let chars: Vec<char> = href.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let angle = chars.is_empty()
        || chars.iter().any(|c| c.is_whitespace() || matches!(c, '(' | ')' | '<' | '>' | '\\'));
    let mut out = String::with_capacity(chars.len() + 2);
    if angle {
        out.push('<');
    }
    for (i, c) in chars.iter().enumerate() {
        let entity = *c == '&' && {
            let name = chars[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || **c == '#')
                .count();
            name > 0 && chars.get(i + 1 + name) == Some(&';')
        };
        if entity || (angle && matches!(c, '<' | '>' | '\\')) {
            out.push('\\');
        }
        out.push(*c);
    }
    if angle {
        out.push('>');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Inline {
        Inline::plain(s)
    }

    fn styled(s: &str, bold: bool, italic: bool) -> Inline {
        Inline::Text { text: s.into(), style: Style { bold, italic, ..Style::default() } }
    }

    fn para(s: &str) -> Block {
        Block::Paragraph(vec![text(s)])
    }

    /// `print` of `blocks` is what comes out of `print(parse(print(blocks)))`,
    /// and, where the tree has nothing the spelling can lose, the tree.
    fn stable(blocks: &[Block]) -> String {
        let once = print(blocks);
        let back = parse(&once);
        let twice = print(&back);
        assert_eq!(once, twice, "not stable:\n{once}\n--- became ---\n{twice}\n{back:?}");
        once
    }

    fn exact(blocks: Vec<Block>) -> String {
        let once = stable(&blocks);
        assert_eq!(parse(&once), blocks, "tree changed through\n{once}");
        once
    }

    #[test]
    fn reads_the_common_shapes() {
        let blocks = parse(
            "# Title\n\nSome **bold**, *italic*, ~~gone~~ and `code`.\n\n- one\n- two\n    - deep\n\n\
             1. first\n2. second\n\n> quoted\n\n---\n\n```rust\nfn main() {}\n```\n",
        );
        assert_eq!(blocks.len(), 7, "{blocks:?}");
        assert!(matches!(&blocks[0], Block::Heading { level: 1, .. }));
        let Block::List(bullets) = &blocks[2] else { panic!("{blocks:?}") };
        assert_eq!(bullets.items.len(), 2);
        assert!(matches!(bullets.items[1].blocks[1], Block::List(_)));
        let Block::List(numbers) = &blocks[3] else { panic!() };
        assert_eq!(numbers.start, Some(1));
        assert!(matches!(&blocks[4], Block::Quote(_)));
        assert_eq!(blocks[5], Block::Rule);
        assert_eq!(blocks[6], Block::Code { lang: "rust".into(), text: "fn main() {}".into() });
    }

    #[test]
    fn page_break_comment_is_a_page_break() {
        let blocks = parse("one\n\n<!-- page break -->\n\ntwo\n");
        assert_eq!(blocks, vec![para("one"), Block::PageBreak, para("two")]);
        assert_eq!(print(&blocks), "one\n\n<!-- page break -->\n\ntwo\n");
        // Written as words it stays words, never a break.
        exact(vec![para("<!-- page break -->")]);
    }

    #[test]
    fn raw_html_is_text() {
        let blocks = parse("<div onclick=\"x()\">hi</div>\n\nand <b>inline</b> too\n");
        let Block::Paragraph(first) = &blocks[0] else { panic!("{blocks:?}") };
        assert_eq!(plain_text(first), "<div onclick=\"x()\">hi</div>");
        let Block::Paragraph(second) = &blocks[1] else { panic!() };
        assert_eq!(plain_text(second), "and <b>inline</b> too");
        stable(&blocks);
    }

    #[test]
    fn pictures_and_links() {
        let blocks = parse(
            "![a cat](files:0190-abc)\n\n![two](picture:2) and [a **link**](https://x.test/a_b?c=1&d=2)\n",
        );
        assert_eq!(
            blocks[0],
            Block::Paragraph(vec![Inline::Picture {
                key: "files:0190-abc".into(),
                alt: "a cat".into()
            }])
        );
        let Block::Paragraph(second) = &blocks[1] else { panic!() };
        assert!(matches!(&second[0], Inline::Picture { key, .. } if key == "picture:2"));
        let Some(Inline::Link { href, text }) = second.last() else { panic!("{second:?}") };
        assert_eq!(href, "https://x.test/a_b?c=1&d=2");
        assert_eq!(plain_text(text), "a link");
        assert_eq!(
            print(&blocks),
            "![a cat](files:0190-abc)\n\n![two](picture:2) and [a **link**](https://x.test/a_b?c=1&d=2)\n"
        );
        stable(&blocks);
    }

    #[test]
    fn task_items() {
        let blocks = parse("- [ ] todo\n- [x] done\n- plain\n");
        let Block::List(list) = &blocks[0] else { panic!() };
        assert_eq!(list.items[0].task, Some(false));
        assert_eq!(list.items[1].task, Some(true));
        assert_eq!(list.items[2].task, None);
        assert_eq!(print(&blocks), "- [ ] todo\n- [x] done\n- plain\n");
    }

    #[test]
    fn tables_keep_alignment_and_pipes() {
        let table = Block::Table(Table {
            align: vec![Align::None, Align::Left, Align::Center, Align::Right],
            head: vec![vec![text("a")], vec![text("b|c")], vec![text("d")], vec![text("e")]],
            rows: vec![
                vec![
                    vec![text("1")],
                    vec![Inline::Text {
                        text: "x|y".into(),
                        style: Style { code: true, ..Style::default() },
                    }],
                    vec![],
                    vec![styled("bold", true, false)],
                ],
                vec![vec![text("2")], vec![text("*star*")], vec![text("_")], vec![text("\\")]],
            ],
        });
        let printed = exact(vec![table]);
        assert!(printed.contains("| --- | :--- | :---: | ---: |"), "{printed}");
        assert!(printed.contains("b\\|c"), "{printed}");
    }

    #[test]
    fn short_rows_are_padded() {
        let blocks = parse("| a | b | c |\n|---|---|---|\n| 1 |\n| 1 | 2 | 3 | 4 |\n");
        let Block::Table(table) = &blocks[0] else { panic!("{blocks:?}") };
        assert!(table.rows.iter().all(|r| r.len() == 3), "{table:?}");
    }

    #[test]
    fn code_fences_hold_backticks() {
        let blocks = vec![
            Block::Code { lang: "md".into(), text: "```\ninner\n```".into() },
            Block::Code { lang: String::new(), text: String::new() },
            Block::Code { lang: String::new(), text: "a\n\nb\n".into() },
            Block::Code { lang: "x`y".into(), text: "z".into() },
        ];
        exact(blocks);
    }

    #[test]
    fn inline_code_holds_backticks() {
        for code in ["a`b", "`", "``x``", " lead", "both ", " both ", "x"] {
            let words = vec![
                text("see "),
                Inline::Text { text: code.into(), style: Style { code: true, ..Style::default() } },
                text(" ok"),
            ];
            exact(vec![Block::Paragraph(words)]);
        }
    }

    #[test]
    fn text_that_looks_like_markup_stays_text() {
        for line in [
            "# not a heading",
            "#hashtag and trailing #",
            "1. not a list",
            "2) nor this",
            "- nor this",
            "+ nor this",
            "> nor a quote",
            "* star * and _ under _ and ` tick",
            "[not](a link) and ![no](picture)",
            "a | pipe",
            "```not a fence",
            "~~~ nor this",
            "===",
            "---",
            "<b>tag</b> &amp; &copy; \\ back",
            "***",
            "12345 and 1.5 are fine",
        ] {
            exact(vec![para(line)]);
            exact(vec![Block::Heading { level: 2, text: vec![text(line)] }]);
            exact(vec![Block::Quote(vec![para(line)])]);
            exact(vec![Block::List(List {
                start: None,
                items: vec![Item { task: None, blocks: vec![para(line)] }],
            })]);
        }
    }

    #[test]
    fn nested_lists_and_mixed_items() {
        let item = |blocks| Item { task: None, blocks };
        let inner = Block::List(List { start: Some(3), items: vec![item(vec![para("c")])] });
        let list = Block::List(List {
            start: None,
            items: vec![
                item(vec![para("a"), inner.clone()]),
                Item { task: Some(true), blocks: vec![para("b")] },
                item(vec![para("two"), para("paragraphs")]),
                item(vec![Block::Code { lang: "sh".into(), text: "ls\n\nls".into() }]),
                item(vec![inner.clone()]),
                item(vec![Block::Quote(vec![para("q")]), para("after")]),
                item(vec![]),
                item(vec![Block::Rule]),
            ],
        });
        exact(vec![list]);
    }

    #[test]
    fn lists_side_by_side_stay_two() {
        let one = |t: &str| {
            Block::List(List {
                start: None,
                items: vec![Item { task: None, blocks: vec![para(t)] }],
            })
        };
        exact(vec![one("a"), one("b"), one("c")]);
        let numbered = |t: &str| {
            Block::List(List {
                start: Some(1),
                items: vec![Item { task: None, blocks: vec![para(t)] }],
            })
        };
        exact(vec![numbered("a"), numbered("b")]);
        exact(vec![one("a"), para("between"), one("b")]);
    }

    #[test]
    fn numbers_count_up_from_the_start() {
        let list = Block::List(List {
            start: Some(8),
            items: (0..5).map(|_| Item { task: None, blocks: vec![para("x")] }).collect(),
        });
        let printed = exact(vec![list]);
        assert!(printed.starts_with("8. x\n9. x\n10. x\n11. x\n12. x\n"), "{printed}");
    }

    #[test]
    fn styles_nest_and_keep_their_spaces() {
        let words = vec![
            text("a "),
            styled("bold ", true, false),
            styled("both", true, true),
            styled(" bold", true, false),
            text(" "),
            styled(" italic ", false, true),
            text(" end"),
        ];
        let printed = stable(&[Block::Paragraph(words)]);
        assert!(printed.contains("**bold *both* bold**"), "{printed}");
        assert!(printed.contains("*italic*"), "{printed}");
    }

    #[test]
    fn breaks_inside_a_paragraph() {
        let words =
            vec![text("one"), Inline::Break, text("- two"), Inline::Break, text("1. three")];
        let printed = exact(vec![Block::Paragraph(words)]);
        assert_eq!(printed, "one\\\n\\- two\\\n1\\. three\n");
    }

    #[test]
    fn tight_and_loose_items_both_read() {
        let tight = parse("- a\n- b\n");
        let loose = parse("- a\n\n- b\n");
        assert_eq!(tight, loose);
    }

    #[test]
    fn quotes_hold_blocks() {
        exact(vec![Block::Quote(vec![
            para("a"),
            Block::List(List {
                start: None,
                items: vec![Item { task: None, blocks: vec![para("x")] }],
            }),
            Block::Code { lang: String::new(), text: "c\n\nd".into() },
            Block::Quote(vec![para("inner")]),
        ])]);
        exact(vec![Block::Quote(vec![]), para("after")]);
    }

    #[test]
    fn odd_addresses() {
        for href in [
            "https://a.test/(x)",
            "https://a.test/a b",
            "",
            "mailto:a@b.test",
            "a\\b",
            "x&amp;y",
            "<z>",
        ] {
            exact(vec![Block::Paragraph(vec![Inline::Link {
                href: href.into(),
                text: vec![text("t")],
            }])]);
        }
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let quotes = "> ".repeat(5000) + "deep\n";
        let blocks = parse(&quotes);
        assert!(!print(&blocks).is_empty());
        let lists: String = (0..3000).map(|i| format!("{}- x\n", "  ".repeat(i % 60))).collect();
        stable(&parse(&lists));
    }

    #[test]
    fn empty_and_odd_input() {
        assert_eq!(parse(""), Vec::new());
        assert_eq!(print(&[]), "");
        stable(&parse("\u{feff}\r\n\t \r\n"));
        stable(&parse("[x]: http://a.test\n\n[x]\n\n<!--\nunfinished"));
    }

    #[test]
    fn a_corpus_prints_stably() {
        let corpus = [
            "Setext\n======\n\ntext\n---\n",
            "* a\n* b\n\n\n+ c\n",
            "1) a\n2) b\n",
            "    indented code\n\nafter\n",
            "a  \nb\\\nc\n",
            "***bold italic*** and **a *b* c** and *a **b** c*\n",
            "**bold**text and *it*alic\n",
            "[![img](files:x)](https://a.test)\n",
            "<https://auto.link>\n",
            "| a | b |\n|:-|-:|\n| `x\\|y` | z |\n",
            "- a\n    - b\n        - c\n- d\n",
            "> - quoted\n>   list\n>\n> ```\n> code\n> ```\n",
            "Term &amp; entity &#35; and \\* escaped\n",
            "- [ ]\n- [x] \n",
            "<div>\nblock\n</div>\n\n<!-- a comment -->\n",
        ];
        for md in corpus {
            stable(&parse(md));
        }
    }

    /// A deterministic spread of trees, to find the spellings that do not
    /// come back.
    #[test]
    fn random_trees_print_stably() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let words = [
            "a", "bb", "x y", " ", "*", "_", "#", "1.", "-", "`", "|", "[", "]", "<", "&", "~~",
            "\\", "é", "\"q\"", "(p)", "0)",
        ];
        for _ in 0..6000 {
            let inlines = |next: &mut dyn FnMut(u64) -> u64| {
                (0..=next(4))
                    .map(|_| match next(8) {
                        0 => Inline::Link {
                            href: ["https://a.test", "x y", "a(b)"][next(3) as usize].into(),
                            text: vec![text(words[next(21) as usize]), styled("s", true, false)],
                        },
                        1 => Inline::Break,
                        2 => Inline::Picture {
                            key: "files:1".into(),
                            alt: words[next(21) as usize].into(),
                        },
                        _ => {
                            // A mark next to punctuation on one side and a
                            // letter on the other is not read as one (that is
                            // CommonMark's rule, not ours), so styled words
                            // are letters; code and plain words are anything.
                            let marked = next(3) == 0;
                            let strike = marked && next(3) == 0;
                            let style = Style {
                                bold: marked && !strike && next(2) == 0,
                                italic: marked && !strike && next(2) == 0,
                                strike,
                                code: !marked && next(8) == 0,
                            };
                            let letters = ["a", "bb", "x y", "é", "7"];
                            let word = if marked {
                                letters[next(5) as usize].to_owned()
                            } else {
                                words[next(21) as usize].to_owned() + words[next(21) as usize]
                            };
                            Inline::Text { text: word, style }
                        }
                    })
                    .collect::<Vec<_>>()
            };
            let block = match next(5) {
                0 => Block::Heading { level: 1 + next(6) as u8, text: inlines(&mut next) },
                1 => Block::Quote(vec![Block::Paragraph(inlines(&mut next))]),
                2 => Block::List(List {
                    start: if next(2) == 0 { None } else { Some(next(20)) },
                    items: vec![Item {
                        task: None,
                        blocks: vec![Block::Paragraph(inlines(&mut next))],
                    }],
                }),
                _ => Block::Paragraph(inlines(&mut next)),
            };
            let once = print(std::slice::from_ref(&block));
            let twice = print(&parse(&once));
            assert_eq!(once, twice, "{block:?}");
        }
    }
}
