//! The words on a slide, in both directions: a Markdown body drawn as
//! DrawingML paragraphs ([`paragraphs_of`]), and a shape's paragraphs read
//! back into the same blocks ([`blocks_of`]).
//!
//! A slide has no styles to hang a heading or a quotation on, so what the
//! Markdown tree holds is spelled in the paragraph's own properties, in a
//! way this module reads back exactly:
//!
//! - a list item is a bullet (`a:buChar`) or a number (`a:buAutoNum`, with
//!   `startAt`) at `lvl` = its depth; a task item's text begins `☐ ` or `☑ `;
//! - a heading is a bold paragraph with no bullet whose runs carry one of the
//!   sizes in [`HEADING_SIZES`] (explicit `sz`), one size a level;
//! - a quotation is a paragraph with no bullet indented by [`QUOTE_MARGIN`];
//! - a code block is a paragraph a line, in Consolas, with no space before
//!   it (the one place a paragraph says `spcBef` of 0);
//! - everything else is a paragraph with no bullet.
//!
//! A deck from elsewhere is read by what it says in the same properties, but
//! never as a heading, quotation or code: a size or an indent in someone
//! else's file means nothing of the kind.
//!
//! Rules and page breaks have no place on a slide and are left out; a
//! picture in the text is its words; a table is drawn as a table by the
//! slide's own code ([`super::slide`]) and only reaches here, as rows of
//! text, when it sits inside a list or a quotation.

use std::collections::HashMap;

use roxmltree::Node;

use crate::documents::formats::markdown::{Align, Block, Inline, Item, List, Style, Table};
use crate::documents::formats::package::esc;
use crate::documents::formats::zipped::{attr, children, is_named, rel_id};

/// Where a bullet's text starts, and how far its bullet hangs.
pub(in super::super) const BULLET_MARGIN: i64 = 342_900;
/// How much further in each level of a list starts.
pub(in super::super) const LEVEL_STEP: i64 = 457_200;
const QUOTE_MARGIN: i64 = 457_200;
/// PowerPoint has nine levels, 0 to 8.
const MAX_LEVEL: usize = 8;
/// How deeply quotations and lists may nest before the rest is left out.
const MAX_NESTING: usize = 16;
const MAX_ROWS: usize = 1_000;
const MAX_COLUMNS: usize = 50;
/// The size in hundredths of a point a heading's runs carry, by level.
const HEADING_SIZES: [u32; 6] = [2800, 2600, 2400, 2200, 2100, 2000];
const CODE_FONT: &str = "Consolas";
pub(in super::super) const CODE_SIZE: u32 = 1600;
const TASK_OPEN: &str = "\u{2610} ";
const TASK_DONE: &str = "\u{2611} ";
const BREAK: &str = "<a:br><a:rPr lang=\"en-US\" dirty=\"0\"/></a:br>";

// ---- writing ----------------------------------------------------------------

/// One drawn paragraph, and what the slide needs to know to fit it.
pub(in super::super) struct Para {
    pub xml: String,
    /// Characters of text, for estimating how many lines it takes.
    pub chars: usize,
    /// The type size in hundredths of a point.
    pub size: u32,
    pub lvl: usize,
}

/// How the runs of a paragraph are set beyond what the words say.
#[derive(Clone, Copy, Default)]
pub(in super::super) struct Look {
    pub bold: bool,
    pub size: Option<u32>,
    /// Colour the text with the theme's text colour explicitly, as a table's
    /// cells need (they inherit from no placeholder).
    pub fill: bool,
}

/// The bullet size a list level has, in hundredths of a point.
fn level_size(lvl: usize) -> u32 {
    match lvl {
        0 => 2000,
        1 => 1800,
        _ => 1600,
    }
}

/// Whether a link goes somewhere outside the app: the only ones a slide
/// keeps as links.
pub(in super::super) fn allowed_link(href: &str) -> bool {
    let href = href.trim().to_ascii_lowercase();
    href.starts_with("http:") || href.starts_with("https:") || href.starts_with("mailto:")
}

/// The runs of `inlines`, appended to `out`. `link` files a link and gives
/// the relationship id the run points to; `rid` is the link already open.
pub(in super::super) fn runs(
    inlines: &[Inline],
    look: Look,
    link: &mut dyn FnMut(&str) -> String,
    rid: Option<&str>,
    out: &mut String,
    chars: &mut usize,
    depth: usize,
) {
    for inline in inlines {
        match inline {
            Inline::Text { text, style } => text_runs(text, *style, look, rid, out, chars),
            Inline::Link { href, text } => {
                if depth >= MAX_NESTING {
                    continue;
                }
                let own = allowed_link(href).then(|| link(href));
                let rid = own.as_deref().or(rid);
                runs(text, look, link, rid, out, chars, depth + 1);
            }
            Inline::Picture { alt, .. } => {
                text_runs(alt, Style::default(), look, rid, out, chars);
            }
            Inline::Break => {
                out.push_str(BREAK);
                *chars += 1;
            }
        }
    }
}

