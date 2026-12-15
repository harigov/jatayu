//! Writing a text document as a Word file (`.docx`).
//!
//! A Word file is a zip of XML parts that must agree with each other: a
//! content type for every part, a relationship for every part the body
//! points to (the styles, the numbering, the footer, each picture, each
//! link), `w:sectPr` last in the body, and the children of every property
//! element in the order the schema gives, which Word enforces by offering to
//! "repair" a file that breaks it. This writes the smallest such package
//! that carries what a [`Block`] tree holds, and writes it so that
//! [`super::load`] reads the very same blocks back.
//!
//! Choices that make the way back exact, none of which a reader sees:
//!
//! - every list is its own `w:num` (a numbered one with its start as a
//!   `startOverride`), so two lists never run together;
//! - what belongs to a list item but is not its first paragraph is written
//!   with `numId` 0 at the item's level (Word's own way to say "indented
//!   under this item, without a number");
//! - a code block's first paragraph holds a bookmark `jatayu_code[_hex]`
//!   that says where it begins and in which language, so two code blocks in
//!   a row stay two;
//! - a table's bold header comes from its style's first-row formatting, not
//!   from bold runs, so a header that was bold on purpose is still told
//!   from one that only looks so.
//!
//! What a Word file cannot say for a block that sits inside another -- a
//! table, a heading or a rule inside a quote or a list item -- is written
//! after the quote or the item, at the top level.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use jatayu_core::authoring::{Paper, Picture, Pictures, TextDoc};

use crate::documents::formats::WriteError;
use crate::documents::formats::markdown::{Align, Block, Inline, List, Style, Table, lone_picture};
use crate::documents::formats::package::{
    Package, esc, ooxml_app_props, ooxml_core_props, ooxml_root_rels,
};
use crate::documents::formats::zipped::MAX_DEPTH;

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
    xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
    xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// One inch, in twentieths of a point.
const MARGIN: u64 = 1440;
/// English Metric Units in a twentieth of a point.
const EMU_PER_TWIP: u64 = 635;
/// EMU in a pixel at the 96 a screen has to the inch.
const EMU_PER_PIXEL: u64 = 9525;
/// The most columns Word lets a table have.
const MAX_TABLE_COLUMNS: usize = 63;
/// The deepest a list is numbered: Word has nine levels.
const LAST_LEVEL: usize = 8;
/// What a bookmark's name may hold of a code block's language, in bytes
/// (Word's names are at most forty characters, and the marker takes twelve).
const LANG_BYTES: usize = 14;

