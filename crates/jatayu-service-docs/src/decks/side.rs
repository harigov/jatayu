//! One side of a card: HTML made into Markdown and a list of media.
//!
//! The HTML is a stranger's. Only words, a little emphasis and the names of
//! media come out of it: no script, no style and no address. The walk is
//! written here, on the tree `dom_query` makes, so that nothing is carried
//! over that was not put there on purpose.

use dom_query::{Document, Node};

use super::{Side, SideMedia, SideMediaKind};
use crate::formats::html::{has_scheme, percent_decode};

/// The most a side's words may weigh, in bytes.
const MAX_TEXT: usize = 11_000;
/// How deep the walk goes before it takes what is left as plain words: the
/// recursion is on the stack.
const MAX_DEPTH: usize = 64;
/// The most pictures and recordings of one side: far more than a card keeps.
const MAX_MEDIA: usize = 50;
/// More tags than this is no card, and the parser's work grows with the
/// square of how deeply they are nested.
const MAX_TAGS: usize = 10_000;
/// Longer than this between its marks is not one formula.
const MAX_FORMULA: usize = 8_000;
/// What stands where a formula was while the page is parsed.
const FORMULA: char = '\u{e000}';
const END: char = '\u{e001}';

/// A side, and what on it could not come.
#[derive(Debug, Default)]
pub(super) struct Made {
    pub side: Side,
    /// Addresses on the internet that pictures or sound were to come from.
    pub remote: Vec<String>,
    /// Media of a kind that cannot be shown.
    pub other: Vec<String>,
}

/// `html` as a side of a card.
pub(super) fn from_html(html: &str) -> Made {
    walk(html, true)
}

/// The words of `html`, a line for each block, with no markup at all.
pub(super) fn plain(html: &str) -> String {
    walk(html, false).side.text
}

/// Words that are not HTML, as a side: what Markdown would read as markup is
/// escaped and the lines are kept.
pub(super) fn from_text(text: &str) -> Side {
    let mut out = Out::new(true);
    for line in text.lines() {
        out.text(line);
        out.line_break();
    }
    Side { text: cut(out.text), media: Vec::new() }
}

fn walk(html: &str, markdown: bool) -> Made {
    let html = html.replace([FORMULA, END], "");
    if html.matches('<').count() > MAX_TAGS {
        return Made::default();
    }
    let (html, formulas) = lift_formulas(&html);
    let page = Document::from(html.as_str());
    let mut walk = Walk { formulas, ..Walk::default() };
    let mut out = Out::new(markdown);
    walk.children(&mut out, &page.root(), 0);
    out.close_marks();
    Made {
        side: Side { text: cut(out.text), media: walk.media },
        remote: walk.remote,
        other: walk.other,
    }
}

/// `text` held to [`MAX_TEXT`].
fn cut(mut text: String) -> String {
    if text.len() > MAX_TEXT {
        let mut end = MAX_TEXT - '…'.len_utf8();
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    }
    text
}

// ---- writing ------------------------------------------------------------

/// The words as they are written. Spaces, line breaks and emphasis are owed
/// until there is a word to put them beside, so that none is left hanging.
struct Out {
    markdown: bool,
    text: String,
    breaks: usize,
    space: bool,
    /// The emphasis asked for, outermost first, and how much of it is written.
    marks: Vec<&'static str>,
    opened: usize,
    /// The mark just closed and where the text ended then: opened again at
    /// once, the two are one.
    closed: Option<(&'static str, usize)>,
}

impl Out {
    fn new(markdown: bool) -> Self {
        Self {
            markdown,
            text: String::new(),
            breaks: 0,
            space: false,
            marks: Vec::new(),
            opened: 0,
            closed: None,
        }
    }

    fn gap(&mut self) {
        if !self.text.is_empty() {
            if self.breaks > 0 {
                (0..self.breaks).for_each(|_| self.text.push('\n'));
            } else if self.space && !self.text.ends_with([' ', '\n']) {
                self.text.push(' ');
            }
        }
        self.breaks = 0;
        self.space = false;
    }

