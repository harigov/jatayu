//! A PowerPoint file read back into a [`Deck`], to change it and write it
//! again.
//!
//! For a deck this app wrote, the result is exactly the deck that was
//! written: each slide's layout from its layout part's `type`, its title,
//! subtitle, body and right column from the placeholders (and, for text that
//! follows a table, the text boxes named for their column), its picture from
//! the first picture (kept as `picture:<n>`), the notes from the notes page's
//! body, the theme from the master's page colour and the theme's `accent1`.
//! The words are read back into Markdown by [`super::write::text`].
//!
//! A deck from elsewhere is read as far as that shape goes: placeholders as
//! above, any other text box appended to the body as paragraphs, a layout
//! guessed from what the slide has when its layout says nothing (LibreOffice
//! writes decks with no title or body placeholders at all, so a first short
//! line with no placeholder is the title, as [`super::parse`] reads it).
//! What cannot be held is named for the person: always the design, then
//! charts, SmartArt, animations and transitions, audio and video, embedded
//! objects, comments, merged table cells, and what could not be read.

use std::collections::HashMap;

use jatayu_core::authoring::{
    DEFAULT_ACCENT, Deck, Layout, Loaded, MAX_SLIDES, Picture, Pictures, Slide, Source, Theme,
};
use roxmltree::Node;

use super::write::text::{Links, blocks_of, plain_of, table_of};
use super::{NOT_PPTX, spine};
use crate::documents::formats::ParseError;
use crate::documents::formats::markdown::{self, Block};
use crate::documents::formats::package::ooxml_made_here;
use crate::documents::formats::zipped::{
    Archive, MAX_DEPTH, Rel, attr, children, core_meta, dom, is_named, main_part, rel_id,
    rel_of_kind, rels,
};

const DESIGN: &str = "its design (backgrounds, fonts, colours and where things sit)";
/// The longest first line without a placeholder that is taken for a title.
const TITLE_CHARS: usize = 100;

/// A PowerPoint file read back into its slides and the pictures on them.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let own = ooxml_made_here(bytes);
    let mut zip = Archive::open(bytes, NOT_PPTX)?;
    let main = main_part(&mut zip, "ppt/presentation.xml");
    let text = zip.required(&main, NOT_PPTX)?;
    let doc = dom(&text)?;
    if doc.root_element().tag_name().name() != "presentation" {
        return Err(ParseError(format!("This is not {NOT_PPTX}.")));
    }
    let package = rels(&mut zip, &main);
    let (dark, accent) = look_of(&mut zip, &package);

    let mut reader = Reader {
        zip,
        own,
        pictures: Pictures::new(),
        picture_keys: HashMap::new(),
        layouts: HashMap::new(),
        left_out: Vec::new(),
    };
    let mut slides = Vec::new();
    let mut unread = 0usize;
    for entry in doc.descendants().filter(|n| is_named(n, "sldId")) {
        if slides.len() >= MAX_SLIDES {
            reader.note("the slides after the 200th");
            break;
        }
        let path = rel_id(&entry)
            .and_then(|id| package.iter().find(|rel| rel.id == id))
            .map(|rel| rel.target.clone());
        match path.and_then(|path| reader.slide(&path)) {
            Some(slide) => slides.push(slide),
            None => unread += 1,
        }
    }
    if unread > 0 {
        reader.note(&format!("{unread} slide(s) that could not be read"));
    }

    let title = core_meta(&mut reader.zip).title;
    let deck = Deck { title, theme: Theme { dark, accent }, slides };
    let left_out = if own {
        Vec::new()
    } else {
        let mut all = vec![DESIGN.to_string()];
        all.extend(reader.left_out);
        all
    };
    Ok(Loaded { source: Source::Slides(deck), pictures: reader.pictures, made_here: own, left_out })
}

struct Reader<'a> {
    zip: Archive<'a>,
    own: bool,
    pictures: Pictures,
    /// The key each picture part already has.
    picture_keys: HashMap<String, String>,
    /// The `type` of each layout part read so far.
    layouts: HashMap<String, Option<String>>,
    left_out: Vec<String>,
}

