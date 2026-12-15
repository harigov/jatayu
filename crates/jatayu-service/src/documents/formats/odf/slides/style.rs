//! The parts of an OpenDocument presentation that say how it looks, and
//! nothing about what it says: `styles.xml` (the page, the master page with
//! the deck's background, the paragraph, list, table and presentation styles,
//! and one presentation page layout per [`Layout`]) and the namespaces and
//! font list `content.xml` shares with it.
//!
//! Every colour comes from the deck's [`Theme`]: white and near-black text,
//! or the reverse when dark, and the one accent for the bar under a title,
//! bullets, links and table headings.

use jatayu_core::authoring::{Layout, Theme};

use super::{Rect, areas, layout_name};

/// The namespaces both `content.xml` and `styles.xml` declare.
pub(super) const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
    xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
    xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
    xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
    xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
    xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
    xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
    xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
    xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
    xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" \
    xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
    xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\" \
    xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"";

/// The fonts the styles name, declared as a program expects.
pub(super) const FONTS: &str = "<office:font-face-decls>\
    <style:font-face style:name=\"Calibri\" svg:font-family=\"Calibri\" \
    style:font-family-generic=\"swiss\"/>\
    <style:font-face style:name=\"Calibri Light\" svg:font-family=\"'Calibri Light'\" \
    style:font-family-generic=\"swiss\"/>\
    <style:font-face style:name=\"Consolas\" svg:font-family=\"Consolas\" \
    style:font-family-generic=\"modern\"/>\
    </office:font-face-decls>";

/// The colours of a deck.
pub(super) struct Palette {
    pub background: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub rule: &'static str,
    /// The fill of a table's body cells.
    pub cell: &'static str,
    pub accent: String,
}

impl Palette {
    pub fn of(theme: &Theme) -> Self {
        let accent = if valid_hex(&theme.accent) {
            theme.accent.to_ascii_uppercase()
        } else {
            jatayu_core::authoring::DEFAULT_ACCENT.to_string()
        };
        if theme.dark {
            Self {
                background: "111827",
                text: "F3F4F6",
                muted: "9CA3AF",
                rule: "374151",
                cell: "1F2937",
                accent,
            }
        } else {
            Self {
                background: "FFFFFF",
                text: "1F2937",
                muted: "6B7280",
                rule: "D1D5DB",
                cell: "FFFFFF",
                accent,
            }
        }
    }
}

pub(super) fn valid_hex(text: &str) -> bool {
    text.len() == 6 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A paragraph style: size in points, weight, colour, alignment and font.
struct Para<'a> {
    name: &'a str,
    size: f64,
    bold: bool,
    italic: bool,
    color: &'a str,
    align: Option<&'a str>,
    font: &'a str,
    /// Extra paragraph properties (margins, borders).
    extra: &'a str,
}

fn paragraph(p: Para<'_>) -> String {
    let align = p.align.map(|a| format!(" fo:text-align=\"{a}\"")).unwrap_or_default();
    let weight = if p.bold { " fo:font-weight=\"bold\"" } else { "" };
    let slant = if p.italic { " fo:font-style=\"italic\"" } else { "" };
    format!(
        "<style:style style:name=\"{}\" style:family=\"paragraph\">\
         <style:paragraph-properties{align} {}/>\
         <style:text-properties fo:font-size=\"{}pt\" fo:color=\"#{}\" \
         fo:font-family=\"{}\"{weight}{slant}/></style:style>",
        p.name, p.extra, p.size, p.color, p.font
    )
}

