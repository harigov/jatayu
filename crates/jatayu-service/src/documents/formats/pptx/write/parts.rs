//! The parts of a presentation that do not depend on its slides: the
//! package's table of contents, the presentation itself, the theme, the
//! slide master, the five layouts, and the notes master.
//!
//! These follow what PowerPoint itself saves for a deck of its own: the
//! same relationships between the parts, the ids in the ranges it uses
//! (the master from 2147483648, the layouts after it, slides from 256), and
//! every part named in `[Content_Types].xml`. A part missing from there, or a
//! layout the master does not list, is what makes it offer to repair a file.

use jatayu_core::authoring::Layout;

use super::slide::{
    Area, BODY_AREA, CAPTION_AREA, LEFT, MARGIN, OPENING_SUBTITLE, OPENING_TITLE, PICTURE_AREA,
    RIGHT, SECTION_SUBTITLE, SECTION_TITLE, SLIDE_H, SLIDE_W, TITLE_AREA,
};
use crate::documents::formats::package::esc;

pub(super) const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub(super) const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
     xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument";

/// The relationship ids the presentation uses for its parts; slide `n`
/// (from 0) is `rId{SLIDE_RID + n}`.
pub(super) const SLIDE_RID: usize = 10;
const RID_NOTES_MASTER: &str = "rId6";

/// The layouts, in the order they are numbered: `slideLayout1.xml` is the
/// first.
pub(super) const LAYOUTS: [Layout; 5] =
    [Layout::Title, Layout::Section, Layout::Content, Layout::TwoColumns, Layout::Picture];

/// The 1-based number of the layout part `layout` is in.
pub(super) fn layout_number(layout: Layout) -> usize {
    LAYOUTS.iter().position(|l| *l == layout).map_or(3, |at| at + 1)
}

fn layout_type(layout: Layout) -> (&'static str, &'static str) {
    match layout {
        Layout::Title => ("title", "Title Slide"),
        Layout::Section => ("secHead", "Section Header"),
        Layout::Content => ("obj", "Title and Content"),
        Layout::TwoColumns => ("twoObj", "Two Content"),
        Layout::Picture => ("picTx", "Picture with Caption"),
    }
}

// ---- the package ------------------------------------------------------------

/// `[Content_Types].xml`: `slides` slides, of which those in `notes`
/// (1-based) have a notes page.
pub(super) fn content_types(slides: usize, notes: &[usize]) -> String {
    let mut out = format!(
        "{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>"
    );
    let mut over = |name: &str, kind: &str| {
        out.push_str(&format!("<Override PartName=\"{name}\" ContentType=\"{CT}.{kind}\"/>"));
    };
    over("/ppt/presentation.xml", "presentationml.presentation.main+xml");
    over("/ppt/slideMasters/slideMaster1.xml", "presentationml.slideMaster+xml");
    for n in 1..=LAYOUTS.len() {
        over(&format!("/ppt/slideLayouts/slideLayout{n}.xml"), "presentationml.slideLayout+xml");
    }
    for n in 1..=slides {
        over(&format!("/ppt/slides/slide{n}.xml"), "presentationml.slide+xml");
    }
    over("/ppt/theme/theme1.xml", "theme+xml");
    over("/ppt/presProps.xml", "presentationml.presProps+xml");
    over("/ppt/viewProps.xml", "presentationml.viewProps+xml");
    over("/ppt/tableStyles.xml", "presentationml.tableStyles+xml");
    if !notes.is_empty() {
        over("/ppt/notesMasters/notesMaster1.xml", "presentationml.notesMaster+xml");
        over("/ppt/theme/theme2.xml", "theme+xml");
    }
    for n in notes {
        over(&format!("/ppt/notesSlides/notesSlide{n}.xml"), "presentationml.notesSlide+xml");
    }
    out.push_str(
        "<Override PartName=\"/docProps/core.xml\" \
         ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         <Override PartName=\"/docProps/app.xml\" \
         ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\
         </Types>",
    );
    out
}

