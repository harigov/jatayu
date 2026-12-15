//! A presentation as an OpenDocument file (`.odp`): what LibreOffice Impress
//! opens, and PowerPoint reads, from a [`Deck`] -- and back into a deck, to
//! change it.
//!
//! # What is written
//!
//! A 28 cm by 15.75 cm (16:9) page, one master page holding the deck's
//! background (white, or near-black when dark), and a page a slide. Each
//! slide's shapes are placeholders -- `presentation:class` `title`,
//! `subtitle`, `outline` and `graphic` -- with a position of their own, so a
//! slide looks right whichever program draws it. Which layout a slide has is
//! kept as the page's `presentation:presentation-page-layout-name` (`JTitle`,
//! `JSection`, `JContent`, `JTwoColumns`, `JPicture`), each defined in
//! `styles.xml`, which is what [`load`] reads back exactly. A content slide's
//! title has a short accent bar under it (a plain rectangle, not a
//! placeholder); bullets are in the accent; a table in a body is a native
//! table in a frame under the words that come before it; the notes are the
//! page's `presentation:notes`. Pictures are parts of `Pictures/`, listed in
//! the manifest like everything else.
//!
//! The look itself -- the colours, fonts, paragraph, list and table styles --
//! is in [`style`], the words of a slide in [`text`].
//!
//! # What is read
//!
//! [`load`] reads a deck written here exactly. A presentation from elsewhere
//! is read as far as a deck can hold it: the title, subtitle and first two
//! `outline` frames are the title, subtitle and the two columns; the first
//! picture is the picture; other text boxes are appended to the body; the
//! layout is guessed from what the slide has. Some programs (the trap in the
//! reader in `odf.rs`) draw a slide without a title placeholder, so the first
//! short paragraph is taken as the title. What the deck cannot hold is named
//! in `left_out`.

mod style;
mod text;

use std::collections::HashMap;

use jatayu_core::authoring::{
    DEFAULT_ACCENT, Deck, LOADED_PICTURE, Layout, Loaded, MAX_SLIDES, Picture, Pictures, Slide,
    Source, Theme,
};
use roxmltree::{Document, Node};

use crate::documents::formats::markdown::{self, Block, plain_text};
use crate::documents::formats::package::{esc, odf_made_here, odf_manifest, odf_meta, odf_package};
use crate::documents::formats::zipped::{
    Archive, MAX_DEPTH, attr, children, dom, is_named, resolve,
};
use crate::documents::formats::{ParseError, WriteError};

use style::{FONTS, NOTES_PAGE, NOTES_TEXT, NS, valid_hex};
use text::{Reader, Writer, height_of, plain_paragraph};

const MIME: &str = "application/vnd.oasis.opendocument.presentation";

// ---- geometry ---------------------------------------------------------------

/// A rectangle on the page, in centimetres.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// `svg:x`, `svg:y`, `svg:width` and `svg:height`.
    pub fn attrs(&self) -> String {
        format!(
            "svg:x=\"{:.2}cm\" svg:y=\"{:.2}cm\" svg:width=\"{:.2}cm\" svg:height=\"{:.2}cm\"",
            self.x, self.y, self.w, self.h
        )
    }
}

/// Where a layout puts what it has.
pub(super) struct Areas {
    pub title: Rect,
    pub subtitle: Option<Rect>,
    pub body: Option<Rect>,
    pub right: Option<Rect>,
    pub picture: Option<Rect>,
    /// The accent bar under the title.
    pub bar: Option<Rect>,
}

/// The areas of `layout`; with `picture` a content slide gives the right
/// half of its width to it.
pub(super) fn areas(layout: Layout, picture: bool) -> Areas {
    let title = Rect::new(1.5, 0.8, 25.0, 2.0);
    let bar = Some(Rect::new(1.5, 2.9, 3.0, 0.12));
    match layout {
        Layout::Title => Areas {
            title: Rect::new(2.0, 4.4, 24.0, 3.6),
            subtitle: Some(Rect::new(2.0, 8.3, 24.0, 2.6)),
            body: None,
            right: None,
            picture: None,
            bar: None,
        },
        Layout::Section => Areas {
            title: Rect::new(2.0, 5.0, 24.0, 2.6),
            subtitle: Some(Rect::new(2.0, 7.8, 24.0, 2.0)),
            body: None,
            right: None,
            picture: None,
            bar: None,
        },
        Layout::Content => Areas {
            title,
            subtitle: None,
            body: Some(Rect::new(1.5, 3.6, if picture { 12.2 } else { 25.0 }, 10.6)),
            right: None,
            picture: picture.then(|| Rect::new(14.3, 3.6, 12.2, 10.6)),
            bar,
        },
        Layout::TwoColumns => Areas {
            title,
            subtitle: None,
            body: Some(Rect::new(1.5, 3.6, 12.0, 10.6)),
            right: Some(Rect::new(14.5, 3.6, 12.0, 10.6)),
            picture: None,
            bar,
        },
        Layout::Picture => Areas {
            title,
            subtitle: None,
            body: Some(Rect::new(1.5, 12.7, 25.0, 1.8)),
            right: None,
            picture: Some(Rect::new(1.5, 3.4, 25.0, 9.0)),
            bar,
        },
    }
}

