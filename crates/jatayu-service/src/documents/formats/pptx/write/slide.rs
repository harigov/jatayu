//! One slide: where its shapes go, and what each shape says.
//!
//! Every shape is a placeholder of the slide's layout *with its own
//! position*, so the slide looks right in a program that ignores the layout
//! as well as in one that follows it. What the layouts offer is in
//! [`super::parts`]; the sizes here are the same ones, in one place.
//!
//! A body is Markdown. Text goes in the body's placeholder; a table is a
//! graphic frame in the place the text leaves it, under the text that comes
//! before it, with whatever follows in a text box under the table. Text too
//! long for its box is stored shrunk (`fontScale`), as PowerPoint would
//! store it after fitting the text itself, so it fits when first opened.

use std::collections::HashMap;

use jatayu_core::authoring::{Layout, Picture, Pictures, Slide};

use super::parts::{GROUP, NS, XML, layout_number};
use super::text::{
    BULLET_MARGIN, LEVEL_STEP, Para, cell_paragraph, paragraphs_of, plain_paragraph,
};
use crate::documents::formats::markdown::{self, Block, Inline, Table};
use crate::documents::formats::package::esc;

pub(super) const SLIDE_W: i64 = 12_192_000;
pub(super) const SLIDE_H: i64 = 6_858_000;

/// A rectangle on the slide, in EMU (914,400 to an inch).
#[derive(Clone, Copy)]
pub(super) struct Area {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Area {
    const fn new(x: i64, y: i64, w: i64, h: i64) -> Self {
        Self { x, y, w, h }
    }

    pub fn xfrm(self) -> String {
        format!(
            "<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
            self.x, self.y, self.w, self.h
        )
    }
}

pub(super) const MARGIN: i64 = 685_800;
const WIDE: i64 = SLIDE_W - 2 * MARGIN;
const HALF: i64 = 5_257_800;
pub(super) const TITLE_AREA: Area = Area::new(MARGIN, 320_040, WIDE, 960_120);
const BAR: Area = Area::new(MARGIN, 1_325_880, 914_400, 54_864);
pub(super) const BODY_AREA: Area = Area::new(MARGIN, 1_600_200, WIDE, 4_572_000);
pub(super) const LEFT: Area = Area::new(MARGIN, 1_600_200, HALF, 4_572_000);
pub(super) const RIGHT: Area = Area::new(6_248_400, 1_600_200, HALF, 4_572_000);
pub(super) const PICTURE_AREA: Area = Area::new(MARGIN, 1_600_200, WIDE, 3_886_200);
pub(super) const CAPTION_AREA: Area = Area::new(MARGIN, 5_600_700, WIDE, 640_080);
pub(super) const OPENING_TITLE: Area = Area::new(914_400, 2_057_400, 10_363_200, 1_371_600);
pub(super) const OPENING_SUBTITLE: Area = Area::new(914_400, 3_600_000, 10_363_200, 1_000_000);
pub(super) const SECTION_TITLE: Area = Area::new(914_400, 2_286_000, 10_363_200, 1_257_300);
pub(super) const SECTION_SUBTITLE: Area = Area::new(914_400, 3_771_900, 10_363_200, 1_000_000);

/// The row of a table, and the space between things in a column.
const ROW_HEIGHT: i64 = 370_840;
const GAP: i64 = 91_440;
const MIN_TEXT: i64 = 365_760;
const MAX_TABLE_ROWS: usize = 100;
const MAX_TABLE_COLUMNS: usize = 30;
const RULE_GREY: &str = "9CA3AF";

// ---- what a slide points to ---------------------------------------------------

/// What a relationship of a slide points to.
pub(super) enum RelKind {
    Layout(usize),
    Image(String),
    Link(String),
    Notes(usize),
}

/// A slide's relationships, with their ids.
pub(super) struct Rels {
    pub items: Vec<(String, RelKind)>,
    next: usize,
    urls: HashMap<String, String>,
}

impl Rels {
    fn new(layout: usize) -> Self {
        Self {
            items: vec![("rId1".to_string(), RelKind::Layout(layout))],
            next: 2,
            urls: HashMap::new(),
        }
    }

    pub fn push(&mut self, kind: RelKind) -> String {
        let id = format!("rId{}", self.next);
        self.next += 1;
        self.items.push((id.clone(), kind));
        id
    }