/// `doc`, whose Markdown is `blocks`, as a Word file.
pub fn write(doc: &TextDoc, blocks: &[Block], pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    let (page_w, page_h) = match doc.paper {
        Paper::A4 => (11906, 16838),
        Paper::Letter => (12240, 15840),
    };
    let mut out = Out::new(pictures, page_w - 2 * MARGIN, page_h - 2 * MARGIN);
    out.blocks(blocks, 0);
    if out.body.is_empty() {
        // A body must hold something to open in every program.
        out.body.push_str("<w:p/>");
    }

    let numbered = !out.nums.is_empty();
    let png = out.media.iter().any(|m| m.picture.extension() == "png");
    let jpeg = out.media.iter().any(|m| m.picture.extension() == "jpeg");

    let document = format!(
        "{XML}<w:document {NS}><w:body>{}<w:sectPr>\
         <w:footerReference w:type=\"default\" r:id=\"rId4\"/>\
         <w:pgSz w:w=\"{page_w}\" w:h=\"{page_h}\"/>\
         <w:pgMar w:top=\"{MARGIN}\" w:right=\"{MARGIN}\" w:bottom=\"{MARGIN}\" \
         w:left=\"{MARGIN}\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>\
         </w:sectPr></w:body></w:document>",
        out.body
    );

    let mut rels = String::new();
    let fixed = |rels: &mut String, id: &str, kind: &str, target: &str| {
        let _ =
            write!(rels, "<Relationship Id=\"{id}\" Type=\"{REL}/{kind}\" Target=\"{target}\"/>");
    };
    fixed(&mut rels, "rId1", "styles", "styles.xml");
    if numbered {
        fixed(&mut rels, "rId2", "numbering", "numbering.xml");
    }
    fixed(&mut rels, "rId3", "settings", "settings.xml");
    fixed(&mut rels, "rId4", "footer", "footer1.xml");
    for media in &out.media {
        let target = format!("media/{}", media.name);
        fixed(&mut rels, &media.rid, "image", &target);
    }
    for (href, rid) in &out.links {
        let _ = write!(
            rels,
            "<Relationship Id=\"{rid}\" Type=\"{REL}/hyperlink\" Target=\"{}\" \
             TargetMode=\"External\"/>",
            esc(href)
        );
    }
    let rels = format!(
        "{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         {rels}</Relationships>"
    );

    let mut types = String::from(
        "<Default Extension=\"rels\" \
         ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>",
    );
    if png {
        types.push_str("<Default Extension=\"png\" ContentType=\"image/png\"/>");
    }
    if jpeg {
        types.push_str("<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>");
    }
    let office = "application/vnd.openxmlformats-officedocument";
    let over = |types: &mut String, part: &str, kind: &str| {
        let _ = write!(types, "<Override PartName=\"/{part}\" ContentType=\"{kind}\"/>");
    };
    over(&mut types, "word/document.xml", &format!("{office}.wordprocessingml.document.main+xml"));
    over(&mut types, "word/styles.xml", &format!("{office}.wordprocessingml.styles+xml"));
    if numbered {
        over(&mut types, "word/numbering.xml", &format!("{office}.wordprocessingml.numbering+xml"));
    }
    over(&mut types, "word/settings.xml", &format!("{office}.wordprocessingml.settings+xml"));
    over(&mut types, "word/footer1.xml", &format!("{office}.wordprocessingml.footer+xml"));
    over(
        &mut types,
        "docProps/core.xml",
        "application/vnd.openxmlformats-package.core-properties+xml",
    );
    over(&mut types, "docProps/app.xml", &format!("{office}.extended-properties+xml"));
    let types = format!(
        "{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         {types}</Types>"
    );

    let mut zip = Package::new();
    zip.deflated("[Content_Types].xml", types.as_bytes())?;
    zip.deflated("_rels/.rels", ooxml_root_rels("word/document.xml").as_bytes())?;
    zip.deflated("docProps/core.xml", ooxml_core_props(&doc.title).as_bytes())?;
    zip.deflated("docProps/app.xml", ooxml_app_props().as_bytes())?;
    zip.deflated("word/document.xml", document.as_bytes())?;
    zip.deflated("word/_rels/document.xml.rels", rels.as_bytes())?;
    zip.deflated("word/styles.xml", styles().as_bytes())?;
    if numbered {
        zip.deflated("word/numbering.xml", numbering(&out.nums).as_bytes())?;
    }
    zip.deflated("word/settings.xml", settings().as_bytes())?;
    zip.deflated("word/footer1.xml", footer().as_bytes())?;
    for media in &out.media {
        zip.stored(&format!("word/media/{}", media.name), &media.picture.bytes)?;
    }
    zip.finish()
}

// ---- the body ----------------------------------------------------------------

/// A picture put in the package.
struct Media<'a> {
    rid: String,
    name: String,
    picture: &'a Picture,
}

/// A list's numbering: one `w:num`.
struct Num {
    ordered: bool,
    start: u64,
    level: usize,
}

/// What a paragraph's properties say.
#[derive(Default)]
struct Props<'s> {
    style: Option<&'s str>,
    /// `numId` and `ilvl`.
    num: Option<(usize, usize)>,
    /// A rule: a line under an empty paragraph.
    rule: bool,
    /// Space before and after, in twentieths of a point.
    spacing: Option<(u32, u32)>,
    /// Left indent in twentieths of a point.
    indent: Option<u64>,
    jc: Option<&'s str>,
}

impl Props<'_> {
    /// The `w:pPr`, its children in the schema's order.
    fn xml(&self) -> String {
        let mut s = String::new();
        if let Some(style) = self.style {
            let _ = write!(s, "<w:pStyle w:val=\"{style}\"/>");
        }
        if let Some((id, level)) = self.num {
            let _ = write!(
                s,
                "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{id}\"/></w:numPr>"
            );
        }
        if self.rule {
            s.push_str(
                "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" \
                 w:color=\"A0A0A0\"/></w:pBdr>",
            );
        }
        if let Some((before, after)) = self.spacing {
            let _ = write!(s, "<w:spacing w:before=\"{before}\" w:after=\"{after}\"/>");
        }
        if let Some(left) = self.indent {
            let _ = write!(s, "<w:ind w:left=\"{left}\"/>");
        }
        if let Some(jc) = self.jc {
            let _ = write!(s, "<w:jc w:val=\"{jc}\"/>");
        }
        if s.is_empty() { s } else { format!("<w:pPr>{s}</w:pPr>") }
    }
}

struct Out<'a> {
    pictures: &'a Pictures,
    /// The text area, in twentieths of a point.
    width: u64,
    height: u64,
    body: String,
    nums: Vec<Num>,
    media: Vec<Media<'a>>,
    media_by_key: BTreeMap<String, usize>,
    links: BTreeMap<String, String>,
    next_rid: u32,
    next_shape: u32,
    next_mark: u32,
}

impl<'a> Out<'a> {
    fn new(pictures: &'a Pictures, width: u64, height: u64) -> Self {
        Self {
            pictures,
            width,
            height,
            body: String::new(),
            nums: Vec::new(),
            media: Vec::new(),
            media_by_key: BTreeMap::new(),
            links: BTreeMap::new(),
            // 1 to 4 are the styles, numbering, settings and footer.
            next_rid: 10,
            next_shape: 1,
            next_mark: 1,
        }
    }

