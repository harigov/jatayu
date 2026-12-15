//! Reading a Word file (`.docx`) back into a text document, to change it.
//!
//! The reverse of [`super::write`]: `word/document.xml` is read paragraph by
//! paragraph into [`Block`]s, and those are printed as Markdown. A file this
//! app wrote comes back as the very blocks it was written from; a file made
//! elsewhere comes back as far as Markdown can hold it, and what it cannot
//! hold is named in [`Loaded::left_out`].
//!
//! Real Word files are read the way [`super::parse`] reads them -- a heading
//! is a paragraph whose style (through `w:basedOn`) or outline level says so,
//! `mc:AlternateContent` is read once, tracked deletions are not there -- and
//! then more is kept: a list is the run of paragraphs with the same `numId`,
//! its kind and start from `numbering.xml` (a `startOverride` first), counted
//! on across an interruption as Word does; the first row of a table is its
//! head; bold, italic, strike-through and monospace runs are styles; links
//! are the external relationships (and `HYPERLINK` fields); pictures are
//! numbered `picture:1`, `picture:2` ... in the order the body first meets
//! them.
//!
//! Three marks of this app's own are read back: a code block begins at the
//! paragraph with a `jatayu_code[_hex]` bookmark (its language in hex), a
//! paragraph with `numId` 0 at a list level belongs to the item above it,
//! and a table's head is whatever its first row holds.
//!
//! Everything is bounded: nesting by [`MAX_DEPTH`], work by
//! [`MAX_BLOCKS`], pictures by [`MAX_PICTURES`], and the zip by
//! [`Archive`]'s own caps.

use std::collections::HashMap;

use jatayu_core::authoring::{
    LOADED_PICTURE, Loaded, Paper, Picture, Pictures, Source, TextBody, TextDoc,
};
use roxmltree::Node;

use crate::documents::formats::ParseError;
use crate::documents::formats::html::MAX_BLOCKS;
use crate::documents::formats::markdown::{self, Align, Block, Inline, Item, List, Style, Table};
use crate::documents::formats::package::ooxml_made_here;
use crate::documents::formats::zipped::{
    Archive, MAX_DEPTH, attr, children, core_meta, dom, is_named, main_part, rel_of_kind, rels,
};

const NOT_DOCX: &str = "a Word document";
/// The most pictures taken out of one file.
const MAX_PICTURES: usize = 500;
/// What every file made elsewhere loses.
const LOOKS: &str = "the fonts, colours and spacing it was given";

/// A Word file read back into Markdown and the pictures in it.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let read = read(bytes)?;
    Ok(Loaded {
        source: Source::Text(TextDoc {
            title: read.title,
            body: TextBody::Markdown(markdown::print(&read.blocks)),
            paper: read.paper,
        }),
        pictures: read.pictures,
        made_here: read.made_here,
        left_out: read.left_out,
    })
}

/// What a file holds, before it is printed as Markdown.
struct Read {
    blocks: Vec<Block>,
    title: String,
    paper: Paper,
    pictures: Pictures,
    made_here: bool,
    left_out: Vec<String>,
}

fn read(bytes: &[u8]) -> Result<Read, ParseError> {
    let mut zip = Archive::open(bytes, NOT_DOCX)?;
    let main = main_part(&mut zip, "word/document.xml");
    let text = zip.required(&main, NOT_DOCX)?;
    let doc = dom(&text)?;
    if doc.root_element().tag_name().name() != "document" {
        return Err(ParseError(format!("This is not {NOT_DOCX}.")));
    }
    let made_here = ooxml_made_here(bytes);

    let package = rels(&mut zip, &main);
    let part = |suffix: &str, default: &str| {
        rel_of_kind(&package, suffix).map(|r| r.target.clone()).unwrap_or_else(|| default.into())
    };
    let styles = zip
        .xml(&part("/styles", "word/styles.xml"))
        .ok()
        .flatten()
        .map(|text| Styles::parse(&text))
        .unwrap_or_default();
    let numbering = zip
        .xml(&part("/numbering", "word/numbering.xml"))
        .ok()
        .flatten()
        .map(|text| Numbering::parse(&text))
        .unwrap_or_default();
    let links = external_links(&mut zip, &main);
    let images: HashMap<String, String> = package
        .iter()
        .filter(|r| r.kind.ends_with("/image"))
        .map(|r| (r.id.clone(), r.target.clone()))
        .collect();

    let body = doc.root_element().children().find(|n| is_named(n, "body"));
    let mut reader = Reader {
        zip: &mut zip,
        styles,
        numbering,
        links,
        images,
        made_here,
        raw: Vec::new(),
        pictures: Pictures::new(),
        by_part: HashMap::new(),
        counters: HashMap::new(),
        flags: Vec::new(),
        work: 0,
    };
    if let Some(body) = body {
        reader.body(body, 0);
    }
    let Reader { raw, pictures, mut flags, .. } = reader;
    let blocks = assemble(merge(raw));

    let sect = body
        .and_then(|b| b.children().rfind(|n| is_named(n, "sectPr")))
        .or_else(|| doc.descendants().rfind(|n| is_named(n, "sectPr")));
    let paper = paper_of(sect);

    let mut left_out = Vec::new();
    if !made_here {
        scan(&doc, &mut flags);
        parts_left_out(&mut zip, &package, &mut flags);
        left_out.push(LOOKS.to_string());
        left_out.extend(flags.iter().map(|f| (*f).to_string()));
    }
    let title = core_meta(&mut zip).title;
    Ok(Read { blocks, title, paper, pictures, made_here, left_out })
}

/// The paper a section's `w:pgSz` names: Letter when its short side is Letter's
/// 8.5 inches, A4 for everything else.
fn paper_of(sect: Option<Node<'_, '_>>) -> Paper {
    let size = sect.and_then(|s| s.children().find(|n| is_named(n, "pgSz")));
    let side = |name: &str| size.and_then(|n| attr(&n, name)).and_then(|v| v.parse::<i64>().ok());
    match (side("w"), side("h")) {
        (Some(w), Some(h)) if (w.min(h) - 12240).abs() < 150 => Paper::Letter,
        _ => Paper::A4,
    }
}

/// The external relationships of the main part that are links: id → address.
fn external_links(zip: &mut Archive<'_>, main: &str) -> HashMap<String, String> {
    let (dir, file) = main.rsplit_once('/').unwrap_or(("", main));
    let path = if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    };
    let mut out = HashMap::new();
    let Ok(Some(text)) = zip.xml(&path) else { return out };
    let Ok(doc) = dom(&text) else { return out };
    for node in doc.descendants().filter(|n| is_named(n, "Relationship")) {
        let external =
            node.attribute("TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("external"));
        let hyperlink = node.attribute("Type").is_some_and(|t| t.ends_with("/hyperlink"));
        if let (true, true, Some(id), Some(target)) =
            (external, hyperlink, node.attribute("Id"), node.attribute("Target"))
        {
            out.insert(id.to_string(), target.to_string());
        }
    }
    out
}

// ---- styles and numbering ------------------------------------------------------

/// What a paragraph style makes of a paragraph.
#[derive(Clone, Default)]
struct PStyle {
    /// A heading's level.
    heading: Option<u8>,
    code: bool,
    quote: bool,
    /// A built-in bullet or number list style.
    list: bool,
    /// The numbering the style carries: `numId` and `ilvl`.
    num: Option<(String, u8)>,
}

/// What a character style makes of a run.
#[derive(Clone, Copy, Default)]
struct CStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

#[derive(Default)]
struct Styles {
    paragraphs: HashMap<String, PStyle>,
    characters: HashMap<String, CStyle>,
}