/// The name of the page layout a slide layout is written with.
pub(super) fn layout_name(layout: Layout) -> &'static str {
    match layout {
        Layout::Title => "JTitle",
        Layout::Section => "JSection",
        Layout::Content => "JContent",
        Layout::TwoColumns => "JTwoColumns",
        Layout::Picture => "JPicture",
    }
}

fn layout_named(name: &str) -> Option<Layout> {
    Layout::ALL.into_iter().find(|layout| layout_name(*layout) == name)
}

/// `picture` shrunk to fit inside `area` and centred in it. Without a size
/// (a picture's width and height are never zero when it was made ready) it
/// fills the area.
fn fitted(picture: &Picture, area: Rect) -> Rect {
    if picture.width == 0 || picture.height == 0 {
        return area;
    }
    let (w, h) = (f64::from(picture.width), f64::from(picture.height));
    let scale = (area.w / w).min(area.h / h);
    let (fw, fh) = (w * scale, h * scale);
    Rect::new(area.x + (area.w - fw) / 2.0, area.y + (area.h - fh) / 2.0, fw, fh)
}

// ---- writing ----------------------------------------------------------------

/// `deck` as an OpenDocument presentation (`.odp`).
pub fn write(deck: &Deck, pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    if deck.slides.len() > MAX_SLIDES {
        return Err(WriteError(format!(
            "A presentation can have at most {MAX_SLIDES} slides; this one has {}.",
            deck.slides.len()
        )));
    }
    // The pictures the slides show, each once, in the order they first appear.
    let mut used: Vec<(String, &Picture)> = Vec::new();
    let mut names: HashMap<&str, usize> = HashMap::new();
    for slide in &deck.slides {
        if !matches!(slide.layout, Layout::Content | Layout::Picture) {
            continue;
        }
        let Some(key) = slide.picture.as_deref() else { continue };
        let Some(picture) = pictures.get(key) else { continue };
        if !names.contains_key(key) {
            used.push((
                format!("Pictures/image{}.{}", used.len() + 1, picture.extension()),
                picture,
            ));
            names.insert(key, used.len() - 1);
        }
    }

    let mut writer = Writer::new();
    let mut pages = String::new();
    for (at, slide) in deck.slides.iter().enumerate() {
        let picture = slide
            .picture
            .as_deref()
            .filter(|_| matches!(slide.layout, Layout::Content | Layout::Picture))
            .and_then(|key| names.get(key))
            .and_then(|&n| used.get(n));
        page(at + 1, slide, picture, &mut writer, &mut pages);
    }

    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {NS} \
         office:version=\"1.3\"><office:scripts/>{FONTS}<office:automatic-styles>\
         <style:style style:name=\"dp1\" style:family=\"drawing-page\">\
         <style:drawing-page-properties presentation:background-visible=\"true\" \
         presentation:background-objects-visible=\"true\" presentation:display-footer=\"false\" \
         presentation:display-page-number=\"false\" presentation:display-date-time=\"false\"/>\
         </style:style>{}{}</office:automatic-styles>\
         <office:body><office:presentation>{pages}</office:presentation></office:body>\
         </office:document-content>",
        style::list_styles(&deck.theme),
        writer.automatic_styles()
    );

    let mut manifest_parts = vec![("Pictures/".to_string(), String::new())];
    for (name, picture) in &used {
        manifest_parts.push((name.clone(), picture.mime.clone()));
    }
    let mut package = odf_package(MIME)?;
    package.deflated("content.xml", content.as_bytes())?;
    package.deflated("styles.xml", style::styles(&deck.theme).as_bytes())?;
    package.deflated("meta.xml", odf_meta(&deck.title).as_bytes())?;
    package.deflated("META-INF/manifest.xml", odf_manifest(MIME, &manifest_parts).as_bytes())?;
    for (name, picture) in &used {
        package.stored(name, &picture.bytes)?;
    }
    package.finish()
}

/// A text frame: a placeholder of `class` when there is one, else a plain
/// text box.
fn text_frame(out: &mut String, class: Option<&str>, name: &str, area: Rect, inner: &str) {
    let inner = if inner.is_empty() { "<text:p text:style-name=\"JBody\"/>" } else { inner };
    match class {
        Some(class) => out.push_str(&format!(
            "<draw:frame draw:name=\"{name}\" presentation:style-name=\"JP-{class}\" {} \
             presentation:class=\"{class}\"><draw:text-box>{inner}</draw:text-box></draw:frame>",
            area.attrs()
        )),
        None => out.push_str(&format!(
            "<draw:frame draw:name=\"{name}\" draw:style-name=\"JPlain\" {}>\
             <draw:text-box>{inner}</draw:text-box></draw:frame>",
            area.attrs()
        )),
    }
}

