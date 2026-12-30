//! A note and a template made into the two sides of a card.
//!
//! What Anki's templates can say: fields, `{{#Field}}` and `{{^Field}}`, the
//! filters, the special fields and cloze. A field's words are put in as they
//! are and never read as a template, so nothing can include itself.

/// The most one side may come to, as HTML.
const MAX_SIDE: usize = 256 * 1024;
/// More filters than this on one field is nobody's template.
const MAX_FILTERS: usize = 10;
/// How deep conditionals and clozes may sit inside one another.
const MAX_DEPTH: usize = 32;
/// Stands before the answer in [`told`], to find its sentence by.
const MARK: char = '\u{e002}';

/// What one card's template is filled from.
pub(super) struct Card<'a> {
    pub names: &'a [String],
    pub values: &'a [&'a str],
    pub tags: &'a [String],
    pub deck: &'a str,
    /// The template's own name.
    pub template: &'a str,
    /// The note type's name.
    pub kind: &'a str,
    /// Which cloze this card asks, for a cloze note type.
    pub cloze: Option<u32>,
}

/// A card's two sides, as HTML.
pub(super) struct Sides {
    pub front: String,
    pub back: String,
    /// The field the cloze was asked from.
    pub cloze: Option<String>,
}

pub(super) fn render(question: &str, answer: &str, card: &Card<'_>) -> Sides {
    let mut cloze = None;
    let front = fill(question, card, false, &mut cloze);
    let back = fill(answer, card, true, &mut None);
    let back = answer_only(&back, &front).to_string();
    Sides { front, back, cloze }
}

fn fill(template: &str, card: &Card<'_>, answer: bool, cloze: &mut Option<String>) -> String {
    let mut out = String::new();
    // For each conditional that is open, whether what is in it shows.
    let mut shown: Vec<bool> = Vec::new();
    let mut rest = template;
    loop {
        let showing = shown.last().copied().unwrap_or(true);
        let tag = rest.split_once("{{").and_then(|(before, after)| {
            after.split_once("}}").map(|(tag, after)| (before, tag.trim(), after))
        });
        let Some((before, tag, after)) = tag else {
            if showing {
                out.push_str(rest);
            }
            break;
        };
        if showing {
            out.push_str(before);
        }
        rest = after;
        if let Some(name) = tag.strip_prefix('#') {
            let show = showing && shown.len() < MAX_DEPTH && has_words(name.trim(), card);
            shown.push(show);
        } else if let Some(name) = tag.strip_prefix('^') {
            let show = showing && shown.len() < MAX_DEPTH && !has_words(name.trim(), card);
            shown.push(show);
        } else if tag.starts_with('/') {
            shown.pop();
        } else if showing {
            out.push_str(&replace(tag, card, answer, cloze));
        }
        if out.len() > MAX_SIDE {
            break;
        }
    }
    out.truncate(cut(&out, MAX_SIDE).len());
    out
}

/// The beginning of `text`, no longer than `most` bytes.
fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A field's value by its name: exactly, else whatever the case of its
/// letters.
fn field<'a>(name: &str, card: &Card<'a>) -> Option<&'a str> {
    let exact = card.names.iter().position(|n| n == name);
    let at = exact.or_else(|| {
        let name = name.to_lowercase();
        card.names.iter().position(|n| n.to_lowercase() == name)
    })?;
    card.values.get(at).copied()
}

/// One of the fields Anki makes up, as HTML.
fn special(name: &str, card: &Card<'_>) -> Option<String> {
    Some(match name {
        "Tags" => escape(&card.tags.join(" ")),
        "Deck" => escape(card.deck),
        "Subdeck" => escape(card.deck.rsplit("::").next().unwrap_or(card.deck)),
        "Card" => escape(card.template),
        "Type" => escape(card.kind),
        // Flags are not brought in, and the front is cut from the back anyway.
        "CardFlag" | "FrontSide" => String::new(),
        _ => return None,
    })
}

/// Whether `{{#name}}` shows.
fn has_words(name: &str, card: &Card<'_>) -> bool {
    if let Some(value) = field(name, card) {
        return !is_empty(value);
    }
    if let Some(value) = special(name, card) {
        return !value.is_empty();
    }
    // `{{#c2}}` asks whether this is the second cloze's card.
    let number = name.strip_prefix('c').and_then(|n| n.parse::<u32>().ok());
    number.is_some() && number == card.cloze
}

/// Nothing but space, line breaks and empty blocks, as Anki judges it.
fn is_empty(value: &str) -> bool {
    let mut rest = value.trim_start();
    while let Some((tag, after)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
        let tag = tag.trim_matches(['/', ' ']).to_ascii_lowercase();
        if tag != "br" && tag != "div" {
            break;
        }
        rest = after.trim_start();
    }
    rest.is_empty()
}