    fn rid(&mut self) -> String {
        let id = format!("rId{}", self.next_rid);
        self.next_rid += 1;
        id
    }

    fn blocks(&mut self, blocks: &[Block], depth: usize) {
        for block in blocks {
            self.block(block, depth);
        }
    }

    fn block(&mut self, block: &Block, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match block {
            Block::Heading { level, text } => {
                let style = format!("Heading{}", (*level).clamp(1, 6));
                let content = self.inlines(text, false);
                self.para(&Props { style: Some(&style), ..Props::default() }, &content);
            }
            Block::Paragraph(inlines) => match lone_picture(inlines) {
                Some((key, alt)) => {
                    // A picture on a line of its own is centred; one the
                    // file does not have leaves nothing behind.
                    if let Some(run) = self.picture(key, alt) {
                        self.para(&Props { jc: Some("center"), ..Props::default() }, &run);
                    }
                }
                None => {
                    let content = self.inlines(inlines, false);
                    self.para(&Props::default(), &content);
                }
            },
            Block::List(list) => self.list(list, 0, depth),
            Block::Table(table) => self.table(table),
            Block::Code { lang, text } => self.code(lang, text, None),
            Block::Quote(blocks) => self.quote(blocks, 1, depth),
            Block::Rule => {
                self.para(&Props { rule: true, spacing: Some((120, 120)), ..Props::default() }, "")
            }
            Block::PageBreak => self.para(&Props::default(), "<w:r><w:br w:type=\"page\"/></w:r>"),
        }
    }

    fn para(&mut self, props: &Props<'_>, content: &str) {
        let _ = write!(self.body, "<w:p>{}{content}</w:p>", props.xml());
    }

    // ---- lists ---------------------------------------------------------------

    fn list(&mut self, list: &List, level: usize, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let level = level.min(LAST_LEVEL);
        self.nums.push(Num {
            ordered: list.start.is_some(),
            start: list.start.unwrap_or(1),
            level,
        });
        let id = self.nums.len();
        for item in &list.items {
            let (first, rest) = match item.blocks.split_first() {
                Some((Block::Paragraph(inlines), rest)) => (Some(inlines), rest),
                _ => (None, item.blocks.as_slice()),
            };
            let mut content = String::new();
            if let Some(done) = item.task {
                let mark = if done { "\u{2611} " } else { "\u{2610} " };
                content.push_str(&text_run(mark, Style::default(), false));
            }
            if let Some(inlines) = first {
                content.push_str(&self.inlines(inlines, false));
            }
            self.para(
                &Props { style: Some("ListParagraph"), num: Some((id, level)), ..Props::default() },
                &content,
            );
            let indent = 720 + 360 * level as u64;
            for block in rest {
                match block {
                    Block::List(nested) => self.list(nested, level + 1, depth + 1),
                    Block::Paragraph(inlines) => {
                        let content = self.inlines(inlines, false);
                        self.para(
                            &Props {
                                style: Some("ListParagraph"),
                                num: Some((0, level)),
                                indent: Some(indent),
                                ..Props::default()
                            },
                            &content,
                        );
                    }
                    Block::Code { lang, text } => self.code(lang, text, Some((level, indent))),
                    other => self.block(other, depth + 1),
                }
            }
        }
    }

    // ---- quotes and code -----------------------------------------------------

    fn quote(&mut self, blocks: &[Block], level: u64, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for block in blocks {
            match block {
                Block::Paragraph(inlines) => {
                    let content = self.inlines(inlines, false);
                    let indent = (level > 1).then_some(720 * level);
                    self.para(
                        &Props { style: Some("Quote"), indent, ..Props::default() },
                        &content,
                    );
                }
                Block::Quote(inner) => self.quote(inner, level + 1, depth + 1),
                other => self.block(other, depth + 1),
            }
        }
    }