/// One slide as a `draw:page`.
fn page(
    number: usize,
    slide: &Slide,
    picture: Option<&(String, &Picture)>,
    writer: &mut Writer,
    out: &mut String,
) {
    let layout = slide.layout;
    let a = areas(layout, picture.is_some());
    out.push_str(&format!(
        "<draw:page draw:name=\"Slide {number}\" draw:style-name=\"dp1\" \
         draw:master-page-name=\"Default\" \
         presentation:presentation-page-layout-name=\"{}\">",
        layout_name(layout)
    ));

    let (title_style, subtitle_style) = match layout {
        Layout::Title => ("JTitleCentre", "JSubtitleCentre"),
        Layout::Section => ("JSectionTitle", "JSubtitle"),
        _ => ("JTitle", "JSubtitle"),
    };
    let mut inner = String::new();
    plain_paragraph(title_style, &slide.title, &mut inner);
    text_frame(out, Some("title"), "Title", a.title, &inner);
    if let Some(bar) = a.bar {
        out.push_str(&format!(
            "<draw:rect draw:name=\"Accent bar\" draw:style-name=\"JBar\" {}/>",
            bar.attrs()
        ));
    }
    if let Some(area) = a.subtitle {
        let mut inner = String::new();
        plain_paragraph(subtitle_style, &slide.subtitle, &mut inner);
        text_frame(out, Some("subtitle"), "Subtitle", area, &inner);
    }

    writer.body = if layout == Layout::Picture { "JCaption" } else { "JBody" };
    if let Some(area) = a.body {
        column(writer, &slide.body, area, "Body", out);
    }
    writer.body = "JBody";
    if let Some(area) = a.right {
        column(writer, &slide.right, area, "Right", out);
    }

    if let (Some(area), Some((name, picture))) = (a.picture, picture) {
        let r = fitted(picture, area);
        out.push_str(&format!(
            "<draw:frame draw:name=\"Picture\" draw:style-name=\"JPlain\" \
             presentation:class=\"graphic\" {}><draw:image xlink:href=\"{}\" \
             xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\">\
             <text:p/></draw:image></draw:frame>",
            r.attrs(),
            esc(name)
        ));
    }

    if !slide.notes.trim().is_empty() {
        let mut inner = String::new();
        for line in slide.notes.split('\n') {
            plain_paragraph("JNotes", line, &mut inner);
        }
        out.push_str(&format!(
            "<presentation:notes><draw:page-thumbnail presentation:class=\"page\" {}/>\
             <draw:frame presentation:style-name=\"JP-notes\" {} presentation:class=\"notes\">\
             <draw:text-box>{inner}</draw:text-box></draw:frame></presentation:notes>",
            NOTES_PAGE.attrs(),
            NOTES_TEXT.attrs()
        ));
    }
    out.push_str("</draw:page>");
}

/// One column of a slide: the Markdown `markdown` in the outline frame at
/// `area`. A table in it is a frame under the words above it, and the words
/// after it a text box under the table; only the first table is drawn.
fn column(writer: &mut Writer, markdown: &str, area: Rect, name: &str, out: &mut String) {
    let blocks = markdown::parse(markdown);
    let at = blocks.iter().position(|b| matches!(b, Block::Table(_)));
    let Some(at) = at else {
        let mut inner = String::new();
        writer.blocks(&blocks, &mut inner);
        text_frame(out, Some("outline"), name, area, &inner);
        return;
    };
    let (before, rest) = blocks.split_at(at);
    let after = rest.get(1..).unwrap_or_default();
    let Some(Block::Table(table)) = rest.first() else { return };

    let above = if before.is_empty() {
        0.8
    } else {
        (height_of(before, area.w) + 0.3).clamp(0.8, area.h * 0.6)
    };
    let mut inner = String::new();
    writer.blocks(before, &mut inner);
    text_frame(out, Some("outline"), name, Rect { h: above, ..area }, &inner);

    let rows = 1 + table.rows.len();
    let room = area.h - above;
    let height = (rows as f64 * 1.1).min(room.max(1.1));
    let at = Rect::new(area.x, area.y + above, area.w, height);
    writer.table(table, at, out);

    let used = above + height;
    if area.h - used > 0.8 && after.iter().any(|b| !matches!(b, Block::Table(_))) {
        let mut inner = String::new();
        writer.blocks(after, &mut inner);
        let rest = Rect::new(area.x, area.y + used, area.w, area.h - used);
        text_frame(out, None, &format!("{name} more"), rest, &inner);
    }
}

// ---- loading ----------------------------------------------------------------