fn text_runs(
    text: &str,
    style: Style,
    look: Look,
    rid: Option<&str>,
    out: &mut String,
    chars: &mut usize,
) {
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            out.push_str(BREAK);
            *chars += 1;
        }
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        out.push_str(&run(line, style, look, rid));
        *chars += line.chars().count();
    }
}

fn run(text: &str, style: Style, look: Look, rid: Option<&str>) -> String {
    let mut out = String::from("<a:r><a:rPr lang=\"en-US\"");
    if let Some(size) = look.size {
        out.push_str(&format!(" sz=\"{size}\""));
    }
    if style.bold || look.bold {
        out.push_str(" b=\"1\"");
    }
    if style.italic {
        out.push_str(" i=\"1\"");
    }
    if style.strike {
        out.push_str(" strike=\"sngStrike\"");
    }
    out.push_str(" dirty=\"0\">");
    if look.fill {
        out.push_str("<a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill>");
    }
    if style.code {
        out.push_str(&format!(
            "<a:latin typeface=\"{CODE_FONT}\"/><a:cs typeface=\"{CODE_FONT}\"/>"
        ));
    }
    if let Some(rid) = rid {
        out.push_str(&format!("<a:hlinkClick r:id=\"{}\"/>", esc(rid)));
    }
    out.push_str("</a:rPr><a:t>");
    out.push_str(&esc(text));
    out.push_str("</a:t></a:r>");
    out
}

/// One paragraph of `runs`: an empty one keeps its properties and says so.
fn paragraph(props: &str, runs: &str) -> String {
    if runs.is_empty() {
        format!("<a:p>{props}<a:endParaRPr lang=\"en-US\" dirty=\"0\"/></a:p>")
    } else {
        format!("<a:p>{props}{runs}</a:p>")
    }
}

/// `blocks` as the paragraphs of a text body. `link` files a link and
/// gives its relationship id; `accent` colours the bullets.
pub(in super::super) fn paragraphs_of(
    blocks: &[Block],
    accent: &str,
    link: &mut dyn FnMut(&str) -> String,
) -> Vec<Para> {
    let mut writer = Writer { accent, link, paras: Vec::new() };
    writer.blocks(blocks, 0, false);
    writer.paras
}

struct Writer<'a> {
    accent: &'a str,
    link: &'a mut dyn FnMut(&str) -> String,
    paras: Vec<Para>,
}