/// A relationships part holding `(id, type suffix, target)` entries, the
/// type being `{REL}/{suffix}`.
pub(super) fn rels_part(entries: &[(String, &str, String)]) -> String {
    let mut out = format!("{XML}<Relationships xmlns=\"{REL_NS}\">");
    for (id, kind, target) in entries {
        out.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{REL}/{kind}\" Target=\"{}\"/>",
            esc(target)
        ));
    }
    out.push_str("</Relationships>");
    out
}

/// `ppt/presentation.xml`.
pub(super) fn presentation(slides: usize, notes_master: bool) -> String {
    let mut out = format!(
        "{XML}<p:presentation {NS} saveSubsetFonts=\"1\">\
         <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>"
    );
    if notes_master {
        out.push_str(&format!(
            "<p:notesMasterIdLst><p:notesMasterId r:id=\"{RID_NOTES_MASTER}\"/></p:notesMasterIdLst>"
        ));
    }
    out.push_str("<p:sldIdLst>");
    for n in 0..slides {
        out.push_str(&format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + n, SLIDE_RID + n));
    }
    out.push_str(&format!(
        "</p:sldIdLst><p:sldSz cx=\"{SLIDE_W}\" cy=\"{SLIDE_H}\"/>\
         <p:notesSz cx=\"6858000\" cy=\"9144000\"/>\
         <p:defaultTextStyle><a:defPPr><a:defRPr lang=\"en-US\"/></a:defPPr>\
         <a:lvl1pPr marL=\"0\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" \
         latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1800\" kern=\"1200\">\
         <a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill>\
         <a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/>\
         </a:defRPr></a:lvl1pPr></p:defaultTextStyle></p:presentation>"
    ));
    out
}

/// `ppt/_rels/presentation.xml.rels`.
pub(super) fn presentation_rels(slides: usize, notes_master: bool) -> String {
    let mut entries: Vec<(String, &str, String)> = vec![
        ("rId1".into(), "slideMaster", "slideMasters/slideMaster1.xml".into()),
        ("rId2".into(), "theme", "theme/theme1.xml".into()),
        ("rId3".into(), "presProps", "presProps.xml".into()),
        ("rId4".into(), "viewProps", "viewProps.xml".into()),
        ("rId5".into(), "tableStyles", "tableStyles.xml".into()),
    ];
    if notes_master {
        entries.push((
            RID_NOTES_MASTER.into(),
            "notesMaster",
            "notesMasters/notesMaster1.xml".into(),
        ));
    }
    for n in 0..slides {
        entries.push((
            format!("rId{}", SLIDE_RID + n),
            "slide",
            format!("slides/slide{}.xml", n + 1),
        ));
    }
    rels_part(&entries)
}

pub(super) fn pres_props() -> String {
    format!("{XML}<p:presentationPr {NS}/>")
}

pub(super) fn view_props() -> String {
    format!(
        "{XML}<p:viewPr {NS}><p:normalViewPr><p:restoredLeft sz=\"15620\"/>\
         <p:restoredTop sz=\"94660\"/></p:normalViewPr>\
         <p:gridSpacing cx=\"72008\" cy=\"72008\"/></p:viewPr>"
    )
}

pub(super) fn table_styles() -> String {
    format!(
        "{XML}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\"/>"
    )
}

// ---- the theme --------------------------------------------------------------

/// The colours the look is made of: the page, the text, the muted text.
struct Palette {
    dk1: &'static str,
    lt1: &'static str,
    dk2: &'static str,
    lt2: &'static str,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette { dk1: "111827", lt1: "F3F4F6", dk2: "1F2937", lt2: "9CA3AF" }
    } else {
        Palette { dk1: "1F2937", lt1: "FFFFFF", dk2: "4B5563", lt2: "F3F4F6" }
    }
}