/// An OpenDocument presentation read back into its slides and pictures.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let (mut zip, content) = super::open(bytes, "presentation", "an OpenDocument presentation")?;
    let doc = dom(&content)?;
    let named = zip.xml("styles.xml").ok().flatten().unwrap_or_default();
    let named = dom(&named).ok();
    let Some(deck_node) = super::body(&doc, "presentation") else {
        return Err(ParseError("This is not an OpenDocument presentation.".into()));
    };
    let made_here = odf_made_here(bytes);
    let mut reader = Reader::new(&doc, named.as_ref());
    let mut seen = Seen::default();
    let mut slides = Vec::new();
    let mut pictures = Pictures::new();
    let mut too_many = false;
    for (at, node) in deck_node.children().filter(|n| is_named(n, "page")).enumerate() {
        if at >= MAX_SLIDES {
            too_many = true;
            break;
        }
        let mut read = PageRead::default();
        {
            let mut ctx = Ctx {
                zip: &mut zip,
                reader: &mut reader,
                pictures: &mut pictures,
                by_path: &mut seen.by_path,
                flags: &mut seen.flags,
            };
            for child in children(node) {
                shape(child, &mut read, &mut ctx, 0);
            }
            if let Some(notes) = node.children().find(|n| is_named(n, "notes")) {
                for frame in children(notes).into_iter().filter(|n| is_named(n, "frame")) {
                    if matches!(attr(&frame, "class"), Some("notes") | None) {
                        read.notes = ctx.reader.plain(frame);
                        break;
                    }
                }
            }
        }
        slides.push(slide_of(read, attr(&node, "presentation-page-layout-name"), at, made_here));
    }

    let meta = super::meta_of(&mut zip);
    let deck = Deck { title: meta.title, theme: theme_of(named.as_ref()), slides };
    let mut left_out = Vec::new();
    if !made_here {
        left_out.push("its design (backgrounds, fonts, colours and where things sit)".to_string());
        left_out.extend(seen.flags.names(&doc));
    }
    if too_many {
        left_out.push(format!("the slides after the {MAX_SLIDES}th"));
    }
    if seen.flags.unsupported_pictures {
        left_out.push("pictures of a kind a deck cannot keep".to_string());
    }
    Ok(Loaded { source: Source::Slides(deck), pictures, made_here, left_out })
}

/// What one page held.
#[derive(Default)]
struct PageRead {
    title: String,
    subtitle: String,
    /// The text of each outline frame; text boxes and tables follow the one
    /// before them.
    columns: Vec<Vec<Block>>,
    picture: Option<String>,
    notes: String,
}

#[derive(Default)]
struct Flags {
    extra_pictures: bool,
    unsupported_pictures: bool,
}

impl Flags {
    /// What the file holds that a deck cannot, in a few words each.
    fn names(&self, doc: &Document<'_>) -> Vec<String> {
        let (mut charts, mut media, mut comments, mut animation, mut shapes) =
            (false, false, false, false, false);
        for node in doc.descendants().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "object" | "object-ole" => charts = true,
                "plugin" => media = true,
                "annotation" => comments = true,
                "animations" => animation = true,
                "page" if node.attributes().any(|a| a.name().starts_with("transition")) => {
                    animation = true
                }
                "custom-shape" | "ellipse" | "line" | "polygon" | "polyline" | "path"
                | "connector" | "circle" => shapes = true,
                "rect" if attr(&node, "name") != Some("Accent bar") => shapes = true,
                _ => {}
            }
        }
        let mut out = Vec::new();
        for (found, what) in [
            (charts, "charts and embedded objects"),
            (media, "audio and video"),
            (comments, "comments"),
            (animation, "animations and transitions"),
            (shapes, "drawn shapes"),
            (self.extra_pictures, "more than one picture on a slide"),
        ] {
            if found {
                out.push(what.to_string());
            }
        }
        out
    }
}

#[derive(Default)]
struct Seen {
    by_path: HashMap<String, Option<String>>,
    flags: Flags,
}

/// What reading a page needs beside the page.
struct Ctx<'z, 'b> {
    zip: &'z mut Archive<'b>,
    reader: &'z mut Reader,
    pictures: &'z mut Pictures,
    by_path: &'z mut HashMap<String, Option<String>>,
    flags: &'z mut Flags,
}

/// One shape of a page: its title, its words, its picture, or nothing if it is
/// the page number, a footer or the date.
fn shape(node: Node<'_, '_>, page: &mut PageRead, ctx: &mut Ctx<'_, '_>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match node.tag_name().name() {
        "g" => {
            for child in children(node) {
                shape(child, page, ctx, depth + 1);
            }
        }
        "frame" | "custom-shape" => match attr(&node, "class") {
            Some("title") => {
                if page.title.is_empty() {
                    page.title = ctx.reader.plain(node);
                }
            }
            Some("subtitle") => page.subtitle = ctx.reader.plain(node),
            Some("outline") => {
                let blocks = ctx.reader.blocks(node, 0);
                page.columns.push(blocks);
            }
            Some(
                "notes" | "page-number" | "footer" | "date-time" | "header" | "page" | "handout",
            ) => {}
            _ => other(node, page, ctx),
        },
        _ => {}
    }
}

/// A frame that is not a placeholder of its own kind: a picture, a table, or
/// a text box, whose words go after what came before.
fn other(node: Node<'_, '_>, page: &mut PageRead, ctx: &mut Ctx<'_, '_>) {
    if let Some(image) = node.children().find(|n| is_named(n, "image")) {
        if page.picture.is_some() {
            ctx.flags.extra_pictures = true;
        } else if let Some(href) = attr(&image, "href") {
            page.picture = picture_key(href, ctx);
        }
        return;
    }
    let blocks = ctx.reader.blocks(node, 0);
    if blocks.is_empty() {
        return;
    }
    if page.columns.is_empty() {
        page.columns.push(Vec::new());
    }
    if let Some(last) = page.columns.last_mut() {
        last.extend(blocks);
    }
}