/// `styles.xml` for a deck of `theme`.
pub(super) fn styles(theme: &Theme) -> String {
    let c = Palette::of(theme);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {NS} \
         office:version=\"1.3\">{FONTS}<office:styles>"
    );

    // The accent, kept where a loader can find it.
    out.push_str(&format!(
        "<style:style style:name=\"JAccent\" style:family=\"text\">\
         <style:text-properties fo:color=\"#{}\"/></style:style>\
         ",
        c.accent
    ));

    // Shapes without a frame of their own, and the bar under a title.
    out.push_str(
        "<style:style style:name=\"JPlain\" style:family=\"graphic\">\
         <style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" \
         draw:auto-grow-height=\"false\" draw:auto-grow-width=\"false\" \
         fo:padding-top=\"0cm\" fo:padding-bottom=\"0cm\" fo:padding-left=\"0cm\" \
         fo:padding-right=\"0cm\"/></style:style>",
    );
    out.push_str(&format!(
        "<style:style style:name=\"JBar\" style:family=\"graphic\">\
         <style:graphic-properties draw:stroke=\"none\" draw:fill=\"solid\" \
         draw:fill-color=\"#{}\"/></style:style>",
        c.accent
    ));

    // What a placeholder is: no line, no fill, text where its class puts it.
    for (name, vertical, shrink) in [
        ("JP-title", "middle", false),
        ("JP-subtitle", "top", false),
        ("JP-outline", "top", true),
        ("JP-notes", "top", false),
    ] {
        let shrink = if shrink { " style:shrink-to-fit=\"true\"" } else { "" };
        out.push_str(&format!(
            "<style:style style:name=\"{name}\" style:family=\"presentation\">\
             <style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" \
             draw:textarea-vertical-align=\"{vertical}\" draw:textarea-horizontal-align=\"left\" \
             draw:auto-grow-height=\"false\" draw:auto-grow-width=\"false\"{shrink} \
             fo:padding-top=\"0.1cm\" fo:padding-bottom=\"0.1cm\" fo:padding-left=\"0.1cm\" \
             fo:padding-right=\"0.1cm\"/></style:style>"
        ));
    }

    // One page layout a slide layout: where its placeholders sit.
    for layout in Layout::ALL {
        let a = areas(layout, false);
        out.push_str(&format!(
            "<style:presentation-page-layout style:name=\"{}\">",
            layout_name(layout)
        ));
        out.push_str(&placeholder("title", a.title));
        if let Some(r) = a.subtitle {
            out.push_str(&placeholder("subtitle", r));
        }
        for r in [a.body, a.right].into_iter().flatten() {
            out.push_str(&placeholder("outline", r));
        }
        if let Some(r) = a.picture {
            out.push_str(&placeholder("graphic", r));
        }
        out.push_str("</style:presentation-page-layout>");
    }
    out.push_str("</office:styles>");

    // The page (28 cm by 15.75 cm, 16:9), the notes page, the background.
    out.push_str(&format!(
        "<office:automatic-styles>\
         <style:page-layout style:name=\"PM1\"><style:page-layout-properties \
         fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" fo:margin-left=\"0cm\" \
         fo:margin-right=\"0cm\" fo:page-width=\"28cm\" fo:page-height=\"15.75cm\" \
         style:print-orientation=\"landscape\"/></style:page-layout>\
         <style:page-layout style:name=\"PM2\"><style:page-layout-properties \
         fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" fo:margin-left=\"0cm\" \
         fo:margin-right=\"0cm\" fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" \
         style:print-orientation=\"portrait\"/></style:page-layout>\
         <style:style style:name=\"Mdp1\" style:family=\"drawing-page\">\
         <style:drawing-page-properties draw:fill=\"solid\" draw:fill-color=\"#{}\"/>\
         </style:style></office:automatic-styles>",
        c.background
    ));

    // The master page: its title and outline as an empty deck would show
    // them, and the notes page every slide's notes sit on.
    let content = areas(Layout::Content, false);
    let body = content.body.unwrap_or(content.title);
    out.push_str(&format!(
        "<office:master-styles><style:master-page style:name=\"Default\" \
         style:page-layout-name=\"PM1\" draw:style-name=\"Mdp1\">\
         <draw:frame presentation:style-name=\"JP-title\" {} presentation:class=\"title\" \
         presentation:placeholder=\"true\"><draw:text-box>\
         <text:p text:style-name=\"JTitle\">Click to edit the title</text:p></draw:text-box>\
         </draw:frame>\
         <draw:frame presentation:style-name=\"JP-outline\" {} presentation:class=\"outline\" \
         presentation:placeholder=\"true\"><draw:text-box>\
         <text:p text:style-name=\"JBody\">Click to edit the text</text:p></draw:text-box>\
         </draw:frame>\
         <presentation:notes style:page-layout-name=\"PM2\">\
         <draw:page-thumbnail presentation:class=\"page\" {}/>\
         <draw:frame presentation:style-name=\"JP-notes\" {} presentation:class=\"notes\" \
         presentation:placeholder=\"true\"><draw:text-box/></draw:frame>\
         </presentation:notes></style:master-page></office:master-styles>\
         </office:document-styles>",
        content.title.attrs(),
        body.attrs(),
        NOTES_PAGE.attrs(),
        NOTES_TEXT.attrs(),
    ));
    out
}

