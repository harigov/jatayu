//! A deck as the page the browser prints into a PDF of slides: one 16:9 page
//! a slide, laid out as the PowerPoint writer lays its slides out.
//!
//! Each slide is a box of the page's own size (`@page` is 13.333 by 7.5
//! inches with no margin) that breaks to a new page after it, so the printed
//! PDF has exactly one page a slide whatever the browser thinks of the text
//! inside. A browser cannot shrink text to fit a box the way PowerPoint's
//! autofit does, so the type size steps down with how much a slide says, and
//! anything that still overflows is cut at the slide's edge rather than
//! spilling onto a page of its own.
//!
//! The page is made safe by being made from nothing but escaped text and
//! `data:` pictures: no script, no link to a style sheet, no picture from the
//! web. A picture whose key is not in the map is left out, as every writer
//! leaves it. Speaker notes are not printed.

use std::fmt::Write as _;

use base64::Engine;
use jatayu_core::authoring::{DEFAULT_ACCENT, Deck, Layout, Picture, Pictures, Slide};

use crate::documents::formats::markdown::{self, Block, Inline, Item, List, Table};
use crate::documents::formats::package::esc;

/// The page for `deck`: a whole HTML document.
pub(super) fn page(deck: &Deck, pictures: &Pictures) -> String {
    let accent = accent_of(&deck.theme.accent);
    let (background, text) =
        if deck.theme.dark { ("111827", "F3F4F6") } else { ("FFFFFF", "1F2937") };
    let mut out = String::new();
    out.push_str("<!doctype html><html><head><meta charset=\"utf-8\">");
    out.push_str("<meta name=\"generator\" content=\"Jatayu\">");
    out.push_str(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         style-src 'unsafe-inline'; img-src data:; font-src data:\">",
    );
    if !deck.title.trim().is_empty() {
        let _ = write!(out, "<title>{}</title>", esc(deck.title.trim()));
    }
    out.push_str("<style>");
    out.push_str(&style(&accent, background, text));
    out.push_str("</style></head><body>");
    for slide in &deck.slides {
        slide_html(&mut out, slide, pictures);
    }
    out.push_str("</body></html>");
    out
}

/// Six hex digits, upper case, or the default accent: what comes out of a
/// loaded file is not trusted to be a colour before it is put in a style.
fn accent_of(given: &str) -> String {
    let given = given.trim().trim_start_matches('#');
    if given.len() == 6 && given.bytes().all(|b| b.is_ascii_hexdigit()) {
        given.to_ascii_uppercase()
    } else {
        DEFAULT_ACCENT.to_string()
    }
}