impl Styles {
    fn parse(text: &str) -> Styles {
        let Ok(doc) = dom(text) else { return Styles::default() };
        let mut paragraphs: Vec<(String, Option<String>, PStyle)> = Vec::new();
        let mut characters: Vec<(String, Option<String>, CStyle)> = Vec::new();
        for style in doc.descendants().filter(|n| is_named(n, "style")) {
            let Some(id) = attr(&style, "styleId") else { continue };
            let name = style
                .children()
                .find(|n| is_named(n, "name"))
                .and_then(|n| attr(&n, "val"))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let based =
                style.children().find(|n| is_named(n, "basedOn")).and_then(|n| attr(&n, "val"));
            let ppr = style.children().find(|n| is_named(n, "pPr"));
            let rpr = style.children().find(|n| is_named(n, "rPr"));
            let look = run_look(rpr);
            match attr(&style, "type") {
                Some("paragraph") => {
                    let mut own = PStyle::default();
                    if name == "title" {
                        own.heading = Some(1);
                    } else if let Some(level) = name.strip_prefix("heading ") {
                        own.heading =
                            level.trim().parse::<u8>().ok().filter(|n| (1..=9).contains(n));
                    } else if let Some(level) = ppr
                        .and_then(|p| p.children().find(|n| is_named(n, "outlineLvl")))
                        .and_then(|n| attr(&n, "val"))
                        .and_then(|v| v.parse::<u8>().ok())
                        .filter(|n| *n < 9)
                    {
                        own.heading = Some(level + 1);
                    }
                    own.code = name == "code"
                        || name.contains("preformatted")
                        || name.contains("source code")
                        || look.code;
                    own.quote = name.contains("quote")
                        || name.contains("block text")
                        || name.contains("block quotation");
                    own.list = name.starts_with("list bullet") || name.starts_with("list number");
                    own.num = ppr
                        .and_then(|p| p.children().find(|n| is_named(n, "numPr")))
                        .and_then(num_of);
                    paragraphs.push((id.to_string(), based.map(str::to_string), own));
                }
                Some("character") => {
                    characters.push((id.to_string(), based.map(str::to_string), look));
                }
                _ => {}
            }
        }
        let mut out = Styles {
            paragraphs: paragraphs.iter().map(|(id, _, own)| (id.clone(), own.clone())).collect(),
            characters: characters.iter().map(|(id, _, own)| (id.clone(), *own)).collect(),
        };
        // What a style is based on is what it is, unless it says otherwise.
        for _ in 0..6 {
            for (id, based, _) in &paragraphs {
                let Some(parent) = based.as_ref().and_then(|b| out.paragraphs.get(b)).cloned()
                else {
                    continue;
                };
                let style = out.paragraphs.entry(id.clone()).or_default();
                style.heading = style.heading.or(parent.heading);
                style.code |= parent.code;
                style.quote |= parent.quote;
                style.list |= parent.list;
                if style.num.is_none() {
                    style.num = parent.num;
                }
            }
            for (id, based, _) in &characters {
                let Some(parent) = based.as_ref().and_then(|b| out.characters.get(b)).copied()
                else {
                    continue;
                };
                let style = out.characters.entry(id.clone()).or_default();
                style.bold |= parent.bold;
                style.italic |= parent.italic;
                style.strike |= parent.strike;
                style.code |= parent.code;
            }
        }
        out
    }
}

/// `numId` and `ilvl` of a `w:numPr`; `None` when there is no `numId`.
fn num_of(num_pr: Node<'_, '_>) -> Option<(String, u8)> {
    let id = num_pr.children().find(|n| is_named(n, "numId")).and_then(|n| attr(&n, "val"))?;
    if id == "0" {
        return None;
    }
    let level = num_pr
        .children()
        .find(|n| is_named(n, "ilvl"))
        .and_then(|n| attr(&n, "val"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Some((id.to_string(), level))
}

/// Whether a toggle element (`w:b`, `w:i`) is on: present, and not set to
/// `0`, `false` or `off`.
fn on(node: &Node<'_, '_>) -> bool {
    !matches!(attr(node, "val"), Some("0" | "false" | "off"))
}

fn is_mono(font: &str) -> bool {
    let font = font.to_ascii_lowercase();
    [
        "mono",
        "courier",
        "consolas",
        "menlo",
        "monaco",
        "lucida console",
        "andale",
        "typewriter",
        "source code",
        "fira code",
        "cascadia",
    ]
    .iter()
    .any(|name| font.contains(name))
}

/// What a run's properties set directly.
fn run_look(rpr: Option<Node<'_, '_>>) -> CStyle {
    let mut look = CStyle::default();
    let Some(rpr) = rpr else { return look };
    for node in rpr.children().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "b" => look.bold = on(&node),
            "i" => look.italic = on(&node),
            "strike" | "dstrike" => look.strike = on(&node),
            "rFonts" => {
                look.code = ["ascii", "hAnsi", "cs", "eastAsia"]
                    .iter()
                    .filter_map(|a| attr(&node, a))
                    .any(is_mono);
            }
            _ => {}
        }
    }
    look
}

/// One level of a list.
#[derive(Clone, Copy)]
struct Level {
    /// Numbers rather than bullets.
    ordered: bool,
    start: u64,
}

struct NumDef {
    abstract_id: String,
    /// `startOverride`s by level.
    starts: HashMap<u8, u64>,
    /// Whole levels redefined for this list.
    levels: HashMap<u8, Level>,
}

#[derive(Default)]
struct Numbering {
    abstracts: HashMap<String, HashMap<u8, Level>>,
    nums: HashMap<String, NumDef>,
}

fn level_of(lvl: Node<'_, '_>) -> (u8, Level) {
    let at = attr(&lvl, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0);
    let format = lvl
        .children()
        .find(|n| is_named(n, "numFmt"))
        .and_then(|n| attr(&n, "val"))
        .unwrap_or("decimal");
    let start = lvl
        .children()
        .find(|n| is_named(n, "start"))
        .and_then(|n| attr(&n, "val"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    (at, Level { ordered: !matches!(format, "bullet" | "none"), start })
}

impl Numbering {
    fn parse(text: &str) -> Numbering {
        let Ok(doc) = dom(text) else { return Numbering::default() };
        let mut out = Numbering::default();
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "abstractNum" => {
                    let Some(id) = attr(&node, "abstractNumId") else { continue };
                    let levels = node
                        .children()
                        .filter(|n| is_named(n, "lvl"))
                        .map(level_of)
                        .collect::<HashMap<_, _>>();
                    out.abstracts.insert(id.to_string(), levels);
                }
                "num" => {
                    let Some(id) = attr(&node, "numId") else { continue };
                    let abstract_id = node
                        .children()
                        .find(|n| is_named(n, "abstractNumId"))
                        .and_then(|n| attr(&n, "val"))
                        .unwrap_or_default()
                        .to_string();
                    let mut def =
                        NumDef { abstract_id, starts: HashMap::new(), levels: HashMap::new() };
                    for over in node.children().filter(|n| is_named(n, "lvlOverride")) {
                        let at = attr(&over, "ilvl").and_then(|v| v.parse().ok()).unwrap_or(0);
                        if let Some(start) = over
                            .children()
                            .find(|n| is_named(n, "startOverride"))
                            .and_then(|n| attr(&n, "val"))
                            .and_then(|v| v.parse().ok())
                        {
                            def.starts.insert(at, start);
                        }
                        if let Some(lvl) = over.children().find(|n| is_named(n, "lvl")) {
                            let (_, level) = level_of(lvl);
                            def.levels.insert(at, level);
                        }
                    }
                    out.nums.insert(id.to_string(), def);
                }
                _ => {}
            }
        }
        out
    }

    /// The level `ilvl` of list `num`: its kind, and its first number.
    fn level(&self, num: &str, ilvl: u8) -> Option<Level> {
        let def = self.nums.get(num)?;
        let base = def
            .levels
            .get(&ilvl)
            .or_else(|| self.abstracts.get(&def.abstract_id).and_then(|a| a.get(&ilvl)))
            .copied()?;
        Some(Level {
            ordered: base.ordered,
            start: def.starts.get(&ilvl).copied().unwrap_or(base.start),
        })
    }
}

// ---- the body --------------------------------------------------------------------

/// What reading the body leaves, before lists, code and quotes are put
/// together from their paragraphs.
enum Raw {
    Block(Block),
    Item {
        ilvl: u8,
        num: String,
        ordered: bool,
        number: u64,
        content: Vec<Inline>,
    },
    /// A block that belongs to the list item above, at `ilvl`.
    Cont {
        ilvl: u8,
        block: Block,
    },
    /// A line of code: `lang` is `Some` where a block begins.
    Code {
        lang: Option<String>,
        line: String,
        ilvl: Option<u8>,
    },
    Quote {
        depth: usize,
        block: Block,
    },
}