    /// One `Code` paragraph a line. `inside` is the list level and indent of
    /// the item it belongs to, if any.
    fn code(&mut self, lang: &str, text: &str, inside: Option<(usize, u64)>) {
        let mut name = String::from("jatayu_code");
        let mut end = lang.len().min(LANG_BYTES);
        while !lang.is_char_boundary(end) {
            end -= 1;
        }
        if end > 0 {
            name.push('_');
            for byte in lang[..end].bytes() {
                let _ = write!(name, "{byte:02x}");
            }
        }
        let mark = self.next_mark;
        self.next_mark += 1;
        for (at, line) in text.split('\n').enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let props = Props {
                style: Some("Code"),
                num: inside.map(|(level, _)| (0, level)),
                indent: inside.map(|(_, indent)| indent),
                ..Props::default()
            };
            let mut content = String::new();
            if at == 0 {
                let _ = write!(content, "<w:bookmarkStart w:id=\"{mark}\" w:name=\"{name}\"/>");
            }
            content.push_str(&plain_run(line));
            if at == 0 {
                let _ = write!(content, "<w:bookmarkEnd w:id=\"{mark}\"/>");
            }
            self.para(&props, &content);
        }
    }

    // ---- tables --------------------------------------------------------------

    fn table(&mut self, table: &Table) {
        let columns = table
            .head
            .len()
            .max(table.rows.iter().map(Vec::len).max().unwrap_or(0))
            .min(MAX_TABLE_COLUMNS);
        if columns == 0 {
            return;
        }
        let each = self.width / columns as u64;
        let mut xml = format!(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/>\
             <w:tblW w:w=\"{}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/>\
             <w:tblLook w:val=\"0420\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"0\" \
             w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>",
            each * columns as u64
        );
        for _ in 0..columns {
            let _ = write!(xml, "<w:gridCol w:w=\"{each}\"/>");
        }
        xml.push_str("</w:tblGrid>");
        let all = std::iter::once((&table.head, true)).chain(table.rows.iter().map(|r| (r, false)));
        for (row, head) in all {
            xml.push_str("<w:tr>");
            if head {
                xml.push_str("<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>");
            }
            for column in 0..columns {
                let jc = match table.align.get(column) {
                    Some(Align::Left) => Some("left"),
                    Some(Align::Center) => Some("center"),
                    Some(Align::Right) => Some("right"),
                    _ => None,
                };
                let content = match row.get(column) {
                    Some(inlines) => self.inlines(inlines, false),
                    None => String::new(),
                };
                let props = Props { spacing: Some((40, 40)), jc, ..Props::default() };
                let _ = write!(
                    xml,
                    "<w:tc><w:tcPr><w:tcW w:w=\"{each}\" w:type=\"dxa\"/></w:tcPr>\
                     <w:p>{}{content}</w:p></w:tc>",
                    props.xml()
                );
            }
            xml.push_str("</w:tr>");
        }
        xml.push_str("</w:tbl>");
        self.body.push_str(&xml);
        // Two tables with nothing between them are one table to Word, and
        // the body may not end on a table.
        self.para(&Props { spacing: Some((0, 0)), ..Props::default() }, "");
    }

    // ---- runs ----------------------------------------------------------------

    fn inlines(&mut self, inlines: &[Inline], in_link: bool) -> String {
        let mut out = String::new();
        for inline in inlines {
            match inline {
                Inline::Text { text, style } => out.push_str(&text_run(text, *style, in_link)),
                Inline::Link { href, text } => {
                    if in_link || !linkable(href) {
                        out.push_str(&self.inlines(text, in_link));
                        continue;
                    }
                    let mut inner = self.inlines(text, true);
                    if inner.is_empty() {
                        inner = text_run(href, Style::default(), true);
                    }
                    let rid = self.link(href);
                    let _ = write!(
                        out,
                        "<w:hyperlink r:id=\"{rid}\" w:history=\"1\">{inner}</w:hyperlink>"
                    );
                }
                Inline::Picture { key, alt } => {
                    if let Some(run) = self.picture(key, alt) {
                        out.push_str(&run);
                    }
                }
                Inline::Break => out.push_str("<w:r><w:br/></w:r>"),
            }
        }
        out
    }

    /// The relationship that points to `href`, made on the first use.
    fn link(&mut self, href: &str) -> String {
        if let Some(rid) = self.links.get(href) {
            return rid.clone();
        }
        let rid = self.rid();
        self.links.insert(href.to_string(), rid.clone());
        rid
    }

    /// An inline drawing of the picture `key` names, at its own size scaled
    /// down to fit the text; `None` when no picture came with the key.
    fn picture(&mut self, key: &str, alt: &str) -> Option<String> {
        let pictures = self.pictures;
        let picture = pictures.get(key)?;
        if picture.bytes.is_empty() {
            return None;
        }
        let (rid, name) = match self.media_by_key.get(key) {
            Some(at) => (self.media[*at].rid.clone(), self.media[*at].name.clone()),
            None => {
                let name = format!("image{}.{}", self.media.len() + 1, picture.extension());
                let rid = self.rid();
                self.media_by_key.insert(key.to_string(), self.media.len());
                self.media.push(Media { rid: rid.clone(), name: name.clone(), picture });
                (rid, name)
            }
        };
        let (mut cx, mut cy) = if picture.width == 0 || picture.height == 0 {
            (480 * EMU_PER_PIXEL, 320 * EMU_PER_PIXEL)
        } else {
            (u64::from(picture.width) * EMU_PER_PIXEL, u64::from(picture.height) * EMU_PER_PIXEL)
        };
        let (max_w, max_h) = (self.width * EMU_PER_TWIP, self.height * EMU_PER_TWIP * 2 / 3);
        if cx > max_w {
            cy = cy * max_w / cx;
            cx = max_w;
        }
        if cy > max_h {
            cx = cx * max_h / cy;
            cy = max_h;
        }
        let (cx, cy) = (cx.max(1), cy.max(1));
        let id = self.next_shape;
        self.next_shape += 1;
        Some(format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
             <wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
             <wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{}\"/>\
             <wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
             <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
             <pic:pic><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{}\"/><pic:cNvPicPr/></pic:nvPicPr>\
             <pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
             </a:graphicData></a:graphic></wp:inline></w:drawing></w:r>",
            esc(alt),
            esc(&name),
        ))
    }
}