fn style(accent: &str, background: &str, text: &str) -> String {
    format!(
        "@page {{ size: 13.333in 7.5in; margin: 0 }}\n\
         * {{ box-sizing: border-box }}\n\
         html, body {{ margin: 0; padding: 0; background: #{background} }}\n\
         body {{ color: #{text}; font-family: Calibri, Carlito, 'Segoe UI', 'Helvetica Neue', \
         Arial, sans-serif; -webkit-print-color-adjust: exact; print-color-adjust: exact }}\n\
         .slide {{ width: 13.333in; height: 7.5in; overflow: hidden; position: relative; \
         padding: 0.65in 0.9in; background: #{background}; break-after: page; \
         break-inside: avoid; display: flex; flex-direction: column }}\n\
         .slide:last-child {{ break-after: auto }}\n\
         .slide h1 {{ margin: 0; font-size: 32pt; line-height: 1.15; font-weight: 600; \
         font-family: 'Calibri Light', Carlito, Calibri, 'Segoe UI', Arial, sans-serif }}\n\
         .bar {{ width: 0.9in; height: 0.06in; background: #{accent}; margin: 0.16in 0 0.3in }}\n\
         .sub {{ margin: 0; font-size: 20pt; opacity: 0.7 }}\n\
         .slide-title, .slide-section {{ justify-content: center }}\n\
         .slide-title {{ align-items: center; text-align: center }}\n\
         .slide-title h1 {{ font-size: 48pt }}\n\
         .slide-title .bar {{ margin: 0.25in auto }}\n\
         .slide-title .sub {{ font-size: 24pt }}\n\
         .slide-section h1 {{ font-size: 40pt }}\n\
         .body {{ flex: 1; min-height: 0; overflow: hidden; font-size: 20pt; line-height: 1.3 }}\n\
         .body.small {{ font-size: 16pt }}\n\
         .body.tiny {{ font-size: 13pt }}\n\
         .body > :first-child {{ margin-top: 0 }}\n\
         .body p {{ margin: 0 0 0.5em }}\n\
         .body ul, .body ol {{ margin: 0 0 0.5em; padding-left: 1.3em }}\n\
         .body li {{ margin: 0.2em 0 }}\n\
         .body li::marker {{ color: #{accent} }}\n\
         .body a {{ color: #{accent} }}\n\
         .body code, .body pre {{ font-family: Consolas, 'DejaVu Sans Mono', monospace; \
         font-size: 0.85em }}\n\
         .body pre {{ margin: 0 0 0.5em; white-space: pre-wrap }}\n\
         .body blockquote {{ margin: 0 0 0.5em; padding-left: 0.4em; \
         border-left: 0.05in solid #{accent} }}\n\
         .body table {{ border-collapse: collapse; margin: 0 0 0.5em }}\n\
         .body th, .body td {{ border: 1px solid #{accent}; padding: 0.06in 0.12in; \
         text-align: left }}\n\
         .body th {{ background: #{accent}; color: #FFFFFF }}\n\
         .body hr {{ border: 0; border-top: 1px solid #{accent}; margin: 0.4em 0 }}\n\
         .body h2, .body h3, .body h4, .body h5, .body h6 {{ margin: 0 0 0.4em; font-size: 1.1em }}\n\
         .body img {{ max-width: 100%; max-height: 3in }}\n\
         .cols {{ flex: 1; min-height: 0; display: grid; grid-template-columns: 1fr 1fr; \
         gap: 0.5in }}\n\
         .cols > * {{ min-width: 0 }}\n\
         .pic {{ min-height: 0; min-width: 0; position: relative }}\n\
         .pic img {{ position: absolute; inset: 0; width: 100%; height: 100%; \
         object-fit: contain; object-position: center }}\n\
         .slide-picture .pic {{ flex: 1 }}\n\
         .slide-picture .body {{ flex: none; margin-top: 0.15in; font-size: 14pt; \
         text-align: center; opacity: 0.8 }}\n"
    )
}

fn slide_html(out: &mut String, slide: &Slide, pictures: &Pictures) {
    let class = match slide.layout {
        Layout::Title => "title",
        Layout::Section => "section",
        Layout::Content => "content",
        Layout::TwoColumns => "two-columns",
        Layout::Picture => "picture",
    };
    let _ = write!(out, "<section class=\"slide slide-{class}\">");
    let title = slide.title.trim();
    let subtitle = slide.subtitle.trim();
    match slide.layout {
        Layout::Title | Layout::Section => {
            let _ = write!(out, "<h1>{}</h1><div class=\"bar\"></div>", esc(title));
            if !subtitle.is_empty() {
                let _ = write!(out, "<p class=\"sub\">{}</p>", esc(subtitle));
            }
        }
        Layout::Content => {
            heading(out, title);
            let picture = slide.picture.as_deref().and_then(|key| pictures.get(key));
            match picture {
                Some(picture) => {
                    out.push_str("<div class=\"cols\">");
                    body(out, &slide.body, pictures);
                    let _ = write!(out, "<div class=\"pic\">{}</div></div>", img(picture, ""));
                }
                None => body(out, &slide.body, pictures),
            }
        }
        Layout::TwoColumns => {
            heading(out, title);
            out.push_str("<div class=\"cols\">");
            body(out, &slide.body, pictures);
            body(out, &slide.right, pictures);
            out.push_str("</div>");
        }
        Layout::Picture => {
            heading(out, title);
            let picture = slide.picture.as_deref().and_then(|key| pictures.get(key));
            match picture {
                Some(picture) => {
                    let _ = write!(out, "<div class=\"pic\">{}</div>", img(picture, ""));
                }
                None => out.push_str("<div class=\"pic\"></div>"),
            }
            if !slide.body.trim().is_empty() {
                body(out, &slide.body, pictures);
            }
        }
    }
    out.push_str("</section>");
}

fn heading(out: &mut String, title: &str) {
    let _ = write!(out, "<h1>{}</h1><div class=\"bar\"></div>", esc(title));
}

/// A body's Markdown as a box of lists and paragraphs, in a type size that
/// steps down as the text grows.
fn body(out: &mut String, markdown: &str, pictures: &Pictures) {
    let blocks = markdown::parse(markdown);
    let size = match markdown.chars().count() {
        0..=450 => "",
        451..=800 => " small",
        _ => " tiny",
    };
    let _ = write!(out, "<div class=\"body{size}\">");
    blocks_html(out, &blocks, pictures, 0);
    out.push_str("</div>");
}