/// What `{{filter:filter:Field}}` comes to.
fn replace(tag: &str, card: &Card<'_>, answer: bool, cloze: &mut Option<String>) -> String {
    let mut parts: Vec<&str> = tag.split(':').collect();
    let name = parts.pop().unwrap_or_default().trim();
    let own = |value: &str| cut(value, MAX_SIDE).to_string();
    let Some(mut value) = field(name, card).map(own).or_else(|| special(name, card)) else {
        return String::new();
    };
    parts.truncate(MAX_FILTERS);
    // A box to type the answer in: nothing on the front, the words on the back.
    let typed = parts.iter().any(|filter| filter.trim() == "type");
    if typed && !answer {
        return String::new();
    }
    // Right to left, as Anki applies them.
    for filter in parts.iter().rev().map(|filter| filter.trim()) {
        value = match filter {
            "cloze" => match card.cloze {
                None => value,
                Some(number) => {
                    let pieces = clozes(&value);
                    if !asks(&pieces, number) {
                        String::new()
                    } else if typed {
                        answers(&pieces, number).join(", ")
                    } else {
                        cloze.get_or_insert_with(|| value.clone());
                        let face = if answer { Face::Back } else { Face::Front };
                        let mut out = String::new();
                        show(&pieces, number, face, &mut out);
                        out
                    }
                }
            },
            "text" => strip_tags(&value),
            "furigana" => readings(&value, Reading::Both),
            "kana" => readings(&value, Reading::Kana),
            "kanji" => readings(&value, Reading::Kanji),
            // Speech made by the computer is not brought in.
            filter if filter.starts_with("tts") => String::new(),
            // `type`, `nc`, `hint` and what an add-on made: the words as they are.
            _ => value,
        };
    }
    value
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let tag =
            rest[at + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        match rest[at..].find('>') {
            Some(end) if tag => {
                out.push_str(&rest[..at]);
                rest = &rest[at + end + 1..];
            }
            None => break,
            _ => {
                out.push_str(&rest[..=at]);
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[derive(Clone, Copy)]
enum Reading {
    Both,
    Kana,
    Kanji,
}

/// Anki's furigana, `漢字[かんじ]`: a word and, in brackets, how it is read.
/// A space before the word says where it begins.
fn readings(value: &str, which: Reading) -> String {
    let value = value.replace("&nbsp;", " ");
    let mut out = String::new();
    let mut rest = value.as_str();
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']').map(|at| open + at) else { break };
        let head = &rest[..open];
        let start = head.rfind([' ', '>']).map_or(0, |at| at + 1);
        let (before, base) = head.split_at(start);
        let reading = &rest[open + 1..close];
        if base.is_empty() || reading.is_empty() || reading.starts_with("sound:") {
            out.push_str(&rest[..=close]);
        } else {
            out.push_str(before.strip_suffix(' ').unwrap_or(before));
            match which {
                Reading::Both => {
                    out.push_str(&format!("<ruby><rb>{base}</rb><rt>{reading}</rt></ruby>"))
                }
                Reading::Kana => out.push_str(reading),
                Reading::Kanji => out.push_str(base),
            }
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// What comes before `<hr id=answer>`, or repeats the front, cut from a back.
fn answer_only<'a>(back: &'a str, front: &str) -> &'a str {
    let lower = back.to_ascii_lowercase();
    for (at, _) in lower.match_indices("<hr") {
        let Some(end) = lower[at..].find('>').map(|end| at + end) else { break };
        let tag = lower[at..end].replace(['"', '\''], "");
        if tag.split_whitespace().any(|word| word.trim_end_matches('/') == "id=answer") {
            return &back[end + 1..];
        }
    }
    let front = front.trim();
    match back.trim_start().strip_prefix(front) {
        Some(rest)
            if !front.is_empty()
                && (rest.is_empty()
                    || rest.starts_with(|c: char| c == '<' || c.is_whitespace())) =>
        {
            rest
        }
        _ => back,
    }
}

// ---- cloze --------------------------------------------------------------

enum Piece<'a> {
    Text(&'a str),
    Cloze { numbers: Vec<u32>, inside: Vec<Piece<'a>>, hint: Option<&'a str> },
}

/// `{{c1::` or `{{c1,2::` at the start of `text`: its numbers and its length.
fn opening(text: &str) -> Option<(Vec<u32>, usize)> {
    let rest = text.strip_prefix("{{c")?;
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != ',')?;
    if !rest[end..].starts_with("::") {
        return None;
    }
    let numbers: Vec<u32> = rest[..end].split(',').filter_map(|n| n.parse().ok()).collect();
    (!numbers.is_empty()).then_some((numbers, "{{c".len() + end + "::".len()))
}

/// `text` as words and the clozes in it, one inside another. One that is never
/// closed is words.
fn clozes(text: &str) -> Vec<Piece<'_>> {
    struct Open<'a> {
        numbers: Vec<u32>,
        mark: &'a str,
        inside: Vec<Piece<'a>>,
    }
    let bytes = text.as_bytes();
    let mut top: Vec<Piece<'_>> = Vec::new();
    let mut open: Vec<Open<'_>> = Vec::new();
    let (mut from, mut at) = (0, 0);
    // Once there is no `}}` ahead, it is not looked for again.
    let mut closes = true;
    while at < bytes.len() {
        let rest = &bytes[at..];
        if rest.starts_with(b"{{c")
            && open.len() < MAX_DEPTH
            && let Some((numbers, length)) = opening(&text[at..])
        {
            let inside = open.last_mut().map_or(&mut top, |o| &mut o.inside);
            inside.push(Piece::Text(&text[from..at]));
            open.push(Open { numbers, mark: &text[at..at + length], inside: Vec::new() });
            at += length;
            from = at;
            continue;
        }
        let mut end = None;
        if !open.is_empty() && rest.starts_with(b"}}") {
            end = Some((None, at + 2));
        } else if !open.is_empty() && closes && rest.starts_with(b"::") {
            match text[at + 2..].find("}}") {
                Some(length) => {
                    end = Some((Some(&text[at + 2..at + 2 + length]), at + 2 + length + 2));
                }
                None => closes = false,
            }
        }
        if let Some((hint, after)) = end
            && let Some(mut done) = open.pop()
        {
            done.inside.push(Piece::Text(&text[from..at]));
            let inside = open.last_mut().map_or(&mut top, |o| &mut o.inside);
            inside.push(Piece::Cloze { numbers: done.numbers, inside: done.inside, hint });
            at = after;
            from = at;
            continue;
        }
        at += 1;
    }
    let inside = open.last_mut().map_or(&mut top, |o| &mut o.inside);
    inside.push(Piece::Text(&text[from..]));
    while let Some(never) = open.pop() {
        let inside = open.last_mut().map_or(&mut top, |o| &mut o.inside);
        inside.push(Piece::Text(never.mark));
        inside.extend(never.inside);
    }
    top
}