/// `ppt/theme/theme1.xml` (and `theme2.xml`, the notes' own): the Office
/// colour scheme with `accent1` the deck's accent, and Calibri.
pub(super) fn theme(dark: bool, accent: &str) -> String {
    let c = palette(dark);
    let line = |w: u32| {
        format!(
            "<a:ln w=\"{w}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><a:solidFill>\
             <a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/>\
             <a:miter lim=\"800000\"/></a:ln>"
        )
    };
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        "{XML}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         name=\"Jatayu\"><a:themeElements><a:clrScheme name=\"Jatayu\">\
         <a:dk1><a:srgbClr val=\"{}\"/></a:dk1><a:lt1><a:srgbClr val=\"{}\"/></a:lt1>\
         <a:dk2><a:srgbClr val=\"{}\"/></a:dk2><a:lt2><a:srgbClr val=\"{}\"/></a:lt2>\
         <a:accent1><a:srgbClr val=\"{accent}\"/></a:accent1>\
         <a:accent2><a:srgbClr val=\"7C3AED\"/></a:accent2>\
         <a:accent3><a:srgbClr val=\"059669\"/></a:accent3>\
         <a:accent4><a:srgbClr val=\"D97706\"/></a:accent4>\
         <a:accent5><a:srgbClr val=\"DC2626\"/></a:accent5>\
         <a:accent6><a:srgbClr val=\"0891B2\"/></a:accent6>\
         <a:hlink><a:srgbClr val=\"{accent}\"/></a:hlink>\
         <a:folHlink><a:srgbClr val=\"7C3AED\"/></a:folHlink></a:clrScheme>\
         <a:fontScheme name=\"Office\"><a:majorFont><a:latin typeface=\"Calibri Light\"/>\
         <a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont>\
         <a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>\
         </a:minorFont></a:fontScheme>\
         <a:fmtScheme name=\"Office\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst>\
         <a:lnStyleLst>{}{}{}</a:lnStyleLst>\
         <a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst>\
         <a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme>\
         </a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        c.dk1,
        c.lt1,
        c.dk2,
        c.lt2,
        line(6350),
        line(12700),
        line(19050),
    )
}

// ---- the master -------------------------------------------------------------

pub(super) const GROUP: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
     <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/>\
     <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";

/// What a placeholder in a master or a layout looks like: `ph` the
/// placeholder's own element, `body_pr` the attributes of its `a:bodyPr`,
/// `list_style` its `a:lstStyle`'s levels, `prompt` the words shown while it
/// is empty. Shapes with no words (`prompt` empty) have no text body.
fn placeholder(
    id: u32,
    name: &str,
    ph: &str,
    area: Area,
    body_pr: &str,
    list_style: &str,
    prompt: &str,
) -> String {
    let text = if prompt.is_empty() {
        String::new()
    } else {
        format!(
            "<p:txBody><a:bodyPr{body_pr}><a:normAutofit/></a:bodyPr><a:lstStyle>{list_style}</a:lstStyle>\
             <a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{}</a:t></a:r></a:p></p:txBody>",
            esc(prompt)
        )
    };
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/>\
         </p:cNvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\">\
         <a:avLst/></a:prstGeom></p:spPr>{text}</p:sp>",
        esc(name),
        area.xfrm()
    )
}

const CLR_MAP: &str = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" \
     accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" \
     accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";
const CLR_MAP_DARK: &str = "<p:clrMap bg1=\"dk1\" tx1=\"lt1\" bg2=\"dk2\" tx2=\"lt2\" accent1=\"accent1\" \
     accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" \
     accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";