    /// The id for a link to `url`, the same one for the same address.
    pub fn link(&mut self, url: &str) -> String {
        if let Some(id) = self.urls.get(url) {
            return id.clone();
        }
        let id = self.push(RelKind::Link(url.to_string()));
        self.urls.insert(url.to_string(), id.clone());
        id
    }
}

/// The pictures put in the file so far, each once however many slides use it.
pub(super) struct Media<'a> {
    pictures: &'a Pictures,
    names: HashMap<String, String>,
    pub files: Vec<(String, &'a Picture)>,
}

impl<'a> Media<'a> {
    pub fn new(pictures: &'a Pictures) -> Self {
        Self { pictures, names: HashMap::new(), files: Vec::new() }
    }

    /// The part name (`image1.png`) and size of the picture `key` names, or
    /// `None` when there is no such picture to put in.
    fn get(&mut self, key: &str) -> Option<(String, u32, u32)> {
        let picture = self.pictures.get(key)?;
        let known = self.names.get(key).cloned();
        let name = known.unwrap_or_else(|| {
            let name = format!("image{}.{}", self.files.len() + 1, picture.extension());
            self.names.insert(key.to_string(), name.clone());
            self.files.push((name.clone(), picture));
            name
        });
        Some((name, picture.width, picture.height))
    }
}

/// A drawn slide: its XML and what it points to.
pub(super) struct Made {
    pub xml: String,
    pub rels: Rels,
}

struct Builder<'a, 'm> {
    accent: &'a str,
    media: &'a mut Media<'m>,
    next_id: u32,
    rels: Rels,
    shapes: String,
}

/// `slide` drawn with the accent `accent`.
pub(super) fn build(slide: &Slide, accent: &str, media: &mut Media<'_>) -> Made {
    let mut b = Builder {
        accent,
        media,
        next_id: 2,
        rels: Rels::new(layout_number(slide.layout)),
        shapes: String::new(),
    };
    match slide.layout {
        Layout::Title => {
            b.title("<p:ph type=\"ctrTitle\"/>", OPENING_TITLE, &slide.title);
            b.quiet(
                "<p:ph type=\"subTitle\" idx=\"1\"/>",
                OPENING_SUBTITLE,
                &slide.subtitle,
                "ctr",
            );
        }
        Layout::Section => {
            b.title("<p:ph type=\"title\"/>", SECTION_TITLE, &slide.title);
            b.quiet("<p:ph type=\"body\" idx=\"1\"/>", SECTION_SUBTITLE, &slide.subtitle, "l");
        }
        Layout::Content => {
            b.bar();
            b.title("<p:ph type=\"title\"/>", TITLE_AREA, &slide.title);
            let picture = slide.picture.as_deref().and_then(|key| b.media.get(key));
            let area = if picture.is_some() { LEFT } else { BODY_AREA };
            b.column(&markdown::parse(&slide.body), area, Some("<p:ph idx=\"1\"/>"), "Body");
            if let Some(picture) = picture {
                b.picture(picture, RIGHT, None);
            }
        }
        Layout::TwoColumns => {
            b.bar();
            b.title("<p:ph type=\"title\"/>", TITLE_AREA, &slide.title);
            b.column(
                &markdown::parse(&slide.body),
                LEFT,
                Some("<p:ph sz=\"half\" idx=\"1\"/>"),
                "Body",
            );
            b.column(
                &markdown::parse(&slide.right),
                RIGHT,
                Some("<p:ph sz=\"half\" idx=\"2\"/>"),
                "Right",
            );
        }
        Layout::Picture => {
            b.bar();
            b.title("<p:ph type=\"title\"/>", TITLE_AREA, &slide.title);
            if let Some(picture) = slide.picture.as_deref().and_then(|key| b.media.get(key)) {
                b.picture(picture, PICTURE_AREA, Some("<p:ph type=\"pic\" idx=\"1\"/>"));
            }
            b.column(
                &markdown::parse(&slide.body),
                CAPTION_AREA,
                Some("<p:ph type=\"body\" sz=\"half\" idx=\"2\"/>"),
                "Body",
            );
        }
    }
    let xml = format!(
        "{XML}<p:sld {NS}><p:cSld><p:spTree>{GROUP}{}</p:spTree></p:cSld>\
         <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
        b.shapes
    );
    Made { xml, rels: b.rels }
}

enum Segment {
    Text(Vec<Block>),
    Table(Table),
}

impl Builder<'_, '_> {
    /// The next shape id: unique on the slide, from 2 (1 is the tree).
    fn id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn placeholder(&mut self, name: &str, ph: &str, area: Area, fit: &str, paragraphs: &str) {
        let id = self.id();
        self.shapes.push_str(&format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{} {id}\"/><p:cNvSpPr>\
             <a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr>\
             <p:spPr>{}</p:spPr><p:txBody><a:bodyPr>{fit}</a:bodyPr><a:lstStyle/>{paragraphs}\
             </p:txBody></p:sp>",
            esc(name),
            area.xfrm()
        ));
    }

