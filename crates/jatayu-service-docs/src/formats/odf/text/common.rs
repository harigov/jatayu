//! What the writer's `styles.xml` and `content.xml` have in common: the
//! namespaces, the named styles every text refers to, and the list styles.
//!
//! Every style a paragraph or a span names is either here (a named style, which
//! the person sees in the style list and can change for the whole document)
//! or an automatic style the writer made for one use (a page break before a
//! paragraph, a column's alignment). An automatic style's parent is always a
//! named one, which is what the format asks of it.

use jatayu_core::authoring::Paper;

/// The page's margin on every side, in centimetres.
pub(super) const MARGIN_CM: f64 = 2.0;

/// The deepest level the list styles describe; a list nested deeper is set
/// like the last.
const LIST_LEVELS: usize = 10;

/// The namespaces both `content.xml` and `styles.xml` declare.
pub(super) const NAMESPACES: &str = concat!(
    "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" ",
    "xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" ",
    "xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" ",
    "xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" ",
    "xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" ",
    "xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" ",
    "xmlns:xlink=\"http://www.w3.org/1999/xlink\" ",
    "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" ",
    "xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" ",
    "xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\""
);

/// A length in centimetres, as the format spells it.
pub(super) fn cm(value: f64) -> String {
    format!("{value:.3}cm")
}

/// The width and height of the part of the page text goes on, in centimetres.
/// The height leaves room for the footer.
pub(super) fn text_area(paper: Paper) -> (f64, f64) {
    let (width, height) = paper.size_mm();
    (width / 10.0 - 2.0 * MARGIN_CM, height / 10.0 - 2.0 * MARGIN_CM - 1.0)
}

