//! Cleaning a custom card: HTML and CSS somebody wrote, or the assistant wrote
//! for them, to put on a page. See `docs/plans/custom-cards.md`; the record is
//! `jatayu_core::board::custom`.
//!
//! It is here because the parser is: [`ammonia`] and [`lol_html`], as for a
//! message in [`crate::sanitize`]. The rules are not a message's. A card is
//! drawn on Home all day, with nothing in it to press, so it keeps what draws
//! -- text, inline SVG, pictures from Files -- and nothing that acts, opens or
//! asks: no script, no link, no form, no frame.
//!
//! What keeps a card harmless is the frame the interface draws it in: no
//! scripts, no popups, and a policy that fetches only from this vault's files.
//! This list is what makes a card *behave*, and what tells its writer, in
//! [`Drawn::problems`], why something they wrote is not there.
//!
//! The CSS is not filtered. It is bounded by the same frame: a stylesheet
//! cannot reach the page around it, and an address in it does not load.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use jatayu_core::board::custom::file_named;
use jatayu_core::id::FileId;
use lol_html::html_content::Element;
use lol_html::{RewriteStrSettings, element, rewrite_str, text};

/// A card ready to be put in its frame, and what was left out of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawn {
    /// The HTML, cleaned. A picture is still `files:` and its id: each device
    /// has its own address for a file.
    pub body: String,
    /// The CSS: what was in each `<style>`, in order.
    pub style: String,
    /// What was left out or will not show, a sentence each, saying what to do
    /// instead. For the person in the editor, and for the assistant.
    pub problems: Vec<String>,
}

/// Text markup: what lays out words and pictures.
const HTML_TAGS: &[&str] = &[
    "abbr",
    "address",
    "article",
    "aside",
    "b",
    "bdi",
    "bdo",
    "blockquote",
    "br",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "i",
    "img",
    "ins",
    "kbd",
    "li",
    "main",
    "mark",
    "ol",
    "p",
    "pre",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "section",
    "small",
    "span",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "u",
    "ul",
    "var",
    "wbr",
];

/// SVG that draws. Not its animation elements, which can change an attribute
/// after it was checked (CSS animates a card), nor `foreignObject`, which holds
/// HTML, nor `a`.
const SVG_TAGS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "use",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "textPath",
    "image",
    "marker",
    "mask",
    "clipPath",
    "pattern",
    "linearGradient",
    "radialGradient",
    "stop",
    "filter",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
];

/// Attributes any of them may have. None names an address; those are in
/// [`ADDRESSED`].
#[rustfmt::skip]
const ATTRIBUTES: &[&str] = &[
    // Of anything.
    "class", "id", "style", "title", "lang", "dir", "role", "width", "height", "data-show",
    // Of HTML.
    "align", "valign", "colspan", "rowspan", "span", "start", "reversed", "value", "type",
    "datetime",
    // Of SVG: its frame and shapes.
    "viewBox", "preserveAspectRatio", "xmlns", "version", "x", "y", "x1", "x2", "y1", "y2", "z",
    "cx", "cy", "r", "rx", "ry", "fx", "fy", "fr", "d", "points", "pathLength", "transform",
    "transform-origin",
    // How they are painted.
    "fill", "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-opacity",
    "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-dasharray",
    "stroke-dashoffset", "opacity", "color", "display", "visibility", "overflow", "paint-order",
    "vector-effect", "shape-rendering", "text-rendering", "image-rendering", "color-interpolation",
    "color-interpolation-filters", "mix-blend-mode", "clip-path", "clip-rule", "mask", "filter",
    // Gradients, patterns, masks and markers.
    "offset", "stop-color", "stop-opacity", "gradientUnits", "gradientTransform", "spreadMethod",
    "patternUnits", "patternContentUnits", "patternTransform", "clipPathUnits", "maskUnits",
    "maskContentUnits", "markerWidth", "markerHeight", "markerUnits", "marker-start", "marker-mid",
    "marker-end", "orient", "refX", "refY",
    // Words.
    "text-anchor", "dominant-baseline", "alignment-baseline", "baseline-shift", "font-family",
    "font-size", "font-style", "font-weight", "letter-spacing", "word-spacing", "textLength",
    "lengthAdjust", "startOffset", "method", "spacing", "side", "dx", "dy", "rotate",
    "writing-mode",
    // Filters.
    "filterUnits", "primitiveUnits", "in", "in2", "result", "mode", "values", "stdDeviation",
    "edgeMode", "baseFrequency", "numOctaves", "seed", "stitchTiles", "scale", "xChannelSelector",
    "yChannelSelector", "operator", "k1", "k2", "k3", "k4", "radius", "order", "kernelMatrix",
    "divisor", "bias", "targetX", "targetY", "preserveAlpha", "flood-color", "flood-opacity",
    "lighting-color", "surfaceScale", "diffuseConstant", "specularConstant", "specularExponent",
    "azimuth", "elevation", "pointsAtX", "pointsAtY", "pointsAtZ", "limitingConeAngle",
    "tableValues", "slope", "intercept", "amplitude", "exponent",
];