    /// Text that follows a table, or comes with no placeholder to hold it.
    /// `name` begins with the column it belongs to, which is how it is found
    /// again.
    fn text_box(&mut self, name: &str, area: Area, fit: &str, paragraphs: &str) {
        let id = self.id();
        self.shapes.push_str(&format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{} text {id}\"/><p:cNvSpPr txBox=\"1\"/>\
             <p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
             <a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\" rtlCol=\"0\">{fit}</a:bodyPr>\
             <a:lstStyle><a:lvl1pPr><a:defRPr sz=\"2000\"/></a:lvl1pPr>\
             <a:lvl2pPr><a:defRPr sz=\"1800\"/></a:lvl2pPr>\
             <a:lvl3pPr><a:defRPr sz=\"1600\"/></a:lvl3pPr></a:lstStyle>{paragraphs}\
             </p:txBody></p:sp>",
            esc(name),
            area.xfrm()
        ));
    }

    /// The short accent rule under a title.
    fn bar(&mut self) {
        let id = self.id();
        self.shapes.push_str(&format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Accent bar {id}\"/><p:cNvSpPr/><p:nvPr/>\
             </p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill>\
             <a:srgbClr val=\"{}\"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>",
            BAR.xfrm(),
            self.accent
        ));
    }

    fn title(&mut self, ph: &str, area: Area, text: &str) {
        if text.is_empty() {
            return;
        }
        let paragraph = plain_paragraph(text, "");
        self.placeholder("Title", ph, area, "<a:normAutofit/>", &paragraph);
    }

    /// A subtitle: plain words, no bullet.
    fn quiet(&mut self, ph: &str, area: Area, text: &str, algn: &str) {
        if text.is_empty() {
            return;
        }
        let props = format!("<a:pPr marL=\"0\" indent=\"0\" algn=\"{algn}\"><a:buNone/></a:pPr>");
        let paragraph = plain_paragraph(text, &props);
        self.placeholder("Subtitle", ph, area, "<a:normAutofit/>", &paragraph);
    }

    fn picture(&mut self, (name, width, height): (String, u32, u32), area: Area, ph: Option<&str>) {
        let rid = self.rels.push(RelKind::Image(name));
        let id = self.id();
        let fitted = fit(area, width, height);
        let (ph, locks) = match ph {
            Some(ph) => (ph, "<a:picLocks noGrp=\"1\" noChangeAspect=\"1\"/>"),
            None => ("", "<a:picLocks noChangeAspect=\"1\"/>"),
        };
        self.shapes.push_str(&format!(
            "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture {id}\"/><p:cNvPicPr>{locks}\
             </p:cNvPicPr><p:nvPr>{ph}</p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed=\"{rid}\"/>\
             <a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst=\"rect\">\
             <a:avLst/></a:prstGeom></p:spPr></p:pic>",
            fitted.xfrm()
        ));
    }

    /// `blocks` in `area`: the text in `ph` (or a text box where there is no
    /// placeholder to take it), a table where the text leaves room for it.
    fn column(&mut self, blocks: &[Block], area: Area, ph: Option<&str>, name: &str) {
        let mut segments: Vec<Segment> = Vec::new();
        for block in blocks {
            match (block, segments.last_mut()) {
                (Block::Table(table), _) => segments.push(Segment::Table(table.clone())),
                (other, Some(Segment::Text(text))) => text.push(other.clone()),
                (other, _) => segments.push(Segment::Text(vec![other.clone()])),
            }
        }
        let alone = segments.len() == 1;
        let bottom = area.y + area.h;
        let mut y = area.y;
        for (at, segment) in segments.into_iter().enumerate() {
            match segment {
                Segment::Text(text) => {
                    let paras = {
                        let rels = &mut self.rels;
                        let mut link = |url: &str| rels.link(url);
                        paragraphs_of(&text, self.accent, &mut link)
                    };
                    if paras.is_empty() {
                        continue;
                    }
                    let wanted = estimate(&paras, area.w);
                    let height =
                        if alone { area.h } else { wanted.min((bottom - y).max(MIN_TEXT)) };
                    let fit = autofit(wanted, height);
                    let xml: String = paras.iter().map(|p| p.xml.as_str()).collect();
                    let spot = Area { x: area.x, y, w: area.w, h: height };
                    match ph {
                        Some(ph) if at == 0 => {
                            self.placeholder(&format!("{name} Placeholder"), ph, spot, &fit, &xml);
                        }
                        _ => self.text_box(name, spot, &fit, &xml),
                    }
                    y += height + GAP;
                }
                Segment::Table(table) => {
                    let height = self.table(&table, area, y, name);
                    y += height + GAP;
                }
            }
        }
    }

    /// `table` as a table in a graphic frame at `y`; how tall it is.
    fn table(&mut self, table: &Table, area: Area, y: i64, name: &str) -> i64 {
        let columns = table
            .rows
            .iter()
            .map(Vec::len)
            .chain([table.head.len()])
            .max()
            .unwrap_or(0)
            .min(MAX_TABLE_COLUMNS);
        if columns == 0 {
            return 0;
        }
        let size = if columns > 4 { 1400 } else { 1600 };
        let each = area.w / columns as i64;
        let mut grid = String::new();
        for at in 0..columns {
            let width = if at + 1 == columns { area.w - each * (columns as i64 - 1) } else { each };
            grid.push_str(&format!("<a:gridCol w=\"{width}\"/>"));
        }
        let mut rows = String::new();
        let body = table.rows.iter().take(MAX_TABLE_ROWS);
        let mut count = 0;
        for (at, cells) in std::iter::once(&table.head).chain(body).enumerate() {
            count += 1;
            let header = at == 0;
            rows.push_str(&format!("<a:tr h=\"{ROW_HEIGHT}\">"));
            for column in 0..columns {
                let inlines: &[Inline] = cells.get(column).map_or(&[][..], |cell| cell.as_slice());
                let align = table.align.get(column).copied().unwrap_or_default();
                let paragraph = {
                    let rels = &mut self.rels;
                    cell_paragraph(inlines, align, header, size, &mut |url| rels.link(url))
                };
                let (colour, weight) =
                    if header { (self.accent, 19_050) } else { (RULE_GREY, 6_350) };
                rows.push_str(&format!(
                    "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{paragraph}</a:txBody>\
                     <a:tcPr marL=\"91440\" marR=\"91440\" marT=\"45720\" marB=\"45720\" \
                     anchor=\"ctr\"><a:lnB w=\"{weight}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\">\
                     <a:solidFill><a:srgbClr val=\"{colour}\"/></a:solidFill>\
                     <a:prstDash val=\"solid\"/></a:lnB><a:noFill/></a:tcPr></a:tc>"
                ));
            }
            rows.push_str("</a:tr>");
        }
        let height = ROW_HEIGHT * count;
        let id = self.id();
        self.shapes.push_str(&format!(
            "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"{} table {id}\"/>\
             <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/>\
             </p:nvGraphicFramePr><p:xfrm><a:off x=\"{}\" y=\"{y}\"/><a:ext cx=\"{}\" cy=\"{height}\"/>\
             </p:xfrm><a:graphic><a:graphicData \
             uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl>\
             <a:tblPr firstRow=\"1\" bandRow=\"1\"/><a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl>\
             </a:graphicData></a:graphic></p:graphicFrame>",
            esc(name),
            area.x,
            area.w
        ));
        height
    }
}