impl Writer<'_> {
    fn blocks(&mut self, blocks: &[Block], depth: usize, quoted: bool) {
        if depth > MAX_NESTING {
            return;
        }
        for block in blocks {
            match block {
                Block::Heading { level, text } => self.heading(*level, text),
                Block::Paragraph(inlines) => self.plain(inlines, quoted),
                Block::List(list) => self.list(list, 0, depth),
                Block::Table(table) => self.rows(table),
                Block::Code { text, .. } => self.code(text),
                Block::Quote(inner) => self.blocks(inner, depth + 1, true),
                Block::Rule | Block::PageBreak => {}
            }
        }
    }

    fn push(&mut self, props: String, inlines: &[Inline], look: Look, size: u32, lvl: usize) {
        let mut text = String::new();
        let mut chars = 0;
        runs(inlines, look, &mut *self.link, None, &mut text, &mut chars, 0);
        self.paras.push(Para { xml: paragraph(&props, &text), chars, size, lvl });
    }

    fn heading(&mut self, level: u8, text: &[Inline]) {
        let size = HEADING_SIZES[(level.clamp(1, 6) - 1) as usize];
        let look = Look { bold: true, size: Some(size), fill: false };
        self.push(no_bullet(0), text, look, size, 0);
    }

    fn plain(&mut self, inlines: &[Inline], quoted: bool) {
        let margin = if quoted { QUOTE_MARGIN } else { 0 };
        self.push(no_bullet(margin), inlines, Look::default(), level_size(0), 0);
    }

    fn code(&mut self, text: &str) {
        let props = "<a:pPr marL=\"0\" indent=\"0\"><a:spcBef><a:spcPts val=\"0\"/></a:spcBef>\
                     <a:buNone/></a:pPr>";
        for line in text.split('\n') {
            let line = line.trim_end_matches('\r');
            let mut xml = String::new();
            if line.is_empty() {
                xml = format!(
                    "<a:p>{props}<a:endParaRPr lang=\"en-US\" sz=\"{CODE_SIZE}\" dirty=\"0\"/></a:p>"
                );
            } else {
                let style = Style { code: true, ..Style::default() };
                let look = Look { size: Some(CODE_SIZE), ..Look::default() };
                let mut ignored = 0;
                let mut text_runs_xml = String::new();
                text_runs(line, style, look, None, &mut text_runs_xml, &mut ignored);
                xml.push_str(&paragraph(props, &text_runs_xml));
            }
            self.paras.push(Para { xml, chars: line.chars().count(), size: CODE_SIZE, lvl: 0 });
        }
    }

    /// A table inside a list or a quotation: its rows as lines of cells.
    fn rows(&mut self, table: &Table) {
        let words = |cells: &[Vec<Inline>]| {
            cells
                .iter()
                .map(|cell| crate::documents::formats::markdown::plain_text(cell))
                .collect::<Vec<_>>()
                .join(" | ")
        };
        let mut lines = vec![words(&table.head)];
        lines.extend(table.rows.iter().take(MAX_ROWS).map(|row| words(row)));
        for line in lines {
            let inlines = [Inline::plain(line)];
            self.plain(&inlines, false);
        }
    }

    fn list(&mut self, list: &List, lvl: usize, depth: usize) {
        if depth > MAX_NESTING {
            return;
        }
        let lvl = lvl.min(MAX_LEVEL);
        for item in &list.items {
            let mut rest = item.blocks.as_slice();
            let lead: &[Inline] = match rest.first() {
                Some(Block::Paragraph(inlines)) => {
                    rest = &rest[1..];
                    inlines
                }
                _ => &[],
            };
            let mut inlines = Vec::with_capacity(lead.len() + 1);
            match item.task {
                Some(true) => inlines.push(Inline::plain(TASK_DONE)),
                Some(false) => inlines.push(Inline::plain(TASK_OPEN)),
                None => {}
            }
            inlines.extend_from_slice(lead);
            let props = self.bullet(lvl, list.start);
            self.push(props, &inlines, Look::default(), level_size(lvl), lvl);
            for block in rest {
                match block {
                    Block::List(nested) => self.list(nested, lvl + 1, depth + 1),
                    other => self.blocks(std::slice::from_ref(other), depth + 1, false),
                }
            }
        }
    }

    fn bullet(&self, lvl: usize, start: Option<u64>) -> String {
        let margin = BULLET_MARGIN + LEVEL_STEP * lvl as i64;
        let colour = format!("<a:buClr><a:srgbClr val=\"{}\"/></a:buClr>", self.accent);
        let mark = match start {
            Some(start) => {
                // startAt is 1 to 32767; the numbers PowerPoint counts on its
                // own from there.
                let at = start.clamp(1, 32_767);
                let at = if at == 1 { String::new() } else { format!(" startAt=\"{at}\"") };
                format!("<a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"arabicPeriod\"{at}/>")
            }
            None => {
                let glyph = if lvl.is_multiple_of(2) { "\u{2022}" } else { "\u{2013}" };
                format!("<a:buFont typeface=\"Arial\"/><a:buChar char=\"{glyph}\"/>")
            }
        };
        format!(
            "<a:pPr marL=\"{margin}\" indent=\"-{BULLET_MARGIN}\" lvl=\"{lvl}\">{colour}{mark}</a:pPr>"
        )
    }
}

/// Paragraph properties for text with no bullet, `margin` in.
fn no_bullet(margin: i64) -> String {
    format!("<a:pPr marL=\"{margin}\" indent=\"0\"><a:buNone/></a:pPr>")
}

/// `text` as one paragraph with `props`: a new line in it is a line break,
/// so a two-line title stays one paragraph.
pub(in super::super) fn plain_paragraph(text: &str, props: &str) -> String {
    let mut out = String::new();
    let mut chars = 0;
    text_runs(text, Style::default(), Look::default(), None, &mut out, &mut chars);
    paragraph(props, &out)
}

/// `text` as a paragraph a line: what speaker notes are.
pub(in super::super) fn plain_paragraphs(text: &str) -> String {
    text.split('\n').map(|line| plain_paragraph(line.trim_end_matches('\r'), "")).collect()
}