/// One thing found on a slide, in the order the slide holds them.
enum Piece {
    /// A placeholder that is neither title, subtitle nor furniture.
    Holder {
        idx: Option<String>,
        blocks: Vec<Block>,
        plain: String,
    },
    /// A text box: the words as blocks, as plain text, and whether its name
    /// puts it in the right column.
    Loose {
        right: bool,
        blocks: Vec<Block>,
        plain: String,
    },
    Table {
        right: bool,
        table: markdown::Table,
    },
}

#[derive(Default)]
struct Found {
    title: String,
    has_title: bool,
    opening: bool,
    subtitle: Option<String>,
    pieces: Vec<Piece>,
    pictures: Vec<String>,
    boxes: usize,
}

impl Reader<'_> {
    fn note(&mut self, what: &str) {
        if !self.left_out.iter().any(|known| known == what) {
            self.left_out.push(what.to_string());
        }
    }

    fn slide(&mut self, path: &str) -> Option<Slide> {
        let text = self.zip.xml(path).ok()??;
        let doc = dom(&text).ok()?;
        let own_rels = rels(&mut self.zip, path);
        let links = external_links(&mut self.zip, path);

        let mut found = Found::default();
        self.walk(spine(doc.root_element()), &links, &mut found, 0);
        if doc.descendants().any(|n| is_named(&n, "timing")) {
            self.note("animations");
        }
        if doc.descendants().any(|n| is_named(&n, "transition")) {
            self.note("slide transitions");
        }
        if own_rels.iter().any(|rel| rel.kind.ends_with("/comments")) {
            self.note("comments");
        }

        let kind = rel_of_kind(&own_rels, "/slideLayout").map(|rel| rel.target.clone());
        let kind = kind.and_then(|path| self.layout_type(&path));
        let holders = found.pieces.iter().filter(|p| matches!(p, Piece::Holder { .. })).count();
        let layout = kind.as_deref().and_then(layout_of_type).unwrap_or(if found.opening {
            Layout::Title
        } else if holders >= 2 {
            Layout::TwoColumns
        } else {
            Layout::Content
        });

        let mut slide =
            Slide { layout, title: found.title.trim_end().to_string(), ..Slide::default() };
        let (mut body, mut right) = (Vec::new(), Vec::new());
        let mut plain = Vec::new();
        let mut seen = 0usize;
        for piece in found.pieces {
            match piece {
                Piece::Holder { idx, blocks, plain: words } => {
                    let second = layout == Layout::TwoColumns
                        && match idx.as_deref() {
                            Some("2") => true,
                            Some("1") => false,
                            _ => seen >= 1,
                        };
                    seen += 1;
                    if !words.is_empty() {
                        plain.push(words);
                    }
                    if second { right.extend(blocks) } else { body.extend(blocks) }
                }
                Piece::Loose { right: second, blocks, plain: words } => {
                    if !words.is_empty() {
                        plain.push(words);
                    }
                    if second && layout == Layout::TwoColumns {
                        right.extend(blocks);
                    } else {
                        body.extend(blocks);
                    }
                }
                Piece::Table { right: second, table } => {
                    if second && layout == Layout::TwoColumns {
                        right.push(Block::Table(table));
                    } else {
                        body.push(Block::Table(table));
                    }
                }
            }
        }
        match layout {
            Layout::Title | Layout::Section => {
                let mut words: Vec<String> = found.subtitle.into_iter().collect();
                words.extend(plain);
                slide.subtitle = words.join("\n");
            }
            _ => {
                slide.body = print(&body);
                slide.right = print(&right);
            }
        }

        if let Some(rid) = found.pictures.first() {
            let holds = matches!(layout, Layout::Content | Layout::Picture);
            if !holds {
                self.note("pictures on slides that cannot show one");
            } else if let Some(key) = self.picture(&own_rels, rid) {
                slide.picture = Some(key);
            }
        }
        if found.pictures.len() > 1 {
            self.note("more than one picture on a slide");
        }
        if let Some(rel) = rel_of_kind(&own_rels, "/notesSlide") {
            slide.notes = self.notes(&rel.target.clone()).trim_end_matches('\n').to_string();
        }
        Some(slide)
    }

    /// The `type` of the layout part at `path`, read once.
    fn layout_type(&mut self, path: &str) -> Option<String> {
        if let Some(known) = self.layouts.get(path) {
            return known.clone();
        }
        let kind = self.zip.xml(path).ok().flatten().and_then(|text| {
            dom(&text).ok().and_then(|d| d.root_element().attribute("type").map(str::to_string))
        });
        self.layouts.insert(path.to_string(), kind.clone());
        kind
    }

    fn walk(&mut self, tree: Option<Node<'_, '_>>, links: &Links, found: &mut Found, depth: usize) {
        let Some(tree) = tree else { return };
        if depth > MAX_DEPTH {
            return;
        }
        for shape in children(tree) {
            match shape.tag_name().name() {
                "sp" => self.shape(shape, links, found),
                "grpSp" => self.walk(Some(shape), links, found, depth + 1),
                "pic" => self.pic(shape, found),
                "graphicFrame" => self.frame(shape, links, found),
                _ => {}
            }
        }
    }

    fn shape(&mut self, shape: Node<'_, '_>, links: &Links, found: &mut Found) {
        let holder = shape
            .children()
            .find(|n| is_named(n, "nvSpPr"))
            .and_then(|nv| nv.descendants().find(|n| is_named(n, "ph")));
        let Some(body) = shape.children().find(|n| is_named(n, "txBody")) else { return };
        match holder {
            Some(ph) => match attr(&ph, "type").unwrap_or("obj") {
                "title" | "ctrTitle" => {
                    if found.has_title {
                        found.title.push('\n');
                    }
                    found.title.push_str(&plain_of(body));
                    found.has_title = true;
                    found.opening |= attr(&ph, "type") == Some("ctrTitle");
                }
                "subTitle" => {
                    let words = plain_of(body);
                    match &mut found.subtitle {
                        Some(known) => {
                            known.push('\n');
                            known.push_str(&words);
                        }
                        none => *none = Some(words),
                    }
                }
                "sldNum" | "dt" | "ftr" | "hdr" | "sldImg" => {}
                _ => {
                    let plain = plain_of(body);
                    let blocks = blocks_of(body, links, true, self.own);
                    let idx = attr(&ph, "idx").map(str::to_string);
                    found.pieces.push(Piece::Holder { idx, blocks, plain });
                }
            },
            None => {
                let name = shape
                    .descendants()
                    .find(|n| is_named(n, "cNvPr"))
                    .and_then(|n| attr(&n, "name"))
                    .unwrap_or_default();
                let right = self.own && name.starts_with("Right");
                let plain = plain_of(body);
                found.boxes += 1;
                // LibreOffice's decks have no placeholders: the first short
                // line is the title.
                let paragraphs = body.children().filter(|n| is_named(n, "p")).count();
                if !self.own
                    && !found.has_title
                    && found.boxes == 1
                    && paragraphs == 1
                    && !plain.is_empty()
                    && plain.chars().count() <= TITLE_CHARS
                {
                    found.title = plain;
                    found.has_title = true;
                    return;
                }
                let blocks = blocks_of(body, links, false, self.own);
                if blocks.is_empty() && plain.is_empty() {
                    return;
                }
                found.pieces.push(Piece::Loose { right, blocks, plain });
            }
        }
    }

    fn pic(&mut self, pic: Node<'_, '_>, found: &mut Found) {
        let media = pic.descendants().any(|n| {
            ["videoFile", "audioFile", "wavAudioFile", "quickTimeFile"]
                .iter()
                .any(|name| is_named(&n, name))
        });
        if media {
            self.note("audio or video");
            return;
        }
        let embed = pic
            .descendants()
            .filter(|n| is_named(n, "blip"))
            .flat_map(|blip| blip.attributes().collect::<Vec<_>>())
            .find(|a| a.name() == "embed")
            .map(|a| a.value().to_string());
        if let Some(rid) = embed {
            found.pictures.push(rid);
        }
    }

    fn frame(&mut self, frame: Node<'_, '_>, links: &Links, found: &mut Found) {
        let uri = frame
            .descendants()
            .find(|n| is_named(n, "graphicData"))
            .and_then(|n| n.attribute("uri"))
            .unwrap_or_default();
        if uri.ends_with("/chart") || uri.contains("chart") {
            self.note("charts");
            return;
        }
        if uri.ends_with("/diagram") {
            self.note("SmartArt diagrams");
            return;
        }
        if frame.descendants().any(|n| is_named(&n, "oleObj")) {
            self.note("embedded objects");
            return;
        }
        let Some(tbl) = frame.descendants().find(|n| is_named(n, "tbl")) else { return };
        if tbl.descendants().any(|n| {
            is_named(&n, "tc")
                && (n.attribute("hMerge").is_some()
                    || n.attribute("vMerge").is_some()
                    || n.attribute("gridSpan").is_some()
                    || n.attribute("rowSpan").is_some())
        }) {
            self.note("merged table cells");
        }
        let name = frame
            .descendants()
            .find(|n| is_named(n, "cNvPr"))
            .and_then(|n| attr(&n, "name"))
            .unwrap_or_default();
        let right = self.own && name.starts_with("Right");
        if let Some(table) = table_of(tbl, links) {
            found.pieces.push(Piece::Table { right, table });
        }
    }

    /// The key of the picture the relationship `rid` of a slide names,
    /// putting its bytes among the pictures the first time.
    fn picture(&mut self, own_rels: &[Rel], rid: &str) -> Option<String> {
        let path = own_rels.iter().find(|rel| rel.id == rid)?.target.clone();
        if let Some(key) = self.picture_keys.get(&path) {
            return Some(key.clone());
        }
        let mime = mime_of(&path);
        let Some(mime) = mime else {
            self.note("pictures in a format it cannot read");
            return None;
        };
        let bytes = self.zip.read(&path).ok().flatten()?;
        let key = format!("picture:{}", self.pictures.len() + 1);
        self.pictures
            .insert(key.clone(), Picture { mime: mime.to_string(), bytes, width: 0, height: 0 });
        self.picture_keys.insert(path, key.clone());
        Some(key)
    }

    /// The speaker notes on the notes page at `path`: the body placeholder's
    /// words, else (for a program that draws no placeholders) its text boxes'.
    fn notes(&mut self, path: &str) -> String {
        let Some(text) = self.zip.xml(path).ok().flatten() else { return String::new() };
        let Ok(doc) = dom(&text) else { return String::new() };
        let Some(tree) = spine(doc.root_element()) else { return String::new() };
        let mut placed = Vec::new();
        let mut loose = Vec::new();
        for shape in children(tree).into_iter().filter(|n| is_named(n, "sp")) {
            let Some(body) = shape.children().find(|n| is_named(n, "txBody")) else { continue };
            let ph = shape
                .children()
                .find(|n| is_named(n, "nvSpPr"))
                .and_then(|nv| nv.descendants().find(|n| is_named(n, "ph")));
            match ph {
                Some(ph) if matches!(attr(&ph, "type").unwrap_or("body"), "body" | "obj") => {
                    placed.push(plain_of(body));
                }
                Some(_) => {}
                None => loose.push(plain_of(body)),
            }
        }
        if placed.is_empty() { loose.join("\n") } else { placed.join("\n") }
    }
}