/// The largest rectangle of the picture's shape that fits `area`, centred in
/// it. A picture of unknown size fills it.
fn fit(area: Area, width: u32, height: u32) -> Area {
    if width == 0 || height == 0 {
        return area;
    }
    let (pw, ph) = (f64::from(width), f64::from(height));
    let scale = (area.w as f64 / pw).min(area.h as f64 / ph);
    let (w, h) = ((pw * scale) as i64, (ph * scale) as i64);
    Area { x: area.x + (area.w - w) / 2, y: area.y + (area.h - h) / 2, w, h }
}

/// How tall `paras` come out in a box `width` wide, roughly: an average
/// letter is half as wide as the type is high, a line a fifth taller.
fn estimate(paras: &[Para], width: i64) -> i64 {
    let mut total = 91_440.0;
    for para in paras {
        let points = f64::from(para.size) / 100.0;
        let indent = (BULLET_MARGIN + LEVEL_STEP * para.lvl as i64) as f64;
        let room = (width as f64 - 182_880.0 - indent).max(914_400.0);
        let per_line = (room / (points * 0.5 * 12_700.0)).max(8.0);
        let lines = (para.chars as f64 / per_line).ceil().max(1.0);
        total += lines * points * 1.2 * 12_700.0 + 76_200.0;
    }
    total as i64
}