/// A paragraph's content: words and pictures, and where a page ends.
enum Seg {
    In(Inline),
    PageBreak,
}

#[derive(Default)]
struct Flow {
    out: Vec<Seg>,
    fields: Vec<Field>,
}

/// A complex field (`fldChar` begin to end) being read.
struct Field {
    instr: String,
    /// Past the separator: what follows is the field's shown result.
    result: bool,
    link: Option<String>,
    shown: Vec<Inline>,
}

impl Flow {
    fn push(&mut self, inline: Inline) {
        match self.fields.last_mut() {
            Some(field) if field.result && field.link.is_some() => {
                push_inline(&mut field.shown, inline)
            }
            _ => self.out.push(Seg::In(inline)),
        }
    }
}

/// `inline` added to `to`, joined to the text before it if it has the same
/// style.
fn push_inline(to: &mut Vec<Inline>, inline: Inline) {
    if let (Some(Inline::Text { text: last, style: before }), Inline::Text { text, style }) =
        (to.last_mut(), &inline)
        && before == style
    {
        last.push_str(text);
        return;
    }
    to.push(inline);
}

struct Reader<'z, 'a> {
    zip: &'z mut Archive<'a>,
    styles: Styles,
    numbering: Numbering,
    links: HashMap<String, String>,
    images: HashMap<String, String>,
    made_here: bool,
    raw: Vec<Raw>,
    pictures: Pictures,
    /// The picture key each media part already has.
    by_part: HashMap<String, String>,
    /// The next number of each list level, as Word counts on.
    counters: HashMap<(String, u8), u64>,
    flags: Vec<&'static str>,
    work: usize,
}

/// What a paragraph's properties make of it.
struct Look {
    heading: Option<u8>,
    code: bool,
    quote: bool,
    list: Option<(String, u8)>,
    /// A paragraph with `numId` 0 at a level: belongs to the item above.
    cont: Option<u8>,
    rule: bool,
    /// Where a code block begins, and its language.
    mark: Option<String>,
    indent: i64,
}

impl Reader<'_, '_> {
    fn flag(&mut self, what: &'static str) {
        if !self.flags.contains(&what) {
            self.flags.push(what);
        }
    }

    fn full(&self) -> bool {
        self.raw.len() >= MAX_BLOCKS || self.work >= MAX_BLOCKS
    }

    /// The paragraphs and tables inside `node`, in order.
    fn body(&mut self, node: Node<'_, '_>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in children(node) {
            if self.full() {
                return;
            }
            match child.tag_name().name() {
                "p" => self.paragraph(child),
                "tbl" => self.table(child, depth),
                // Wrappers: a content control, a smart tag, an insertion.
                "sdt" | "sdtContent" | "customXml" | "smartTag" | "ins" | "moveTo" => {
                    self.body(child, depth + 1)
                }
                _ => {}
            }
        }
    }

    fn look(&self, p: Node<'_, '_>) -> Look {
        let props = p.children().find(|n| is_named(n, "pPr"));
        let prop = |name: &str| props.and_then(|pr| pr.children().find(|n| is_named(n, name)));
        let style = prop("pStyle")
            .and_then(|n| attr(&n, "val"))
            .and_then(|id| self.styles.paragraphs.get(id))
            .cloned()
            .unwrap_or_default();
        let outline = prop("outlineLvl")
            .and_then(|n| attr(&n, "val"))
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|n| *n < 9)
            .map(|n| n + 1);
        let heading = outline.or(style.heading).map(|level| level.min(6));