/// The attributes that hold an address, and the elements that may have one:
/// a picture's, and a reference to something in the same drawing. Judged by
/// [`keep_attribute`].
const ADDRESSED: &[(&str, &[&str])] = &[
    ("img", &["src", "alt"]),
    ("image", &["href"]),
    ("use", &["href"]),
    ("textPath", &["href"]),
    ("linearGradient", &["href"]),
    ("radialGradient", &["href"]),
    ("pattern", &["href"]),
];

/// What goes with its contents: text inside these is not words to show.
const WITH_CONTENTS: &[&str] = &[
    "script",
    "style",
    "title",
    "desc",
    "metadata",
    "template",
    "noscript",
    "noembed",
    "noframes",
    "iframe",
    "object",
    "video",
    "audio",
    "canvas",
    "select",
    "textarea",
    "math",
    "xmp",
    "plaintext",
];

/// Left out without a word: the parts of a whole document that a card has no
/// use for, and what a drawing program leaves in its files.
const UNREMARKED: &[&str] =
    &["html", "head", "body", "title", "meta", "base", "style", "desc", "metadata"];

static CLEANER: LazyLock<ammonia::Builder<'static>> = LazyLock::new(|| {
    let set = |words: &[&'static str]| words.iter().copied().collect::<HashSet<_>>();
    let mut builder = ammonia::Builder::empty();
    builder
        .clean_content_tags(set(WITH_CONTENTS))
        .tags(HTML_TAGS.iter().chain(SVG_TAGS).copied().collect())
        .generic_attributes(set(ATTRIBUTES))
        .generic_attribute_prefixes(set(&["aria-"]))
        .tag_attributes(
            ADDRESSED
                .iter()
                .map(|(tag, attributes)| (*tag, set(attributes)))
                .collect::<HashMap<_, _>>(),
        )
        .url_schemes(set(&["files", "data"]))
        .link_rel(None)
        .attribute_filter(keep_attribute);
    builder
});

/// The addresses ammonia's list of schemes is too wide for: a picture is a
/// file of the vault's or a picture written into the card, and a reference
/// stays inside the drawing.
fn keep_attribute<'v>(tag: &str, attribute: &str, value: &'v str) -> Option<Cow<'v, str>> {
    let keep = match (tag, attribute) {
        ("img" | "image", "src" | "href") => {
            file_named(value).is_some() || is_inline(value, "data:image/")
        }
        (_, "href") => value.trim_start().starts_with('#'),
        _ => true,
    };
    keep.then_some(Cow::Borrowed(value))
}

/// Clean a card. `shows` answers whether a file is a picture in Files that a
/// card can draw; one that is not is a problem, and is left where it is, so
/// that a file put back shows again.
pub fn draw(html: &str, shows: impl Fn(FileId) -> bool) -> Drawn {
    let problems = RefCell::new(Problems { found: Vec::new(), shows });
    let blocks = RefCell::new(String::new());
    // A whole page's own <html> and <body> are not kept, and the frame has its
    // own: what they were styled with is said of those, after everything else,
    // as a style attribute is.
    let page = RefCell::new(String::new());
    // A walk that changes nothing: what it finds is what the list below will
    // take out, and the text of each `<style>`. HTML it cannot get through is
    // cleaned all the same; its writer is only told less.
    let settings = RewriteStrSettings::new()
        // Not strict: markup that could be read two ways is walked all the same.
        .with_strict(false)
        .append_element_content_handler(element!("*", |el| {
            problems.borrow_mut().element(el);
            let tag = el.tag_name();
            if let ("html" | "body", Some(style)) = (tag.as_str(), el.get_attribute("style")) {
                page.borrow_mut().push_str(&format!("{tag} {{ {} }}\n", plain(&style)));
            }
            Ok(())
        }))
        .append_element_content_handler(text!("style", |chunk| {
            blocks.borrow_mut().push_str(chunk.as_str());
            if chunk.last_in_text_node() {
                blocks.borrow_mut().push('\n');
            }
            Ok(())
        }));
    let _ = rewrite_str(html, settings);
    let style = (blocks.into_inner() + &page.into_inner()).trim().to_string();
    let mut problems = problems.into_inner();
    problems.css(&style);
    Drawn { body: CLEANER.clean(html).to_string(), style, problems: problems.found }
}