/// The `a:normAutofit` for text that wants `wanted` of a box `height` high:
/// shrunk as PowerPoint shrinks it, in its steps, when it does not fit.
fn autofit(wanted: i64, height: i64) -> String {
    if wanted <= height || height <= 0 {
        return "<a:normAutofit/>".to_string();
    }
    // Lines get both fewer and shorter as type shrinks, so height goes with
    // the square of the scale.
    let need = (height as f64 / wanted as f64).sqrt();
    let scale = [92_500, 85_000, 77_500, 70_000, 62_500, 55_000, 47_500, 40_000, 32_500, 25_000]
        .into_iter()
        .find(|step| f64::from(*step) / 100_000.0 <= need)
        .unwrap_or(25_000);
    let tighter = if scale <= 77_500 { 20_000 } else { 10_000 };
    format!("<a:normAutofit fontScale=\"{scale}\" lnSpcReduction=\"{tighter}\"/>")
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;
    use crate::documents::formats::markdown::Align;
    use crate::documents::formats::pptx::write::text::{Links, blocks_of, table_of};

    fn table() -> Table {
        Table {
            align: vec![Align::Left, Align::Right],
            head: vec![vec![Inline::plain("Item")], vec![Inline::plain("Cost")]],
            rows: vec![
                vec![vec![Inline::plain("Tea")], vec![Inline::plain("3")]],
                vec![vec![Inline::plain("Cake")], vec![Inline::plain("5")]],
            ],
        }
    }

    #[test]
    fn text_before_a_table_is_in_the_placeholder_and_text_after_it_under_it() {
        let pictures = Pictures::new();
        let mut media = Media::new(&pictures);
        let mut b = Builder {
            accent: "2563EB",
            media: &mut media,
            next_id: 2,
            rels: Rels::new(3),
            shapes: String::new(),
        };
        let words = |t: &str| Block::Paragraph(vec![Inline::plain(t)]);
        let blocks = [words("Before"), Block::Table(table()), words("After")];
        b.column(&blocks, BODY_AREA, Some("<p:ph idx=\"1\"/>"), "Body");
        let xml = format!(
            "<p:spTree xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
             xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
             xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">{}</p:spTree>",
            b.shapes
        );
        let doc = Document::parse(&xml).unwrap();
        let names: Vec<&str> = doc
            .descendants()
            .filter(|n| n.has_tag_name("cNvPr"))
            .filter_map(|n| n.attribute("name"))
            .collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names[0].starts_with("Body Placeholder") && names[1].starts_with("Body table"));
        assert!(names[2].starts_with("Body text"));
        let frame = doc.descendants().find(|n| n.has_tag_name("graphicFrame")).unwrap();
        assert!(frame.descendants().any(|n| n.has_tag_name("tblGrid")));
        let tbl = frame.descendants().find(|n| n.has_tag_name("tbl")).unwrap();
        assert_eq!(table_of(tbl, &Links::new()).unwrap(), table());
        let after = doc.descendants().rfind(|n| n.has_tag_name("txBody")).unwrap();
        assert_eq!(blocks_of(after, &Links::new(), false, true), vec![words("After")]);
    }

    #[test]
    fn a_picture_is_fitted_and_centred_in_its_area() {
        let wide = fit(RIGHT, 400, 100);
        assert_eq!(wide.w, RIGHT.w);
        assert_eq!(wide.h, RIGHT.w / 4);
        assert_eq!(wide.y, RIGHT.y + (RIGHT.h - wide.h) / 2);
        let tall = fit(RIGHT, 100, 400);
        assert_eq!(tall.h, RIGHT.h);
        assert!(tall.x > RIGHT.x);
        let unknown = fit(RIGHT, 0, 0);
        assert_eq!((unknown.w, unknown.h), (RIGHT.w, RIGHT.h));
    }

    #[test]
    fn long_text_is_stored_shrunk_and_short_text_is_not() {
        assert_eq!(autofit(100, 200), "<a:normAutofit/>");
        let shrunk = autofit(4_000_000, 1_000_000);
        assert!(
            shrunk.contains("fontScale=\"47500\"") || shrunk.contains("fontScale=\"55000\""),
            "{shrunk}"
        );
    }
}
