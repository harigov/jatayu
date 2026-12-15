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

/// One block of a document.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// `level` from 1 to 6.
    Heading { level: u8, text: Vec<Inline> },
    Paragraph(Vec<Inline>),
    List(List),
    Table(Table),
    /// A fenced or indented code block: its text without the final newline,
    /// and the language named after the fence, if any.
    Code { lang: String, text: String },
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
            Inline::Picture { key, alt } if found.is_none() => found = Some((key.as_str(), alt.as_str())),
            Inline::Text { text, .. } if text.trim().is_empty() => {}
            Inline::Break => {}
            _ => return None,
        }
    }
    found
}

/// Read `markdown` into blocks. Never fails: what is not understood is
/// text. CONTRACT STUB -- filled in by the "html" agent.
pub fn parse(markdown: &str) -> Vec<Block> {
    let _ = (markdown, PAGE_BREAK);
    Vec::new()
}

/// Write `blocks` as Markdown, in the canonical spelling the module doc
/// describes, ending with one newline. CONTRACT STUB -- filled in by the
/// "html" agent.
pub fn print(blocks: &[Block]) -> String {
    let _ = blocks;
    String::new()
}