/// Whether an address is a `data:` one of the kind `prefix` names.
fn is_inline(address: &str, prefix: &str) -> bool {
    address.trim().get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

struct Problems<F> {
    found: Vec<String>,
    shows: F,
}

impl<F: Fn(FileId) -> bool> Problems<F> {
    fn say(&mut self, sentence: String) {
        // Said once however often it happened, and never a wall of them.
        if self.found.len() < 12 && !self.found.contains(&sentence) {
            self.found.push(sentence);
        }
    }

    fn element(&mut self, el: &Element<'_, '_>) {
        let tag = el.tag_name();
        match tag.as_str() {
            "script" => self.scripts(),
            "a" | "area" if el.has_attribute("href") => self.say(
                "Nothing in a card can be pressed, so the link was left out and its words kept."
                    .into(),
            ),
            "a" => {}
            // Their style is kept, by `draw`.
            "html" | "body" if el.has_attribute("class") || el.has_attribute("id") => self.say(
                format!("The class or id of <{tag}> was left out. In the CSS, style {tag} itself."),
            ),
            "link" => self.stylesheet(),
            "animate" | "animatetransform" | "animatemotion" | "animatecolor" | "set" => self.say(
                format!("<{tag}> was left out. To move something, use @keyframes in the CSS."),
            ),
            tag if UNREMARKED.contains(&tag) => {}
            tag if !known(tag) => self.say(format!(
                "<{tag}> was left out. A card shows text, inline SVG and pictures from Files."
            )),
            _ => {}
        }
        for attribute in el.attributes() {
            let (name, value) = (attribute.name(), plain(&attribute.value()));
            match (tag.as_str(), name.as_str()) {
                ("img", "src") | ("image", "href" | "xlink:href") => self.picture(&value),
                (_, "style") => self.css(&value),
                (_, name) if name.starts_with("on") => self.scripts(),
                _ => {}
            }
        }
    }

    fn scripts(&mut self) {
        self.say(
            "Scripts do not run in a card, so they were left out. To show a different one of \
             several things each day, put data-show=\"daily\" on the element that holds them."
                .into(),
        );
    }

    fn stylesheet(&mut self) {
        self.say(
            "A stylesheet from an address does not load. Write its rules in a <style>. \
             var(--font-ui), var(--font-read) and var(--font-mono) are the app’s typefaces."
                .into(),
        );
    }

    /// The address of a picture in the HTML.
    fn picture(&mut self, address: &str) {
        let address = address.trim();
        if address.is_empty() || is_inline(address, "data:image/") {
            return;
        }
        match file_named(address) {
            Some(id) => self.file(id),
            None => self.say(format!(
                "The picture “{}” does not load: a card shows only pictures from Files. Add it to \
                 Files and use src=\"files:ID\".",
                short(address)
            )),
        }
    }

    fn file(&mut self, id: FileId) {
        if !(self.shows)(id) {
            self.say(format!(
                "files:{id} does not show. It has to be a picture in Files, and a PNG, JPEG, GIF, \
                 WebP, AVIF, BMP or SVG."
            ));
        }
    }

    /// The addresses in a stylesheet or a `style` attribute.
    fn css(&mut self, css: &str) {
        let css = without_comments(css);
        // Lowered byte for byte, so a place in one is the same place in both.
        let lower = css.to_ascii_lowercase();
        if lower.contains("@import") {
            self.stylesheet();
        }
        let mut from = 0;
        while let Some(at) = lower[from..].find("url(") {
            let start = from + at + "url(".len();
            let Some(end) = css[start..].find(')').map(|n| start + n) else { break };
            let address = css[start..end].trim().trim_matches(['"', '\'']).trim();
            from = end;
            if address.is_empty() || address.starts_with('#') || is_inline(address, "data:") {
                continue;
            }
            // Already said, in better words.
            let import = lower[..start - "url(".len()].trim_end().ends_with("@import");
            match file_named(address) {
                Some(id) => self.file(id),
                None if import => {}
                None => self.say(format!(
                    "“{}” in the CSS does not load: a card shows only pictures from Files. Add it \
                     to Files and use url(files:ID).",
                    short(address)
                )),
            }
        }
    }
}

/// An attribute as it reads: the walk hands over what was typed, and a quote
/// inside a quoted value has to be typed as an entity.
fn plain(value: &str) -> String {
    value.replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// Whether a tag, in lower case as the walk names it, is one a card keeps.
fn known(tag: &str) -> bool {
    HTML_TAGS.contains(&tag) || SVG_TAGS.iter().any(|known| known.eq_ignore_ascii_case(tag))
}

/// Enough of an address to know it by.
fn short(address: &str) -> String {
    const MOST: usize = 60;
    if address.chars().count() <= MOST {
        return address.to_string();
    }
    address.chars().take(MOST).chain(['…']).collect()
}

fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(open) = rest.find("/*") {
        out.push_str(&rest[..open]);
        rest = rest[open..].find("*/").map_or("", |close| &rest[open + close + 2..]);
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: &str = "018f0000-0000-7000-8000-000000000001";
    const GONE: &str = "018f0000-0000-7000-8000-000000000002";

    fn drawn(html: &str, css: &str) -> Drawn {
        draw(&format!("<style>{css}</style>{html}"), |id| id.to_string() == PICTURE)
    }

    fn body(html: &str) -> String {
        drawn(html, "").body
    }

    #[test]
    fn a_quote_comes_out_as_it_went_in() {
        let html = "<blockquote class=\"day\" data-show=\"daily\" style=\"color: var(--accent)\">\
                    <p>Be <em>here</em>.</p><p>Go slowly.</p></blockquote>";
        let card = drawn(html, ".day { font-family: var(--font-read) }");
        assert_eq!(card.body, html);
        assert_eq!(card.style, ".day { font-family: var(--font-read) }");
        assert_eq!(card.problems, Vec::<String>::new());
    }

    /// Case matters in SVG, and the walk names tags in lower case.
    #[test]
    fn a_drawing_comes_out_as_it_went_in() {
        let html = "<svg viewBox=\"0 0 10 10\" aria-label=\"Sun\"><defs>\
                    <linearGradient id=\"g\"><stop offset=\"0\" stop-color=\"#fc0\"></stop>\
                    </linearGradient></defs><circle cx=\"5\" cy=\"5\" r=\"4\" fill=\"url(#g)\">\
                    </circle><use href=\"#g\"></use></svg>";
        let card = drawn(html, "");
        assert_eq!(card.body, html);
        assert_eq!(card.problems, Vec::<String>::new());
    }

    #[test]
    fn nothing_that_runs_opens_or_asks_is_left() {
        for html in [
            "<script>alert(1)</script>",
            "<p onclick=\"alert(1)\">a</p>",
            "<a href=\"https://example.com\">a</a>",
            "<a href=\"javascript:alert(1)\" target=\"_blank\">a</a>",
            "<svg><a href=\"javascript:alert(1)\"><text>a</text></a></svg>",
            "<svg><set attributeName=\"href\" to=\"javascript:alert(1)\"></set></svg>",
            "<svg><animate attributeName=\"href\" values=\"javascript:alert(1)\"></animate></svg>",
            "<svg><foreignObject><iframe src=\"https://example.com\"></iframe></foreignObject></svg>",
            "<svg><use href=\"https://example.com/a.svg#b\"></use></svg>",
            "<svg><use xlink:href=\"data:image/svg+xml,x#b\"></use></svg>",
            "<iframe src=\"https://example.com\"></iframe>",
            "<object data=\"https://example.com\"></object>",
            "<form action=\"https://example.com\"><input name=\"password\"><button>Go</button></form>",
            "<meta http-equiv=\"refresh\" content=\"0;url=https://example.com\">",
            "<base href=\"https://example.com/\">",
            "<link rel=\"stylesheet\" href=\"https://example.com/a.css\">",
            "<video src=\"https://example.com/a.mp4\"></video>",
            "<img src=\"https://example.com/a.png\" onerror=\"alert(1)\">",
            "<img src=\"javascript:alert(1)\">",
            "<img src=\"data:text/html,<script>alert(1)</script>\">",
            "<details><summary>a</summary>b</details>",
        ] {
            let out = body(html).to_lowercase();
            for bad in [
                "script",
                "alert",
                "href",
                "onclick",
                "onerror",
                "example.com",
                "iframe",
                "<form",
                "<input",
                "<button",
                "<object",
                "<meta",
                "<base",
                "<link",
                "<video",
                "<set",
                "<animate",
                "<details",
                "password",
            ] {
                assert!(!out.contains(bad), "{bad} is left of {html}: {out}");
            }
        }
    }

    #[test]
    fn the_words_of_a_link_are_kept_and_said() {
        let card = drawn("<p>Read <a href=\"https://example.com\">this</a>.</p>", "");
        assert_eq!(card.body, "<p>Read this.</p>");
        assert_eq!(card.problems.len(), 1);
        assert!(card.problems[0].contains("link"), "{:?}", card.problems);
    }

    #[test]
    fn the_css_is_every_style_block_in_order() {
        let card = drawn("<p>a</p><style>p { color: red }</style>", "p { margin: 0 }");
        assert_eq!(card.body, "<p>a</p>");
        assert_eq!(card.style, "p { margin: 0 }\np { color: red }");
        assert!(card.problems.is_empty());
    }

    #[test]
    fn a_whole_document_is_its_body() {
        let card = drawn(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Card</title>\
             <style>body { padding: 0 }</style></head><body><h1>Hi</h1></body></html>",
            "",
        );
        assert_eq!(card.body, "<h1>Hi</h1>");
        assert_eq!(card.style, "body { padding: 0 }");
        assert_eq!(card.problems, Vec::<String>::new());
    }

    /// A pasted page is as often as not styled on its `<body>`.
    #[test]
    fn the_style_of_a_whole_document_is_kept() {
        let card = drawn(
            "<html class=\"dark\"><body style=\"background: #111; font-family: &quot;X&quot;\">\
             <p>a</p></body></html>",
            "body { background: white }",
        );
        assert_eq!(card.body, "<p>a</p>");
        assert_eq!(
            card.style,
            "body { background: white }\nbody { background: #111; font-family: \"X\" }"
        );
        assert_eq!(card.problems.len(), 1, "{:?}", card.problems);
        assert!(card.problems[0].contains("<html>"));
    }

    #[test]
    fn a_picture_in_a_quoted_style_is_one_of_files() {
        let html = format!("<p style=\"background: url(&quot;files:{PICTURE}&quot;)\">a</p>");
        assert_eq!(drawn(&html, "").problems, Vec::<String>::new());
    }

    #[test]
    fn a_picture_comes_from_files_or_is_written_in() {
        let html = format!(
            "<img src=\"files:{PICTURE}\" alt=\"A hill\"><img src=\"data:image/png;base64,AAAA\">\
             <svg><image href=\"files:{PICTURE}\"></image></svg>"
        );
        let card = drawn(&html, &format!("body {{ background: url( 'files:{PICTURE}' ) }}"));
        assert_eq!(card.body, html);
        assert_eq!(card.problems, Vec::<String>::new());
    }

    #[test]
    fn a_picture_that_will_not_load_is_said() {
        let card = drawn(
            &format!("<img src=\"https://example.com/a.png\"><img src=\"files:{GONE}\">"),
            "div { background: URL(\"https://example.com/b.png\") }\
             /* url(https://example.com/comment.png) */\
             @import url(https://fonts.example.com/css);",
        );
        assert_eq!(card.problems.len(), 4, "{:?}", card.problems);
        assert!(card.problems[0].contains("https://example.com/a.png"));
        assert!(card.problems[1].contains(GONE));
        assert!(card.problems.iter().any(|p| p.contains("stylesheet")));
        assert!(card.problems.iter().any(|p| p.contains("b.png")));
        // Left where it is: put back in Files, it shows again.
        assert!(card.body.contains(GONE));
    }

    #[test]
    fn each_problem_is_said_once_and_there_is_an_end_to_them() {
        let card = drawn(&"<p onclick=\"a()\">a</p>".repeat(5), "");
        assert_eq!(card.problems.len(), 1);
        let many: String =
            (0..50).map(|n| format!("<img src=\"https://example.com/{n}.png\">")).collect();
        assert_eq!(drawn(&many, "").problems.len(), 12);
    }

    /// Whatever is typed half way through a word, the editor's preview asks.
    #[test]
    fn unfinished_markup_does_not_panic() {
        for (html, css) in [
            ("<", "url("),
            ("<p class=\"", "/*"),
            ("<style>p {", "p { background: url(é"),
            ("<svg><style>", "@import"),
            ("é<é>é", "é url(é) é"),
        ] {
            drawn(html, css);
        }
    }
}