/// The `picture:<n>` key of the picture at `href`, adding it to the pictures
/// the first time it is met. `None` for one that is not PNG or JPEG.
fn picture_key(href: &str, ctx: &mut Ctx<'_, '_>) -> Option<String> {
    let path = resolve("", href.trim().trim_start_matches("./"))?;
    if let Some(known) = ctx.by_path.get(&path) {
        return known.clone();
    }
    let found = ctx.zip.read(&path).ok().flatten().and_then(|bytes| {
        let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else {
            return None;
        };
        Some(Picture { mime: mime.to_string(), bytes, width: 0, height: 0 })
    });
    let key = found.map(|picture| {
        let key = format!("{LOADED_PICTURE}{}", ctx.pictures.len() + 1);
        ctx.pictures.insert(key.clone(), picture);
        key
    });
    if key.is_none() {
        ctx.flags.unsupported_pictures = true;
    }
    ctx.by_path.insert(path, key.clone());
    key
}

/// The slide a page was read as.
fn slide_of(mut read: PageRead, declared: Option<&str>, at: usize, made_here: bool) -> Slide {
    let own = declared.and_then(layout_named);
    // Some programs draw a slide with no title placeholder: what it opens
    // with, when that is a short paragraph of its own, is its title. Never so
    // for a deck written here, whose empty title is meant.
    if own.is_none()
        && !made_here
        && read.title.is_empty()
        && let Some(first) = read.columns.first_mut()
        && let Some(Block::Paragraph(text)) = first.first()
    {
        let words = plain_text(text);
        if !words.trim().is_empty() && !words.contains('\n') && words.chars().count() <= 80 {
            read.title = words.trim().to_string();
            first.remove(0);
        }
    }
    let has_right = read.columns.len() >= 2;
    let has_body = read.columns.iter().any(|c| !c.is_empty());
    let layout = own.unwrap_or(if has_right {
        Layout::TwoColumns
    } else if read.picture.is_some() && !has_body {
        Layout::Picture
    } else if read.picture.is_none() && !read.subtitle.is_empty() && !has_body {
        if at == 0 { Layout::Title } else { Layout::Section }
    } else {
        Layout::Content
    });

    let mut columns = read.columns.into_iter();
    let mut body = columns.next().unwrap_or_default();
    let mut right: Vec<Block> = columns.next().unwrap_or_default();
    for more in columns {
        right.extend(more);
    }
    if layout != Layout::TwoColumns {
        body.append(&mut right);
    }
    let print = |blocks: &[Block]| markdown::print(blocks).trim_end_matches('\n').to_string();
    Slide {
        layout,
        title: read.title,
        subtitle: read.subtitle,
        body: print(&body),
        right: print(&right),
        picture: read.picture,
        notes: read.notes,
    }
}