/// The deepest a nest of lists or quotes is followed: a slide that deep is
/// not readable, and a file made to be slow to draw is not drawn.
const MAX_DEPTH: usize = 12;

fn blocks_html(out: &mut String, blocks: &[Block], pictures: &Pictures, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for block in blocks {
        match block {
            Block::Heading { text, .. } => {
                out.push_str("<h2>");
                inlines_html(out, text, pictures);
                out.push_str("</h2>");
            }
            Block::Paragraph(text) => {
                out.push_str("<p>");
                inlines_html(out, text, pictures);
                out.push_str("</p>");
            }
            Block::List(list) => list_html(out, list, pictures, depth),
            Block::Table(table) => table_html(out, table, pictures),
            Block::Code { text, .. } => {
                let _ = write!(out, "<pre>{}</pre>", esc(text));
            }
            Block::Quote(inner) => {
                out.push_str("<blockquote>");
                blocks_html(out, inner, pictures, depth + 1);
                out.push_str("</blockquote>");
            }
            Block::Rule => out.push_str("<hr>"),
            Block::PageBreak => {}
        }
    }
}

fn list_html(out: &mut String, list: &List, pictures: &Pictures, depth: usize) {
    match list.start {
        Some(1) => out.push_str("<ol>"),
        Some(n) => {
            let _ = write!(out, "<ol start=\"{n}\">");
        }
        None => out.push_str("<ul>"),
    }
    for item in &list.items {
        item_html(out, item, pictures, depth);
    }
    out.push_str(if list.start.is_some() { "</ol>" } else { "</ul>" });
}

fn item_html(out: &mut String, item: &Item, pictures: &Pictures, depth: usize) {
    out.push_str("<li>");
    if let Some(done) = item.task {
        out.push_str(if done { "\u{2611} " } else { "\u{2610} " });
    }
    for block in &item.blocks {
        match block {
            // A paragraph in an item is the item's own words, not a box.
            Block::Paragraph(text) => inlines_html(out, text, pictures),
            other => blocks_html(out, std::slice::from_ref(other), pictures, depth + 1),
        }
    }
    out.push_str("</li>");
}