/// Where a slide's thumbnail and its notes sit on the notes page.
pub(super) const NOTES_PAGE: Rect = Rect { x: 2.1, y: 2.0, w: 16.8, h: 9.45 };
pub(super) const NOTES_TEXT: Rect = Rect { x: 2.1, y: 12.5, w: 16.8, h: 14.0 };

fn placeholder(object: &str, r: Rect) -> String {
    format!("<presentation:placeholder presentation:object=\"{object}\" {}/>", r.attrs())
}

/// The styles that go among `content.xml`'s automatic styles: the paragraph
/// styles, a link's, the table cells' and the lists'. Impress takes these
/// from the file's own content and ignores them in `styles.xml` (it drew a
/// numbered list with bullets, a table in its default blue, and every title
/// centred), so they are written the way it writes its own.
pub(super) fn list_styles(theme: &Theme) -> String {
    let c = Palette::of(theme);
    let mut out = String::new();
    out.push_str(&format!(
        "<style:style style:name=\"JLink\" style:family=\"text\">\
         <style:text-properties fo:color=\"#{}\" style:text-underline-style=\"solid\" \
         style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"/>\
         </style:style>",
        c.accent
    ));
    let light = "Calibri Light";
    let normal = "Calibri";
    let none = "fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\"";
    let body = "fo:margin-top=\"0cm\" fo:margin-bottom=\"0.25cm\"";
    for p in [
        Para {
            name: "JTitle",
            size: 32.0,
            bold: true,
            italic: false,
            color: c.text,
            align: Some("start"),
            font: light,
            extra: none,
        },
        Para {
            name: "JTitleCentre",
            size: 44.0,
            bold: true,
            italic: false,
            color: c.text,
            align: Some("center"),
            font: light,
            extra: none,
        },
        Para {
            name: "JSectionTitle",
            size: 40.0,
            bold: true,
            italic: false,
            color: c.text,
            align: Some("start"),
            font: light,
            extra: none,
        },
        Para {
            name: "JSubtitle",
            size: 24.0,
            bold: false,
            italic: false,
            color: c.muted,
            align: Some("start"),
            font: normal,
            extra: none,
        },
        Para {
            name: "JSubtitleCentre",
            size: 24.0,
            bold: false,
            italic: false,
            color: c.muted,
            align: Some("center"),
            font: normal,
            extra: none,
        },
        Para {
            name: "JBody",
            size: 20.0,
            bold: false,
            italic: false,
            color: c.text,
            align: None,
            font: normal,
            extra: body,
        },
        Para {
            name: "JHeading",
            size: 24.0,
            bold: true,
            italic: false,
            color: c.text,
            align: None,
            font: normal,
            extra: body,
        },
        Para {
            name: "JCaption",
            size: 16.0,
            bold: false,
            italic: false,
            color: c.muted,
            align: Some("center"),
            font: normal,
            extra: none,
        },
        Para {
            name: "JNotes",
            size: 12.0,
            bold: false,
            italic: false,
            color: c.text,
            align: None,
            font: normal,
            extra: none,
        },
        Para {
            name: "JCodeBlock",
            size: 16.0,
            bold: false,
            italic: false,
            color: c.text,
            align: None,
            font: "Consolas",
            extra: body,
        },
        Para {
            name: "JQuote",
            size: 20.0,
            bold: false,
            italic: true,
            color: c.muted,
            align: None,
            font: normal,
            extra: "fo:margin-top=\"0cm\" fo:margin-bottom=\"0.25cm\" fo:margin-left=\"0.8cm\"",
        },
    ] {
        out.push_str(&paragraph(p));
    }
    // A rule is an empty paragraph with a line under it.
    out.push_str(&format!(
        "<style:style style:name=\"JRule\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:border-bottom=\"0.75pt solid #{}\" \
         fo:margin-top=\"0cm\" fo:margin-bottom=\"0.25cm\"/>\
         <style:text-properties fo:font-size=\"6pt\"/></style:style>",
        c.rule
    ));

    // Table cells: a paragraph style per alignment, plain and heading, and a
    // box for each kind.
    for (head, color, bold) in [("", c.text, false), ("Head", "FFFFFF", true)] {
        for (suffix, align) in
            [("", None), ("L", Some("start")), ("C", Some("center")), ("R", Some("end"))]
        {
            out.push_str(&paragraph(Para {
                name: &format!("JCell{head}{suffix}"),
                size: 14.0,
                bold,
                italic: false,
                color,
                align,
                font: "Calibri",
                extra: none,
            }));
        }
    }
    out.push_str(&format!(
        "<style:style style:name=\"JCellBox\" style:family=\"table-cell\">\
         <loext:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#{}\" \
         draw:textarea-vertical-align=\"middle\"/>\
         <style:table-cell-properties fo:padding=\"0.15cm\" fo:border=\"0.5pt solid #{}\" \
         fo:background-color=\"#{}\"/></style:style>\
         <style:style style:name=\"JCellHeadBox\" style:family=\"table-cell\">\
         <loext:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#{}\" \
         draw:textarea-vertical-align=\"middle\"/>\
         <style:table-cell-properties fo:padding=\"0.15cm\" fo:border=\"0.5pt solid #{}\" \
         fo:background-color=\"#{}\"/></style:style>",
        c.cell, c.rule, c.cell, c.accent, c.rule, c.accent
    ));
    for (name, numbered) in [("JBullets", false), ("JNumbers", true)] {
        out.push_str(&format!("<text:list-style style:name=\"{name}\">"));
        for level in 1..=10u32 {
            let before = 0.9 * f64::from(level - 1);
            let size = if numbered { 100 } else { 140 };
            let place = format!(
                "<style:list-level-properties text:space-before=\"{before:.2}cm\" \
                 text:min-label-width=\"0.9cm\"/>\
                <style:text-properties fo:font-family=\"Arial\" fo:color=\"#{}\" \
                 fo:font-size=\"{size}%\"/>",
                c.accent
            );
            if numbered {
                out.push_str(&format!(
                    "<text:list-level-style-number text:level=\"{level}\" \
                     style:num-suffix=\".\" style:num-format=\"1\">{place}\
                     </text:list-level-style-number>"
                ));
            } else {
                let mark = if level % 2 == 1 { "\u{2022}" } else { "\u{2013}" };
                out.push_str(&format!(
                    "<text:list-level-style-bullet text:level=\"{level}\" \
                     text:bullet-char=\"{mark}\" text:bullet-relative-size=\"{size}%\">{place}</text:list-level-style-bullet>"
                ));
            }
        }
        out.push_str("</text:list-style>");
    }

    out
}