/// The deck's look: dark when its master page's background is, and the accent
/// this writer keeps in a style of its own.
fn theme_of(styles: Option<&Document<'_>>) -> Theme {
    let mut theme = Theme::default();
    let Some(doc) = styles else { return theme };
    let style_named = |name: &str| {
        doc.descendants().find(|n| is_named(n, "style") && attr(n, "name") == Some(name))
    };
    let color_of = |node: Node<'_, '_>, props: &str, name: &str| {
        let value = node.children().find(|n| is_named(n, props))?;
        let hex = attr(&value, name)?.trim_start_matches('#').to_ascii_uppercase();
        valid_hex(&hex).then_some(hex)
    };
    if let Some(accent) =
        style_named("JAccent").and_then(|n| color_of(n, "text-properties", "color"))
    {
        theme.accent = accent;
    } else {
        theme.accent = DEFAULT_ACCENT.to_string();
    }
    let background = doc
        .descendants()
        .find(|n| is_named(n, "master-page"))
        .and_then(|master| attr(&master, "style-name"))
        .and_then(style_named)
        .and_then(|n| color_of(n, "drawing-page-properties", "fill-color"));
    if let Some(hex) = background {
        let channel = |at: usize| u32::from_str_radix(&hex[at..at + 2], 16).unwrap_or(255);
        let (r, g, b) = (channel(0), channel(2), channel(4));
        theme.dark = r * 299 + g * 587 + b * 114 < 128_000;
    }
    theme
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use jatayu_core::authoring::Slide;
    use zip::ZipArchive;

    use super::*;
    use crate::documents::formats::markdown::{Align, Inline, Item, List, Style, Table};
    use crate::documents::formats::zipped::fixtures::zipped;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-- not really a picture --";

    fn slide(layout: Layout, title: &str) -> Slide {
        Slide { layout, title: title.into(), ..Slide::default() }
    }

    fn deck() -> (Deck, Pictures) {
        let mut pictures = Pictures::new();
        pictures.insert(
            "picture:1".into(),
            Picture { mime: "image/png".into(), bytes: PNG.to_vec(), width: 400, height: 200 },
        );
        let mut notes = slide(Layout::Content, "What changed");
        notes.notes = "Say hello.\nThen the numbers.".into();
        notes.picture = Some("picture:1".into());
        let mut caption = slide(Layout::Picture, "The view");
        caption.picture = Some("picture:1".into());
        let deck = Deck {
            title: "Plan & review".into(),
            theme: Theme { dark: true, accent: "C2410C".into() },
            slides: vec![
                Slide { subtitle: "December <2026>".into(), ..slide(Layout::Title, "Plan") },
                Slide { subtitle: "Part one".into(), ..slide(Layout::Section, "Why") },
                notes,
                slide(Layout::TwoColumns, "Both sides"),
                caption,
            ],
        };
        (deck, pictures)
    }

    fn part(bytes: &[u8], name: &str) -> Vec<u8> {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut out = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut out).unwrap();
        out
    }

    fn text_of(bytes: &[u8], name: &str) -> String {
        String::from_utf8(part(bytes, name)).unwrap()
    }

    #[test]
    fn the_package_is_whole_and_well_formed() {
        let (deck, pictures) = deck();
        let bytes = write(&deck, &pictures).unwrap();
        let mut zip = ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        {
            let first = zip.by_index(0).unwrap();
            assert_eq!(first.name().unwrap(), "mimetype");
            assert_eq!(first.compression(), zip::CompressionMethod::Stored);
        }
        assert_eq!(text_of(&bytes, "mimetype"), MIME);
        assert_eq!(part(&bytes, "Pictures/image1.png"), PNG);

        // Every part parses as XML, and the manifest lists every part.
        let manifest = text_of(&bytes, "META-INF/manifest.xml");
        for name in ["content.xml", "styles.xml", "meta.xml", "META-INF/manifest.xml"] {
            let xml = text_of(&bytes, name);
            roxmltree::Document::parse(&xml).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        for name in ["content.xml", "styles.xml", "meta.xml", "Pictures/", "Pictures/image1.png"] {
            assert!(manifest.contains(&format!("manifest:full-path=\"{name}\"")), "{name}");
        }
        assert!(manifest.contains("manifest:media-type=\"image/png\""));
        // One picture, shown on two slides, is one part.
        assert!(zip.by_name("Pictures/image2.png").is_err());
    }

    #[test]
    fn what_a_slide_refers_to_is_defined() {
        let (deck, pictures) = deck();
        let bytes = write(&deck, &pictures).unwrap();
        let content = text_of(&bytes, "content.xml");
        let styles = text_of(&bytes, "styles.xml");
        let content = roxmltree::Document::parse(&content).unwrap();
        let styles = roxmltree::Document::parse(&styles).unwrap();

        // Every style a page, a shape or a paragraph names exists, in
        // `styles.xml` or among the automatic styles of `content.xml`.
        let mut known: Vec<String> = Vec::new();
        for doc in [&content, &styles] {
            for node in doc.descendants().filter(|n| n.is_element()) {
                if matches!(
                    node.tag_name().name(),
                    "style"
                        | "list-style"
                        | "presentation-page-layout"
                        | "master-page"
                        | "page-layout"
                ) {
                    known.extend(attr(&node, "name").map(str::to_string));
                }
            }
        }
        for node in content.descendants().filter(|n| n.is_element()) {
            for a in node.attributes() {
                if matches!(
                    a.name(),
                    "style-name"
                        | "master-page-name"
                        | "presentation-page-layout-name"
                        | "visited-style-name"
                ) {
                    assert!(known.contains(&a.value().to_string()), "{} = {}", a.name(), a.value());
                }
            }
        }
        // Presentation classes are on the frames, each layout is a page layout.
        let classes: Vec<&str> = content
            .descendants()
            .filter(|n| is_named(n, "frame"))
            .filter_map(|n| attr(&n, "class"))
            .collect();
        for class in ["title", "subtitle", "outline", "graphic", "notes"] {
            assert!(classes.contains(&class), "{class}");
        }
        let pages = content.descendants().filter(|n| is_named(n, "page")).count();
        assert_eq!(pages, 5);
        let width = styles
            .descendants()
            .find(|n| is_named(n, "page-layout-properties"))
            .and_then(|n| attr(&n, "page-width"))
            .unwrap();
        assert_eq!(width, "28cm");
    }

    #[test]
    fn the_readers_find_the_words() {
        let (deck, pictures) = deck();
        let bytes = write(&deck, &pictures).unwrap();
        let doc = super::super::parse_presentation(&bytes).unwrap();
        assert_eq!(doc.pages, 5);
        let all: String = doc.blocks.iter().map(|b| format!("{}\n", b.text)).collect();
        for words in [
            "Slide 1: Plan",
            "December <2026>",
            "Slide 3: What changed",
            "Say hello.",
            "Then the numbers.",
        ] {
            assert!(all.contains(words), "{words} in {all}");
        }
        assert_eq!(doc.meta.title, "Plan & review");
    }

    #[test]
    fn a_deck_written_here_says_so() {
        let (deck, pictures) = deck();
        let bytes = write(&deck, &pictures).unwrap();
        assert!(odf_made_here(&bytes));
        let loaded = load(&bytes).unwrap();
        assert!(loaded.made_here);
        assert!(loaded.left_out.is_empty());
    }

    #[test]
    fn what_has_no_slide_to_ride_on_is_refused() {
        let deck = Deck { slides: vec![Slide::default(); MAX_SLIDES + 1], ..Deck::default() };
        assert!(write(&deck, &Pictures::new()).is_err());
    }

    #[test]
    fn the_layout_theme_notes_and_picture_come_back() {
        let (deck, pictures) = deck();
        let loaded = load(&write(&deck, &pictures).unwrap()).unwrap();
        let Source::Slides(back) = loaded.source else { panic!("not a deck") };
        assert_eq!(back.title, deck.title);
        assert_eq!(back.theme, deck.theme);
        assert_eq!(back.slides.len(), 5);
        for (before, after) in deck.slides.iter().zip(&back.slides) {
            assert_eq!(before.layout, after.layout);
            assert_eq!(before.title, after.title);
            assert_eq!(before.subtitle, after.subtitle);
            assert_eq!(before.notes, after.notes);
        }
        assert_eq!(back.slides[2].picture.as_deref(), Some("picture:1"));
        assert_eq!(back.slides[4].picture.as_deref(), Some("picture:1"));
        assert_eq!(loaded.pictures["picture:1"].bytes, PNG);
        assert_eq!(loaded.pictures["picture:1"].mime, "image/png");
    }

    /// This one needs the Markdown reader and printer.
    #[test]
    fn a_whole_deck_loads_as_it_was_written() {
        let (mut deck, pictures) = deck();
        deck.slides[2].body =
            "- one\n- two\n    - nested\n- **bold** and [a link](https://example.com)".into();
        deck.slides[2].layout = Layout::Content;
        deck.slides[3].body = "1. first\n2. second".into();
        deck.slides[3].right =
            "A paragraph with `code` and *emphasis*.\n\n| a | b |\n| --- | ---: |\n| 1 | 2 |"
                .into();
        deck.slides[4].body = "A caption".into();
        let loaded = load(&write(&deck, &pictures).unwrap()).unwrap();
        assert!(loaded.made_here);
        assert_eq!(loaded.source, Source::Slides(deck));
    }

    fn plain(text: &str) -> Vec<Inline> {
        vec![Inline::plain(text)]
    }

    fn runs(blocks: &[Block]) -> Vec<Block> {
        let mut writer = Writer::new();
        let mut inner = String::new();
        writer.blocks(blocks, &mut inner);
        for block in blocks {
            if let Block::Table(table) = block {
                writer.table(table, Rect::new(1.0, 1.0, 20.0, 5.0), &mut inner);
            }
        }
        let xml = format!(
            "<office:document-content {NS} office:version=\"1.3\">\
             <office:automatic-styles>{}{}</office:automatic-styles>\
             <office:body><office:presentation><draw:page><draw:frame>\
             <draw:text-box>{inner}</draw:text-box></draw:frame></draw:page>\
             </office:presentation></office:body></office:document-content>",
            style::list_styles(&Theme::default()),
            writer.automatic_styles()
        );
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let named = style::styles(&Theme::default());
        let named = roxmltree::Document::parse(&named).unwrap();
        let mut reader = Reader::new(&doc, Some(&named));
        let page = doc.descendants().find(|n| is_named(n, "page")).unwrap();
        reader.blocks(page, 0)
    }

    fn styled(text: &str, bold: bool, italic: bool, strike: bool, code: bool) -> Inline {
        Inline::Text { text: text.into(), style: Style { bold, italic, strike, code } }
    }

    #[test]
    fn blocks_of_text_come_back_as_they_went() {
        let blocks = vec![
            Block::Heading { level: 2, text: plain("Why") },
            Block::Paragraph(vec![
                Inline::plain("plain "),
                styled("bold", true, false, false, false),
                Inline::plain(" "),
                styled("both", true, true, false, false),
                Inline::plain(" "),
                styled("gone", false, false, true, false),
                Inline::plain(" "),
                styled("code", false, false, false, true),
                Inline::Break,
                Inline::Link {
                    href: "https://example.com/a?b=1&c=2".into(),
                    text: plain("a link"),
                },
                Inline::plain(" & <less>"),
            ]),
            Block::List(List {
                start: None,
                items: vec![
                    Item {
                        task: None,
                        blocks: vec![
                            Block::Paragraph(plain("one")),
                            Block::List(List {
                                start: Some(3),
                                items: vec![
                                    Item {
                                        task: None,
                                        blocks: vec![Block::Paragraph(plain("deep"))],
                                    },
                                    Item {
                                        task: None,
                                        blocks: vec![Block::Paragraph(plain("deeper"))],
                                    },
                                ],
                            }),
                        ],
                    },
                    Item { task: Some(true), blocks: vec![Block::Paragraph(plain("done"))] },
                    Item { task: Some(false), blocks: vec![Block::Paragraph(plain("to do"))] },
                ],
            }),
            Block::Rule,
            Block::Quote(vec![Block::Paragraph(plain("said"))]),
            Block::Code { lang: String::new(), text: "fn main() {\n    run();\n}".into() },
            Block::Paragraph(plain("  two  spaces and\ttab")),
        ];
        assert_eq!(runs(&blocks), blocks);
    }

    #[test]
    fn a_table_is_native_and_keeps_its_alignment() {
        let table = Table {
            align: vec![Align::None, Align::Left, Align::Center, Align::Right],
            head: vec![plain("a"), plain("b"), plain("c"), plain("d")],
            rows: vec![
                vec![
                    plain("1"),
                    vec![styled("2", true, false, false, false)],
                    plain(""),
                    plain("4"),
                ]
                .into_iter()
                .map(|c| if c == plain("") { Vec::new() } else { c })
                .collect(),
            ],
        };
        let back = runs(&[Block::Table(table.clone())]);
        assert_eq!(back, vec![Block::Table(table)]);
    }

    #[test]
    fn a_link_that_goes_nowhere_is_only_its_words() {
        let blocks = vec![Block::Paragraph(vec![Inline::Link {
            href: "files:abc".into(),
            text: plain("the plan"),
        }])];
        assert_eq!(runs(&blocks), vec![Block::Paragraph(plain("the plan"))]);
    }

    #[test]
    fn spaces_xml_would_lose_are_written_out() {
        let mut out = String::new();
        text::spaced("a b  c ", &mut out);
        assert_eq!(out, "a b<text:s text:c=\"2\"/>c<text:s text:c=\"1\"/>");
        let mut out = String::new();
        text::spaced(" lead\nnext\t<>", &mut out);
        assert_eq!(out, "<text:s text:c=\"1\"/>lead<text:line-break/>next<text:tab/>&lt;&gt;");
    }

    #[test]
    fn a_presentation_from_elsewhere_is_read_as_far_as_a_deck_goes() {
        let content = r##"<office:document-content
            xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
            xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
            xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
            xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0"
            xmlns:xlink="http://www.w3.org/1999/xlink"
            xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0">
          <office:body><office:presentation>
            <draw:page draw:name="page1">
              <draw:frame presentation:class="title"><draw:text-box><text:p>Welcome</text:p></draw:text-box></draw:frame>
              <draw:frame presentation:class="subtitle"><draw:text-box><text:p>to the show</text:p></draw:text-box></draw:frame>
              <draw:frame presentation:class="page-number"><draw:text-box><text:p>1</text:p></draw:text-box></draw:frame>
            </draw:page>
            <draw:page draw:name="page2">
              <draw:frame presentation:class="title"><draw:text-box><text:p>Two</text:p></draw:text-box></draw:frame>
              <draw:frame presentation:class="outline"><draw:text-box><text:p>left</text:p></draw:text-box></draw:frame>
              <draw:frame presentation:class="outline"><draw:text-box><text:p>right</text:p></draw:text-box></draw:frame>
              <draw:custom-shape><draw:enhanced-geometry/></draw:custom-shape>
              <presentation:notes><draw:page-thumbnail presentation:class="page"/>
                <draw:frame presentation:class="notes"><draw:text-box><text:p>Mind the gap.</text:p></draw:text-box></draw:frame></presentation:notes>
            </draw:page>
            <draw:page draw:name="page3">
              <draw:frame><draw:text-box><text:p>No title placeholder</text:p></draw:text-box></draw:frame>
              <draw:frame><draw:image xlink:href="Pictures/a.png"/></draw:frame>
            </draw:page>
          </office:presentation></office:body></office:document-content>"##;
        let bytes = zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.presentation"),
            ("content.xml", content),
            (
                "meta.xml",
                "<office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\"><office:meta><meta:generator>LibreOffice/24.2</meta:generator></office:meta></office:document-meta>",
            ),
        ]);
        let loaded = load(&bytes).unwrap();
        assert!(!loaded.made_here);
        assert!(loaded.left_out[0].starts_with("its design"));
        assert!(loaded.left_out.iter().any(|w| w.contains("drawn shapes")));
        let Source::Slides(deck) = loaded.source else { panic!("not a deck") };
        assert_eq!(deck.slides.len(), 3);
        assert_eq!(
            (deck.slides[0].layout, deck.slides[0].title.as_str()),
            (Layout::Title, "Welcome")
        );
        assert_eq!(deck.slides[0].subtitle, "to the show");
        assert_eq!(deck.slides[1].layout, Layout::TwoColumns);
        assert_eq!(deck.slides[1].notes, "Mind the gap.");
        assert_eq!(deck.slides[2].title, "No title placeholder");
        assert_eq!(deck.theme, Theme::default());
    }

    #[test]
    fn what_is_not_a_presentation_is_refused() {
        assert!(load(b"not a zip").is_err());
        let text = zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            ("content.xml", "<x/>"),
        ]);
        assert!(load(&text).is_err());
    }
}