    fn settle(&mut self) {
        self.gap();
        while self.opened < self.marks.len() {
            let mark = self.marks[self.opened];
            if self.closed == Some((mark, self.text.len())) {
                self.text.truncate(self.text.len() - mark.len());
            } else {
                self.text.push_str(mark);
            }
            self.closed = None;
            self.opened += 1;
        }
    }

    /// Markup this module writes itself.
    fn raw(&mut self, markup: &str) {
        self.settle();
        self.text.push_str(markup);
    }

    /// Whole lines, which no emphasis reaches into.
    fn block(&mut self, lines: &str, apart: usize) {
        if lines.trim().is_empty() {
            return;
        }
        self.close_marks();
        self.breaks = self.breaks.max(apart);
        self.gap();
        self.text.push_str(lines);
        self.breaks = apart;
    }

    fn close_marks(&mut self) {
        while self.opened > 0 {
            self.opened -= 1;
            self.text.push_str(self.marks[self.opened]);
        }
        self.closed = None;
    }

    /// The next word starts a line.
    fn line(&mut self) {
        self.close_marks();
        self.breaks = self.breaks.max(1);
    }

    /// A break that was written: two leave a blank line, and no more do.
    fn line_break(&mut self) {
        self.close_marks();
        self.breaks = (self.breaks + 1).min(2);
    }

    /// Begin emphasis; false when there is nothing to end.
    fn open(&mut self, mark: &'static str) -> bool {
        let new = self.markdown && !self.marks.contains(&mark);
        if new {
            self.marks.push(mark);
        }
        new
    }

    fn close(&mut self) {
        if let Some(mark) = self.marks.pop()
            && self.opened > self.marks.len()
        {
            self.text.push_str(mark);
            self.closed = Some((mark, self.text.len()));
            self.opened = self.marks.len();
        }
    }