/// One paragraph of a table's cell.
pub(in super::super) fn cell_paragraph(
    inlines: &[Inline],
    align: Align,
    header: bool,
    size: u32,
    link: &mut dyn FnMut(&str) -> String,
) -> String {
    let algn = match align {
        Align::None => "",
        Align::Left => " algn=\"l\"",
        Align::Center => " algn=\"ctr\"",
        Align::Right => " algn=\"r\"",
    };
    let look = Look { bold: header, size: Some(size), fill: true };
    let mut out = String::new();
    let mut chars = 0;
    runs(inlines, look, link, None, &mut out, &mut chars, 0);
    if out.is_empty() {
        format!("<a:p><a:pPr{algn}/><a:endParaRPr lang=\"en-US\" sz=\"{size}\" dirty=\"0\"/></a:p>")
    } else {
        format!("<a:p><a:pPr{algn}/>{out}</a:p>")
    }
}

// ---- reading ----------------------------------------------------------------

/// The external links a slide holds, by relationship id.
pub(in super::super) type Links = HashMap<String, String>;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Bullet {
    No,
    Dot,
    Num(u64),
}

/// One paragraph as read, before it is a block.
struct Read {
    lvl: usize,
    bullet: Bullet,
    margin: i64,
    /// `spcBef` of 0 stated: how this module marks a line of code.
    tight: bool,
    /// The one size every text run carries, if they all carry the same.
    size: Option<u32>,
    bold: bool,
    all_code: bool,
    inlines: Vec<Inline>,
}

enum Piece {
    Text { text: String, style: Style, href: Option<String>, size: Option<u32> },
    Break,
}

/// The paragraphs of the text body `body` as blocks. `bulleted` is whether
/// a paragraph that says nothing about its bullet has one (a body
/// placeholder's do); `own` whether this app wrote the file, which is the
/// only time a size, an indent or a font means a heading, a quotation or
/// code.
pub(in super::super) fn blocks_of(
    body: Node<'_, '_>,
    links: &Links,
    bulleted: bool,
    own: bool,
) -> Vec<Block> {
    let paras: Vec<Read> = body
        .children()
        .filter(|n| is_named(n, "p"))
        .map(|p| read_paragraph(p, links, bulleted))
        .collect();
    let mut blocks = Vec::new();
    let mut at = 0;
    while at < paras.len() {
        let para = &paras[at];
        if own && para.tight && para.bullet == Bullet::No && para.all_code {
            let mut lines = Vec::new();
            while let Some(line) = paras.get(at) {
                if !(line.tight && line.bullet == Bullet::No && line.all_code) {
                    break;
                }
                lines.push(crate::documents::formats::markdown::plain_text(&line.inlines));
                at += 1;
            }
            blocks.push(Block::Code { lang: String::new(), text: lines.join("\n") });
            continue;
        }
        if para.bullet != Bullet::No {
            let list = list_from(&paras, &mut at, para.lvl);
            blocks.push(Block::List(list));
            continue;
        }
        if para.inlines.is_empty() {
            at += 1;
            continue;
        }
        if own && let Some(level) = heading_level(para) {
            blocks.push(Block::Heading { level, text: unbold(&para.inlines) });
            at += 1;
            continue;
        }
        if own && para.margin == QUOTE_MARGIN {
            let mut inner = Vec::new();
            while let Some(line) = paras.get(at) {
                if line.bullet != Bullet::No
                    || line.margin != QUOTE_MARGIN
                    || line.inlines.is_empty()
                {
                    break;
                }
                inner.push(Block::Paragraph(line.inlines.clone()));
                at += 1;
            }
            blocks.push(Block::Quote(inner));
            continue;
        }
        blocks.push(Block::Paragraph(para.inlines.clone()));
        at += 1;
    }
    blocks
}

fn heading_level(para: &Read) -> Option<u8> {
    let size = para.size?;
    if !para.bold {
        return None;
    }
    HEADING_SIZES.iter().position(|s| *s == size).map(|at| at as u8 + 1)
}

/// `inlines` with the bold a heading is drawn in taken off again.
fn unbold(inlines: &[Inline]) -> Vec<Inline> {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text { text, style } => {
                Inline::Text { text: text.clone(), style: Style { bold: false, ..*style } }
            }
            Inline::Link { href, text } => Inline::Link { href: href.clone(), text: unbold(text) },
            other => other.clone(),
        })
        .collect()
}