/// Blocks as the Markdown a slide keeps, without the newline at the end.
fn print(blocks: &[Block]) -> String {
    markdown::print(blocks).trim_end_matches('\n').to_string()
}

/// The layout a layout part's `type` names, if it says.
fn layout_of_type(kind: &str) -> Option<Layout> {
    Some(match kind {
        "title" => Layout::Title,
        "secHead" => Layout::Section,
        "twoObj" | "twoTxTwoObj" => Layout::TwoColumns,
        "picTx" | "pic" => Layout::Picture,
        "obj" | "tx" | "objTx" | "txAndObj" | "objOnly" | "titleOnly" => Layout::Content,
        _ => return None,
    })
}

fn mime_of(path: &str) -> Option<&'static str> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        _ => return None,
    })
}

/// The links a part holds, by relationship id. `rels` leaves these out (they
/// point outside the archive), so they are read here.
fn external_links(zip: &mut Archive<'_>, part: &str) -> Links {
    let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
    let path = if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    };
    let mut out = Links::new();
    let Ok(Some(text)) = zip.xml(&path) else { return out };
    let Ok(doc) = dom(&text) else { return out };
    for node in doc.descendants().filter(|n| is_named(n, "Relationship")) {
        let external =
            node.attribute("TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("external"));
        if let (true, Some(id), Some(target)) =
            (external, node.attribute("Id"), node.attribute("Target"))
        {
            out.insert(id.to_string(), target.to_string());
        }
    }
    out
}