    /// Words from the file.
    fn text(&mut self, words: &str) {
        let chars: Vec<char> = words.chars().collect();
        let mut opens_line = None;
        for (at, &ch) in chars.iter().enumerate() {
            if ch.is_whitespace() {
                self.space = true;
                continue;
            }
            if ch.is_control() {
                continue;
            }
            self.settle();
            if self.markdown {
                if self.text.is_empty() || self.text.ends_with('\n') {
                    opens_line = block_mark(&chars[at..]).map(|n| at + n);
                }
                if opens_line == Some(at) || is_markup(&chars, at) {
                    self.text.push('\\');
                }
            }
            self.text.push(ch);
        }
    }
}

/// Where a line that begins with `rest` needs a backslash so as not to be a
/// heading, a quotation, a list or a rule.
fn block_mark(rest: &[char]) -> Option<usize> {
    let first = *rest.first()?;
    let ends = |at: usize| rest.get(at).is_none_or(|c| c.is_whitespace());
    let rule = || {
        rest.iter().all(|&c| c == first || c.is_whitespace())
            && rest.iter().filter(|&&c| c == first).count() >= 2
    };
    match first {
        '#' => ends(rest.iter().take_while(|&&c| c == '#').count()).then_some(0),
        '>' => Some(0),
        '-' | '+' | '*' => (ends(1) || rule()).then_some(0),
        '=' | '_' => rule().then_some(0),
        '0'..='9' => {
            let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            (matches!(rest.get(digits), Some('.' | ')')) && ends(digits + 1)).then_some(digits)
        }
        _ => None,
    }
}

/// Whether the character at `at` would be read as markup where it stands. As
/// few as will do: a backslash is a thing somebody may see.
fn is_markup(chars: &[char], at: usize) -> bool {
    let ch = chars[at];
    let before = at.checked_sub(1).map(|i| chars[i]);
    let after = chars.get(at + 1).copied();
    let space = |c: Option<char>| c.is_some_and(char::is_whitespace);
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let word = |c: Option<char>| c.is_some_and(|c| c != ch && !c.is_whitespace());
    match ch {
        '\\' => after.is_none_or(|c| c.is_ascii_punctuation()),
        '`' => true,
        '*' => !(space(before) && space(after)),
        // `snake_case` is left alone.
        '_' => !(space(before) && space(after) || letter(before) && letter(after)),
        '<' => after.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')),
        ']' => after == Some('('),
        // `~~struck~~` and `==marked==`, but not `a == b`.
        '~' | '=' => (before == Some(ch) || after == Some(ch)) && (word(before) || word(after)),
        _ => false,
    }
}

/// `text` as a code span, in enough backticks to hold the ones in it.
fn code_span(text: &str) -> String {
    let ticks = "`".repeat(longest_ticks(text) + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    format!("{ticks}{pad}{text}{pad}{ticks}")
}

fn longest_ticks(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

// ---- formulas -----------------------------------------------------------

/// Take every formula out of `html` before it is parsed, leaving its number:
/// a formula is kept as it was typed, and Markdown and the tree would both
/// change it.
fn lift_formulas(html: &str) -> (String, Vec<String>) {
    const PAIRS: [(&str, &str); 6] = [
        ("\\(", "\\)"),
        ("\\[", "\\]"),
        ("[latex]", "[/latex]"),
        ("[$$]", "[/$$]"),
        ("[$]", "[/$]"),
        ("<anki-mathjax", "</anki-mathjax>"),
    ];
    let mut out = String::with_capacity(html.len());
    let mut formulas = Vec::new();
    let mut done = 0;
    for (at, _) in html.match_indices(['\\', '[', '<']) {
        if at < done {
            continue;
        }
        let rest = &html[at..];
        let Some(&(open, close)) = PAIRS.iter().find(|(open, _)| rest.starts_with(open)) else {
            continue;
        };
        let mut window = rest.len().min(MAX_FORMULA);
        while !rest.is_char_boundary(window) {
            window -= 1;
        }
        let Some(end) = rest[..window].find(close) else { continue };
        let formula = if open == "<anki-mathjax" {
            let Some((tag, inside)) = rest[..end].split_once('>') else { continue };
            let (open, close) = if tag.contains("block") { ("\\[", "\\]") } else { ("\\(", "\\)") };
            format!("{open}{}{close}", typed(inside))
        } else {
            typed(&rest[..end + close.len()])
        };
        out.push_str(&html[done..at]);
        out.push(FORMULA);
        out.push_str(&formulas.len().to_string());
        out.push(END);
        formulas.push(formula);
        done = at + end + close.len();
    }
    out.push_str(&html[done..]);
    (out, formulas)
}

/// The characters a formula's HTML stands for, on one line.
fn typed(html: &str) -> String {
    let text = if html.contains(['<', '&']) {
        let spaced = html.replace("<br>", " ").replace("<br/>", " ").replace("<br />", " ");
        Document::fragment(spaced.as_str()).root().text().to_string()
    } else {
        html.to_string()
    };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---- the walk -----------------------------------------------------------

#[derive(Default)]
struct Walk {
    formulas: Vec<String>,
    media: Vec<SideMedia>,
    remote: Vec<String>,
    other: Vec<String>,
    /// Inside an item of a list, where a list is not set apart.
    in_item: bool,
}

impl Walk {
    fn children(&mut self, out: &mut Out, node: &Node<'_>, depth: usize) {
        for child in node.children_it(false) {
            self.node(out, &child, depth + 1);
        }
    }

    /// What is inside `node`, written on its own: an item, a cell, a quotation.
    fn render(&mut self, node: &Node<'_>, depth: usize, markdown: bool) -> String {
        let mut out = Out::new(markdown);
        self.children(&mut out, node, depth);
        out.close_marks();
        out.text
    }

    fn node(&mut self, out: &mut Out, node: &Node<'_>, depth: usize) {
        if node.is_text() {
            self.words(out, &node.text());
            return;
        }
        if !node.is_element() {
            return;
        }
        if depth > MAX_DEPTH {
            out.text(&node.text());
            return;
        }
        match tag(node).as_str() {
            "script" | "style" | "head" | "iframe" | "object" | "embed" | "noscript"
            | "template" | "button" | "input" | "select" | "textarea" | "canvas" | "title"
            | "meta" | "link" | "base" | "map" | "rp" => {}
            "br" => out.line_break(),
            "img" | "image" => {
                let src = node.attr("src").unwrap_or_default();
                let alt = node.attr("alt").unwrap_or_default();
                self.medium(&src, &alt, SideMediaKind::Picture, true);
            }
            name @ ("audio" | "video") => {
                let kind =
                    if name == "audio" { SideMediaKind::Sound } else { SideMediaKind::Video };
                let sources = node.children_it(false).filter(|child| child.has_name("source"));
                for source in std::iter::once(*node).chain(sources) {
                    if let Some(src) = source.attr("src") {
                        self.medium(&src, "", kind, true);
                    }
                }
            }
            // An SVG picture can hold scripts.
            "svg" => self.other.push("svg".into()),
            "b" | "strong" => self.marked(out, node, "**", depth),
            "i" | "em" | "cite" | "dfn" | "var" => self.marked(out, node, "_", depth),
            "s" | "strike" | "del" => self.marked(out, node, "~~", depth),
            "code" | "kbd" | "samp" | "tt" => {
                let code = self.render(node, depth, false).replace('\n', " ");
                if !code.is_empty() {
                    let code = if out.markdown { code_span(&code) } else { code };
                    out.raw(&code);
                }
            }
            "pre" | "listing" | "xmp" => self.preformatted(out, node),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                out.line();
                self.marked(out, node, "**", depth);
                out.line();
            }
            "ul" => self.list(out, node, None, depth),
            "ol" => {
                let start = node.attr("start").and_then(|n| n.parse().ok()).unwrap_or(1);
                self.list(out, node, Some(start), depth);
            }
            "li" => {
                out.line();
                if out.markdown {
                    out.raw("- ");
                }
                self.children(out, node, depth);
                out.line();
            }
            "blockquote" => {
                let mut quote = self.render(node, depth, out.markdown);
                if out.markdown && !quote.is_empty() {
                    let lines: Vec<String> = quote
                        .lines()
                        .map(|line| format!("> {line}").trim_end().to_string())
                        .collect();
                    quote = lines.join("\n");
                }
                out.block(&quote, 2);
            }
            "table" => self.table(out, node, depth),
            "rt" => {
                if !node.text().trim().is_empty() {
                    out.space = true;
                    out.raw("(");
                    self.children(out, node, depth);
                    out.space = false;
                    out.raw(")");
                }
            }
            "sub" => self.script(out, node, false, depth),
            "sup" => self.script(out, node, true, depth),
            "div" | "p" | "hr" | "center" | "section" | "article" | "aside" | "header"
            | "footer" | "nav" | "main" | "figure" | "figcaption" | "details" | "summary"
            | "address" | "dl" | "dt" | "dd" | "form" | "fieldset" | "caption" | "tr" => {
                out.line();
                self.children(out, node, depth);
                out.line();
            }
            "td" | "th" => {
                out.space = true;
                self.children(out, node, depth);
                out.space = true;
            }
            _ => self.children(out, node, depth),
        }
    }

    /// A run of text, which may name a sound or hold a formula's place.
    fn words(&mut self, out: &mut Out, text: &str) {
        let mut rest = text;
        loop {
            let formula = rest.find(FORMULA);
            let sound = rest.find("[sound:");
            match (formula, sound) {
                (Some(at), sound) if sound.is_none_or(|s| at < s) => {
                    out.text(&rest[..at]);
                    let after = &rest[at + FORMULA.len_utf8()..];
                    let (number, after) = after.split_once(END).unwrap_or(("", after));
                    let formula = number.parse().ok().and_then(|n: usize| self.formulas.get(n));
                    if let Some(formula) = formula {
                        let written =
                            if out.markdown { code_span(formula) } else { formula.clone() };
                        out.raw(&written);
                    }
                    rest = after;
                }
                (_, Some(at)) => {
                    let after = &rest[at + "[sound:".len()..];
                    let Some((name, after)) = after.split_once(']') else { break };
                    out.text(&rest[..at]);
                    self.medium(name, "", SideMediaKind::Sound, false);
                    rest = after;
                }
                _ => break,
            }
        }
        out.text(rest);
    }

    /// A picture or a recording named by `src`. `address` says it was written
    /// as one, with `%20` for a space.
    fn medium(&mut self, src: &str, alt: &str, kind: SideMediaKind, address: bool) {
        let src = src.trim();
        if src.is_empty() {
            return;
        }
        if src.starts_with("//") || has_scheme(src) {
            let list = if src.starts_with("data:") { &mut self.other } else { &mut self.remote };
            list.push(src.chars().take(200).collect());
            return;
        }
        let name = if address { percent_decode(src) } else { src.to_string() };
        match kind_of(&name, kind) {
            None => self.other.push(name),
            Some(kind) => {
                if self.media.len() < MAX_MEDIA && !self.media.iter().any(|m| m.name == name) {
                    let alt = alt.split_whitespace().collect::<Vec<_>>().join(" ");
                    self.media.push(SideMedia { name, kind, alt });
                }
            }
        }
    }

    fn marked(&mut self, out: &mut Out, node: &Node<'_>, mark: &'static str, depth: usize) {
        let opened = out.open(mark);
        self.children(out, node, depth);
        if opened {
            out.close();
        }
    }

    /// `text` with each formula back in its place.
    fn with_formulas(&self, text: &str) -> String {
        let mut pieces = text.split(FORMULA);
        let mut out = pieces.next().unwrap_or_default().to_string();
        for piece in pieces {
            let (number, after) = piece.split_once(END).unwrap_or(("", piece));
            if let Some(formula) = number.parse().ok().and_then(|n: usize| self.formulas.get(n)) {
                out.push_str(formula);
            }
            out.push_str(after);
        }
        out
    }

    fn preformatted(&mut self, out: &mut Out, node: &Node<'_>) {
        let mut code = String::new();
        for inner in node.descendants_it() {
            if inner.is_text() {
                code.push_str(&inner.text());
            } else if inner.has_name("br") {
                code.push('\n');
            }
        }
        let code = self.with_formulas(&code);
        let code = code.trim_matches('\n').trim_end();
        if code.trim().is_empty() {
            return;
        }
        if out.markdown {
            let fence = "`".repeat((longest_ticks(code) + 1).max(3));
            out.block(&format!("{fence}\n{code}\n{fence}"), 2);
        } else {
            out.block(code, 2);
        }
    }

    fn list(&mut self, out: &mut Out, node: &Node<'_>, start: Option<u32>, depth: usize) {
        let mut number = start.unwrap_or(1);
        let mut items = Vec::new();
        let outer = self.in_item;
        for child in node.children_it(false) {
            self.in_item = true;
            let item = child.has_name("li");
            let body = if item {
                self.render(&child, depth + 1, out.markdown)
            } else {
                // A list straight inside a list, or words between the items.
                let mut inner = Out::new(out.markdown);
                self.node(&mut inner, &child, depth + 1);
                inner.close_marks();
                inner.text
            };
            self.in_item = outer;
            if body.is_empty() {
                continue;
            }
            let mark = match (out.markdown, item, start) {
                (false, ..) => String::new(),
                (true, false, _) => "  ".into(),
                (true, true, Some(_)) => format!("{number}. "),
                (true, true, None) => "- ".into(),
            };
            number = number.saturating_add(u32::from(item));
            let indent = format!("\n{}", " ".repeat(mark.len()));
            items.push(format!("{mark}{}", body.replace('\n', &indent)));
        }
        // Words straight after a list would be read as part of its last item,
        // so the outermost one has a blank line after it.
        out.block(&items.join("\n"), if outer { 1 } else { 2 });
    }

    /// A table of data as a Markdown table. One that lays a page out, with
    /// another inside it or a single column, is walked as lines.
    fn table(&mut self, out: &mut Out, node: &Node<'_>, depth: usize) {
        let elements = move || node.descendants_it().filter(Node::is_element);
        let rows: Vec<Vec<Node<'_>>> = elements()
            .filter(|inner| inner.has_name("tr"))
            .map(|row| {
                row.children_it(false)
                    .filter(|cell| cell.has_name("td") || cell.has_name("th"))
                    .collect()
            })
            .collect();
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns < 2 || elements().any(|inner| inner.has_name("table")) {
            out.line();
            self.children(out, node, depth);
            out.line();
            return;
        }
        for caption in elements().filter(|inner| inner.has_name("caption")) {
            self.node(out, &caption, depth + 1);
        }
        let mut lines = Vec::new();
        let mut words = false;
        for row in &rows {
            let mut cells: Vec<String> = row
                .iter()
                .map(|cell| self.render(cell, depth + 2, out.markdown).replace('\n', " "))
                .collect();
            words |= cells.iter().any(|cell| !cell.is_empty());
            if out.markdown {
                cells.resize(columns, String::new());
                let cells: Vec<String> =
                    cells.iter().map(|cell| cell.replace('|', "\\|")).collect();
                lines.push(format!("| {} |", cells.join(" | ")));
                if lines.len() == 1 {
                    lines.push(format!("|{}", " --- |".repeat(columns)));
                }
            } else {
                lines.push(cells.join(" "));
            }
        }
        if words {
            out.block(&lines.join("\n"), 2);
        }
    }

    /// Small letters above or below the line, in Unicode's own where it has
    /// every one of them.
    fn script(&mut self, out: &mut Out, node: &Node<'_>, up: bool, depth: usize) {
        let text = self.render(node, depth, false);
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        match text.chars().map(|c| small(c, up)).collect::<Option<String>>() {
            Some(small) => out.raw(&small),
            None => {
                out.raw(if up { "^(" } else { "_(" });
                out.text(text);
                out.raw(")");
            }
        }
    }
}

fn small(ch: char, up: bool) -> Option<char> {
    let (from, to) = if up {
        ("0123456789+-−=()nidrsth", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁼⁽⁾ⁿⁱᵈʳˢᵗʰ")
    } else {
        ("0123456789+-−=()aeoxhklmnpst", "₀₁₂₃₄₅₆₇₈₉₊₋₋₌₍₎ₐₑₒₓₕₖₗₘₙₚₛₜ")
    };
    from.chars().position(|c| c == ch).and_then(|at| to.chars().nth(at))
}

/// What a file is, by the end of its name; `tag` when the name does not say.
/// None for one that cannot be shown. The caller sniffs the bytes.
fn kind_of(name: &str, tag: SideMediaKind) -> Option<SideMediaKind> {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match extension.as_deref().unwrap_or("") {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "avif" => Some(SideMediaKind::Picture),
        "mp3" | "wav" | "ogg" | "oga" | "opus" | "m4a" | "aac" | "flac" | "3gp" => {
            Some(SideMediaKind::Sound)
        }
        "mp4" | "m4v" | "webm" | "mov" | "mkv" | "ogv" | "avi" => Some(SideMediaKind::Video),
        "svg" | "svgz" | "tif" | "tiff" | "heic" | "swf" | "wma" | "wmv" | "flv" => None,
        _ => Some(tag),
    }
}

fn tag(node: &Node<'_>) -> String {
    node.node_name().map(|name| name.to_ascii_lowercase()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(html: &str) -> String {
        from_html(html).side.text
    }

    fn names(made: &Made) -> Vec<&str> {
        made.side.media.iter().map(|medium| medium.name.as_str()).collect()
    }

    #[test]
    fn blocks_and_emphasis_become_markdown() {
        assert_eq!(text("a<br>b<div>c</div><div><br></div><div>d</div>"), "a\nb\nc\n\nd");
        assert_eq!(text("el <b>perro </b>y <i>gato</i>"), "el **perro** y _gato_");
        assert_eq!(text("<b>one<br>two</b> <b></b>"), "**one**\n**two**");
        assert_eq!(text("<b>a</b><b>b</b>"), "**ab**");
        assert_eq!(text("<h2>Title</h2>words"), "**Title**\nwords");
        assert_eq!(text("<ul><li>one</li><li>two</li></ul>after"), "- one\n- two\n\nafter");
        assert_eq!(text("<ol><li>one<ul><li>in</li></ul></li></ol>"), "1. one\n   - in");
        assert_eq!(text("<blockquote>a<br>b</blockquote>"), "> a\n> b");
        assert_eq!(
            text("<table><tr><th>a</th><th>b</th></tr><tr><td>1|2</td></tr></table>"),
            "| a | b |\n| --- | --- |\n| 1\\|2 |  |"
        );
        assert_eq!(text("<pre>a *b*\n  c</pre>"), "```\na *b*\n  c\n```");
        assert_eq!(text("say <code>a_*`b</code>"), "say ``a_*`b``");
        assert_eq!(text("a&nbsp;&nbsp;<a href=\"https://x.y\">link</a>"), "a link");
    }

    #[test]
    fn scripts_and_small_letters_and_ruby() {
        assert_eq!(text("x<sup>2</sup> H<sub>2</sub>O e<sup>x y</sup>"), "x² H₂O e^(x y)");
        assert_eq!(text("<ruby>漢字<rp>(</rp><rt>かんじ</rt></ruby>を"), "漢字 (かんじ)を");
        assert_eq!(
            text("<script>alert(1)</script><style>b{}</style><!-- no --><button>x</button>yes"),
            "yes"
        );
    }

    #[test]
    fn formulas_are_kept_as_typed() {
        assert_eq!(text(r"Solve \(a_i^2 &lt; b_i\)"), r"Solve `\(a_i^2 < b_i\)`");
        assert_eq!(text(r"\[x<br>*y*\] [latex]x_1[/latex]"), r"`\[x *y*\]` `[latex]x_1[/latex]`");
        assert_eq!(text("<anki-mathjax block=\"true\">a_1</anki-mathjax>"), r"`\[a_1\]`");
        assert_eq!(plain(r"\(a_b\)"), r"\(a_b\)");
        assert_eq!(text(r"<pre>x \(a\) \(b\)</pre>"), "```\nx \\(a\\) \\(b\\)\n```");
    }

    #[test]
    fn only_what_would_be_markup_is_escaped() {
        assert_eq!(text("one *star* two_under_score"), r"one \*star\* two_under_score");
        assert_eq!(text("2 * 3 = 6, a == b, a < b"), "2 * 3 = 6, a == b, a < b");
        assert_eq!(text("- no<br># no<br>1. no<br>&gt; no"), "\\- no\n\\# no\n1\\. no\n\\> no");
        assert_eq!(text("[x](y) &lt;u&gt; ____"), r"[x\](y) \<u> \_\_\_\_");
        assert_eq!(from_text("*a*\n\n\nb").text, "\\*a\\*\n\nb");
        assert_eq!(plain("<b>*a*</b>"), "*a*");
    }

    #[test]
    fn media_are_named_once_and_nothing_is_fetched() {
        let made = from_html(
            "<img src=\"my%20cat.png\" alt=\"A  cat\">[sound:a.mp3]<img src=\"my cat.png\">\
             <video><source src=\"v.mp4\"></video><img src=\"//a.b/c.png\">\
             <img src=\"https://a.b/c.png\"><img src=\"d.svg\"><svg></svg>",
        );
        assert_eq!(names(&made), ["my cat.png", "a.mp3", "v.mp4"]);
        assert_eq!(made.side.media[0].alt, "A cat");
        assert_eq!(made.side.media[1].kind, SideMediaKind::Sound);
        assert_eq!(made.side.media[2].kind, SideMediaKind::Video);
        assert_eq!(made.remote.len(), 2);
        assert_eq!(made.other, ["d.svg", "svg"]);
        assert_eq!(made.side.text, "");
    }

    #[test]
    fn a_long_or_tangled_side_is_held_to_a_size() {
        let long = text(&"é".repeat(20_000));
        assert!(long.len() <= MAX_TEXT && long.ends_with('…'), "{}", long.len());
        assert_eq!(text(&"<div>".repeat(MAX_TAGS + 1)), "");
        let deep = format!("{}deep", "<span>".repeat(5_000));
        assert_eq!(text(&deep), "deep");
    }
}