        let direct = prop("numPr");
        let direct_id = direct
            .and_then(|n| n.children().find(|c| is_named(c, "numId")))
            .and_then(|n| attr(&n, "val"));
        let direct_level = direct
            .and_then(|n| n.children().find(|c| is_named(c, "ilvl")))
            .and_then(|n| attr(&n, "val"))
            .and_then(|v| v.parse::<u8>().ok());
        let (list, cont) = match direct_id {
            Some("0") => (None, direct_level),
            Some(id) => (Some((id.to_string(), direct_level.unwrap_or(0))), None),
            None if heading.is_none() => match style.num.clone() {
                Some(num) => (Some(num), None),
                None if style.list => (Some((String::new(), 0)), None),
                None => (None, None),
            },
            None => (None, None),
        };
        let rule = prop("pBdr").is_some_and(|b| {
            b.children()
                .any(|n| is_named(&n, "bottom") && !matches!(attr(&n, "val"), Some("nil" | "none")))
        });
        let mark = p
            .children()
            .filter(|n| is_named(n, "bookmarkStart"))
            .find_map(|n| attr(&n, "name").and_then(lang_of));
        let indent = prop("ind")
            .and_then(|n| attr(&n, "left").or_else(|| attr(&n, "start")))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        Look { heading, code: style.code, quote: style.quote, list, cont, rule, mark, indent }
    }

    fn paragraph(&mut self, p: Node<'_, '_>) {
        self.work += 1;
        let look = self.look(p);
        let props = p.children().find(|n| is_named(n, "pPr"));
        if props
            .and_then(|pr| pr.children().find(|n| is_named(n, "pageBreakBefore")))
            .is_some_and(|n| on(&n))
        {
            self.raw.push(Raw::Block(Block::PageBreak));
        }
        let mut flow = Flow::default();
        self.runs(p, &mut flow, 0);
        // A page break ends one piece of the paragraph and starts the next.
        let mut pieces: Vec<(Vec<Inline>, bool)> = Vec::new();
        let mut current = Vec::new();
        for seg in flow.out {
            match seg {
                Seg::In(inline) => push_inline(&mut current, inline),
                Seg::PageBreak => pieces.push((std::mem::take(&mut current), true)),
            }
        }
        pieces.push((current, false));
        for (content, page_break) in pieces {
            self.emit(&look, content);
            if page_break {
                self.raw.push(Raw::Block(Block::PageBreak));
            }
        }
    }

    /// One paragraph's worth of `content`, as what `look` says it is.
    fn emit(&mut self, look: &Look, content: Vec<Inline>) {
        let is_code = look.code || look.mark.is_some();
        if is_blank(&content) {
            if look.rule {
                self.raw.push(Raw::Block(Block::Rule));
            } else if is_code {
                self.raw.push(Raw::Code {
                    lang: look.mark.clone(),
                    line: String::new(),
                    ilvl: look.cont,
                });
            } else if let Some((num, ilvl)) = &look.list {
                self.item(num, *ilvl, Vec::new());
            }
            return;
        }
        if let Some(level) = look.heading {
            self.raw.push(Raw::Block(Block::Heading { level, text: trim_breaks(content) }));
        } else if is_code || (!self.made_here && all_mono(&content)) {
            self.raw.push(Raw::Code {
                lang: look.mark.clone(),
                line: code_text(&content),
                ilvl: look.cont,
            });
        } else if let Some((num, ilvl)) = &look.list {
            self.item(num, *ilvl, content);
        } else if look.quote {
            let depth = usize::try_from((look.indent + 360) / 720).unwrap_or(1).clamp(1, 16);
            self.raw.push(Raw::Quote { depth, block: Block::Paragraph(content) });
        } else if let Some(ilvl) = look.cont {
            self.raw.push(Raw::Cont { ilvl, block: Block::Paragraph(content) });
        } else {
            self.raw.push(Raw::Block(Block::Paragraph(content)));
        }
    }

    fn item(&mut self, num: &str, ilvl: u8, content: Vec<Inline>) {
        let (ordered, number) = match self.numbering.level(num, ilvl) {
            Some(level) if level.ordered => {
                self.counters.retain(|(n, l), _| !(n == num && *l > ilvl));
                let next = self.counters.entry((num.to_string(), ilvl)).or_insert(level.start);
                let number = *next;
                *next += 1;
                (true, number)
            }
            _ => (false, 1),
        };
        self.raw.push(Raw::Item { ilvl, num: num.to_string(), ordered, number, content });
    }

    // ---- runs ------------------------------------------------------------------

    /// The words, pictures and breaks inside `node`, added to `flow`.
    fn runs(&mut self, node: Node<'_, '_>, flow: &mut Flow, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in children(node) {
            match child.tag_name().name() {
                "r" => self.run(child, flow),
                "hyperlink" => {
                    let href = attr_rel(&child, "id")
                        .and_then(|id| self.links.get(id))
                        .filter(|href| linkable(href))
                        .cloned();
                    self.linked(child, href, flow, depth);
                }
                "fldSimple" => {
                    let instr = attr(&child, "instr").unwrap_or_default();
                    if is_toc(instr) {
                        self.flag("a table of contents");
                    }
                    let href = hyperlink_of(instr);
                    self.linked(child, href, flow, depth);
                }
                "ins" | "moveTo" => {
                    self.flag("tracked changes");
                    self.runs(child, flow, depth + 1);
                }
                "del" | "moveFrom" => self.flag("tracked changes"),
                "smartTag" | "sdt" | "sdtContent" | "customXml" | "bdo" | "dir" => {
                    self.runs(child, flow, depth + 1)
                }
                "oMath" | "oMathPara" => self.flag("equations"),
                _ => {}
            }
        }
    }

    /// What is inside `node`, as a link to `href` if it has one.
    fn linked(&mut self, node: Node<'_, '_>, href: Option<String>, flow: &mut Flow, depth: usize) {
        let Some(href) = href else {
            self.runs(node, flow, depth + 1);
            return;
        };
        let mut inner = Flow::default();
        self.runs(node, &mut inner, depth + 1);
        let mut text = Vec::new();
        for seg in inner.out {
            match seg {
                Seg::In(inline) => push_inline(&mut text, inline),
                Seg::PageBreak => flow.out.push(Seg::PageBreak),
            }
        }
        if !text.is_empty() {
            flow.push(Inline::Link { href, text });
        }
    }

    fn run_style(&self, r: Node<'_, '_>) -> Style {
        let rpr = r.children().find(|n| is_named(n, "rPr"));
        let mut style = Style::default();
        if let Some(named) = rpr
            .and_then(|pr| pr.children().find(|n| is_named(n, "rStyle")))
            .and_then(|n| attr(&n, "val"))
            .and_then(|id| self.styles.characters.get(id))
        {
            style = Style {
                bold: named.bold,
                italic: named.italic,
                strike: named.strike,
                code: named.code,
            };
        }
        for node in rpr.into_iter().flat_map(|pr| pr.children()).filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "b" => style.bold = on(&node),
                "i" => style.italic = on(&node),
                "strike" | "dstrike" => style.strike = on(&node),
                "rFonts"
                    if ["ascii", "hAnsi", "cs", "eastAsia"]
                        .iter()
                        .filter_map(|a| attr(&node, a))
                        .any(is_mono) =>
                {
                    style.code = true;
                }
                _ => {}
            }
        }
        style
    }

    fn run(&mut self, r: Node<'_, '_>, flow: &mut Flow) {
        let style = self.run_style(r);
        let mut words = String::new();
        let flush = |flow: &mut Flow, words: &mut String| {
            if !words.is_empty() {
                flow.push(Inline::Text { text: std::mem::take(words), style });
            }
        };
        for part in children(r) {
            match part.tag_name().name() {
                "t" => words.push_str(part.text().unwrap_or_default()),
                "tab" => words.push('\t'),
                "noBreakHyphen" => words.push('-'),
                "instrText" => {
                    if let Some(field) = flow.fields.last_mut()
                        && !field.result
                    {
                        field.instr.push_str(part.text().unwrap_or_default());
                    }
                }
                "fldChar" => {
                    flush(flow, &mut words);
                    match attr(&part, "fldCharType") {
                        Some("begin") if flow.fields.len() < 8 => flow.fields.push(Field {
                            instr: String::new(),
                            result: false,
                            link: None,
                            shown: Vec::new(),
                        }),
                        Some("separate") => {
                            if let Some(field) = flow.fields.last_mut() {
                                field.result = true;
                                field.link = hyperlink_of(&field.instr);
                                if is_toc(&field.instr) {
                                    self.flag("a table of contents");
                                }
                            }
                        }
                        Some("end") => {
                            if let Some(field) = flow.fields.pop()
                                && let Some(href) = field.link
                                && !field.shown.is_empty()
                            {
                                flow.push(Inline::Link { href, text: field.shown });
                            }
                        }
                        _ => {}
                    }
                }
                "br" => {
                    flush(flow, &mut words);
                    match attr(&part, "type") {
                        Some("page") => flow.out.push(Seg::PageBreak),
                        Some("column") => {}
                        _ => flow.push(Inline::Break),
                    }
                }
                "cr" => {
                    flush(flow, &mut words);
                    flow.push(Inline::Break);
                }
                "drawing" | "pict" | "object" => {
                    flush(flow, &mut words);
                    self.drawing(part, flow);
                }
                _ => {}
            }
        }
        flush(flow, &mut words);
    }

    /// A drawing: its picture if it has one, and a note of what else it holds.
    fn drawing(&mut self, node: Node<'_, '_>, flow: &mut Flow) {
        if node.tag_name().name() == "object" {
            self.flag("embedded objects");
        }
        let mut alt = String::new();
        let mut rid = None;
        for n in node.descendants().filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "txbxContent" => self.flag("text boxes"),
                "chart" => self.flag("charts"),
                "OLEObject" => self.flag("embedded objects"),
                "docPr" if alt.is_empty() => {
                    alt = attr(&n, "descr").unwrap_or_default().to_string()
                }
                "blip" if rid.is_none() => rid = attr_rel(&n, "embed"),
                "imagedata" if rid.is_none() => rid = attr_rel(&n, "id"),
                _ => {}
            }
        }
        if let Some(key) = rid.and_then(|rid| self.picture_key(rid)) {
            flow.push(Inline::Picture { key, alt });
        }
    }

    /// The key of the picture relationship `rid` points to, taking it out of
    /// the file the first time.
    fn picture_key(&mut self, rid: &str) -> Option<String> {
        let target = self.images.get(rid)?.clone();
        if let Some(key) = self.by_part.get(&target) {
            return Some(key.clone());
        }
        if self.pictures.len() >= MAX_PICTURES {
            return None;
        }
        let bytes = self.zip.read(&target).ok().flatten()?;
        let extension = target.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        let mime = match extension.as_deref() {
            Some("png") => "image/png",
            Some("jpg" | "jpeg" | "jpe") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("bmp") => "image/bmp",
            Some("webp") => "image/webp",
            Some("tif" | "tiff") => "image/tiff",
            Some("svg") => "image/svg+xml",
            Some("emf") => "image/emf",
            Some("wmf") => "image/wmf",
            _ => "application/octet-stream",
        };
        let key = format!("{LOADED_PICTURE}{}", self.pictures.len() + 1);
        self.pictures
            .insert(key.clone(), Picture { mime: mime.to_string(), bytes, width: 0, height: 0 });
        self.by_part.insert(target, key.clone());
        Some(key)
    }

    // ---- tables ----------------------------------------------------------------

    fn table(&mut self, table: Node<'_, '_>, depth: usize) {
        let mut rows: Vec<Vec<(Vec<Inline>, Align)>> = Vec::new();
        for row in children(table).into_iter().filter(|n| is_named(n, "tr")) {
            self.work += 1;
            if self.full() || depth > MAX_DEPTH {
                break;
            }
            let mut cells = Vec::new();
            for cell in children(row).into_iter().filter(|n| is_named(n, "tc")) {
                let props = cell.children().find(|n| is_named(n, "tcPr"));
                let span = props
                    .and_then(|p| p.children().find(|n| is_named(n, "gridSpan")))
                    .and_then(|n| attr(&n, "val"))
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 64);
                let continued = props
                    .and_then(|p| p.children().find(|n| is_named(n, "vMerge")))
                    .is_some_and(|n| attr(&n, "val").is_none_or(|v| v == "continue"));
                let (content, align) =
                    if continued { (Vec::new(), Align::None) } else { self.cell(cell) };
                cells.push((content, align));
                // A merged cell says its words once; the columns it covers
                // are left empty.
                cells.extend((1..span).map(|_| (Vec::new(), Align::None)));
            }
            rows.push(cells);
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let mut rows = rows.into_iter();
        let head = rows.next().unwrap_or_default();
        let mut align: Vec<Align> = head.iter().map(|(_, a)| *a).collect();
        align.resize(columns, Align::None);
        let mut head: Vec<Vec<Inline>> = head.into_iter().map(|(c, _)| c).collect();
        head.resize(columns, Vec::new());
        let rows = rows
            .map(|row| {
                let mut row: Vec<Vec<Inline>> = row.into_iter().map(|(c, _)| c).collect();
                row.resize(columns, Vec::new());
                row
            })
            .collect();
        self.raw.push(Raw::Block(Block::Table(Table { align, head, rows })));
    }

    /// A cell's paragraphs as one run of words, a break between paragraphs,
    /// and the alignment of the first.
    fn cell(&mut self, cell: Node<'_, '_>) -> (Vec<Inline>, Align) {
        let mut paragraphs = Vec::new();
        self.paragraphs_in(cell, &mut paragraphs, 0);
        let mut out: Vec<Inline> = Vec::new();
        let mut align = None;
        for p in paragraphs {
            if align.is_none() {
                align = Some(
                    p.children()
                        .find(|n| is_named(n, "pPr"))
                        .and_then(|pr| pr.children().find(|n| is_named(n, "jc")))
                        .and_then(|n| attr(&n, "val"))
                        .map_or(Align::None, |v| match v {
                            "left" | "start" => Align::Left,
                            "center" => Align::Center,
                            "right" | "end" => Align::Right,
                            _ => Align::None,
                        }),
                );
            }
            let mut flow = Flow::default();
            self.runs(p, &mut flow, 0);
            let mut words = Vec::new();
            for seg in flow.out {
                if let Seg::In(inline) = seg {
                    push_inline(&mut words, inline);
                }
            }
            if is_blank(&words) {
                continue;
            }
            if !out.is_empty() {
                out.push(Inline::Break);
            }
            for inline in words {
                push_inline(&mut out, inline);
            }
        }
        (out, align.unwrap_or_default())
    }

    fn paragraphs_in<'a, 'i>(
        &mut self,
        node: Node<'a, 'i>,
        out: &mut Vec<Node<'a, 'i>>,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        for child in children(node) {
            match child.tag_name().name() {
                "p" => out.push(child),
                "tbl" => {
                    self.flag("nested tables");
                    self.paragraphs_in(child, out, depth + 1);
                }
                "tr" | "tc" | "sdt" | "sdtContent" | "customXml" | "ins" | "smartTag" => {
                    self.paragraphs_in(child, out, depth + 1)
                }
                _ => {}
            }
        }
    }
}