fn level_style(n: usize, accent: &str) -> String {
    let size = match n {
        1 => 2000,
        2 => 1800,
        _ => 1600,
    };
    let margin = 342_900 + 457_200 * (n as i64 - 1);
    let glyph = if n % 2 == 1 { "\u{2022}" } else { "\u{2013}" };
    format!(
        "<a:lvl{n}pPr marL=\"{margin}\" indent=\"-342900\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" \
         eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:lnSpc><a:spcPct val=\"100000\"/>\
         </a:lnSpc><a:spcBef><a:spcPts val=\"600\"/></a:spcBef>\
         <a:buClr><a:srgbClr val=\"{accent}\"/></a:buClr><a:buFont typeface=\"Arial\"/>\
         <a:buChar char=\"{glyph}\"/><a:defRPr sz=\"{size}\" kern=\"1200\"><a:solidFill>\
         <a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/>\
         <a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl{n}pPr>"
    )
}

/// `ppt/slideMasters/slideMaster1.xml`: the page (white, or `111827` when
/// dark), the text (`1F2937` or `F3F4F6`), the title and body styles and
/// the layouts it lists.
pub(super) fn master(dark: bool, accent: &str) -> String {
    let c = palette(dark);
    let background = if dark { c.dk1 } else { c.lt1 };
    let footer = |id, name, ph, x, w, algn: &str| {
        format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr>\
             <a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"{ph}\" sz=\"quarter\" \
             idx=\"{}\"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"6356350\"/>\
             <a:ext cx=\"{w}\" cy=\"365125\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/>\
             </a:prstGeom></p:spPr><p:txBody><a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" \
             rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\" anchor=\"ctr\"/><a:lstStyle>\
             <a:lvl1pPr algn=\"{algn}\"><a:defRPr sz=\"1200\"><a:solidFill><a:schemeClr val=\"tx2\"/>\
             </a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle><a:p><a:endParaRPr lang=\"en-US\"/>\
             </a:p></p:txBody></p:sp>",
            match ph {
                "dt" => 2,
                "ftr" => 3,
                _ => 4,
            }
        )
    };
    let mut out = format!(
        "{XML}<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{background}\"/>\
         </a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GROUP}"
    );
    out.push_str(&placeholder(
        2,
        "Title Placeholder 1",
        "<p:ph type=\"title\"/>",
        TITLE_AREA,
        " vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\" anchor=\"b\"",
        "",
        "Click to edit Master title style",
    ));
    let body_prompt = "Click to edit Master text styles";
    out.push_str(&placeholder(
        3,
        "Text Placeholder 2",
        "<p:ph type=\"body\" idx=\"1\"/>",
        BODY_AREA,
        " vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"",
        "",
        body_prompt,
    ));
    out.push_str(&footer(4, "Date Placeholder 3", "dt", MARGIN, 2_743_200, "l"));
    out.push_str(&footer(5, "Footer Placeholder 4", "ftr", 4_038_600, 4_114_800, "ctr"));
    out.push_str(&footer(6, "Slide Number Placeholder 5", "sldNum", 8_610_600, 2_895_600, "r"));
    out.push_str("</p:spTree></p:cSld>");
    out.push_str(if dark { CLR_MAP_DARK } else { CLR_MAP });
    out.push_str("<p:sldLayoutIdLst>");
    for n in 1..=LAYOUTS.len() {
        out.push_str(&format!(
            "<p:sldLayoutId id=\"{}\" r:id=\"rId{n}\"/>",
            2_147_483_648u64 + n as u64
        ));
    }
    out.push_str("</p:sldLayoutIdLst><p:txStyles><p:titleStyle>");
    out.push_str(
        "<a:lvl1pPr algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" \
         hangingPunct=\"1\"><a:lnSpc><a:spcPct val=\"90000\"/></a:lnSpc><a:spcBef>\
         <a:spcPct val=\"0\"/></a:spcBef><a:buNone/><a:defRPr sz=\"3200\" b=\"1\" kern=\"1200\">\
         <a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mj-lt\"/>\
         <a:ea typeface=\"+mj-ea\"/><a:cs typeface=\"+mj-cs\"/></a:defRPr></a:lvl1pPr>",
    );
    out.push_str("</p:titleStyle><p:bodyStyle>");
    for n in 1..=5 {
        out.push_str(&level_style(n, accent));
    }
    out.push_str(
        "</p:bodyStyle><p:otherStyle><a:defPPr><a:defRPr lang=\"en-US\"/></a:defPPr>\
         <a:lvl1pPr marL=\"0\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" \
         latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1800\" kern=\"1200\"><a:solidFill>\
         <a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/>\
         <a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl1pPr>\
         </p:otherStyle></p:txStyles></p:sldMaster>",
    );
    out
}