/// The list that starts at `paras[*at]`, whose items are `level` deep, and
/// moves `at` past it. The first paragraph is always taken, so the caller's
/// loop always moves on.
fn list_from(paras: &[Read], at: &mut usize, level: usize) -> List {
    let first = &paras[*at];
    let numbered = matches!(first.bullet, Bullet::Num(_));
    let start = match first.bullet {
        Bullet::Num(n) => Some(n),
        _ => None,
    };
    let mut items: Vec<Item> = Vec::new();
    while let Some(para) = paras.get(*at) {
        if para.bullet == Bullet::No || para.lvl < level {
            break;
        }
        if para.lvl > level {
            let nested = list_from(paras, at, para.lvl);
            match items.last_mut() {
                Some(last) => last.blocks.push(Block::List(nested)),
                None => items.push(Item { task: None, blocks: vec![Block::List(nested)] }),
            }
            continue;
        }
        if matches!(para.bullet, Bullet::Num(_)) != numbered {
            break;
        }
        items.push(item_of(para));
        *at += 1;
    }
    List { start, items }
}

fn item_of(para: &Read) -> Item {
    let mut inlines = para.inlines.clone();
    let mut task = None;
    if let Some(Inline::Text { text, style }) = inlines.first_mut() {
        for (glyph, done) in [(TASK_OPEN, false), (TASK_DONE, true)] {
            if let Some(rest) = text.strip_prefix(glyph) {
                task = Some(done);
                *text = rest.to_string();
                let _ = style;
                break;
            }
        }
    }
    if task.is_some()
        && matches!(inlines.first(), Some(Inline::Text { text, .. }) if text.is_empty())
    {
        inlines.remove(0);
    }
    Item { task, blocks: vec![Block::Paragraph(inlines)] }
}

fn number<T: std::str::FromStr>(node: Option<Node<'_, '_>>, name: &str) -> Option<T> {
    node.and_then(|n| n.attribute(name)).and_then(|v| v.trim().parse().ok())
}

fn read_paragraph(p: Node<'_, '_>, links: &Links, bulleted: bool) -> Read {
    let props = p.children().find(|n| is_named(n, "pPr"));
    let lvl = number::<usize>(props, "lvl").unwrap_or(0).min(MAX_LEVEL);
    let margin = number::<i64>(props, "marL").unwrap_or(0);
    let mut bullet = if bulleted { Bullet::Dot } else { Bullet::No };
    let mut tight = false;
    if let Some(props) = props {
        for child in props.children().filter(|c| c.is_element()) {
            match child.tag_name().name() {
                "buNone" => bullet = Bullet::No,
                "buChar" | "buBlip" => bullet = Bullet::Dot,
                "buAutoNum" => {
                    bullet = Bullet::Num(number::<u64>(Some(child), "startAt").unwrap_or(1));
                }
                "spcBef" => {
                    tight = child
                        .children()
                        .any(|s| is_named(&s, "spcPts") && s.attribute("val") == Some("0"));
                }
                _ => {}
            }
        }
    }

    let mut pieces = Vec::new();
    for part in children(p) {
        match part.tag_name().name() {
            "r" | "fld" => {
                if is_named(&part, "fld")
                    && attr(&part, "type")
                        .is_some_and(|t| t.to_ascii_lowercase().starts_with("slidenum"))
                {
                    continue;
                }
                let text: String = part
                    .children()
                    .filter(|n| is_named(n, "t"))
                    .map(|t| t.text().unwrap_or_default())
                    .collect();
                if text.is_empty() {
                    continue;
                }
                let props = part.children().find(|n| is_named(n, "rPr"));
                let flag = |name: &str| {
                    props.and_then(|pr| attr(&pr, name)).is_some_and(|v| matches!(v, "1" | "true"))
                };
                let style = Style {
                    bold: flag("b"),
                    italic: flag("i"),
                    strike: props
                        .and_then(|pr| attr(&pr, "strike"))
                        .is_some_and(|v| v != "noStrike"),
                    code: props.is_some_and(is_monospace),
                };
                let href = props
                    .and_then(|pr| pr.children().find(|n| is_named(n, "hlinkClick")))
                    .and_then(|link| rel_id(&link))
                    .map(str::to_string);
                let size = number::<u32>(props, "sz");
                pieces.push(Piece::Text { text, style, href, size });
            }
            "br" => pieces.push(Piece::Break),
            _ => {}
        }
    }

    let texts = || {
        pieces.iter().filter_map(|piece| match piece {
            Piece::Text { size, style, .. } => Some((*size, *style)),
            Piece::Break => None,
        })
    };
    let size = texts()
        .next()
        .and_then(|(size, _)| size)
        .filter(|first| texts().all(|(size, _)| size == Some(*first)));
    let bold = texts().next().is_some() && texts().all(|(_, style)| style.bold);
    let all_code = texts().all(|(_, style)| style.code);
    Read { lvl, bullet, margin, tight, size, bold, all_code, inlines: inlines_of(pieces, links) }
}

