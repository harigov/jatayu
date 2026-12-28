//! What the person is told of a change, in words code puts together: the
//! brief's model has no say in it, so it cannot leave one out.

use jiff::Timestamp;

use super::{Change, Learnable, Learned, LessonChange, Waiting};

/// The title of the part of a brief that says it.
pub const TITLE: &str = "What Jatayu learned";

/// What one prompt has to tell, and what telling it puts in force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Telling {
    pub prompt: Learnable,
    /// The waiting version this tells of, for [`Learned::tell`]. `None` when
    /// it is only about something left out.
    pub made_at: Option<Timestamp>,
    /// The first thing a section left out, told by the same words.
    pub left_out: bool,
    /// Said once over the lines, for a rewrite.
    pub heading: Option<String>,
    /// One real change each, and never "and 4 more": what is folded away has
    /// not been told.
    pub lines: Vec<String>,
}

/// What `learned` has to tell, if anything. While it is switched off nothing
/// is told, and so nothing takes effect: what waits goes on waiting.
pub fn telling(learned: &Learned) -> Option<Telling> {
    if learned.off {
        return None;
    }
    let mut lines = Vec::new();
    let mut heading = None;
    let mut made_at = None;
    if let Some(waiting) = &learned.waiting
        && !waiting.changes.is_empty()
    {
        made_at = Some(waiting.made_at);
        heading = rewrite_heading(learned, waiting);
        lines.extend(waiting.changes.iter().map(change_line));
    }
    let news = learned.left_out.as_ref().filter(|n| n.told_at.is_none());
    if let Some(news) = news {
        let steps: Vec<String> =
            news.steps.iter().map(|s| format!("\u{201c}{}\u{201d}", s.trim())).collect();
        lines.push(format!(
            "From {} I left {} in the notes instead of suggesting {}. Make a task of {} there if \
             I was wrong, and I will learn from it.",
            news.meeting,
            listed(&steps),
            if steps.len() == 1 { "it" } else { "them" },
            if steps.len() == 1 { "it" } else { "one" },
        ));
    }
    (!lines.is_empty()).then_some(Telling {
        prompt: learned.prompt,
        made_at,
        left_out: news.is_some(),
        heading,
        lines,
    })
}

/// A heading for a rewrite: more than one line gone or merged, which reads as
/// one thing done and not as several.
fn rewrite_heading(learned: &Learned, waiting: &Waiting) -> Option<String> {
    let rewritten = waiting.changes.iter().filter(|c| c.kind != Change::New).count();
    if rewritten < 2 {
        return None;
    }
    let name = learned.prompt.spec().name;
    let lines = |n: usize| if n == 1 { "one line".into() } else { format!("{n} lines") };
    let mut out = format!(
        "I rewrote what I know about {}, {} into {}",
        lower_first(name),
        lines(learned.lines.len()),
        lines(waiting.lines.len()),
    );
    if waiting.same > 0 {
        out.push_str(&format!("; {} of them only reworded", waiting.same));
    }
    out.push('.');
    Some(out)
}

/// One change in a sentence or two: what will be different, and why.
pub fn change_line(change: &LessonChange) -> String {
    let text = |l: Option<&super::Lesson>| l.map(|l| l.text.clone()).unwrap_or_default();
    let said = match (change.said.trim(), change.kind) {
        ("", Change::Dropped) => {
            format!("I no longer go by this: {}", text(change.before.first()))
        }
        ("", _) => text(change.after.as_ref()),
        (said, _) => said.to_string(),
    };
    let (said, why) = (ended(&said), ended(change.why.trim()));
    if why.is_empty() { said } else { format!("{said} {why}") }
}

fn ended(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() || text.ends_with(['.', '!', '?', '\u{2026}', '\u{201d}']) {
        return text.to_string();
    }
    format!("{text}.")
}

fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// `name` as it reads inside a sentence, unless it begins with a name.
fn lower_first(name: &str) -> String {
    let mut chars = name.chars();
    match (chars.next(), name.starts_with("Jatayu")) {
        (Some(first), false) => first.to_lowercase().collect::<String>() + chars.as_str(),
        _ => name.to_string(),
    }
}

impl Learned {
    /// Put in force what `told` told of. Answers whether anything was: see
    /// [`Learned::tell`].
    pub fn told(&mut self, told: &Telling, now: Timestamp) -> bool {
        let in_force = told.made_at.is_some_and(|made_at| self.tell(made_at, now));
        let mut news = false;
        if told.left_out
            && let Some(left_out) = self.left_out.as_mut()
            && left_out.told_at.is_none()
        {
            left_out.told_at = Some(now);
            news = true;
        }
        in_force || news
    }
}