// ---- small readers ---------------------------------------------------------------

/// The attribute `name` in the relationships namespace: `r:embed`, `r:id`.
fn attr_rel<'a>(node: &Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| {
            a.name() == name && a.namespace().is_some_and(|ns| ns.ends_with("/relationships"))
        })
        .map(|a| a.value())
}

fn linkable(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
}

/// Where a `HYPERLINK "address"` field instruction goes, if it goes outside
/// the document.
fn hyperlink_of(instr: &str) -> Option<String> {
    let instr = instr.trim();
    let head = instr.get(..9)?;
    if !head.eq_ignore_ascii_case("hyperlink") {
        return None;
    }
    let rest = instr[9..].trim_start();
    if rest.contains("\\l") {
        return None;
    }
    let address = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => rest.split_whitespace().next()?,
    };
    linkable(address).then(|| address.to_string())
}

fn is_toc(instr: &str) -> bool {
    instr.trim_start().to_ascii_uppercase().starts_with("TOC")
}

/// The language of a code block from the name of its bookmark; `None` for a
/// bookmark that is not the marker.
fn lang_of(name: &str) -> Option<String> {
    let rest = name.strip_prefix("jatayu_code")?;
    let hex = rest.strip_prefix('_').unwrap_or("");
    let bytes: Option<Vec<u8>> = (0..hex.len() / 2)
        .map(|at| hex.get(at * 2..at * 2 + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()))
        .collect();
    Some(bytes.and_then(|b| String::from_utf8(b).ok()).unwrap_or_default())
}

/// Whether `inlines` show nothing: no words but spaces, no pictures.
fn is_blank(inlines: &[Inline]) -> bool {
    inlines.iter().all(|inline| match inline {
        Inline::Text { text, .. } => text.trim().is_empty(),
        Inline::Break => true,
        Inline::Link { text, .. } => is_blank(text),
        Inline::Picture { .. } => false,
    })
}

/// A paragraph set entirely in a monospace font.
fn all_mono(inlines: &[Inline]) -> bool {
    let mut any = false;
    for inline in inlines {
        match inline {
            Inline::Text { text, style } => {
                if !text.trim().is_empty() {
                    if !style.code {
                        return false;
                    }
                    any = true;
                }
            }
            Inline::Break => {}
            _ => return false,
        }
    }
    any
}

/// A code paragraph's text: its words, a break as a new line.
fn code_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::Break => out.push('\n'),
            Inline::Link { text, .. } => out.push_str(&code_text(text)),
            Inline::Picture { .. } => {}
        }
    }
    out
}

/// `inlines` without breaks at either end.
fn trim_breaks(mut inlines: Vec<Inline>) -> Vec<Inline> {
    while matches!(inlines.last(), Some(Inline::Break)) {
        inlines.pop();
    }
    let lead = inlines.iter().take_while(|i| matches!(i, Inline::Break)).count();
    inlines.drain(..lead);
    inlines
}

// ---- what was left out ------------------------------------------------------------

/// What the body shows of what Markdown cannot hold.
fn scan(doc: &roxmltree::Document<'_>, flags: &mut Vec<&'static str>) {
    let mut add = |what: &'static str| {
        if !flags.contains(&what) {
            flags.push(what);
        }
    };
    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "ins" | "del" | "moveFrom" | "moveTo" => add("tracked changes"),
            "commentReference" | "commentRangeStart" => add("comments"),
            "footnoteReference" => add("footnotes"),
            "endnoteReference" => add("endnotes"),
            "txbxContent" => add("text boxes"),
            "chart" => add("charts"),
            "OLEObject" | "object" => add("embedded objects"),
            "oMath" | "oMathPara" => add("equations"),
            "relIds" => add("diagrams"),
            "wsp" => {
                if !node.descendants().any(|n| is_named(&n, "txbxContent")) {
                    add("shapes");
                }
            }
            "gridSpan" => {
                if attr(&node, "val").and_then(|v| v.parse::<u32>().ok()).is_some_and(|n| n > 1) {
                    add("merged table cells");
                }
            }
            "vMerge" => add("merged table cells"),
            "instrText" if is_toc(node.text().unwrap_or_default()) => {
                add("a table of contents");
            }
            _ => {}
        }
    }
}

/// What the parts beside the body hold: comments, and headers and footers
/// that say more than a page number.
fn parts_left_out(
    zip: &mut Archive<'_>,
    package: &[crate::documents::formats::zipped::Rel],
    flags: &mut Vec<&'static str>,
) {
    for rel in package {
        let comments = rel.kind.ends_with("/comments");
        let framing = rel.kind.ends_with("/header") || rel.kind.ends_with("/footer");
        if !comments && !framing {
            continue;
        }
        let Ok(Some(text)) = zip.xml(&rel.target) else { continue };
        let Ok(doc) = dom(&text) else { continue };
        let what = if comments {
            doc.descendants().any(|n| is_named(&n, "comment")).then_some("comments")
        } else {
            let said: String =
                doc.descendants().filter(|n| is_named(n, "t")).filter_map(|n| n.text()).collect();
            // A page number is what a footer is for; its shown "1" is not words.
            said.chars()
                .any(|c| !c.is_ascii_digit() && !c.is_whitespace())
                .then_some("headers and footers")
        };
        if let Some(what) = what
            && !flags.contains(&what)
        {
            flags.push(what);
        }
    }
}