fn table_html(out: &mut String, table: &Table, pictures: &Pictures) {
    out.push_str("<table><thead><tr>");
    for cell in &table.head {
        out.push_str("<th>");
        inlines_html(out, cell, pictures);
        out.push_str("</th>");
    }
    out.push_str("</tr></thead><tbody>");
    for row in &table.rows {
        out.push_str("<tr>");
        for cell in row {
            out.push_str("<td>");
            inlines_html(out, cell, pictures);
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
}

fn inlines_html(out: &mut String, inlines: &[Inline], pictures: &Pictures) {
    for inline in inlines {
        match inline {
            Inline::Text { text, style } => {
                let mut open = Vec::new();
                for (on, tag) in [
                    (style.bold, "strong"),
                    (style.italic, "em"),
                    (style.strike, "s"),
                    (style.code, "code"),
                ] {
                    if on {
                        let _ = write!(out, "<{tag}>");
                        open.push(tag);
                    }
                }
                out.push_str(&esc(text));
                for tag in open.into_iter().rev() {
                    let _ = write!(out, "</{tag}>");
                }
            }
            Inline::Link { href, text } => {
                // Only links that mean something on paper or in a viewer.
                if is_web_link(href) {
                    let _ = write!(out, "<a href=\"{}\">", esc(href));
                    inlines_html(out, text, pictures);
                    out.push_str("</a>");
                } else {
                    inlines_html(out, text, pictures);
                }
            }
            Inline::Picture { key, alt } => {
                if let Some(picture) = pictures.get(key) {
                    out.push_str(&img(picture, alt));
                }
            }
            Inline::Break => out.push_str("<br>"),
        }
    }
}

fn is_web_link(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    ["http:", "https:", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
}

/// A picture as an `<img>` holding its own bytes.
fn img(picture: &Picture, alt: &str) -> String {
    let mime = if picture.mime == "image/png" { "image/png" } else { "image/jpeg" };
    let data = base64::engine::general_purpose::STANDARD.encode(&picture.bytes);
    format!("<img alt=\"{}\" src=\"data:{mime};base64,{data}\">", esc(alt))
}

#[cfg(test)]
mod tests {
    use jatayu_core::authoring::Theme;

    use super::*;

    fn slide(layout: Layout, title: &str) -> Slide {
        Slide { layout, title: title.into(), ..Slide::default() }
    }

    fn dot() -> Picture {
        Picture { mime: "image/png".into(), bytes: vec![1, 2, 3, 4], width: 1, height: 1 }
    }

    fn deck(slides: Vec<Slide>) -> Deck {
        Deck { title: "Q4 <review>".into(), theme: Theme::default(), slides }
    }

    #[test]
    fn every_slide_is_a_page_box_of_its_layout() {
        let html = page(
            &deck(vec![
                slide(Layout::Title, "Opening"),
                slide(Layout::Section, "Part one"),
                slide(Layout::Content, "Facts"),
                slide(Layout::TwoColumns, "Versus"),
                slide(Layout::Picture, "Look"),
            ]),
            &Pictures::new(),
        );
        assert_eq!(html.matches("<section class=\"slide ").count(), 5);
        for layout in ["title", "section", "content", "two-columns", "picture"] {
            assert_eq!(html.matches(&format!("slide slide-{layout}\"")).count(), 1, "{layout}");
        }
        assert!(html.contains("@page { size: 13.333in 7.5in; margin: 0 }"));
        assert!(html.contains("break-after: page"));
        assert!(html.contains("<title>Q4 &lt;review&gt;</title>"));
        assert!(html.contains("<h1>Opening</h1>"));
    }

    #[test]
    fn the_theme_sets_the_background_text_and_accent() {
        let mut dark = deck(vec![slide(Layout::Content, "x")]);
        dark.theme = Theme { dark: true, accent: "e11d48".into() };
        let html = page(&dark, &Pictures::new());
        assert!(html.contains("background: #111827"));
        assert!(html.contains("color: #F3F4F6"));
        assert!(html.contains("#E11D48"));

        let light = page(&deck(vec![slide(Layout::Content, "x")]), &Pictures::new());
        assert!(light.contains("background: #FFFFFF"));
        assert!(light.contains(&format!("#{DEFAULT_ACCENT}")));

        // Not a colour: never put in a style.
        let mut odd = deck(vec![]);
        odd.theme.accent = "red; } body { display:none".into();
        let html = page(&odd, &Pictures::new());
        assert!(!html.contains("display:none"));
        assert!(html.contains(&format!("#{DEFAULT_ACCENT}")));
    }

    #[test]
    fn every_piece_of_text_is_escaped() {
        let mut s = slide(Layout::Title, "<script>alert(1)</script>");
        s.subtitle = "a & b \"c\"".into();
        let html = page(&deck(vec![s]), &Pictures::new());
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("a &amp; b &quot;c&quot;"));
    }

    #[test]
    fn pictures_are_data_uris_and_a_missing_one_is_left_out() {
        let mut with = slide(Layout::Content, "Here");
        with.picture = Some("files:a".into());
        let mut without = slide(Layout::Picture, "Gone");
        without.picture = Some("files:missing".into());
        let mut pictures = Pictures::new();
        pictures.insert("files:a".into(), dot());
        let html = page(&deck(vec![with, without]), &pictures);
        assert_eq!(html.matches("<img ").count(), 1);
        assert!(html.contains("src=\"data:image/png;base64,AQIDBA==\""));
        assert!(!html.contains("files:"));
    }

    #[test]
    fn a_body_is_drawn_as_lists_and_paragraphs_and_notes_are_not_printed() {
        let mut s = slide(Layout::TwoColumns, "Both");
        s.body = "- one\n- two **bold**\n\nA paragraph.".into();
        s.right = "1. first\n2. second".into();
        s.notes = "secret speaker notes".into();
        let html = page(&deck(vec![s]), &Pictures::new());
        assert!(html.contains("<ul><li>one</li>"), "{html}");
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<p>A paragraph.</p>"));
        assert!(html.contains("<ol><li>first</li>"));
        assert_eq!(html.matches("class=\"body").count(), 2);
        assert!(!html.contains("secret speaker notes"));
    }

    #[test]
    fn only_web_links_stay_links() {
        let mut s = slide(Layout::Content, "Links");
        s.body = "[web](https://example.com) [file](files:abc) [js](javascript:alert(1))".into();
        let html = page(&deck(vec![s]), &Pictures::new());
        assert!(html.contains("<a href=\"https://example.com\">web</a>"), "{html}");
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("href=\"files:"));
    }
}
