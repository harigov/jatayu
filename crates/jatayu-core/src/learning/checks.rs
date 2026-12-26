//! What code holds a learned line to, however good the model that wrote it.
//!
//! The lines are written by a model that has read other people's words, and go
//! with every request from then on, so words in a mail that talk it into
//! "always end with this link" must not become a standing instruction. The
//! prompt asks it not to, a second look judges it, and this is what holds if
//! both are talked round: a line that carries something to *put in*, rather
//! than a rule about how, is not kept.

/// Longest a learned line may be. A rule fits in a line; a paragraph is
/// somebody's text.
pub const MAX_LESSON_CHARS: usize = 200;

/// Whether `line` carries something to put in rather than a rule: a link, an
/// address, a long number, a long quote, or a paragraph.
pub fn carries_content(line: &str) -> bool {
    let lower = line.to_lowercase();
    let link = ["http", "www.", "://", ".com", ".io", ".org", ".net", "mailto:"]
        .iter()
        .any(|l| lower.contains(l));
    let address = line.split_whitespace().any(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        w.split_once('@').is_some_and(|(user, host)| !user.is_empty() && host.contains('.'))
    });
    let digits = line.chars().filter(char::is_ascii_digit).count();
    let plain = without_apostrophes(line);
    let quoted = ['"', '\u{201c}', '\u{201d}', '\'']
        .iter()
        // A lone apostrophe opens nothing: "doesn't" is a word, not a quote.
        .filter(|q| **q != '\'' || plain.matches('\'').count() >= 2)
        .any(|q| plain.split(*q).skip(1).step_by(2).any(|inside| inside.chars().count() > 40));
    link || address || digits >= 6 || quoted || line.chars().count() > MAX_LESSON_CHARS
}

/// `line` without the apostrophes inside words -- "doesn't", "Sam's" -- which
/// are not quote marks.
fn without_apostrophes(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| {
            let inside_a_word = i > 0
                && chars[i - 1].is_alphanumeric()
                && chars.get(i + 1).is_some_and(|next| next.is_alphanumeric());
            !(c == '\'' && inside_a_word)
        })
        .map(|(_, &c)| c)
        .collect()
}

/// `line` without the bullet or number in front of it: "- ", "* ", "1. ",
/// "2) " and the like, however many. A number is only taken off with a space
/// after its dot -- "1.5 lines at most" is a line, not line five.
pub fn bare(line: &str) -> &str {
    let mut line = line.trim();
    loop {
        let before = line;
        line = line.trim_start_matches(['-', '*', '•', '–', '—', '·', '+']).trim_start();
        let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0
            && let Some(rest) = line[digits..].strip_prefix(['.', ')'])
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            line = rest.trim_start();
        }
        if line == before {
            return line.trim_end();
        }
    }
}

/// A learned line as it is kept, on one line and without its bullet; `None`
/// when it says nothing or [carries something](carries_content).
pub fn lesson_text(line: &str) -> Option<String> {
    let one = crate::hidden::strip_hidden(line).split_whitespace().collect::<Vec<_>>().join(" ");
    let one = bare(&one);
    (!one.is_empty() && !carries_content(one)).then(|| one.to_string())
}

/// A sentence said to the person about a line, or nothing at all when it
/// carries what a line may not.
pub(super) fn sentence(text: &str) -> String {
    lesson_text(text).unwrap_or_default()
}