#[derive(Clone, Copy)]
enum Face {
    Front,
    Back,
    /// Every answer shown, and the asked one marked.
    Told,
}

fn show(pieces: &[Piece<'_>], number: u32, face: Face, out: &mut String) {
    for piece in pieces {
        match piece {
            Piece::Text(text) => out.push_str(text),
            Piece::Cloze { numbers, inside, hint } if numbers.contains(&number) => match face {
                Face::Front => {
                    out.push('[');
                    out.push_str(hint.unwrap_or("…"));
                    out.push(']');
                }
                Face::Back => {
                    out.push_str("<b>");
                    show(inside, number, face, out);
                    out.push_str("</b>");
                }
                Face::Told => {
                    out.push(MARK);
                    show(inside, number, face, out);
                }
            },
            Piece::Cloze { inside, .. } => show(inside, number, face, out),
        }
    }
}

fn asks(pieces: &[Piece<'_>], number: u32) -> bool {
    pieces.iter().any(|piece| match piece {
        Piece::Text(_) => false,
        Piece::Cloze { numbers, inside, .. } => numbers.contains(&number) || asks(inside, number),
    })
}

/// The words hidden on the card that asks cloze `number`.
fn answers(pieces: &[Piece<'_>], number: u32) -> Vec<String> {
    let mut out = Vec::new();
    for piece in pieces {
        if let Piece::Cloze { numbers, inside, .. } = piece {
            if numbers.contains(&number) {
                let mut words = String::new();
                // No cloze is numbered 0, so all of it shows.
                show(inside, 0, Face::Back, &mut words);
                out.push(words);
            } else {
                out.extend(answers(inside, number));
            }
        }
    }
    out
}

/// A cloze field with every answer in it, for [`sentence`] to search.
pub(super) fn told(value: &str, number: u32) -> String {
    let mut out = String::new();
    show(&clozes(value), number, Face::Told, &mut out);
    out
}

/// The sentence of `words` (the plain words of [`told`]) that has the answer.
pub(super) fn sentence(words: &str) -> String {
    let Some(line) = words.lines().find(|line| line.contains(MARK)) else {
        return String::new();
    };
    let mark = line.find(MARK).unwrap_or(0);
    let (mut start, mut end) = (0, line.len());
    for (at, ch) in line.char_indices() {
        let after = at + ch.len_utf8();
        let stops = matches!(ch, '。' | '！' | '？')
            || matches!(ch, '.' | '!' | '?')
                && line[after..].chars().next().is_none_or(char::is_whitespace);
        if stops && after <= mark {
            start = after;
        } else if stops && at > mark {
            end = after;
            break;
        }
    }
    line[start..end].replace(MARK, "").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sides(question: &str, answer: &str, fields: &[(&str, &str)], cloze: Option<u32>) -> Sides {
        let names: Vec<String> = fields.iter().map(|(name, _)| name.to_string()).collect();
        let values: Vec<&str> = fields.iter().map(|(_, value)| *value).collect();
        let tags = vec!["a".to_string(), "b<".to_string()];
        let card = Card {
            names: &names,
            values: &values,
            tags: &tags,
            deck: "Top::Sub",
            template: "Card 1",
            kind: "Basic",
            cloze,
        };
        render(question, answer, &card)
    }

    fn front(question: &str, fields: &[(&str, &str)]) -> String {
        sides(question, "", fields, None).front
    }

    #[test]
    fn a_cloze_hides_its_own_and_shows_the_rest() {
        let text = "{{c1::a {{c2::b}} c::hint}} and {{c2::d}} {{c3::open";
        let one = sides("{{cloze:T}}", "{{cloze:T}}", &[("T", text)], Some(1));
        assert_eq!(one.front, "[hint] and d {{c3::open");
        assert_eq!(one.back, "<b>a b c</b> and d {{c3::open");
        let two = sides("{{cloze:T}}", "{{cloze:T}}", &[("T", text)], Some(2));
        assert_eq!(two.front, "a […] c and […] {{c3::open");
        assert_eq!(two.back, "a <b>b</b> c and <b>d</b> {{c3::open");
        assert_eq!(sides("{{cloze:T}}", "", &[("T", text)], Some(9)).front, "");
        assert_eq!(sides("{{cloze:T}}", "", &[("T", "{{c1,2::x}}")], Some(2)).front, "[…]");
        let typed = sides("q{{type:cloze:T}}", "{{type:cloze:T}}", &[("T", text)], Some(2));
        assert_eq!((typed.front.as_str(), typed.back.as_str()), ("q", "b, d"));
        assert_eq!(sentence(&told("One. The {{c1::cat}} sat. Two.", 1)), "The cat sat.");
    }

    #[test]
    fn conditionals_show_what_has_words() {
        let fields = [("A", "x"), ("B", "<div><br></div> "), ("C", "")];
        assert_eq!(front("{{#A}}a{{/A}}{{#B}}b{{/B}}{{^C}}not c{{/C}}", &fields), "anot c");
        assert_eq!(front("{{#B}}{{#A}}no{{/A}}{{A}}{{/B}}end", &fields), "end");
        let cloze = sides("{{#c2}}two{{/c2}}{{^c1}}not one{{/c1}}", "", &fields, Some(2));
        assert_eq!(cloze.front, "twonot one");
        let deep = format!("{}x{}y", "{{#A}}".repeat(40), "{{/A}}".repeat(40));
        assert_eq!(front(&deep, &fields), "y");
        assert_eq!(front("{{A}} {{ never", &fields), "x {{ never");
    }

    #[test]
    fn fields_filters_and_special_fields() {
        let fields = [("Front", "<b>x</b> &amp;"), ("R", "日本[にほん] の 本[ほん]")];
        assert_eq!(front("{{front}}|{{Nothing}}|{{FrontSide}}", &fields), "<b>x</b> &amp;||");
        assert_eq!(front("{{text:Front}}", &fields), "x &amp;");
        assert_eq!(front("{{hint:Front}}{{mine:Front}}", &fields), "<b>x</b> &amp;".repeat(2));
        assert_eq!(front("{{tts en_US:Front}}{{type:Front}}", &fields), "");
        // The space that says where a word begins goes, as in Anki.
        assert_eq!(front("{{kana:R}}", &fields), "にほん のほん");
        assert_eq!(front("{{kanji:R}}", &fields), "日本 の本");
        assert_eq!(
            front("{{furigana:R}}", &fields),
            "<ruby><rb>日本</rb><rt>にほん</rt></ruby> の<ruby><rb>本</rb><rt>ほん</rt></ruby>"
        );
        assert_eq!(
            front("{{Tags}} {{Deck}} {{Subdeck}} {{Card}} {{Type}}{{CardFlag}}", &fields),
            "a b&lt; Top::Sub Sub Card 1 Basic"
        );
    }

    #[test]
    fn a_back_loses_the_front() {
        let fields = [("F", "cat"), ("B", "gato")];
        let back = |answer: &str| sides("{{F}}", answer, &fields, None).back;
        assert_eq!(back("{{FrontSide}}<hr id=answer>{{B}}"), "gato");
        assert_eq!(back("{{F}}<hr class=a id=\"answer\" />{{B}}"), "gato");
        assert_eq!(back("{{F}}<br>{{B}}"), "<br>gato");
        assert_eq!(back("{{F}}hedral"), "cathedral");
    }
}