/// Whether a link goes somewhere outside the app: a `files:` link means
/// nothing in a file somebody else opens.
fn linkable(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
}

/// A run of `text` in `style`.
fn text_run(text: &str, style: Style, in_link: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut props = String::new();
    if style.code {
        props.push_str("<w:rStyle w:val=\"CodeChar\"/>");
    } else if in_link {
        props.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
    }
    if style.bold {
        props.push_str("<w:b/><w:bCs/>");
    }
    if style.italic {
        props.push_str("<w:i/><w:iCs/>");
    }
    if style.strike {
        props.push_str("<w:strike/>");
    }
    if style.code && in_link {
        props.push_str("<w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/>");
    }
    let mut run = String::from("<w:r>");
    if !props.is_empty() {
        let _ = write!(run, "<w:rPr>{props}</w:rPr>");
    }
    push_words(&mut run, text);
    run.push_str("</w:r>");
    run
}

/// A run of `text` with nothing set on it.
fn plain_run(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut run = String::from("<w:r>");
    push_words(&mut run, text);
    run.push_str("</w:r>");
    run
}

/// `text` as the content of a run: tabs and line breaks as the elements
/// that mean them, the rest as `w:t` with its spaces kept.
fn push_words(run: &mut String, text: &str) {
    let mut word = String::new();
    let flush = |run: &mut String, word: &mut String| {
        if !word.is_empty() {
            let _ = write!(run, "<w:t xml:space=\"preserve\">{}</w:t>", esc(word));
            word.clear();
        }
    };
    for c in text.chars() {
        match c {
            '\t' => {
                flush(run, &mut word);
                run.push_str("<w:tab/>");
            }
            '\n' => {
                flush(run, &mut word);
                run.push_str("<w:br/>");
            }
            '\r' => {}
            c => word.push(c),
        }
    }
    flush(run, &mut word);
}

// ---- the other parts ---------------------------------------------------------