/// `styles.xml`: the named styles, the page and its footer.
pub(super) fn styles_xml(paper: Paper) -> String {
    let (width, height) = paper.size_mm();
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-styles {NAMESPACES} office:version=\"1.3\">\
         <office:font-face-decls>\
         <style:font-face style:name=\"Calibri\" svg:font-family=\"Calibri\" \
         style:font-family-generic=\"swiss\" style:font-pitch=\"variable\"/>\
         <style:font-face style:name=\"Courier New\" svg:font-family=\"'Courier New'\" \
         style:font-family-generic=\"modern\" style:font-pitch=\"fixed\"/>\
         </office:font-face-decls><office:styles>\
         <style:default-style style:family=\"paragraph\">\
         <style:text-properties style:font-name=\"Calibri\" fo:font-size=\"11pt\"/>\
         </style:default-style>\
         <style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>\
         <style:style style:name=\"Heading\" style:family=\"paragraph\" \
         style:parent-style-name=\"Standard\" style:next-style-name=\"Text_20_body\" \
         style:class=\"text\">\
         <style:paragraph-properties fo:margin-top=\"0.4cm\" fo:margin-bottom=\"0.15cm\" \
         fo:keep-with-next=\"always\"/>\
         <style:text-properties fo:font-weight=\"bold\"/></style:style>"
    );
    for (level, size) in [(1, 20.0), (2, 16.0), (3, 13.5), (4, 12.0), (5, 11.0), (6, 11.0)] {
        let italic = if level == 6 { " fo:font-style=\"italic\"" } else { "" };
        out.push_str(&format!(
            "<style:style style:name=\"Heading_20_{level}\" style:display-name=\"Heading {level}\" \
             style:family=\"paragraph\" style:parent-style-name=\"Heading\" \
             style:next-style-name=\"Text_20_body\" style:default-outline-level=\"{level}\" \
             style:class=\"text\"><style:text-properties fo:font-size=\"{size}pt\"{italic}/>\
             </style:style>"
        ));
    }
    out.push_str(
        "<style:style style:name=\"Text_20_body\" style:display-name=\"Text body\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"text\">\
         <style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0.2cm\" \
         fo:line-height=\"115%\"/></style:style>\
         <style:style style:name=\"Picture_20_Centered\" style:display-name=\"Picture Centered\" \
         style:family=\"paragraph\" style:parent-style-name=\"Text_20_body\" style:class=\"text\">\
         <style:paragraph-properties fo:text-align=\"center\"/></style:style>\
         <style:style style:name=\"List_20_Contents\" style:display-name=\"List Contents\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"html\">\
         <style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0.1cm\" \
         fo:line-height=\"115%\"/></style:style>\
         <style:style style:name=\"Quotations\" style:family=\"paragraph\" \
         style:parent-style-name=\"Standard\" style:class=\"html\">\
         <style:paragraph-properties fo:margin-left=\"0.8cm\" fo:margin-right=\"0cm\" \
         fo:margin-top=\"0cm\" fo:margin-bottom=\"0.2cm\" fo:padding-left=\"0.3cm\" \
         fo:border-left=\"2pt solid #9ca3af\" fo:border-top=\"none\" fo:border-bottom=\"none\" \
         fo:border-right=\"none\"/>\
         <style:text-properties fo:font-style=\"italic\" fo:color=\"#4b5563\"/></style:style>\
         <style:style style:name=\"Preformatted_20_Text\" style:display-name=\"Preformatted Text\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"html\">\
         <style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" \
         fo:background-color=\"#f3f4f6\" fo:padding=\"0.05cm\" fo:border=\"none\"/>\
         <style:text-properties style:font-name=\"Courier New\" fo:font-size=\"9.5pt\"/>\
         </style:style>\
         <style:style style:name=\"Code_Last\" style:display-name=\"Code Last\" \
         style:family=\"paragraph\" style:parent-style-name=\"Preformatted_20_Text\" \
         style:class=\"html\">\
         <style:paragraph-properties fo:margin-bottom=\"0.25cm\"/></style:style>\
         <style:style style:name=\"Horizontal_20_Line\" style:display-name=\"Horizontal Line\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"html\">\
         <style:paragraph-properties fo:margin-top=\"0.1cm\" fo:margin-bottom=\"0.2cm\" \
         fo:border-bottom=\"0.5pt solid #9ca3af\" fo:border-top=\"none\" fo:border-left=\"none\" \
         fo:border-right=\"none\"/><style:text-properties fo:font-size=\"6pt\"/></style:style>\
         <style:style style:name=\"Table_20_Contents\" style:display-name=\"Table Contents\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"extra\">\
         <style:paragraph-properties fo:margin-top=\"0.05cm\" fo:margin-bottom=\"0.05cm\"/>\
         </style:style>\
         <style:style style:name=\"Table_20_Heading\" style:display-name=\"Table Heading\" \
         style:family=\"paragraph\" style:parent-style-name=\"Table_20_Contents\" \
         style:class=\"extra\"><style:text-properties fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"Footer\" style:family=\"paragraph\" \
         style:parent-style-name=\"Standard\" style:class=\"extra\">\
         <style:paragraph-properties fo:text-align=\"center\"/>\
         <style:text-properties fo:font-size=\"9pt\"/></style:style>\
         <style:style style:name=\"Source_20_Text\" style:display-name=\"Source Text\" \
         style:family=\"text\"><style:text-properties style:font-name=\"Courier New\" \
         fo:font-size=\"95%\" fo:background-color=\"#f3f4f6\"/></style:style>\
         <style:style style:name=\"Internet_20_link\" style:display-name=\"Internet link\" \
         style:family=\"text\"><style:text-properties fo:color=\"#0563c1\" \
         style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" \
         style:text-underline-color=\"font-color\"/></style:style>\
         <style:style style:name=\"Visited_Internet_Link\" \
         style:display-name=\"Visited Internet Link\" style:family=\"text\">\
         <style:text-properties fo:color=\"#954f72\" style:text-underline-style=\"solid\" \
         style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"/>\
         </style:style>\
         <style:style style:name=\"Graphics\" style:family=\"graphic\">\
         <style:graphic-properties text:anchor-type=\"paragraph\" svg:x=\"0cm\" svg:y=\"0cm\" \
         style:wrap=\"dynamic\" style:number-wrapped-paragraphs=\"no-limit\" \
         style:vertical-pos=\"top\" style:vertical-rel=\"paragraph\" \
         style:horizontal-pos=\"center\" style:horizontal-rel=\"paragraph\"/></style:style>\
         </office:styles>",
    );
    out.push_str(&format!(
        "<office:automatic-styles><style:page-layout style:name=\"pm1\">\
         <style:page-layout-properties fo:page-width=\"{}\" fo:page-height=\"{}\" \
         style:print-orientation=\"portrait\" fo:margin-top=\"{m}\" fo:margin-bottom=\"{m}\" \
         fo:margin-left=\"{m}\" fo:margin-right=\"{m}\" style:writing-mode=\"lr-tb\"/>\
         <style:footer-style><style:header-footer-properties fo:min-height=\"0.6cm\" \
         fo:margin-top=\"0.4cm\"/></style:footer-style></style:page-layout>\
         </office:automatic-styles><office:master-styles>\
         <style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\">\
         <style:footer><text:p text:style-name=\"Footer\">\
         <text:page-number text:select-page=\"current\">1</text:page-number></text:p>\
         </style:footer></style:master-page></office:master-styles></office:document-styles>",
        cm(width / 10.0),
        cm(height / 10.0),
        m = cm(MARGIN_CM),
    ));
    out
}

/// The two list styles, for bullets (`LB`) and numbers (`LN`), each with
/// every level: bullets •, ◦, ▪ in turn and numbers 1., a., i. in turn.
pub(super) fn list_styles() -> String {
    let mut out = String::new();
    for (name, numbered) in [("LB", false), ("LN", true)] {
        out.push_str(&format!("<text:list-style style:name=\"{name}\">"));
        for level in 1..=LIST_LEVELS {
            let at = cm(0.9 * level as f64);
            let place = format!(
                "<style:list-level-properties \
                 text:list-level-position-and-space-mode=\"label-alignment\">\
                 <style:list-level-label-alignment text:label-followed-by=\"listtab\" \
                 text:list-tab-stop-position=\"{at}\" fo:text-indent=\"-0.600cm\" \
                 fo:margin-left=\"{at}\"/></style:list-level-properties>"
            );
            if numbered {
                let format = ["1", "a", "i"][(level - 1) % 3];
                out.push_str(&format!(
                    "<text:list-level-style-number text:level=\"{level}\" \
                     style:num-suffix=\".\" style:num-format=\"{format}\">{place}\
                     </text:list-level-style-number>"
                ));
            } else {
                let bullet = ["\u{2022}", "\u{25E6}", "\u{25AA}"][(level - 1) % 3];
                out.push_str(&format!(
                    "<text:list-level-style-bullet text:level=\"{level}\" \
                     text:bullet-char=\"{bullet}\">{place}</text:list-level-style-bullet>"
                ));
            }
        }
        out.push_str("</text:list-style>");
    }
    out
}