/// `ppt/slideMasters/_rels/slideMaster1.xml.rels`.
pub(super) fn master_rels() -> String {
    let mut entries: Vec<(String, &str, String)> = (1..=LAYOUTS.len())
        .map(|n| (format!("rId{n}"), "slideLayout", format!("../slideLayouts/slideLayout{n}.xml")))
        .collect();
    entries.push((format!("rId{}", LAYOUTS.len() + 1), "theme", "../theme/theme1.xml".into()));
    rels_part(&entries)
}

// ---- the layouts ------------------------------------------------------------

const ANCHOR_BOTTOM: &str = " anchor=\"b\"";

fn size_style(size: u32, algn: &str, bold: bool) -> String {
    let b = if bold { " b=\"1\"" } else { "" };
    format!("<a:lvl1pPr algn=\"{algn}\"><a:defRPr sz=\"{size}\"{b}/></a:lvl1pPr>")
}

/// A subtitle or caption's style: no bullet, muted, `size`.
fn quiet_style(size: u32, algn: &str) -> String {
    format!(
        "<a:lvl1pPr marL=\"0\" indent=\"0\" algn=\"{algn}\"><a:buNone/><a:defRPr sz=\"{size}\">\
         <a:solidFill><a:schemeClr val=\"tx2\"/></a:solidFill></a:defRPr></a:lvl1pPr>"
    )
}

/// `ppt/slideLayouts/slideLayoutN.xml` for `layout`.
pub(super) fn layout(layout: Layout) -> String {
    let (kind, name) = layout_type(layout);
    let title = |ph: &str, area: Area, style: &str| {
        placeholder(
            2,
            "Title 1",
            ph,
            area,
            ANCHOR_BOTTOM,
            style,
            "Click to edit Master title style",
        )
    };
    let text = |id: u32, ph: &str, area: Area| {
        placeholder(
            id,
            &format!("Content Placeholder {}", id - 1),
            ph,
            area,
            "",
            "",
            "Click to edit Master text styles",
        )
    };
    let shapes = match layout {
        Layout::Title => format!(
            "{}{}",
            title("<p:ph type=\"ctrTitle\"/>", OPENING_TITLE, &size_style(4800, "ctr", true)),
            placeholder(
                3,
                "Subtitle 2",
                "<p:ph type=\"subTitle\" idx=\"1\"/>",
                OPENING_SUBTITLE,
                "",
                &quiet_style(2400, "ctr"),
                "Click to edit Master subtitle style",
            )
        ),
        Layout::Section => format!(
            "{}{}",
            title("<p:ph type=\"title\"/>", SECTION_TITLE, &size_style(4400, "l", true)),
            placeholder(
                3,
                "Text Placeholder 2",
                "<p:ph type=\"body\" idx=\"1\"/>",
                SECTION_SUBTITLE,
                "",
                &quiet_style(2400, "l"),
                "Click to edit Master text styles",
            )
        ),
        Layout::Content => format!(
            "{}{}",
            title("<p:ph type=\"title\"/>", TITLE_AREA, ""),
            text(3, "<p:ph idx=\"1\"/>", BODY_AREA)
        ),
        Layout::TwoColumns => format!(
            "{}{}{}",
            title("<p:ph type=\"title\"/>", TITLE_AREA, ""),
            text(3, "<p:ph sz=\"half\" idx=\"1\"/>", LEFT),
            text(4, "<p:ph sz=\"half\" idx=\"2\"/>", RIGHT)
        ),
        Layout::Picture => format!(
            "{}{}{}",
            title("<p:ph type=\"title\"/>", TITLE_AREA, ""),
            placeholder(
                3,
                "Picture Placeholder 2",
                "<p:ph type=\"pic\" idx=\"1\"/>",
                PICTURE_AREA,
                "",
                "",
                "Click icon to add picture",
            ),
            placeholder(
                4,
                "Text Placeholder 3",
                "<p:ph type=\"body\" sz=\"half\" idx=\"2\"/>",
                CAPTION_AREA,
                "",
                &quiet_style(1800, "ctr"),
                "Click to edit Master text styles",
            )
        ),
    };
    format!(
        "{XML}<p:sldLayout {NS} type=\"{kind}\" preserve=\"1\"><p:cSld name=\"{name}\"><p:spTree>\
         {GROUP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\
         </p:sldLayout>"
    )
}