fn styles() -> String {
    let mut s = format!("{XML}<w:styles {NS}>");
    s.push_str(
        "<w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/>\
         <w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/>\
         <w:lang w:val=\"en-US\" w:eastAsia=\"en-US\" w:bidi=\"ar-SA\"/>\
         </w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>\
         <w:spacing w:after=\"160\" w:line=\"276\" w:lineRule=\"auto\"/>\
         </w:pPr></w:pPrDefault></w:docDefaults>",
    );
    s.push_str(
        "<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\">\
         <w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
         <w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\">\
         <w:name w:val=\"Default Paragraph Font\"/><w:uiPriority w:val=\"1\"/><w:semiHidden/>\
         <w:unhideWhenUsed/></w:style>\
         <w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\">\
         <w:name w:val=\"Normal Table\"/><w:uiPriority w:val=\"99\"/><w:semiHidden/>\
         <w:unhideWhenUsed/><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar>\
         <w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/>\
         <w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/>\
         </w:tblCellMar></w:tblPr></w:style>\
         <w:style w:type=\"numbering\" w:default=\"1\" w:styleId=\"NoList\">\
         <w:name w:val=\"No List\"/><w:uiPriority w:val=\"99\"/><w:semiHidden/>\
         <w:unhideWhenUsed/></w:style>",
    );
    s.push_str(
        "<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/>\
         <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"10\"/>\
         <w:qFormat/><w:pPr><w:spacing w:after=\"120\" w:line=\"240\" w:lineRule=\"auto\"/>\
         <w:contextualSpacing/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val=\"56\"/>\
         <w:szCs w:val=\"56\"/></w:rPr></w:style>",
    );
    // (size in half points, space before, space after)
    let headings = [
        (32, 360, 120),
        (28, 280, 100),
        (26, 240, 80),
        (24, 200, 60),
        (22, 200, 60),
        (22, 200, 60),
    ];
    for (at, (size, before, after)) in headings.iter().enumerate() {
        let n = at + 1;
        let _ = write!(
            s,
            "<w:style w:type=\"paragraph\" w:styleId=\"Heading{n}\"><w:name w:val=\"heading {n}\"/>\
             <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/>\
             <w:qFormat/><w:pPr><w:keepNext/><w:keepLines/>\
             <w:spacing w:before=\"{before}\" w:after=\"{after}\"/><w:outlineLvl w:val=\"{at}\"/>\
             </w:pPr><w:rPr><w:b/><w:bCs/><w:color w:val=\"1F2937\"/><w:sz w:val=\"{size}\"/>\
             <w:szCs w:val=\"{size}\"/></w:rPr></w:style>"
        );
    }
    s.push_str(
        "<w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\">\
         <w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:uiPriority w:val=\"34\"/>\
         <w:qFormat/><w:pPr><w:spacing w:after=\"60\"/><w:ind w:left=\"720\"/>\
         <w:contextualSpacing/></w:pPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/>\
         <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"29\"/>\
         <w:qFormat/><w:pPr><w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"8\" \
         w:color=\"BFBFBF\"/></w:pBdr><w:spacing w:before=\"120\" w:after=\"120\"/>\
         <w:ind w:left=\"720\"/></w:pPr><w:rPr><w:i/><w:iCs/><w:color w:val=\"595959\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Code\"><w:name w:val=\"Code\"/>\
         <w:basedOn w:val=\"Normal\"/><w:uiPriority w:val=\"30\"/><w:qFormat/><w:pPr>\
         <w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F3F4F6\"/>\
         <w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/>\
         <w:contextualSpacing/></w:pPr><w:rPr>\
         <w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>\
         <w:sz w:val=\"19\"/><w:szCs w:val=\"19\"/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:styleId=\"CodeChar\"><w:name w:val=\"Code Char\"/>\
         <w:basedOn w:val=\"DefaultParagraphFont\"/><w:uiPriority w:val=\"30\"/><w:qFormat/>\
         <w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>\
         <w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/>\
         <w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F3F4F6\"/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/>\
         <w:basedOn w:val=\"DefaultParagraphFont\"/><w:uiPriority w:val=\"99\"/>\
         <w:unhideWhenUsed/><w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style>\
         <w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/>\
         <w:basedOn w:val=\"TableNormal\"/><w:uiPriority w:val=\"39\"/><w:pPr>\
         <w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:tblPr>\
         <w:tblBorders>\
         <w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         </w:tblBorders></w:tblPr>\
         <w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/><w:bCs/></w:rPr><w:tcPr>\
         <w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/></w:tcPr></w:tblStylePr>\
         </w:style>",
    );
    s.push_str("</w:styles>");
    s
}

/// The numbering: one abstract list of bullets, one of numbers, nine levels
/// each, and a `w:num` for every list in the body.
fn numbering(nums: &[Num]) -> String {
    let mut s = format!("{XML}<w:numbering {NS}>");
    for (id, ordered) in [(0, false), (1, true)] {
        let _ = write!(
            s,
            "<w:abstractNum w:abstractNumId=\"{id}\"><w:nsid w:val=\"0A1B2C{id}D\"/>\
             <w:multiLevelType w:val=\"hybridMultilevel\"/>"
        );
        for level in 0..=LAST_LEVEL {
            let (format, text) = if ordered {
                let format = ["decimal", "lowerLetter", "lowerRoman"][level % 3];
                (format, format!("%{}.", level + 1))
            } else {
                ("bullet", ["\u{2022}", "\u{25E6}", "\u{25AA}"][level % 3].to_string())
            };
            let _ = write!(
                s,
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/>\
                 <w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr>\
                 <w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
                720 + 360 * level
            );
        }
        s.push_str("</w:abstractNum>");
    }
    for (at, num) in nums.iter().enumerate() {
        let _ = write!(
            s,
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{}\"/>",
            at + 1,
            u8::from(num.ordered)
        );
        if num.ordered {
            let _ = write!(
                s,
                "<w:lvlOverride w:ilvl=\"{}\"><w:startOverride w:val=\"{}\"/></w:lvlOverride>",
                num.level, num.start
            );
        }
        s.push_str("</w:num>");
    }
    s.push_str("</w:numbering>");
    s
}

fn settings() -> String {
    format!(
        "{XML}<w:settings {NS}><w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"720\"/>\
         <w:compat><w:compatSetting w:name=\"compatibilityMode\" \
         w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"
    )
}