/// Whether a run's font is a fixed-width one: what Markdown calls code.
fn is_monospace(props: Node<'_, '_>) -> bool {
    props.children().filter(|n| is_named(n, "latin")).any(|font| {
        font.attribute("typeface").is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            name.contains("consolas") || name.contains("courier") || name.contains("mono")
        })
    })
}

/// Pieces of text as inlines: runs of one style joined, runs that share a
/// link made into that one link.
fn inlines_of(pieces: Vec<Piece>, links: &Links) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut open: Option<(String, Vec<Inline>)> = None;
    let close = |open: &mut Option<(String, Vec<Inline>)>, out: &mut Vec<Inline>| {
        if let Some((href, text)) = open.take() {
            out.push(Inline::Link { href, text });
        }
    };
    for piece in pieces {
        let (target, inline) = match piece {
            Piece::Break => (None, Inline::Break),
            Piece::Text { text, style, href, .. } => {
                let url =
                    href.and_then(|rid| links.get(&rid).cloned()).filter(|url| allowed_link(url));
                (url, Inline::Text { text, style })
            }
        };
        match target {
            Some(url) => {
                if open.as_ref().is_some_and(|(href, _)| *href != url) {
                    close(&mut open, &mut out);
                }
                let (_, text) = open.get_or_insert_with(|| (url, Vec::new()));
                push_joined(text, inline);
            }
            None => {
                close(&mut open, &mut out);
                push_joined(&mut out, inline);
            }
        }
    }
    close(&mut open, &mut out);
    out
}

/// `inline` on the end of `into`, joined to the last if both are text in the
/// same style.
fn push_joined(into: &mut Vec<Inline>, inline: Inline) {
    if let (Some(Inline::Text { text: last, style: before }), Inline::Text { text, style }) =
        (into.last_mut(), &inline)
        && before == style
    {
        last.push_str(text);
        return;
    }
    into.push(inline);
}