// ---- the deck's look ----------------------------------------------------------

/// Whether the deck is dark (its master's page is) and its accent (the
/// theme's `accent1`).
fn look_of(zip: &mut Archive<'_>, package: &[Rel]) -> (bool, String) {
    let master = rel_of_kind(package, "/slideMaster").map(|rel| rel.target.clone());
    let master_text = master.as_ref().and_then(|path| zip.xml(path).ok().flatten());
    let master_rels = master.as_ref().map(|path| rels(zip, path)).unwrap_or_default();
    let theme_path = rel_of_kind(&master_rels, "/theme")
        .or_else(|| rel_of_kind(package, "/theme"))
        .map(|rel| rel.target.clone());
    let theme_text = theme_path.and_then(|path| zip.xml(&path).ok().flatten());
    let theme = theme_text.as_deref().and_then(|text| dom(text).ok());
    let master = master_text.as_deref().and_then(|text| dom(text).ok());

    let scheme = |name: &str| -> Option<String> {
        let theme = theme.as_ref()?;
        let slot = theme
            .descendants()
            .find(|n| is_named(n, name) && n.parent().is_some_and(|p| is_named(&p, "clrScheme")))?;
        slot.children().find(|n| n.is_element()).and_then(|c| match c.tag_name().name() {
            "srgbClr" => c.attribute("val").map(str::to_string),
            "sysClr" => c.attribute("lastClr").map(str::to_string),
            _ => None,
        })
    };
    let dark = master
        .as_ref()
        .and_then(|doc| {
            let bg = doc.descendants().find(|n| is_named(n, "bg"))?;
            let colour = bg.descendants().find(|n| {
                matches!(n.tag_name().name(), "srgbClr" | "sysClr" | "schemeClr") && n.is_element()
            })?;
            let hex = match colour.tag_name().name() {
                "srgbClr" => colour.attribute("val").map(str::to_string),
                "sysClr" => colour.attribute("lastClr").map(str::to_string),
                _ => {
                    let name = colour.attribute("val")?;
                    let mapped = doc
                        .descendants()
                        .find(|n| is_named(n, "clrMap"))
                        .and_then(|m| m.attribute(name))
                        .unwrap_or(name);
                    scheme(mapped)
                }
            }?;
            luminance(&hex).map(|l| l < 128.0)
        })
        .unwrap_or(false);
    let accent = scheme("accent1")
        .filter(|hex| hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .map_or_else(|| DEFAULT_ACCENT.to_string(), |hex| hex.to_ascii_uppercase());
    (dark, accent)
}

/// How light a colour is, 0 to 255, of six hex digits.
fn luminance(hex: &str) -> Option<f64> {
    if hex.len() != 6 {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok().map(f64::from);
    Some(0.299 * channel(0)? + 0.587 * channel(2)? + 0.114 * channel(4)?)
}