/// The footer: the page number, centred, as a field Word counts.
fn footer() -> String {
    format!(
        "{XML}<w:ftr {NS}><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/>\
         <w:jc w:val=\"center\"/></w:pPr>\
         <w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
         <w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
         <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>\
         <w:r><w:t>1</w:t></w:r>\
         <w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:ftr>"
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::io::{Cursor, Read};

    use jatayu_core::authoring::TextBody;
    use roxmltree::Document;

    use super::super::parse;
    use super::*;
    use crate::documents::formats::markdown::Item;

    fn doc(paper: Paper) -> TextDoc {
        TextDoc { title: "Plans & <notes>".into(), body: TextBody::Markdown(String::new()), paper }
    }

    fn text(s: &str) -> Inline {
        Inline::plain(s)
    }

    fn picture(width: u32, height: u32) -> Picture {
        Picture { mime: "image/png".into(), bytes: vec![0x89, b'P', b'N', b'G'], width, height }
    }

    fn parts(bytes: &[u8]) -> BTreeMap<String, String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut out = BTreeMap::new();
        for at in 0..zip.len() {
            let mut file = zip.by_index(at).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            let name = file.name().map(|n| n.into_owned()).unwrap_or_default();
            out.insert(name, String::from_utf8_lossy(&data).into_owned());
        }
        out
    }

    fn sample() -> Vec<Block> {
        vec![
            Block::Heading { level: 1, text: vec![text("Plans")] },
            Block::Paragraph(vec![
                text("Some "),
                Inline::Text {
                    text: "bold".into(),
                    style: Style { bold: true, ..Style::default() },
                },
                Inline::Break,
                Inline::Link {
                    href: "https://example.com/a?b=1&c=2".into(),
                    text: vec![text("a link")],
                },
            ]),
            Block::List(List {
                start: None,
                items: vec![
                    Item { task: Some(true), blocks: vec![Block::Paragraph(vec![text("done")])] },
                    Item {
                        task: None,
                        blocks: vec![
                            Block::Paragraph(vec![text("parent")]),
                            Block::List(List {
                                start: Some(3),
                                items: vec![Item {
                                    task: None,
                                    blocks: vec![Block::Paragraph(vec![text("child")])],
                                }],
                            }),
                        ],
                    },
                ],
            }),
            Block::Table(Table {
                align: vec![Align::Left, Align::Right],
                head: vec![vec![text("Name")], vec![text("Qty")]],
                rows: vec![vec![vec![text("Tea")], vec![text("4")]]],
            }),
            Block::Code {
                lang: "rust".into(),
                text: "fn main() {\n\tprintln!(\"x < y\");\n}".into(),
            },
            Block::Quote(vec![Block::Paragraph(vec![text("wise words")])]),
            Block::Rule,
            Block::PageBreak,
            Block::Paragraph(vec![Inline::Picture {
                key: "picture:1".into(),
                alt: "A \"cat\"".into(),
            }]),
            Block::Paragraph(vec![
                text("after "),
                Inline::Picture { key: "picture:1".into(), alt: String::new() },
            ]),
        ]
    }

    #[test]
    fn the_package_has_every_part_and_a_content_type_for_each() {
        let mut pictures = Pictures::new();
        pictures.insert("picture:1".into(), picture(800, 600));
        let bytes = write(&doc(Paper::A4), &sample(), &pictures).unwrap();
        let parts = parts(&bytes);
        for name in [
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/core.xml",
            "docProps/app.xml",
            "word/document.xml",
            "word/_rels/document.xml.rels",
            "word/styles.xml",
            "word/numbering.xml",
            "word/settings.xml",
            "word/footer1.xml",
            "word/media/image1.png",
        ] {
            assert!(parts.contains_key(name), "missing {name}");
        }
        // One picture used twice is one part.
        assert_eq!(parts.keys().filter(|k| k.starts_with("word/media/")).count(), 1);
        let types = &parts["[Content_Types].xml"];
        for part in ["document", "styles", "numbering", "settings", "footer"] {
            assert!(types.contains(&format!("wordprocessingml.{part}")), "{part}");
        }
        assert!(types.contains("Extension=\"png\""));
        assert!(!types.contains("Extension=\"jpeg\""));
        // Every part is well-formed XML.
        for (name, xml) in &parts {
            if name.ends_with(".xml") || name.ends_with(".rels") {
                Document::parse(xml).unwrap_or_else(|e| panic!("{name}: {e}"));
            }
        }
    }

    #[test]
    fn relationship_and_shape_ids_are_unique_and_every_reference_resolves() {
        let mut pictures = Pictures::new();
        pictures.insert("picture:1".into(), picture(800, 600));
        let mut blocks = sample();
        blocks.push(Block::Paragraph(vec![Inline::Link {
            href: "mailto:a@b.c".into(),
            text: vec![text("mail")],
        }]));
        let bytes = write(&doc(Paper::Letter), &blocks, &pictures).unwrap();
        let parts = parts(&bytes);
        let rels_xml = &parts["word/_rels/document.xml.rels"];
        let rels = Document::parse(rels_xml).unwrap();
        let ids: Vec<&str> = rels.descendants().filter_map(|n| n.attribute("Id")).collect();
        assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len());
        let document = &parts["word/document.xml"];
        let xml = Document::parse(document).unwrap();
        for node in xml.descendants() {
            for attribute in node.attributes() {
                if attribute.namespace().is_some_and(|ns| ns.ends_with("/relationships")) {
                    assert!(ids.contains(&attribute.value()), "{}", attribute.value());
                }
            }
        }
        let shapes: Vec<&str> = xml
            .descendants()
            .filter(|n| n.tag_name().name() == "docPr")
            .filter_map(|n| n.attribute("id"))
            .collect();
        assert_eq!(shapes.len(), 2);
        assert_eq!(shapes.iter().collect::<BTreeSet<_>>().len(), 2);
        let marks = xml.descendants().filter(|n| n.tag_name().name() == "bookmarkStart").count();
        assert_eq!(marks, 1);
        // The section properties come last in the body, and Letter is Letter.
        let body = xml.root_element().children().find(|n| n.is_element()).unwrap();
        let last = body.children().rfind(|n| n.is_element()).unwrap();
        assert_eq!(last.tag_name().name(), "sectPr");
        assert!(document.contains("w:w=\"12240\" w:h=\"15840\""));
        // An external link carries its mode and an escaped target.
        assert!(rels_xml.contains("TargetMode=\"External\""));
        assert!(rels_xml.contains("mailto:a@b.c"));
        assert!(rels_xml.contains("?b=1&amp;c=2"));
    }

    #[test]
    fn the_existing_reader_finds_the_words() {
        let mut pictures = Pictures::new();
        pictures.insert("picture:1".into(), picture(100, 100));
        let bytes = write(&doc(Paper::A4), &sample(), &pictures).unwrap();
        let read = parse(&bytes).unwrap();
        let texts: Vec<&str> = read.blocks.iter().map(|b| b.text.as_str()).collect();
        assert!(texts.contains(&"Plans"), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("Some bold")));
        assert!(texts.iter().any(|t| t.contains("a link")));
        assert!(texts.iter().any(|t| t.contains("done")));
        assert!(texts.contains(&"child"));
        assert!(texts.iter().any(|t| t.contains("Name | Qty")));
        assert!(texts.iter().any(|t| t.contains("println!(\"x < y\");")));
        assert!(texts.contains(&"wise words"));
        assert_eq!(read.meta.title, "Plans & <notes>");
    }

    #[test]
    fn pictures_are_scaled_to_the_page_and_keep_their_shape() {
        let mut pictures = Pictures::new();
        pictures.insert("files:tall".into(), picture(1000, 4000));
        pictures.insert("files:small".into(), picture(96, 48));
        let blocks = vec![
            Block::Paragraph(vec![Inline::Picture {
                key: "files:tall".into(),
                alt: String::new(),
            }]),
            Block::Paragraph(vec![Inline::Picture {
                key: "files:small".into(),
                alt: String::new(),
            }]),
            Block::Paragraph(vec![Inline::Picture { key: "files:absent".into(), alt: "x".into() }]),
        ];
        let bytes = write(&doc(Paper::A4), &blocks, &pictures).unwrap();
        let document = parts(&bytes).remove("word/document.xml").unwrap();
        let xml = Document::parse(&document).unwrap();
        let extents: Vec<(u64, u64)> = xml
            .descendants()
            .filter(|n| n.tag_name().name() == "extent")
            .map(|n| {
                (
                    n.attribute("cx").unwrap().parse().unwrap(),
                    n.attribute("cy").unwrap().parse().unwrap(),
                )
            })
            .collect();
        assert_eq!(extents.len(), 2, "the one with no picture is left out");
        let (text_w, text_h) = (9026 * 635, 13958 * 635);
        assert!(extents[0].1 <= text_h * 2 / 3);
        assert!(extents[0].0 <= text_w);
        assert!(extents[0].0 * 4 <= extents[0].1 + 4 && extents[0].1 <= extents[0].0 * 4 + 4);
        assert_eq!(extents[1], (96 * 9525, 48 * 9525));
    }

    #[test]
    fn text_is_escaped_and_tabs_and_breaks_become_elements() {
        let blocks = vec![Block::Paragraph(vec![text("a < b & \"c\"\tTab\nnext  spaced ")])];
        let bytes = write(&doc(Paper::A4), &blocks, &Pictures::new()).unwrap();
        let document = parts(&bytes).remove("word/document.xml").unwrap();
        assert!(document.contains("a &lt; b &amp; &quot;c&quot;"));
        assert!(document.contains("<w:tab/>"));
        assert!(document.contains("<w:br/>"));
        assert!(document.contains("xml:space=\"preserve\">next  spaced </w:t>"));
    }

    #[test]
    fn an_empty_document_is_still_a_document() {
        let bytes = write(&doc(Paper::A4), &[], &Pictures::new()).unwrap();
        let parts = parts(&bytes);
        assert!(!parts.contains_key("word/numbering.xml"));
        Document::parse(&parts["word/document.xml"]).unwrap();
        assert!(!parts["word/_rels/document.xml.rels"].contains("numbering"));
    }
}