/// The words of a text body without any structure: a paragraph a line, a
/// line break a line.
pub(in super::super) fn plain_of(body: Node<'_, '_>) -> String {
    let mut lines = Vec::new();
    for p in body.children().filter(|n| is_named(n, "p")) {
        let mut line = String::new();
        for part in children(p) {
            match part.tag_name().name() {
                "r" | "fld" => {
                    if is_named(&part, "fld")
                        && attr(&part, "type")
                            .is_some_and(|t| t.to_ascii_lowercase().starts_with("slidenum"))
                    {
                        continue;
                    }
                    for t in part.children().filter(|n| is_named(n, "t")) {
                        line.push_str(t.text().unwrap_or_default());
                    }
                }
                "br" => line.push('\n'),
                _ => {}
            }
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// The table in the `a:tbl` element `tbl`: its first row the head, the rest
/// the body, every row as wide as the widest, each column aligned as its
/// head cell is.
pub(in super::super) fn table_of(tbl: Node<'_, '_>, links: &Links) -> Option<Table> {
    let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
    let mut align: Vec<Align> = Vec::new();
    for (at, row) in tbl.children().filter(|n| is_named(n, "tr")).take(MAX_ROWS).enumerate() {
        let mut cells = Vec::new();
        for cell in row.children().filter(|n| is_named(n, "tc")).take(MAX_COLUMNS) {
            let mut inlines: Vec<Inline> = Vec::new();
            let mut cell_align = Align::None;
            if let Some(body) = cell.children().find(|n| is_named(n, "txBody")) {
                for (line, p) in body.children().filter(|n| is_named(n, "p")).enumerate() {
                    if line == 0 {
                        cell_align = align_of(p);
                    } else {
                        inlines.push(Inline::Break);
                    }
                    for inline in read_paragraph(p, links, false).inlines {
                        push_joined(&mut inlines, inline);
                    }
                }
            }
            if at == 0 {
                align.push(cell_align);
            }
            cells.push(inlines);
        }
        rows.push(cells);
    }
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return None;
    }
    align.resize(width, Align::None);
    for row in &mut rows {
        row.resize_with(width, Vec::new);
    }
    // The head is drawn bold whatever it says, so bold there says nothing.
    let head = rows.remove(0).iter().map(|cell| unbold(cell)).collect();
    Some(Table { align, head, rows })
}

fn align_of(p: Node<'_, '_>) -> Align {
    let algn = p.children().find(|n| is_named(n, "pPr")).and_then(|pr| pr.attribute("algn"));
    match algn {
        Some("l") => Align::Left,
        Some("ctr") => Align::Center,
        Some("r") => Align::Right,
        _ => Align::None,
    }
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;
    use crate::documents::formats::markdown::{Align, Table};

    const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

    fn styled(text: &str, style: Style) -> Inline {
        Inline::Text { text: text.into(), style }
    }

    fn bold() -> Style {
        Style { bold: true, ..Style::default() }
    }

    fn paragraph(inlines: Vec<Inline>) -> Block {
        Block::Paragraph(inlines)
    }

    fn item(inlines: Vec<Inline>, nested: Option<List>) -> Item {
        let mut blocks = vec![paragraph(inlines)];
        blocks.extend(nested.map(Block::List));
        Item { task: None, blocks }
    }

    /// `blocks` drawn, wrapped as a text body, and read back as `own`.
    fn round(blocks: &[Block], own: bool) -> Vec<Block> {
        let mut count = 0;
        let mut links = Links::new();
        let drawn = {
            let mut file = |url: &str| {
                count += 1;
                let id = format!("rId{count}");
                links.insert(id.clone(), url.to_string());
                id
            };
            paragraphs_of(blocks, "2563EB", &mut file)
        };
        let xml: String = drawn.iter().map(|p| p.xml.as_str()).collect();
        let text = format!("<a:txBody {NS}><a:bodyPr/>{xml}</a:txBody>");
        let doc = Document::parse(&text).unwrap();
        blocks_of(doc.root_element(), &links, false, own)
    }

    #[test]
    fn paragraphs_and_styles_come_back_as_they_went() {
        let blocks = vec![
            paragraph(vec![
                Inline::plain("Plain, "),
                styled("bold", bold()),
                Inline::plain(" and "),
                styled("italic", Style { italic: true, ..Style::default() }),
                Inline::plain(", "),
                styled("struck", Style { strike: true, ..Style::default() }),
                Inline::plain(" and "),
                styled("code", Style { code: true, ..Style::default() }),
                Inline::Break,
                Inline::plain("next line & <escaped>"),
            ]),
            paragraph(vec![
                Inline::plain("See "),
                Inline::Link {
                    href: "https://example.com/a?b=1&c=2".into(),
                    text: vec![Inline::plain("the "), styled("page", bold())],
                },
                Inline::plain("."),
            ]),
        ];
        assert_eq!(round(&blocks, true), blocks);
        assert_eq!(round(&blocks, false), blocks);
    }

    #[test]
    fn a_link_that_goes_nowhere_outside_the_app_is_only_its_words() {
        let blocks = vec![paragraph(vec![Inline::Link {
            href: "files:abc".into(),
            text: vec![Inline::plain("the file")],
        }])];
        assert_eq!(round(&blocks, true), vec![paragraph(vec![Inline::plain("the file")])]);
    }

    #[test]
    fn lists_nest_number_and_carry_tasks() {
        let nested = List {
            start: None,
            items: vec![
                item(vec![Inline::plain("deep")], None),
                item(vec![Inline::plain("deeper")], None),
            ],
        };
        let blocks = vec![
            Block::List(List {
                start: None,
                items: vec![
                    item(vec![Inline::plain("one")], Some(nested)),
                    Item {
                        task: Some(true),
                        blocks: vec![paragraph(vec![styled("done", bold())])],
                    },
                    Item {
                        task: Some(false),
                        blocks: vec![paragraph(vec![Inline::plain("todo")])],
                    },
                ],
            }),
            Block::List(List {
                start: Some(3),
                items: vec![
                    item(vec![Inline::plain("third")], None),
                    item(vec![Inline::plain("fourth")], None),
                ],
            }),
        ];
        assert_eq!(round(&blocks, true), blocks);
    }

    #[test]
    fn numbers_say_where_they_start_and_a_bullet_has_the_accent() {
        let list =
            Block::List(List { start: Some(7), items: vec![item(vec![Inline::plain("x")], None)] });
        let drawn = paragraphs_of(&[list], "ABCDEF", &mut |_| String::new());
        assert!(drawn[0].xml.contains("buAutoNum type=\"arabicPeriod\" startAt=\"7\""));
        assert!(drawn[0].xml.contains("<a:srgbClr val=\"ABCDEF\"/>"));
        let list =
            Block::List(List { start: None, items: vec![item(vec![Inline::plain("x")], None)] });
        let drawn = paragraphs_of(&[list], "ABCDEF", &mut |_| String::new());
        assert!(drawn[0].xml.contains("buChar"));
    }

    #[test]
    fn headings_quotes_and_code_are_what_this_app_wrote_and_nothing_else() {
        let blocks = vec![
            Block::Heading { level: 2, text: vec![Inline::plain("Why")] },
            Block::Heading { level: 6, text: vec![styled("Tiny", Style::default())] },
            Block::Quote(vec![
                paragraph(vec![Inline::plain("To be")]),
                paragraph(vec![Inline::plain("or not")]),
            ]),
            Block::Code { lang: String::new(), text: "fn main() {\n\n    go();\n}".into() },
            paragraph(vec![styled("just code", Style { code: true, ..Style::default() })]),
            paragraph(vec![styled("just bold", bold())]),
        ];
        assert_eq!(round(&blocks, true), blocks);
        // From elsewhere the same properties mean nothing of the kind.
        let elsewhere = round(&blocks, false);
        assert!(elsewhere.iter().all(|b| matches!(b, Block::Paragraph(_))));
    }

    #[test]
    fn what_a_slide_cannot_hold_is_left_out_and_pictures_are_their_words() {
        let blocks = vec![
            paragraph(vec![Inline::plain("a")]),
            Block::Rule,
            Block::PageBreak,
            paragraph(vec![Inline::Picture { key: "files:x".into(), alt: "a cat".into() }]),
        ];
        assert_eq!(
            round(&blocks, true),
            vec![paragraph(vec![Inline::plain("a")]), paragraph(vec![Inline::plain("a cat")])]
        );
    }

    #[test]
    fn a_deck_from_elsewhere_has_bullets_where_a_body_placeholder_does() {
        let text = format!(
            "<a:txBody {NS}><a:p><a:r><a:t>first</a:t></a:r></a:p>\
             <a:p><a:pPr lvl=\"1\"/><a:r><a:t>second</a:t></a:r></a:p>\
             <a:p><a:pPr><a:buNone/></a:pPr><a:r><a:t>plain</a:t></a:r></a:p></a:txBody>"
        );
        let doc = Document::parse(&text).unwrap();
        let blocks = blocks_of(doc.root_element(), &Links::new(), true, false);
        let expected = vec![
            Block::List(List {
                start: None,
                items: vec![item(
                    vec![Inline::plain("first")],
                    Some(List {
                        start: None,
                        items: vec![item(vec![Inline::plain("second")], None)],
                    }),
                )],
            }),
            paragraph(vec![Inline::plain("plain")]),
        ];
        assert_eq!(blocks, expected);
    }

    #[test]
    fn a_table_cell_and_a_table_read_back_with_their_alignment() {
        let table = Table {
            align: vec![Align::Left, Align::Center, Align::Right, Align::None],
            head: vec![
                vec![Inline::plain("a")],
                vec![Inline::plain("b")],
                vec![Inline::plain("c")],
                vec![Inline::plain("d")],
            ],
            rows: vec![vec![
                vec![styled("x", bold())],
                vec![],
                vec![Inline::plain("z"), Inline::Break, Inline::plain("w")],
                vec![Inline::plain("&")],
            ]],
        };
        let mut xml = String::new();
        for (at, row) in std::iter::once(&table.head).chain(&table.rows).enumerate() {
            xml.push_str("<a:tr>");
            for (c, cell) in row.iter().enumerate() {
                let p = cell_paragraph(cell, table.align[c], at == 0, 1600, &mut |_| String::new());
                xml.push_str(&format!("<a:tc><a:txBody><a:bodyPr/>{p}</a:txBody></a:tc>"));
            }
            xml.push_str("</a:tr>");
        }
        let text = format!("<a:tbl {NS}><a:tblGrid/>{xml}</a:tbl>");
        let doc = Document::parse(&text).unwrap();
        let back = table_of(doc.root_element(), &Links::new()).unwrap();
        // The head's cells are bold in the file and so are bold when read.
        let unbolded = |cells: &[Vec<Inline>]| -> Vec<Vec<Inline>> {
            cells.iter().map(|c| unbold(c)).collect()
        };
        assert_eq!(unbolded(&back.head), table.head);
        assert_eq!(back.align, table.align);
        assert_eq!(back.rows, table.rows);
    }

    #[test]
    fn plain_text_keeps_its_lines() {
        let xml = plain_paragraphs("one\n\ntwo");
        let text = format!("<a:txBody {NS}>{xml}</a:txBody>");
        let doc = Document::parse(&text).unwrap();
        assert_eq!(plain_of(doc.root_element()), "one\n\ntwo");
        let xml = plain_paragraph("a\nb", "");
        let text = format!("<a:txBody {NS}>{xml}</a:txBody>");
        let doc = Document::parse(&text).unwrap();
        assert_eq!(plain_of(doc.root_element()), "a\nb");
    }
}