/// `ppt/slideLayouts/_rels/slideLayoutN.xml.rels`: each layout belongs to
/// the one master.
pub(super) fn layout_rels() -> String {
    rels_part(&[("rId1".into(), "slideMaster", "../slideMasters/slideMaster1.xml".into())])
}

// ---- notes ------------------------------------------------------------------

/// `ppt/notesMasters/notesMaster1.xml`: the page speaker notes are printed
/// on, with the slide's picture above the notes.
pub(super) fn notes_master() -> String {
    format!(
        "{XML}<p:notesMaster {NS}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/>\
         </p:bgRef></p:bg><p:spTree>{GROUP}\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image Placeholder 1\"/><p:cNvSpPr>\
         <a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr>\
         <p:ph type=\"sldImg\" idx=\"2\"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm>\
         <a:off x=\"685800\" y=\"1143000\"/><a:ext cx=\"5486400\" cy=\"3086100\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln w=\"12700\">\
         <a:solidFill><a:prstClr val=\"black\"/></a:solidFill></a:ln></p:spPr></p:sp>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes Placeholder 2\"/><p:cNvSpPr>\
         <a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" sz=\"quarter\" idx=\"3\"/>\
         </p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"685800\" y=\"4400550\"/>\
         <a:ext cx=\"5486400\" cy=\"3600450\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/>\
         </a:prstGeom></p:spPr><p:txBody><a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" \
         rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"/><a:lstStyle/><a:p><a:pPr lvl=\"0\"/>\
         <a:r><a:rPr lang=\"en-US\"/><a:t>Click to edit Master text styles</a:t></a:r></a:p>\
         </p:txBody></p:sp></p:spTree></p:cSld>{CLR_MAP}\
         <p:notesStyle><a:lvl1pPr marL=\"0\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" \
         latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1200\" kern=\"1200\"><a:solidFill>\
         <a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/>\
         <a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl1pPr>\
         </p:notesStyle></p:notesMaster>"
    )
}

pub(super) fn notes_master_rels() -> String {
    rels_part(&[("rId1".into(), "theme", "../theme/theme2.xml".into())])
}

/// A notes page: the slide's picture and the notes `paragraphs` (already
/// drawn) in the body.
pub(super) fn notes_slide(paragraphs: &str) -> String {
    format!(
        "{XML}<p:notes {NS}><p:cSld><p:spTree>{GROUP}\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image Placeholder 1\"/><p:cNvSpPr>\
         <a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr>\
         <p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes Placeholder 2\"/><p:cNvSpPr>\
         <a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr>\
         </p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{paragraphs}</p:txBody></p:sp>\
         </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"
    )
}

/// The notes page of slide `slide` (1-based) belongs to the notes master
/// and to its slide.
pub(super) fn notes_slide_rels(slide: usize) -> String {
    rels_part(&[
        ("rId1".into(), "notesMaster", "../notesMasters/notesMaster1.xml".into()),
        ("rId2".into(), "slide", format!("../slides/slide{slide}.xml")),
    ])
}