// ---- putting paragraphs together --------------------------------------------------

/// A paragraph of the body once code and quotes are whole.
enum Tok {
    Block(Block),
    Item { ilvl: u8, num: String, ordered: bool, number: u64, content: Vec<Inline> },
    Cont { ilvl: u8, block: Block },
}

/// Lines of code and paragraphs of a quote, put together into the blocks
/// they make.
fn merge(raw: Vec<Raw>) -> Vec<Tok> {
    let mut out = Vec::new();
    // (list level, language, lines)
    let mut code: Option<(Option<u8>, String, Vec<String>)> = None;
    let mut quote: Vec<(usize, Block)> = Vec::new();
    for item in raw {
        let continues = matches!(
            (&item, &code),
            (Raw::Code { lang: None, ilvl, .. }, Some((open, _, _))) if ilvl == open
        );
        if !continues {
            flush_code(&mut code, &mut out);
        }
        if !matches!(item, Raw::Quote { .. }) {
            flush_quote(&mut quote, &mut out);
        }
        match item {
            Raw::Block(block) => out.push(Tok::Block(block)),
            Raw::Item { ilvl, num, ordered, number, content } => {
                out.push(Tok::Item { ilvl, num, ordered, number, content })
            }
            Raw::Cont { ilvl, block } => out.push(Tok::Cont { ilvl, block }),
            Raw::Code { lang, line, ilvl } => match (&mut code, lang) {
                (Some((_, _, lines)), None) => lines.push(line),
                // A blank line in a style that says code, with no code
                // before it, is only spacing.
                (_, None) if line.is_empty() => {}
                (slot, lang) => *slot = Some((ilvl, lang.unwrap_or_default(), vec![line])),
            },
            Raw::Quote { depth, block } => quote.push((depth, block)),
        }
    }
    flush_code(&mut code, &mut out);
    flush_quote(&mut quote, &mut out);
    out
}

fn flush_code(code: &mut Option<(Option<u8>, String, Vec<String>)>, out: &mut Vec<Tok>) {
    if let Some((ilvl, lang, lines)) = code.take() {
        let block = Block::Code { lang, text: lines.join("\n") };
        out.push(match ilvl {
            Some(ilvl) => Tok::Cont { ilvl, block },
            None => Tok::Block(block),
        });
    }
}

/// The paragraphs of a quote, each at its depth, as nested quotes.
fn flush_quote(quote: &mut Vec<(usize, Block)>, out: &mut Vec<Tok>) {
    if quote.is_empty() {
        return;
    }
    let mut stack: Vec<Vec<Block>> = vec![Vec::new()];
    let close = |stack: &mut Vec<Vec<Block>>| {
        if let Some(inner) = stack.pop()
            && let Some(outer) = stack.last_mut()
        {
            outer.push(Block::Quote(inner));
        }
    };
    for (depth, block) in quote.drain(..) {
        while stack.len() < depth {
            stack.push(Vec::new());
        }
        while stack.len() > depth {
            close(&mut stack);
        }
        if let Some(top) = stack.last_mut() {
            top.push(block);
        }
    }
    while stack.len() > 1 {
        close(&mut stack);
    }
    out.push(Tok::Block(Block::Quote(stack.pop().unwrap_or_default())));
}

/// A list being read.
struct Open {
    ilvl: u8,
    num: String,
    ordered: bool,
    start: u64,
    items: Vec<Item>,
}

/// An item from its first paragraph's words: a leading ballot box makes it a
/// task.
fn item_of(mut content: Vec<Inline>) -> Item {
    let mut task = None;
    if let Some(Inline::Text { text, .. }) = content.first_mut() {
        if let Some(rest) = text.strip_prefix("\u{2610} ") {
            task = Some(false);
            *text = rest.to_string();
        } else if let Some(rest) = text.strip_prefix("\u{2611} ") {
            task = Some(true);
            *text = rest.to_string();
        }
    }
    if task.is_some()
        && matches!(content.first(), Some(Inline::Text { text, .. }) if text.is_empty())
    {
        content.remove(0);
    }
    let blocks = if is_blank(&content) { Vec::new() } else { vec![Block::Paragraph(content)] };
    Item { task, blocks }
}

fn close_one(open: &mut Vec<Open>, out: &mut Vec<Block>) {
    let Some(list) = open.pop() else { return };
    let block = Block::List(List { start: list.ordered.then_some(list.start), items: list.items });
    match open.last_mut().and_then(|parent| parent.items.last_mut()) {
        Some(item) => item.blocks.push(block),
        None => out.push(block),
    }
}

/// Items and what belongs to them as nested lists.
fn assemble(toks: Vec<Tok>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    for tok in toks {
        match tok {
            Tok::Block(block) => {
                while !open.is_empty() {
                    close_one(&mut open, &mut out);
                }
                out.push(block);
            }
            Tok::Item { ilvl, num, ordered, number, content } => {
                while open.last().is_some_and(|l| l.ilvl > ilvl) {
                    close_one(&mut open, &mut out);
                }
                match open.last().map(|l| (l.ilvl == ilvl, l.num == num)) {
                    Some((true, true)) => {
                        if let Some(list) = open.last_mut() {
                            list.items.push(item_of(content));
                        }
                        continue;
                    }
                    Some((true, false)) => close_one(&mut open, &mut out),
                    _ => {}
                }
                open.push(Open {
                    ilvl,
                    num,
                    ordered,
                    start: number,
                    items: vec![item_of(content)],
                });
            }
            Tok::Cont { ilvl, block } => {
                while open.len() > 1 && open.last().is_some_and(|l| l.ilvl > ilvl) {
                    close_one(&mut open, &mut out);
                }
                match open.last_mut().and_then(|list| list.items.last_mut()) {
                    Some(item) => item.blocks.push(block),
                    None => out.push(block),
                }
            }
        }
    }
    while !open.is_empty() {
        close_one(&mut open, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use jatayu_core::authoring::Picture;

    use super::super::write::write;
    use super::*;
    use crate::documents::formats::zipped::fixtures::zipped;

    fn blocks_of(bytes: &[u8]) -> Vec<Block> {
        read(bytes).unwrap().blocks
    }

    fn text(s: &str) -> Inline {
        Inline::plain(s)
    }

    fn para(s: &str) -> Block {
        Block::Paragraph(vec![text(s)])
    }

    fn styled(s: &str, bold: bool, italic: bool, strike: bool, code: bool) -> Inline {
        Inline::Text { text: s.into(), style: Style { bold, italic, strike, code } }
    }

    fn item(blocks: Vec<Block>) -> Item {
        Item { task: None, blocks }
    }

    fn doc(paper: Paper, title: &str) -> TextDoc {
        TextDoc { title: title.into(), body: TextBody::Markdown(String::new()), paper }
    }

    fn pictures() -> Pictures {
        let mut map = Pictures::new();
        map.insert(
            "picture:1".into(),
            Picture { mime: "image/png".into(), bytes: b"first".to_vec(), width: 40, height: 30 },
        );
        map.insert(
            "picture:2".into(),
            Picture { mime: "image/jpeg".into(), bytes: b"second".to_vec(), width: 40, height: 30 },
        );
        map
    }

    fn round_trip(blocks: &[Block]) -> Vec<Block> {
        let bytes = write(&doc(Paper::A4, "T"), blocks, &pictures()).unwrap();
        blocks_of(&bytes)
    }

    #[test]
    fn what_is_written_is_read_back_block_for_block() {
        let blocks = vec![
            Block::Heading { level: 1, text: vec![text("Plans & <more>")] },
            Block::Heading { level: 3, text: vec![styled("Bold", true, false, false, false)] },
            Block::Paragraph(vec![
                text("Some "),
                styled("bold", true, false, false, false),
                text(" and "),
                styled("both", true, true, false, false),
                Inline::Break,
                styled("struck", false, false, true, false),
                text(" "),
                styled("code()", false, false, false, true),
                text("  spaced \u{2014} caf\u{e9}\ttab"),
                Inline::Link {
                    href: "https://example.com/a?b=1&c=2".into(),
                    text: vec![text("a "), styled("link", false, true, false, false)],
                },
                Inline::Link { href: "mailto:me@example.com".into(), text: vec![text("me")] },
            ]),
            Block::List(List {
                start: None,
                items: vec![
                    Item { task: Some(true), blocks: vec![para("done")] },
                    Item { task: Some(false), blocks: vec![para("open")] },
                    item(vec![
                        para("parent"),
                        Block::List(List {
                            start: Some(3),
                            items: vec![
                                item(vec![para("three")]),
                                item(vec![
                                    para("four"),
                                    Block::List(List {
                                        start: None,
                                        items: vec![item(vec![para("deep")])],
                                    }),
                                    para("still four"),
                                ]),
                            ],
                        }),
                    ]),
                    item(vec![
                        para("with code"),
                        Block::Code { lang: "py".into(), text: "a = 1\nb = 2".into() },
                        para("after the code"),
                    ]),
                ],
            }),
            Block::List(List {
                start: Some(1),
                items: vec![item(vec![para("one")]), item(vec![para("two")])],
            }),
            Block::List(List { start: None, items: vec![item(vec![para("bullet")])] }),
            Block::Table(Table {
                align: vec![Align::Left, Align::Center, Align::Right, Align::None],
                head: vec![
                    vec![text("Name")],
                    vec![styled("Bold", true, false, false, false)],
                    vec![text("Qty")],
                    vec![],
                ],
                rows: vec![
                    vec![
                        vec![text("Tea")],
                        vec![text("a"), Inline::Break, text("b")],
                        vec![text("4")],
                        vec![],
                    ],
                    vec![vec![text("Cake")], vec![], vec![text("12")], vec![text("x")]],
                ],
            }),
            Block::Table(Table {
                align: vec![Align::None],
                head: vec![vec![text("Another")]],
                rows: vec![],
            }),
            Block::Code {
                lang: "rust".into(),
                text: "fn main() {\n\n\tprintln!(\"x < y\");\n}".into(),
            },
            Block::Code { lang: String::new(), text: "no language".into() },
            Block::Quote(vec![
                para("wise"),
                para("words"),
                Block::Quote(vec![para("nested"), Block::Quote(vec![para("deeper")])]),
                para("back"),
            ]),
            Block::Rule,
            para("between"),
            Block::PageBreak,
            Block::Paragraph(vec![Inline::Picture {
                key: "picture:1".into(),
                alt: "A \"cat\"".into(),
            }]),
            Block::Paragraph(vec![
                text("see "),
                Inline::Picture { key: "picture:2".into(), alt: String::new() },
                text(" and "),
                Inline::Picture { key: "picture:1".into(), alt: "again".into() },
            ]),
        ];
        let loaded = round_trip(&blocks);
        assert_eq!(loaded.len(), blocks.len());
        for (at, (got, want)) in loaded.iter().zip(&blocks).enumerate() {
            assert_eq!(got, want, "block {at}");
        }
    }

    #[test]
    fn a_file_made_here_says_so_with_its_title_paper_and_pictures() {
        let blocks = vec![
            Block::Paragraph(vec![Inline::Picture { key: "picture:2".into(), alt: "two".into() }]),
            Block::Paragraph(vec![Inline::Picture { key: "picture:1".into(), alt: "one".into() }]),
        ];
        let bytes = write(&doc(Paper::Letter, "My <plan>"), &blocks, &pictures()).unwrap();
        let loaded = load(&bytes).unwrap();
        assert!(loaded.made_here);
        assert!(loaded.left_out.is_empty());
        let Source::Text(text) = &loaded.source else { panic!("not text") };
        assert_eq!(text.title, "My <plan>");
        assert_eq!(text.paper, Paper::Letter);
        assert!(matches!(&text.body, TextBody::Markdown(_)));
        // Keys are numbered by where the body first meets the picture: the
        // second one written comes back first.
        assert_eq!(loaded.pictures.len(), 2);
        assert_eq!(loaded.pictures["picture:1"].bytes, b"second");
        assert_eq!(loaded.pictures["picture:1"].mime, "image/jpeg");
        assert_eq!(loaded.pictures["picture:2"].bytes, b"first");
        assert_eq!(loaded.pictures["picture:2"].mime, "image/png");
        assert_eq!(loaded.pictures["picture:1"].width, 0);
        let again = write(&doc(Paper::A4, "x"), &blocks_of(&bytes), &loaded.pictures).unwrap();
        assert_eq!(blocks_of(&again), blocks_of(&bytes));
        let a4 = write(&doc(Paper::A4, ""), &[], &Pictures::new()).unwrap();
        let Source::Text(text) = load(&a4).unwrap().source else { panic!("not text") };
        assert_eq!(text.paper, Paper::A4);
    }

    #[test]
    fn two_blocks_that_look_alike_stay_two() {
        let blocks = vec![
            Block::Code { lang: "a".into(), text: "one".into() },
            Block::Code { lang: "a".into(), text: "two".into() },
            Block::Table(Table {
                align: vec![Align::None],
                head: vec![vec![text("A")]],
                rows: vec![],
            }),
            Block::Table(Table {
                align: vec![Align::None],
                head: vec![vec![text("B")]],
                rows: vec![],
            }),
            Block::List(List { start: None, items: vec![item(vec![para("x")])] }),
            Block::List(List { start: None, items: vec![item(vec![para("y")])] }),
        ];
        assert_eq!(round_trip(&blocks), blocks);
    }

    #[test]
    fn an_item_that_holds_no_paragraph_first_is_kept_as_far_as_it_can_be() {
        let blocks = vec![Block::List(List {
            start: Some(2),
            items: vec![
                item(vec![]),
                Item { task: Some(true), blocks: vec![] },
                item(vec![para("x")]),
            ],
        })];
        assert_eq!(round_trip(&blocks), blocks);
    }

    // ---- files from elsewhere ---------------------------------------------------------

    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;

    const STYLES: &str = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
        <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style>
        <w:style w:type="paragraph" w:styleId="MyHead"><w:name w:val="My Head"/><w:basedOn w:val="Heading1"/></w:style>
        <w:style w:type="paragraph" w:styleId="Listing"><w:name w:val="Listing"/><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/></w:rPr></w:style>
        <w:style w:type="paragraph" w:styleId="Citation"><w:name w:val="Block Text"/></w:style>
        <w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style>
        </w:styles>"#;

    const NUMBERING: &str = r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
        <w:abstractNum w:abstractNumId="7"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
        <w:abstractNum w:abstractNumId="8"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="7"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="4"/></w:lvlOverride></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="8"/></w:num>
        </w:numbering>"#;

    fn docx(body: &str, extra: &[(&str, &str)]) -> Vec<u8> {
        let document = format!(r#"<w:document {NS}><w:body>{body}</w:body></w:document>"#);
        let mut parts = vec![("word/document.xml", document.as_str())];
        parts.extend_from_slice(extra);
        zipped(&parts)
    }

    const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
        <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/photo.JPG"/>
        <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.org/x" TargetMode="External"/>
        <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="javascript:alert(1)" TargetMode="External"/>
        <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/>
        <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
        <Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
        <Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>
        </Relationships>"#;

    #[test]
    fn a_file_from_elsewhere_loads_as_far_as_markdown_goes_and_names_what_it_loses() {
        let body = r#"
          <w:p><w:pPr><w:pStyle w:val="MyHead"/></w:pPr><w:r><w:t>Report</w:t></w:r></w:p>
          <w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>Sub</w:t></w:r></w:p>
          <w:p><w:r><w:t xml:space="preserve">Plain </w:t></w:r><w:r><w:rPr><w:rStyle w:val="Strong"/></w:rPr><w:t>strong</w:t></w:r>
            <w:r><w:rPr><w:i/><w:strike/></w:rPr><w:t xml:space="preserve"> slant</w:t></w:r>
            <w:hyperlink r:id="rId2"><w:r><w:t>site</w:t></w:r></w:hyperlink>
            <w:hyperlink r:id="rId3"><w:r><w:t>unsafe</w:t></w:r></w:hyperlink>
            <w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> HYPERLINK "https://field.example/" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>field</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
            <w:ins w:id="1"><w:r><w:t> added</w:t></w:r></w:ins><w:del w:id="2"><w:r><w:delText>gone</w:delText></w:r></w:del>
            <w:r><w:footnoteReference w:id="2"/></w:r><w:commentRangeStart w:id="0"/></w:p>
          <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>four</w:t></w:r></w:p>
          <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>five</w:t></w:r></w:p>
          <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>dot</w:t></w:r></w:p>
          <w:p><w:r><w:t>interruption</w:t></w:r></w:p>
          <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>six</w:t></w:r></w:p>
          <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>bullet</w:t></w:r></w:p>
          <w:p><w:pPr><w:pStyle w:val="Listing"/></w:pPr><w:r><w:t>let x = 1;</w:t></w:r></w:p>
          <w:p><w:pPr><w:pStyle w:val="Listing"/></w:pPr><w:r><w:t>let y = 2;</w:t></w:r></w:p>
          <w:p><w:r><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas"/></w:rPr><w:t>mono only</w:t></w:r></w:p>
          <w:p><w:pPr><w:pStyle w:val="Citation"/></w:pPr><w:r><w:t>quoted</w:t></w:r></w:p>
          <w:p><w:r><w:t>before</w:t></w:r><w:r><w:br w:type="page"/></w:r><w:r><w:t>after</w:t></w:r></w:p>
          <w:p><w:r><mc:AlternateContent><mc:Choice Requires="wp"><w:drawing><wp:inline><wp:docPr id="1" name="Picture 1" descr="A photo"/><a:graphic><a:graphicData uri="x"><pic:pic><pic:blipFill><a:blip r:embed="rId1"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r></w:p>
          <w:p><w:r><w:drawing><wp:anchor><wp:docPr id="2" name="Box"/><a:graphic><a:graphicData uri="x"><wps:wsp><wps:txbx><w:txbxContent><w:p><w:r><w:t>in a box</w:t></w:r></w:p></w:txbxContent></wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>
          <w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TOC \o "1-3" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Contents</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
          <w:tbl>
            <w:tr><w:tc><w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Span</w:t></w:r></w:p></w:tc></w:tr>
            <w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr>
          </w:tbl>"#;
        let comments = r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:comment w:id="0"><w:p><w:r><w:t>nice</w:t></w:r></w:p></w:comment></w:comments>"#;
        let footer =
            format!(r#"<w:ftr {NS}><w:p><w:r><w:t>Confidential</w:t></w:r></w:p></w:ftr>"#);
        let core = r#"<cp:coreProperties xmlns:cp="a" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Quarterly</dc:title></cp:coreProperties>"#;
        let app = r#"<Properties xmlns="x"><Application>Microsoft Office Word</Application></Properties>"#;
        let bytes = docx(
            body,
            &[
                ("word/_rels/document.xml.rels", RELS),
                ("word/styles.xml", STYLES),
                ("word/numbering.xml", NUMBERING),
                ("word/comments.xml", comments),
                ("word/footer1.xml", &footer),
                ("word/media/photo.JPG", "jpegbytes"),
                ("docProps/core.xml", core),
                ("docProps/app.xml", app),
            ],
        );
        let loaded = load(&bytes).unwrap();
        assert!(!loaded.made_here);
        assert_eq!(loaded.left_out[0], LOOKS);
        for lost in [
            "tracked changes",
            "comments",
            "footnotes",
            "text boxes",
            "a table of contents",
            "merged table cells",
            "headers and footers",
        ] {
            assert!(loaded.left_out.iter().any(|l| l == lost), "{lost}: {:?}", loaded.left_out);
        }
        let mut seen = loaded.left_out.clone();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), loaded.left_out.len(), "each is named once");
        assert_eq!(loaded.pictures.len(), 1);
        assert_eq!(loaded.pictures["picture:1"].bytes, b"jpegbytes");
        assert_eq!(loaded.pictures["picture:1"].mime, "image/jpeg");

        let blocks = blocks_of(&bytes);
        let expected = vec![
            Block::Heading { level: 1, text: vec![text("Report")] },
            Block::Heading { level: 2, text: vec![text("Sub")] },
            Block::Paragraph(vec![
                text("Plain "),
                styled("strong", true, false, false, false),
                styled(" slant", false, true, true, false),
                Inline::Link { href: "https://example.org/x".into(), text: vec![text("site")] },
                text("unsafe"),
                Inline::Link { href: "https://field.example/".into(), text: vec![text("field")] },
                text(" added"),
            ]),
            Block::List(List {
                start: Some(4),
                items: vec![
                    item(vec![para("four")]),
                    item(vec![
                        para("five"),
                        Block::List(List { start: None, items: vec![item(vec![para("dot")])] }),
                    ]),
                ],
            }),
            para("interruption"),
            Block::List(List { start: Some(6), items: vec![item(vec![para("six")])] }),
            Block::List(List { start: None, items: vec![item(vec![para("bullet")])] }),
            // Code paragraphs one after another are one block, however they
            // were set in code.
            Block::Code { lang: String::new(), text: "let x = 1;\nlet y = 2;\nmono only".into() },
            Block::Quote(vec![para("quoted")]),
            para("before"),
            Block::PageBreak,
            para("after"),
            Block::Paragraph(vec![Inline::Picture {
                key: "picture:1".into(),
                alt: "A photo".into(),
            }]),
            para("Contents"),
            Block::Table(Table {
                align: vec![Align::Right, Align::None, Align::None],
                head: vec![vec![text("Name")], vec![text("Span")], vec![]],
                rows: vec![vec![
                    vec![text("a"), Inline::Break, text("b")],
                    vec![text("c")],
                    vec![],
                ]],
            }),
        ];
        assert_eq!(blocks.len(), expected.len(), "{blocks:#?}");
        for (at, (got, want)) in blocks.iter().zip(&expected).enumerate() {
            assert_eq!(got, want, "block {at}");
        }
        let Source::Text(text) = loaded.source else { panic!("not text") };
        assert_eq!(text.title, "Quarterly");
        let TextBody::Markdown(_) = text.body else { panic!("not markdown") };
    }

    #[test]
    fn a_footer_with_only_a_page_number_loses_nothing() {
        let footer = format!(
            r#"<w:ftr {NS}><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#
        );
        let bytes = docx(
            r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>"#,
            &[("word/_rels/document.xml.rels", RELS), ("word/footer1.xml", &footer)],
        );
        let loaded = load(&bytes).unwrap();
        assert_eq!(loaded.left_out, [LOOKS]);
    }

    #[test]
    fn what_is_not_a_word_file_is_refused_and_a_tangle_is_survived() {
        assert!(load(b"plainly not a zip").is_err());
        assert!(load(&zipped(&[("hello.txt", "hi")])).is_err());
        assert!(load(&zipped(&[("word/document.xml", "<w:document")])).is_err());
        assert!(
            load(&zipped(&[("word/document.xml", r#"<html xmlns="x"><body/></html>"#)])).is_err()
        );
        // Wrappers nested past what the reader follows (the XML parser's own
        // recursion is what limits how many a test can build).
        let deep = format!(
            "{}<w:p><w:r><w:t>deep</w:t></w:r></w:p>{}",
            "<w:sdt><w:sdtContent>".repeat(40),
            "</w:sdtContent></w:sdt>".repeat(40)
        );
        let loaded = load(&docx(&deep, &[])).unwrap();
        let Source::Text(text) = loaded.source else { panic!("not text") };
        assert!(matches!(&text.body, TextBody::Markdown(_)));
    }

    #[test]
    fn a_page_break_before_and_a_rule_are_read() {
        let body = r#"
          <w:p><w:r><w:t>one</w:t></w:r></w:p>
          <w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>two</w:t></w:r></w:p>
          <w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6"/></w:pBdr></w:pPr></w:p>
          <w:p><w:r><w:t xml:space="preserve"> </w:t></w:r></w:p>"#;
        assert_eq!(
            blocks_of(&docx(body, &[])),
            vec![para("one"), Block::PageBreak, para("two"), Block::Rule]
        );
    }
}
