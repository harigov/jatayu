//! Holding a model's words to what the app found.
//!
//! The app chooses what a brief says and the model words it, a line for each entry,
//! tagged with the entry's id. Here every line is read against what is known of its
//! entry. A line that gives a time, a day, a figure or a name nothing says, that calls
//! something done which is not, that has a debt the wrong way round, or that scolds,
//! is replaced by the plain fact. So whichever model wrote it, what is in a brief is
//! true, and everything that was chosen is in it.
//!
//! The headings, the order, the numbering and what is said aloud are made here as
//! well, from the lines that were kept.

use super::list::{CLASH, day_words, time_words};
use super::occasions::ON_THEIR_LIST;
use super::parse::{plain, speakable_from};
use super::{Parsed, words};
use jatayu_core::brief::{
    BriefDigest, BriefEntry, BriefKind, BriefPart, BriefSection, BriefShape, DayKind, EntryKind,
};
use jatayu_core::mail::{frame, times};
use jatayu_core::text::{one_line, one_line_ellipsized, stems, without_accents};
use jatayu_core::zone::zone_of;
use jiff::civil::{Date, Time};
use std::collections::HashSet;

/// The longest one entry's line gets, and the most sentences of the day.
const LINE_WORDS: usize = 45;
const DAY_SENTENCES: usize = 5;
/// The most words of one that is only named, after the first few.
const FEW_WORDS: usize = 22;
/// How much of what somebody wrote the plain fact quotes.
const PLAIN_QUOTE: usize = 150;

/// What the person has said of how they want it, in their own words.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked {
    /// The brief's own paragraph asks for something besides, which is then left in.
    pub more: bool,
    /// They have told Jatayu how to be, which may be to speak another language.
    pub manner: bool,
    /// Their clock runs to twenty-four hours.
    pub hour24: bool,
}

/// The model's answer made into the brief that is kept.
///
/// What the model picked from the list becomes the digest's own pick, in its order.
pub fn finish(d: &mut BriefDigest, answer: Parsed, asked: Asked) -> Parsed {
    settle(d, &answer);
    let d = &*d;
    if (asked.more || asked.manner) && in_another_language(&answer) {
        return as_written(d, answer);
    }
    let today = d.day.unwrap_or_default();
    let shape: Vec<&str> = d.shape.iter().map(|s| s.fact.as_str()).collect();
    let around = Known::of(shape.iter().copied().chain([d.first_name.as_str()]), today);
    let written = Written::read(&answer.parts, d);

    let now = d.made_at.map(|at| at.to_zoned(zone_of(&d.zone)).time());
    let clock = Clock { today, now, hour24: asked.hour24 };
    // What the model wrote of an entry as far as it holds, and whether that is all of it.
    let said = |entry: &BriefEntry, most: usize| -> Option<(String, bool)> {
        let own =
            Known::of(entry.facts.iter().map(String::as_str).chain([entry.title.as_str()]), today);
        let wrong = |l: &str| fault(l, Some(entry), &own, &around, d);
        let mut line = within(&written.of(entry)?, most);
        if !gives_the_pronouns(&line.to_lowercase(), &own, &around) {
            line = by_name(&line, &entry.who);
        }
        match wrong(&line) {
            None => return Some((line, true)),
            Some(why) if !is_a_detail(why) => return None,
            Some(_) => {}
        }
        // The first sentence says what to do, and may be right where the next is not.
        let first = sentences(&line).into_iter().next()?;
        let part = first.split_once("; ").map(|(part, _)| ended(part));
        let who = first_name(&entry.who).to_lowercase();
        [Some(first), part]
            .into_iter()
            .flatten()
            .find(|l| (who.is_empty() || words_of(l).contains(&who)) && wrong(l).is_none())
            .map(|l| (l, false))
    };
    let line = |entry: &BriefEntry| match said(entry, LINE_WORDS) {
        Some((all, true)) => all,
        Some((first, false)) => plain_line(entry, &first, clock),
        None => plain_line(entry, &format!("**{}**", ended(&entry.title)), clock),
    };
    // One of several in a line, so a few words of one sentence.
    let briefly = |entry: &BriefEntry| {
        said(entry, FEW_WORDS)
            .map(|(l, _)| l.replace("**", "").trim().trim_end_matches(['.', ';']).to_string())
            .filter(|l| l.split_whitespace().count() <= FEW_WORDS && !l.contains(['\n', ';']))
            .unwrap_or_else(|| named_briefly(entry, clock))
    };
    let mut parts = vec![BriefPart::new(None, "", needs(d, line, briefly))];
    if let Some(part) = the_day(d, &answer.parts, &around, today) {
        parts.push(part);
    }
    if !d.worth.is_empty() {
        let body: Vec<String> = d.worth.iter().map(|e| format!("- {}", line(e))).collect();
        let section = BriefSection::Occasions;
        parts.push(BriefPart::new(Some(section), section.title(d.kind), body.join("\n")));
    }
    let digest = Known::of([super::DigestMarkdown::to_markdown(d).as_str()], today);
    for section in &d.extras {
        let Some(part) = answer.parts.iter().find(|p| p.section == Some(*section)) else {
            continue;
        };
        // How the day went is what was done in it.
        let done = *section == BriefSection::Review;
        let body = kept_sentences(&part.body, &digest, &around, d, done);
        // "Nothing to flag today" is a heading with nothing under it.
        let nothing = ["Nothing ", "No "].iter().any(|w| body.starts_with(w));
        if !body.is_empty() && !(nothing && body.lines().count() == 1) {
            parts.push(BriefPart::new(Some(*section), section.title(d.kind), body));
        }
    }
    parts.extend(upkeep(d));
    if asked.more {
        let more = |p: &&BriefPart| {
            !p.title.is_empty()
                && p.section.is_none_or(|s| !d.sections.contains(&s))
                && !p.body.trim().is_empty()
        };
        parts.extend(answer.parts.iter().filter(more).cloned());
    }
    parts.retain(|p| !p.body.trim().is_empty());

    let everything = Known::of(
        d.needs
            .iter()
            .chain(&d.next)
            .chain(&d.worth)
            .flat_map(|e| e.facts.iter().chain([&e.title]))
            .map(String::as_str)
            .chain(shape.iter().copied()),
        today,
    );
    let headline = one_line(answer.headline.trim());
    let headline = if headline.is_empty()
        || headline.split_whitespace().count() > 35
        || fault(&headline, None, &everything, &everything, d).is_some()
    {
        // By what was said of the first of them, where that holds.
        let first = d.needs.first().and_then(|e| said(e, LINE_WORDS));
        plain_headline(d, first.and_then(|(l, _)| sentences(&l).into_iter().next()), asked.hour24)
    } else {
        headline
    };
    let spoken = format!("{}{}", greeting(d), speakable_from(&headline, &parts));
    Parsed { headline, parts, spoken }
}

/// How many of the list a brief tells in full, and how many more it names.
pub(super) fn room(d: &BriefDigest) -> (usize, usize) {
    // With little that presses there is still room for a few things.
    const AT_LEAST: usize = 3;
    let list = d.needs.len() + d.next.len() + d.more.len();
    let full = match d.day_kind {
        DayKind::Working => d.needs.len().max(AT_LEAST).min(list),
        _ if d.kind == BriefKind::Weekly => d.needs.len().max(AT_LEAST).min(list),
        _ => d.needs.len(),
    };
    (full, d.next.len().min(list - full))
}

/// Let the model's pick of the list stand, and its order. With the whole list in front
/// of it, it knows better than a rule does what somebody would be sorry to miss; and it
/// forgets more than a rule does, so what has to be said is put back.
fn settle(d: &mut BriefDigest, answer: &Parsed) {
    let (full, few) = room(d);
    // News is not owed, so it is not counted among what was left out.
    let owed = |of: &[BriefEntry]| of.iter().filter(|e| e.kind != EntryKind::News).count();
    let named = owed(&d.needs) + owed(&d.next);
    let picked: Vec<String> =
        Written::read(&answer.parts, d).lines.into_iter().map(|(id, _)| id).collect();
    let at = |e: &BriefEntry| picked.iter().position(|id| *id == e.id).unwrap_or(usize::MAX);
    let mut list = std::mem::take(&mut d.needs);
    list.append(&mut d.next);
    list.append(&mut d.more);
    // What was not picked stays in the app's order, after what was.
    list.sort_by_key(at);
    let mut next = list.split_off(full);
    next.sort_by_key(|e| (!e.must, at(e)));
    next.truncate(few.max(next.iter().filter(|e| e.must).count()));
    d.left_out = (d.left_out as usize + named).saturating_sub(owed(&list) + owed(&next)) as u32;
    (d.needs, d.next) = (list, next);
}

/// How much there has to be of an answer to say what language it is in.
const TELLING_CHARS: usize = 120;

/// Whether the answer is not in English, which is all that can be checked here.
fn in_another_language(answer: &Parsed) -> bool {
    let mut text = answer.headline.clone();
    for part in &answer.parts {
        text.push(' ');
        text.push_str(&part.body);
    }
    text.chars().count() >= TELLING_CHARS && frame::language(&text) != Some("en")
}

/// A brief in the language its person asked for: every check here reads English, and
/// a line replaced by the app's own would be in the wrong language. So it is kept as
/// it was written, without the tags.
fn as_written(d: &BriefDigest, answer: Parsed) -> Parsed {
    let untagged = |body: &str| {
        let lines = body.lines().map(|line| match tagged(bare(line.trim())) {
            Some((_, rest)) => format!("- {rest}"),
            None => line.to_string(),
        });
        lines.collect::<Vec<_>>().join("\n")
    };
    let mut parts: Vec<BriefPart> = answer
        .parts
        .iter()
        .map(|p| BriefPart { body: untagged(&p.body), ..p.clone() })
        .filter(|p| !p.body.trim().is_empty())
        .collect();
    parts.extend(upkeep(d));
    let spoken = speakable_from(&answer.headline, &parts);
    Parsed { headline: answer.headline, parts, spoken }
}

/// What Money and Health have to say, which no model saw.
fn upkeep(d: &BriefDigest) -> Option<BriefPart> {
    if d.upkeep.is_empty() {
        return None;
    }
    let body: Vec<String> = d.upkeep.iter().map(|e| format!("- {}.", e.title)).collect();
    let mut part = BriefPart::new(None, "Renewals and refills", body.join("\n"));
    part.private = true;
    Some(part)
}

// ---- what the model wrote, by entry -----------------------------------------

/// The lines of an answer, by the entry each is about.
struct Written {
    lines: Vec<(String, String)>,
}

impl Written {
    fn read(parts: &[BriefPart], d: &BriefDigest) -> Written {
        let mut lines: Vec<(String, String)> = Vec::new();
        for part in parts {
            // Whether the last tagged line is still going on.
            let mut open = false;
            for raw in part.body.lines() {
                let line = raw.trim();
                if line.is_empty() {
                    open = false;
                    continue;
                }
                let bullet = bare(line);
                if let Some((id, rest)) = tagged(bullet) {
                    lines.push((really_about(rest, &id, d).unwrap_or(id), one_line(rest)));
                    open = true;
                } else if bullet.len() < line.len() {
                    // Somebody who forgot the tag still wrote about something.
                    open = false;
                    if let Some(entry) = about(bullet, d) {
                        lines.push((entry.id.clone(), one_line(bullet)));
                        open = true;
                    }
                } else if open && let Some((_, last)) = lines.last_mut() {
                    last.push(' ');
                    last.push_str(line);
                }
            }
        }
        Written { lines }
    }

    fn of(&self, entry: &BriefEntry) -> Option<String> {
        self.lines
            .iter()
            .find(|(id, line)| *id == entry.id && !line.is_empty())
            .map(|(_, line)| line.clone())
    }
}

/// A line without the bullet or the number in front of it.
fn bare(line: &str) -> &str {
    let rest = line.trim_start_matches(['-', '*', '+', '\u{2022}']);
    if rest.len() < line.len() && rest.starts_with(' ') {
        return rest.trim();
    }
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    if digits.len() < line.len()
        && line.len() - digits.len() <= 2
        && let Some(rest) = digits.strip_prefix(['.', ')'])
    {
        return rest.trim();
    }
    line
}

/// The tag a line begins with, and the rest of it: "[n1] ...", "**[n1]** ...".
fn tagged(line: &str) -> Option<(String, &str)> {
    let open = line.find('[').filter(|at| *at <= 4)?;
    let close = open + line[open..].find(']')?;
    let id = line[open + 1..close].trim().to_lowercase();
    let number = id.strip_prefix(['n', 'w'])?;
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let bold_tag = line[..open].contains("**");
    let mut rest = line[close + 1..].trim_start();
    if bold_tag && rest.starts_with("**") {
        rest = rest[2..].trim_start();
    } else if bold_tag {
        // "**[n1] Reply to Ana.** ..." keeps its bold.
        return Some((id, rest));
    }
    Some((id, rest.trim_start_matches([':', '-', '\u{2013}', '\u{2014}']).trim_start()))
}

/// The one entry an untagged line is about, by the words of its title.
fn about<'a>(line: &str, d: &'a BriefDigest) -> Option<&'a BriefEntry> {
    let said: HashSet<String> = stems(line).into_iter().collect();
    every_entry(d)
        .map(|e| (in_common(e, &said), e))
        .filter(|(n, _)| *n >= 2)
        .max_by_key(|(n, _)| *n)
        .map(|(_, e)| e)
}

/// The entry a line is about where that is plainly not the one it is tagged as. A small
/// model that leaves one out goes on counting, and every tag after it is one off.
fn really_about(line: &str, id: &str, d: &BriefDigest) -> Option<String> {
    let said: HashSet<String> = stems(line).into_iter().collect();
    let tagged = every_entry(d).find(|e| e.id == id).map_or(0, |e| in_common(e, &said));
    let other = every_entry(d).max_by_key(|e| in_common(e, &said))?;
    let shared = in_common(other, &said);
    // One word is enough where it is all there is: "Call Amma".
    let enough = shared >= 2 || shared == 1 && stems(&other.title).len() == 1;
    (enough && shared > 2 * tagged).then(|| other.id.clone())
}

fn every_entry(d: &BriefDigest) -> impl Iterator<Item = &BriefEntry> {
    d.needs.iter().chain(&d.next).chain(&d.more).chain(&d.worth)
}

/// How many words of what `entry` is called are in `said`.
fn in_common(entry: &BriefEntry, said: &HashSet<String>) -> usize {
    let title: HashSet<String> =
        stems(&format!("{} {}", entry.who, entry.title)).into_iter().collect();
    title.intersection(said).count()
}

// ---- the parts --------------------------------------------------------------

/// What needs them, numbered, and how much more there is.
fn needs(
    d: &BriefDigest,
    line: impl Fn(&BriefEntry) -> String,
    briefly: impl Fn(&BriefEntry) -> String,
) -> String {
    let mut out: Vec<String> =
        d.needs.iter().enumerate().map(|(i, e)| format!("{}. {}", i + 1, line(e))).collect();
    let covers =
        d.sections.contains(&BriefSection::Tasks) || d.sections.contains(&BriefSection::Mail);
    if !d.next.is_empty() {
        let before = if out.is_empty() { "On your list" } else { "After those" };
        let after: Vec<String> = d.next.iter().map(briefly).collect();
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push(ended(&format!("{before}: {}", after.join("; "))));
    }
    let closing = match d.day_kind {
        _ if !covers => String::new(),
        DayKind::Quiet if d.needs.is_empty() => "Nothing needs you. It can all wait.".into(),
        DayKind::Quiet => "Everything else can wait.".into(),
        DayKind::Off if d.kind != BriefKind::Weekly && d.needs.is_empty() => {
            match super::choosing::back_to_work(d) {
                Some(day) => {
                    format!("Nothing from work needs you before {}.", day.strftime("%A"))
                }
                None => "Nothing from work needs you.".into(),
            }
        }
        _ if d.needs.is_empty() && d.next.is_empty() && d.left_out == 0 => match d.kind {
            BriefKind::Weekly => "Nothing has to be settled this week.".into(),
            BriefKind::Evening => "Nothing needs you before tomorrow.".into(),
            _ => "Nothing needs you today.".into(),
        },
        _ => match d.left_out {
            0 => String::new(),
            1 => "One more was left out of this brief.".into(),
            n => format!("{n} more were left out of this brief."),
        },
    };
    if !closing.is_empty() {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push(closing);
    }
    out.join("\n")
}

/// The day, or the days: the model's sentences that hold, and what has to be said of
/// it whether or not the model said so.
fn the_day(d: &BriefDigest, parts: &[BriefPart], around: &Known, today: Date) -> Option<BriefPart> {
    if d.shape.is_empty() {
        return None;
    }
    let weekly = d.kind == BriefKind::Weekly;
    let section = if weekly { BriefSection::Week } else { BriefSection::Schedule };
    let days: HashSet<Date> =
        d.shape.iter().filter_map(|s| s.day).filter(|day| *day != today).collect();
    let many = days.len() > 1 || weekly;
    let title = match d.off_until {
        Some(last) if weekend(d.ahead.unwrap_or(today), last) => "The weekend".to_string(),
        Some(last) if d.ahead.is_some_and(|a| a < last) => "Your days off".to_string(),
        _ => section.title(d.kind).to_string(),
    };
    let wrote = parts
        .iter()
        .filter(|p| matches!(p.section, Some(BriefSection::Schedule | BriefSection::Week)))
        .map(|p| p.body.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let sentences = sentences(&wrote);
    let known = Known::of(
        d.shape.iter().map(|s| s.fact.as_str()).chain(
            d.needs.iter().flat_map(|e| e.facts.iter().chain([&e.title])).map(String::as_str),
        ),
        today,
    );
    let held: Vec<&String> = sentences
        .iter()
        .filter(|s| fault(s, None, &known, around, d).is_none())
        .take(DAY_SENTENCES)
        .collect();
    // Half of it wrong is not worth mending.
    let body = if many {
        day_by_day(d, &wrote, &known, around, today)
    } else if held.is_empty() || held.len() * 2 < sentences.len() {
        let said = d.shape.iter().filter(|s| !s.plain.is_empty());
        said.map(|s| s.plain.clone()).collect::<Vec<_>>().join(" ")
    } else {
        let said = held.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
        let unsaid = d.shape.iter().filter(|s| s.must && !says_it(&said, &s.fact));
        let mut lines: Vec<String> = unsaid.map(|s| s.plain.clone()).collect();
        lines.push(said);
        lines.join(" ")
    };
    Some(BriefPart::new(Some(section), title, body))
}

/// Whether `first` to `last` is a Saturday and a Sunday.
fn weekend(first: Date, last: Date) -> bool {
    use jiff::civil::Weekday::{Saturday, Sunday};
    first.weekday() == Saturday && last.weekday() == Sunday && (last - first).get_days() == 1
}

/// Whether `text` says what has to be said: every time of day in `fact`.
fn says_it(text: &str, fact: &str) -> bool {
    let wanted = hours(fact);
    let said = hours(text);
    !wanted.is_empty() && wanted.iter().all(|t| said.contains(t))
}

/// Whether a line about what `who` owes them has them owe it to `who`: "Tell Yesenia
/// whether you can come", of a party they are giving.
fn turns_it_round(line: &str, who: &str) -> bool {
    let words: Vec<&str> =
        line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.iter().any(|w| matches!(*w, "remind" | "reminder" | "nudge" | "chase" | "again")) {
        return false;
    }
    let first = who.split_whitespace().next().unwrap_or_default().to_lowercase();
    let to_them = |pair: &[&str]| {
        matches!(pair[0], "tell" | "give" | "send" | "answer" | "show") && pair[1] == first
    };
    let starts = words.first().is_some_and(|w| matches!(*w, "send" | "answer" | "reply"));
    let owed = ["needs your", "wants your", "waits for you", "waiting for your", "waiting on you"];
    starts
        || !first.is_empty() && words.windows(2).take(6).any(to_them)
        || owed.iter().any(|w| line.contains(w))
}

/// The days of a brief about several, each in a line: as the model said it where that
/// holds for that day, and as the app would where it does not or is missing.
fn day_by_day(d: &BriefDigest, wrote: &str, known: &Known, around: &Known, today: Date) -> String {
    let mut days: Vec<Option<Date>> = Vec::new();
    for s in &d.shape {
        if !days.contains(&s.day) {
            days.push(s.day);
        }
    }
    let lines: Vec<(String, String)> = wrote
        .lines()
        .map(|l| bare(l.trim()))
        .filter(|l| !l.is_empty())
        .map(|l| (plain(l).to_lowercase(), l.to_string()))
        .collect();
    let mut out: Vec<String> = Vec::new();
    let mut used = vec![false; lines.len()];
    for day in days {
        let mine: Vec<&BriefShape> = d.shape.iter().filter(|s| s.day == day).collect();
        let at: HashSet<(i8, i8)> = mine.iter().flat_map(|s| hours(&s.fact)).collect();
        let name = match day {
            Some(day) if day == today && d.kind == BriefKind::Evening => "tonight".to_string(),
            Some(day) => day.strftime("%A").to_string().to_lowercase(),
            None => String::new(),
        };
        // Two Sundays in a week are told in their order.
        let said = (0..lines.len())
            .find(|&i| !used[i] && !name.is_empty() && lines[i].0.starts_with(&name))
            .filter(|&i| {
                used[i] = true;
                let line = &lines[i].1;
                hours(line).iter().all(|t| at.contains(t))
                    && sentences(line).iter().all(|s| fault(s, None, known, around, d).is_none())
            })
            .map(|i| lines[i].1.clone());
        let unsaid = |s: &&&BriefShape| match &said {
            Some(line) => s.must && !says_it(line, &s.fact),
            None => true,
        };
        out.extend(
            mine.iter()
                .filter(unsaid)
                .filter(|s| !s.plain.is_empty())
                .map(|s| format!("- {}", s.plain)),
        );
        out.extend(said.map(|line| format!("- {line}")));
    }
    out.join("\n")
}

/// The sentences of `body` that hold, in its own lines. `done` is whether it tells what
/// was done, which nothing on the list says.
fn kept_sentences(
    body: &str,
    known: &Known,
    around: &Known,
    d: &BriefDigest,
    done: bool,
) -> String {
    let mut out = Vec::new();
    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let bullet = bare(line);
        let mark = if bullet.len() < line.len() { "- " } else { "" };
        let held: Vec<String> = sentences(bullet)
            .into_iter()
            .filter(|s| match fault(s, None, known, around, d) {
                None => true,
                Some(wrong) => done && wrong == CALLS_IT_DONE,
            })
            .collect();
        if !held.is_empty() {
            out.push(format!("{mark}{}", held.join(" ")));
        }
    }
    out.join("\n")
}

/// What stands before a name with a point after it.
const TITLES: &[&str] = &["Dr", "Mr", "Mrs", "Ms", "Mx", "Prof", "St", "vs", "No", "Ex"];

/// `text` in sentences, a line at a time, without bullets. An abbreviation's point
/// ("9 a.m. sharp") ends none.
pub(super) fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines().map(|l| bare(l.trim())).filter(|l| !l.is_empty()) {
        let mut from = 0;
        let chars: Vec<(usize, char)> = line.char_indices().collect();
        for (n, &(at, c)) in chars.iter().enumerate() {
            let next: Option<char> = chars[n + 1..]
                .iter()
                .map(|(_, c)| *c)
                .find(|c| !matches!(c, '*' | '\u{201d}' | '"'));
            let after =
                chars[n + 1..].iter().map(|(_, c)| *c).find(|c| !c.is_whitespace() && *c != '*');
            let ends = matches!(c, '.' | '!' | '?')
                && next.is_none_or(char::is_whitespace)
                && after.is_none_or(|c| !c.is_lowercase())
                && !line[from..at].ends_with(".m")
                && !line[from..at]
                    .rsplit([' ', '(', '*'])
                    .next()
                    .is_some_and(|w| TITLES.contains(&w))
                && line[from..at].split_whitespace().count() > 1;
            if ends {
                // The closing stars belong to the sentence they close.
                let mut end = at + c.len_utf8();
                while line[end..].starts_with(['*', '\u{201d}', '"']) {
                    end += line[end..].chars().next().map_or(1, char::len_utf8);
                }
                out.push(line[from..end].trim().to_string());
                from = end;
            }
        }
        if from < line.len() && !line[from..].trim().is_empty() {
            out.push(line[from..].trim().to_string());
        }
    }
    out
}

/// `line`, cut at the end of a sentence where it runs past `most` words.
fn within(line: &str, most: usize) -> String {
    let count = |s: &str| s.split_whitespace().count();
    if count(line) <= most {
        return line.to_string();
    }
    let mut out = String::new();
    for sentence in sentences(line) {
        if !out.is_empty() && count(&out) + count(&sentence) > most {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&sentence);
    }
    out
}

// ---- the plain fact ---------------------------------------------------------

/// The day and the hour a brief is made at.
#[derive(Clone, Copy)]
struct Clock {
    today: Date,
    now: Option<Time>,
    hour24: bool,
}

/// "Due today", "Due Friday, noon": as somebody would say it on the day. What is late
/// is said to have been due, and no more is made of it.
fn due(by: Date, time: Option<Time>, Clock { today, now, hour24 }: Clock) -> String {
    let days = (by - today).get_days();
    let gone = days < 0 || days == 0 && time.zip(now).is_some_and(|(time, now)| time < now);
    let mut when = match days {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        -6..=6 => by.strftime("%A").to_string(),
        _ => day_words(by),
    };
    if let Some(time) = time {
        when.push_str(&format!(", {}", time_words(time, hour24)));
    }
    if gone { format!("It was due {when}") } else { format!("Due {when}") }
}

/// How much of a title there is room for in a line of several.
const BRIEFLY: usize = 80;

/// "Order Kofi's cake (Wednesday)": one of several in a line.
fn named_briefly(entry: &BriefEntry, clock: Clock) -> String {
    let title = one_line_ellipsized(entry.title.trim().trim_end_matches('.'), BRIEFLY);
    let Some(by) = entry.by.filter(|_| !says_the_day(entry, clock.today)) else { return title };
    let due = due(by, entry.by_time, clock);
    match due.strip_prefix("Due ") {
        Some(when) => format!("{title} ({when})"),
        None => format!("{title} (was due {})", due.trim_start_matches("It was due ")),
    }
}

/// An entry as the app would say it: `first`, which is what to do, then by when, and
/// what they wrote.
fn plain_line(entry: &BriefEntry, first: &str, clock: Clock) -> String {
    let mut line = first.to_string();
    let says = |by: &Date| times::named(first, clock.today).iter().any(|n| n.day == *by);
    let written = !first.contains(entry.title.trim().trim_end_matches('.'));
    if let Some(by) =
        entry.by.filter(|by| if written { !says(by) } else { !says_the_day(entry, clock.today) })
    {
        line.push_str(&format!(" {}.", due(by, entry.by_time, clock)));
    }
    if let Some(clash) = entry.facts.iter().find_map(|f| f.strip_prefix(CLASH)) {
        line.push_str(&format!(" {clash}"));
    }
    if let Some(when) = entry.facts.iter().find_map(|f| f.strip_prefix("When: ")) {
        line.push_str(&format!(" {when}"));
    }
    if !entry.quote.trim().is_empty() {
        let quote = one_line_ellipsized(&entry.quote, PLAIN_QUOTE);
        line.push_str(&format!(" \u{201c}{quote}\u{201d}"));
    }
    line
}

/// `title` with one mark at its end.
fn ended(title: &str) -> String {
    let title = title.trim().trim_end_matches('.');
    let point = if title.ends_with(['?', '!', '\u{2026}']) { "" } else { "." };
    format!("{title}{point}")
}

/// Whether `entry`'s title gives the day it is due already, and nothing is lost by not
/// saying it again: "tomorrow" is more than "Wednesday" is.
fn says_the_day(entry: &BriefEntry, today: Date) -> bool {
    let near = |by: Date| (by - today).get_days() <= 1;
    entry.by.is_some_and(|by| {
        entry.by_time.is_none()
            && !near(by)
            && times::named(&entry.title, today).iter().any(|n| n.day == by)
    })
}

/// The headline where the model's does not hold.
fn plain_headline(d: &BriefDigest, said: Option<String>, hour24: bool) -> String {
    let today = d.day.unwrap_or_default();
    let first = said.map(|l| format!("First: {l}")).or_else(|| {
        d.needs.first().map(|e| {
            let due = e
                .by
                .filter(|by| e.kind != EntryKind::Occasion && *by >= today)
                .filter(|_| !says_the_day(e, today))
                .map(|by| format!(" {}.", due(by, e.by_time, Clock { today, now: None, hour24 })))
                .unwrap_or_default();
            format!("First: **{}**{due}", ended(&e.title))
        })
    });
    let leave = d
        .shape
        .iter()
        .find(|s| s.must && s.day == d.ahead.or(d.day) && s.plain.starts_with("Leave by"))
        .map(|s| s.plain.clone());
    match (d.day_kind, first) {
        (DayKind::Quiet, _) => {
            leave.unwrap_or_else(|| "A quiet day. Everything else can wait.".into())
        }
        (DayKind::Off, None) if d.kind != BriefKind::Weekly => match d.off_until {
            Some(last) if weekend(d.ahead.unwrap_or(last), last) => "The weekend is yours.".into(),
            _ => "A day off, and nothing needs you.".into(),
        },
        (_, Some(first)) => first,
        (_, None) => match d.kind {
            BriefKind::Weekly => "An open week.".into(),
            BriefKind::Evening => "Nothing is waiting for tomorrow.".into(),
            _ => "Nothing needs you today.".into(),
        },
    }
}

/// "Good morning, Sam.": by the clock, on the day it is made.
fn greeting(d: &BriefDigest) -> String {
    let hour = d.made_at.map(|at| at.to_zoned(zone_of(&d.zone)).hour());
    let time = match (hour, d.kind) {
        (Some(0..=11), _) | (None, BriefKind::Morning | BriefKind::Weekly) => "morning",
        (Some(12..=16), _) => "afternoon",
        _ => "evening",
    };
    match d.first_name.trim() {
        "" => format!("Good {time}.\n\n"),
        name => format!("Good {time}, {name}.\n\n"),
    }
}

// ---- what a line may say ----------------------------------------------------

/// What is known, taken apart into what a line can get wrong.
struct Known {
    hours: HashSet<(i8, i8)>,
    days: HashSet<Date>,
    figures: HashSet<String>,
    words: HashSet<String>,
    /// The times that are marked taken.
    taken: HashSet<(i8, i8)>,
}

impl Known {
    fn of<'a>(facts: impl IntoIterator<Item = &'a str>, today: Date) -> Known {
        let mut known = Known {
            hours: HashSet::new(),
            days: HashSet::new(),
            figures: HashSet::new(),
            words: HashSet::new(),
            taken: HashSet::new(),
        };
        for fact in facts {
            let hours = hours(fact);
            if fact.contains("TAKEN") {
                known.taken.extend(hours.iter().copied());
            }
            known.hours.extend(hours);
            known.days.extend(times::named(fact, today).iter().map(|n| n.day));
            known.figures.extend(times::figures(fact));
            known.words.extend(words_of(fact));
        }
        known
    }
}

/// The times of day in `text`, on a twelve hour clock: "3 pm" and "15:00" are one, and
/// a line that says "at 3" of either is right.
fn hours(text: &str) -> HashSet<(i8, i8)> {
    times::clock_times_and_limits(text).into_iter().map(|t| (t.hour() % 12, t.minute())).collect()
}

fn words_of(text: &str) -> HashSet<String> {
    text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '\'' | '\u{2019}')))
        .map(name_of)
        .filter(|w| !w.is_empty())
        .collect()
}

/// A word in lower case, without the 's of what is somebody's.
fn name_of(word: &str) -> String {
    // "Bà ngoại" is who a task calls "ba ngoai".
    let word = without_accents(word).to_lowercase().replace('\u{2019}', "'");
    let word = word.trim_matches('\'');
    word.strip_suffix("'s").unwrap_or(word).to_string()
}

/// Words that say something was done, which only a fact can.
const DONE: &[&str] = &[
    "done",
    "sent",
    "booked",
    "paid",
    "confirmed",
    "finished",
    "signed",
    "submitted",
    "ordered",
    "arranged",
    "sorted",
    "settled",
    "canceled",
    "cancelled",
    "resolved",
    "approved",
    "replied",
    "answered",
    "filed",
    "scheduled",
    "agreed",
];
/// What before one of them says that it was, and what says that it was not.
const WAS: &[&str] = &[
    "is", "are", "was", "were", "has", "have", "been", "already", "it's", "you", "you've", "they",
];
const NOT_YET: &[&str] = &[
    "not", "to", "needs", "need", "once", "until", "if", "get", "unless", "before", "when",
    "hasn't", "isn't", "haven't", "wasn't", "never", "nothing", "want", "wants", "should", "must",
    "can", "be", "nobody", "no", "whether", "after", "still", "what",
];

/// What in the facts says that somebody waits, or wants something.
const WAITS: &[&str] =
    &["wait", "waits", "waiting", "ask", "asks", "asked", "need", "needs", "want", "wants"];

/// What says of somebody that they are a he, and what that they are a she.
const HE: (&[&str], &[&str]) = (
    &["he", "him", "his", "he's", "he'll", "himself"],
    &[
        "mr",
        "husband",
        "father",
        "dad",
        "daddy",
        "papa",
        "brother",
        "son",
        "uncle",
        "nephew",
        "grandfather",
        "grandpa",
        "grandson",
        "boyfriend",
        "boy",
        "man",
    ],
);
const SHE: (&[&str], &[&str]) = (
    &["she", "her", "hers", "she's", "she'll", "herself"],
    &[
        "mrs",
        "ms",
        "miss",
        "wife",
        "mother",
        "mom",
        "mommy",
        "mum",
        "mama",
        "amma",
        "sister",
        "daughter",
        "aunt",
        "auntie",
        "niece",
        "grandmother",
        "grandma",
        "granddaughter",
        "girlfriend",
        "girl",
        "woman",
    ],
);

/// Whether every "he" and "she" of `line` is one the facts give. A name gives none.
fn gives_the_pronouns(line: &str, own: &Known, around: &Known) -> bool {
    let said = words_of(line);
    [HE, SHE].iter().all(|(pronouns, says_so)| {
        let given = |w: &&str| own.words.contains(*w) || around.words.contains(*w);
        !pronouns.iter().any(|w| said.contains(*w))
            || pronouns.iter().any(&given)
            || says_so.iter().any(given)
    })
}

/// `line` with `who`, whom it is about, named where it has a "he" or a "she", and
/// "their" for a "his". What people go by is not to be guessed, and the rest of the line
/// may well be right. One that may be somebody else's is left, to be found.
fn by_name(line: &str, who: &str) -> String {
    let whole: Vec<String> = words_of(who).into_iter().collect();
    let first = first_name(who);
    let said = words_of(line);
    let some = |of: &[&str]| of.iter().any(|w| said.contains(*w));
    // "His mother has asked; she ...": two people, and no telling which.
    let two = some(HE.0) && some(SHE.0) || some(HE.1) || some(SHE.1);
    let words: Vec<&str> = line.split(' ').collect();
    let mut last_name = String::new();
    let mut out: Vec<String> = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let letters = word.trim_matches(|c: char| !c.is_alphanumeric());
        let begins =
            i == 0 || out[i - 1].trim_end_matches('*').ends_with(['.', '!', '?', ':', ';']);
        let lower = letters.to_lowercase().replace('\u{2019}', "'");
        let theirs = last_name.is_empty() || whole.contains(&last_name);
        let named = (!first.is_empty() && !two && theirs).then_some(first);
        let next = words.get(i + 1).map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()));
        let ends = word.ends_with(|c: char| !c.is_alphanumeric() && c != '*');
        // "They" goes with a verb that is the same for one and for many.
        let same_verb = next.is_some_and(|n| {
            n.ends_with("ed")
                || matches!(
                    n,
                    "will"
                        | "would"
                        | "can"
                        | "could"
                        | "may"
                        | "might"
                        | "must"
                        | "should"
                        | "had"
                        | "did"
                        | "said"
                        | "wrote"
                )
        });
        let instead = match lower.as_str() {
            "he" | "she" if same_verb => Some("they".into()),
            "he" | "she" => named.map(str::to_string),
            "he's" | "she's" => named.map(|n| format!("{n}\u{2019}s")),
            "he'll" | "she'll" => named.map(|n| format!("{n} will")),
            "him" => Some("them".into()),
            "his" => Some("their".into()),
            "hers" => Some("theirs".into()),
            "himself" | "herself" => Some("themself".into()),
            "her" if ends || next.is_none_or(|n| AFTER_THEM.contains(&n)) => Some("them".into()),
            "her" => Some("their".into()),
            _ => None,
        };
        match instead {
            Some(instead) => {
                let capital = letters.starts_with(char::is_uppercase);
                let instead = if capital { upper_first(&instead) } else { instead };
                out.push(word.replacen(letters, &instead, 1));
            }
            None => {
                // A name is somebody's, or something's. What a sentence begins with is one
                // where it does something ("Linnea says"), and is a verb elsewhere.
                let after = words.get(i + 1).copied().unwrap_or_default();
                let does = ["will", "wrote", "said", "and"].contains(&after)
                    || after.ends_with('s') && after.starts_with(char::is_lowercase);
                let person = |name: &String| {
                    (!begins || does)
                        && letters.chars().any(char::is_lowercase)
                        && !FEASTS.iter().any(|f| f.contains(&name.as_str()))
                };
                if let Some(name) = names(&format!("a {word}")).pop().filter(person) {
                    last_name = name;
                }
                out.push((*word).to_string());
            }
        }
    }
    out.join(" ")
}

/// What somebody goes by: the first of their names, after a "Dr.".
fn first_name(who: &str) -> &str {
    who.split_whitespace().find(|w| !TITLES.contains(&w.trim_end_matches('.'))).unwrap_or_default()
}

/// What follows a "her" that is somebody and not something of hers.
const AFTER_THEM: &[&str] = &[
    "a", "about", "after", "again", "an", "and", "as", "at", "back", "before", "by", "first",
    "for", "from", "how", "if", "in", "on", "or", "so", "that", "the", "this", "to", "today",
    "tomorrow", "until", "what", "when", "where", "whether", "which", "who", "why", "with", "you",
    "your",
];

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// One feast by the names people write of it in: a mail about "Natal" is about Christmas.
const FEASTS: &[&[&str]] = &[
    &["christmas", "xmas", "natal", "navidad", "natale", "no\u{eb}l", "noel", "weihnachten"],
    &["thanksgiving"],
    &["easter", "pascua", "p\u{e1}scoa", "pasqua", "p\u{e2}ques", "ostern"],
];

/// What nobody wants to be told by whoever looks after them.
const SCOLDS: &[&str] = &[
    "overdue by",
    "days overdue",
    "days late",
    "weeks overdue",
    "months overdue",
    "neglect",
    "been too long",
    "been a while",
    "days since",
    "weeks since",
    "months since",
    "you forgot",
    "you missed",
    "haven't called",
    "haven't spoken",
    "haven't seen",
    "have not called",
    "have not spoken",
    "not caught up",
    "haven't caught up",
    "let it slip",
    "falling behind",
    "you failed",
    "still haven't",
];

/// Words after which a day is a last one.
const LAST_DAY: &[&str] =
    &["by", "due", "before", "closes", "expires", "until", "deadline", "ends", "till"];

/// Whether `part` of a line calls a time good that something is on at.
fn offers_taken(part: &str, own: &Known) -> bool {
    let lower = part.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().join(" ");
    let suits = ["free", "open", "works", "suits", "available", "say yes"]
        .iter()
        .any(|w| words.contains(w));
    let clash =
        ["taken", "clash", "not free", "isn't free", "conflict", "overlap", "busy", "doesn't work"]
            .iter()
            .any(|w| lower.contains(w));
    suits && !clash && hours(part).iter().any(|t| own.taken.contains(t))
}

/// Whether what is wrong with a line is one thing it says, and the rest may be right. One
/// that has somebody wait who does not has not understood what it is about.
fn is_a_detail(wrong: &str) -> bool {
    wrong.contains("nothing says") || wrong.contains("nothing gives") || wrong == CALLS_IT_DONE
}

/// The last thing looked for in a line about nothing on the list.
const CALLS_IT_DONE: &str = "it calls something done";

/// What is wrong with `line`, or `None` when all of it holds. `own` is what is known
/// of what it is about, and `around` of the day it is said on.
fn fault(
    line: &str,
    entry: Option<&BriefEntry>,
    own: &Known,
    around: &Known,
    d: &BriefDigest,
) -> Option<&'static str> {
    let today = d.day.unwrap_or_default();
    let text = plain(line);
    if text.split_whitespace().count() < 2 {
        return Some("it says nothing");
    }
    let lower = text.to_lowercase().replace('\u{2019}', "'");
    if SCOLDS.iter().any(|s| lower.contains(s)) {
        return Some("it scolds");
    }
    // The person has never seen one.
    if lower.contains("the digest") {
        return Some("it speaks of what it was given");
    }
    if lower.contains("nothing shows") || lower.contains("nothing says") {
        return Some("it makes a point of what is not known");
    }
    if d.day_kind == DayKind::Quiet && words::is_hard(&text) {
        return Some("it says why the day is a hard one");
    }
    if let Some(by) = entry.and_then(|e| e.by).filter(|by| *by < today) {
        let due = format!("due {}", by.strftime("%A")).to_lowercase();
        if lower.contains(&due)
            && !["was", "were"].iter().any(|w| lower.contains(&format!("{w} {due}")))
        {
            return Some("a day gone by, said as one to come");
        }
    }
    if entry.is_some_and(|e| e.waits && turns_it_round(&lower, &e.who)) {
        return Some("it turns round who waits for whom");
    }
    let somebody_waits = ["waiting on you", "waiting for you", "waits for you", "waits on you"];
    if entry.is_some_and(|e| e.kind != EntryKind::Reply)
        && somebody_waits.iter().any(|w| lower.contains(w))
        && !WAITS.iter().any(|w| own.words.contains(*w))
    {
        return Some("it has somebody wait who does not");
    }
    if entry.is_some_and(|e| e.facts.iter().any(|f| f.starts_with(ON_THEIR_LIST)))
        && ["nothing is on your list", "not on your list", "isn't on your list"]
            .iter()
            .any(|w| lower.contains(w))
    {
        return Some("it says nothing is on a list that has it");
    }
    if !gives_the_pronouns(&lower, own, around) {
        return Some("a he or a she that nothing gives");
    }
    let said = hours(&text);
    if said.iter().any(|t| !own.hours.contains(t) && !around.hours.contains(t)) {
        return Some("a time nothing says");
    }
    // "3:30 is free; 2:00 is your class": each is said of its own time.
    if sentences(&text).iter().flat_map(|s| s.split("; ")).any(|part| offers_taken(part, own)) {
        return Some("it offers a time that is taken");
    }
    if times::figures(&text).iter().any(|f| !own.figures.contains(f) && !around.figures.contains(f))
    {
        return Some("a figure nothing says");
    }
    for named in times::named(&text, today) {
        let dated = named.words.chars().any(|c| c.is_ascii_digit());
        // "since the 10th" is the one gone by.
        let bare = !named.words.to_lowercase().split(' ').any(|w| MONTHS.contains(&w));
        let same = |day: &Date| {
            *day == named.day
                || (!dated && day.weekday() == named.day.weekday())
                || (dated && bare && day.day() == named.day.day())
        };
        let last = is_last_day(&lower, &named.words.to_lowercase());
        let known = own.days.iter().any(same) || (!last && around.days.iter().any(same));
        // To do it today or tomorrow is advice, and needs nobody to have said so.
        let near =
            (named.day - today).get_days() <= 1 && !dated && !last && !says_weekday(&named.words);
        if !known && !near {
            return Some("a day nothing says");
        }
    }
    let known = |n: &str| own.words.contains(n) || around.words.contains(n);
    let same_feast = |n: &str| FEASTS.iter().any(|f| f.contains(&n) && f.iter().any(|w| known(w)));
    if names(line).iter().any(|n| !known(n) && !same_feast(n)) {
        return Some("a name nothing says");
    }
    if says_done(&lower, own) {
        return Some(CALLS_IT_DONE);
    }
    let entry = entry?;
    let who = entry.who.split_whitespace().next().unwrap_or_default().to_lowercase();
    let has = |phrases: &[String]| phrases.iter().any(|p| lower.contains(p.as_str()));
    let wrong_way = !who.is_empty()
        && match entry.kind {
            EntryKind::Reply => has(&[
                format!("chase {who}"),
                format!("nudge {who}"),
                format!("remind {who}"),
                format!("{who} owes you"),
                format!("waiting for {who} to answer"),
                format!("waiting for {who} to reply"),
                format!("waiting on {who}"),
                format!("{who} hasn't answered"),
                format!("{who} hasn't replied"),
            ]),
            EntryKind::Nudge => has(&[
                format!("reply to {who}"),
                format!("answer {who}"),
                format!("get back to {who}"),
                format!("{who} is waiting"),
                format!("{who} waits for"),
                format!("you owe {who}"),
            ]),
            _ => false,
        };
    wrong_way.then_some("the debt is the wrong way round")
}

fn says_weekday(words: &str) -> bool {
    let lower = words.to_lowercase();
    ["mon", "tue", "wed", "thu", "fri", "sat", "sun"].iter().any(|d| lower.contains(d))
}

/// Whether the day `named` stands after a word that makes it the last one.
fn is_last_day(line: &str, named: &str) -> bool {
    let Some(at) = line.find(named) else { return false };
    let first = named.split_whitespace().next().unwrap_or_default();
    let before = line[..at].split_whitespace().rev().take(2);
    LAST_DAY.contains(&first)
        || before
            .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
            .any(|w| LAST_DAY.contains(&w))
}

/// The capitalised words of `line` that are not there because a sentence begins.
fn names(line: &str) -> Vec<String> {
    const PLAIN: &[&str] =
        &["i", "i'll", "i'm", "i've", "i'd", "am", "pm", "ok", "a", "today", "tomorrow", "tonight"];
    let mut out = Vec::new();
    let mut begins = true;
    for word in line.split_whitespace() {
        let letters = word.trim_matches(|c: char| !c.is_alphanumeric());
        // Bold and quotes open something of their own, which begins with a capital.
        let opens = word.starts_with(['*', '\u{201c}', '"', '(', '[']);
        let first = letters.chars().next();
        if first.is_some_and(char::is_uppercase) && !begins && !opens {
            for piece in letters.split(['-', '/', '&']) {
                let name = name_of(piece);
                let calendar =
                    says_weekday(&name) && name.ends_with("day") || MONTHS.contains(&name.as_str());
                if piece.chars().next().is_some_and(char::is_uppercase)
                    && !PLAIN.contains(&name.as_str())
                    && !calendar
                {
                    out.push(name);
                }
            }
        }
        if !letters.is_empty() {
            let end = word.trim_end_matches(['*', '\u{201d}', '"', ')']);
            begins = end.ends_with(['.', '!', '?', ':', ';', '\u{2014}']) && !end.ends_with(".m.");
        }
    }
    out
}

const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
];

/// Whether `line` calls something done that nothing known of it does.
fn says_done(line: &str, own: &Known) -> bool {
    let words: Vec<&str> = line
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().enumerate().any(|(i, w)| {
        if !DONE.contains(w) || own.words.contains(*w) {
            return false;
        }
        let before = &words[i.saturating_sub(4)..i];
        // Their own mail that waits for an answer was sent.
        if *w == "sent" && before.last() == Some(&"you") && own.words.contains("wrote") {
            return false;
        }
        before.last().is_some_and(|w| WAS.contains(w))
            && !before.iter().any(|w| NOT_YET.contains(w))
    })
}

/// What a day is called where a line names it: for the digest's text.
pub(super) fn day_heading(day: Date, today: Date) -> String {
    match (day - today).get_days() {
        0 => format!("Today, {}", day_words(day)),
        1 => format!("Tomorrow, {}", day_words(day)),
        _ => day_words(day),
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::parse;
    use super::*;
    use jiff::civil::date;

    /// Tuesday 17 November 2026, 7:10 in the morning.
    fn digest() -> BriefDigest {
        let mut reply = BriefEntry::new(
            EntryKind::Reply,
            "thread:1",
            "Answer Dana Kowalczyk about the Joliet call",
        );
        reply.id = "n1".into();
        reply.who = "Dana Kowalczyk".into();
        reply.by = Some(date(2026, 11, 18));
        reply.facts = vec![
            "Dana Kowalczyk wrote Monday, 4:12 pm: Can you do Wednesday at 3:30 pm for the Joliet call?".into(),
            "On the calendar: Wednesday 3:30 pm to 5 pm, Appointment. TAKEN".into(),
        ];
        reply.quote = "Can you do Wednesday at 3:30 pm for the Joliet call?".into();
        let mut task = BriefEntry::new(EntryKind::Task, "task:1", "Send the 4,200 load count");
        task.id = "n2".into();
        task.by = Some(date(2026, 11, 17));
        task.facts = vec!["To do: Send the 4,200 load count, due Tuesday".into()];
        let mut person = BriefEntry::new(EntryKind::Person, "person:1", "Ring Joanna");
        person.id = "w1".into();
        person.who = "Joanna".into();
        person.facts = vec!["Joanna: last in touch in October. The baby came on the 2nd.".into()];
        let shape = |fact: &str, plain: &str, must| BriefShape {
            day: Some(date(2026, 11, 17)),
            fact: fact.into(),
            plain: plain.into(),
            must,
        };
        BriefDigest {
            kind: BriefKind::Morning,
            day: Some(date(2026, 11, 17)),
            ahead: Some(date(2026, 11, 17)),
            first_name: "Priya".into(),
            sections: vec![BriefSection::Tasks, BriefSection::Mail, BriefSection::Schedule],
            needs: vec![reply, task],
            worth: vec![person],
            left_out: 3,
            shape: vec![
                shape("9 am to 9:30 am, Ops standup with Terrence", "Ops standup at 9 am.", false),
                shape(
                    "Leave by 11:20 am for the dentist",
                    "Leave by 11:20 am for the dentist.",
                    true,
                ),
            ],
            ..BriefDigest::default()
        }
    }

    fn finished(d: &BriefDigest, answer: &str) -> Parsed {
        finish(&mut d.clone(), parse(answer), Asked::default())
    }

    fn body(p: &Parsed, section: Option<BriefSection>) -> String {
        p.parts.iter().find(|x| x.section == section).map(|x| x.body.clone()).unwrap_or_default()
    }

    #[test]
    fn words_that_hold_are_kept_and_the_app_numbers_and_closes_the_list() {
        let d = digest();
        let p = finished(
            &d,
            "# Dana needs a yes or no on Wednesday\n\n\
             - [n2] **Send the 4,200 load count** today, before the standup.\n\
             - [n1] **Tell Dana the Joliet call can\u{2019}t be Wednesday at 3:30**: that time is taken.\n\n\
             ## Today {schedule}\nStandup with Terrence at 9. Leave by 11:20 for the dentist.\n\n\
             ## Worth doing {occasions}\n- [w1] Ring Joanna and ask after the baby.\n",
        );
        assert_eq!(p.headline, "Dana needs a yes or no on Wednesday");
        assert_eq!(
            body(&p, None),
            "1. **Send the 4,200 load count** today, before the standup.\n\
             2. **Tell Dana the Joliet call can\u{2019}t be Wednesday at 3:30**: that time is taken.\n\n\
             3 more were left out of this brief."
        );
        assert_eq!(
            body(&p, Some(BriefSection::Schedule)),
            "Standup with Terrence at 9. Leave by 11:20 for the dentist."
        );
        assert_eq!(
            body(&p, Some(BriefSection::Occasions)),
            "- Ring Joanna and ask after the baby."
        );
        assert!(p.spoken.starts_with("Good morning, Priya."), "{}", p.spoken);
    }

    #[test]
    fn whatever_is_left_out_or_wrong_is_said_plainly() {
        let d = digest();
        let p = finished(&d, "# Brief");
        let needs = body(&p, None);
        assert!(
            needs.starts_with("1. **Answer Dana Kowalczyk about the Joliet call.** Due tomorrow."),
            "{needs}"
        );
        assert!(needs.contains("\n2. **Send the 4,200 load count.**"), "{needs}");
        assert!(body(&p, Some(BriefSection::Schedule)).contains("Leave by 11:20 am"));
        assert_eq!(body(&p, Some(BriefSection::Occasions)), "- **Ring Joanna.**");
        assert!(p.headline.starts_with("First: **Answer Dana Kowalczyk"), "{}", p.headline);
        // A time to leave by is said even where the model forgot it.
        let p = finished(&d, "# Brief\n\n## Today {schedule}\nThe standup is at 9.");
        assert_eq!(
            body(&p, Some(BriefSection::Schedule)),
            "Leave by 11:20 am for the dentist. The standup is at 9."
        );
    }

    #[test]
    fn a_line_is_held_to_what_is_known_of_what_it_is_about() {
        let d = digest();
        let today = d.day.unwrap();
        let of = |e: &BriefEntry| {
            Known::of(e.facts.iter().map(String::as_str).chain([e.title.as_str()]), today)
        };
        let around = Known::of(d.shape.iter().map(|s| s.fact.as_str()), today);
        let (dana, count, joanna) = (&d.needs[0], &d.needs[1], &d.worth[0]);
        let said =
            |entry: &BriefEntry, line: &str| fault(line, Some(entry), &of(entry), &around, &d);
        for (entry, line, why) in [
            (
                dana,
                "**Say yes to Dana**: Wednesday at 3:30 is free.",
                "it offers a time that is taken",
            ),
            (dana, "Tell Dana you can do Wednesday at 2:15.", "a time nothing says"),
            (dana, "Answer Dana by Friday.", "a day nothing says"),
            (dana, "Remind Dana about the Joliet call.", "the debt is the wrong way round"),
            (dana, "Answer Dana about the call with Halvorsen.", "a name nothing says"),
            (count, "Send the 5,100 load count.", "a figure nothing says"),
            (count, "The load count was sent.", "it calls something done"),
            (joanna, "Ring Joanna: it has been too long, been a while.", "it scolds"),
            (joanna, "Joanna.", "it says nothing"),
        ] {
            assert_eq!(said(entry, line), Some(why), "{line}");
        }
        for (entry, line) in [
            (
                dana,
                "**Tell Dana no for Wednesday at 3:30**, which is taken, and offer another time.",
            ),
            (dana, "Dana needs an answer about the Joliet call. Do it before the 9 am standup."),
            (count, "**Send the load count** (4,200) today, once it is confirmed."),
            (joanna, "Ring Joanna tonight. Ask how the baby is."),
        ] {
            assert_eq!(said(entry, line), None, "{line}");
        }
    }

    #[test]
    fn a_hard_day_never_says_why_and_offers_nothing_to_read_but_what_must_be_done() {
        let mut d = digest();
        d.day_kind = DayKind::Quiet;
        d.needs.clear();
        d.worth.clear();
        d.left_out = 4;
        let p =
            finished(&d, "# The funeral is at 11\n\n## Today {schedule}\nThe funeral is at 11:20.");
        assert_eq!(p.headline, "Leave by 11:20 am for the dentist.");
        assert_eq!(body(&p, None), "Nothing needs you. It can all wait.");
        assert!(!p.spoken.to_lowercase().contains("funeral"), "{}", p.spoken);
    }

    #[test]
    fn an_untagged_line_finds_its_entry_and_a_tag_is_read_in_bold() {
        let d = digest();
        let answer =
            "# Brief\n\n1. Answer Dana about the Joliet call.\n2. **[n2]** Send the load count.";
        let needs = body(&finished(&d, answer), None);
        assert!(
            needs.starts_with("1. Answer Dana about the Joliet call.\n2. Send the load count."),
            "{needs}"
        );
        assert_eq!(tagged("**[n2] Send it.** Now."), Some(("n2".into(), "Send it.** Now.")));
        assert_eq!(tagged("[Joliet] call"), None);
    }

    #[test]
    fn what_money_and_health_say_is_marked_private_and_read_out() {
        let mut d = digest();
        d.upkeep = vec![BriefEntry::new(
            EntryKind::Occasion,
            "refill:1",
            "Refill Levothyroxine: about 3 days left",
        )];
        let p = finished(&d, "# Brief");
        let private: Vec<_> = p.parts.iter().filter(|x| x.private).collect();
        assert_eq!(private.len(), 1);
        assert_eq!(private[0].body, "- Refill Levothyroxine: about 3 days left.");
        assert!(p.spoken.contains("Levothyroxine"), "{}", p.spoken);
    }

    #[test]
    fn a_brief_in_the_language_they_asked_for_is_left_in_it() {
        let d = digest();
        let answer = "# Heute zuerst die Antwort an Ana.\n\n\
            - [n1] **Antworte Ana**, sie wartet auf die Zahlen und braucht sie bis Mittag.\n\n\
            ## Dein Tag\n\nUm neun ist das Gespräch mit dem Team, danach ist der Tag frei und du \
            hast Zeit für die Vorlage.";
        // Asked for with the brief, or of Jatayu altogether.
        let manner = Asked { manner: true, ..Asked::default() };
        let kept = finish(&mut d.clone(), parse(answer), manner);
        assert_eq!(kept, finish(&mut d.clone(), parse(answer), Asked { more: true, ..manner }));
        assert_eq!(kept.headline, "Heute zuerst die Antwort an Ana.");
        assert!(kept.parts[0].body.contains("- **Antworte Ana**, sie wartet"), "{kept:?}");
        assert!(kept.spoken.contains("danach ist der Tag frei"), "{}", kept.spoken);
        // Nobody asked for another language: what holds is said, in English.
        let kept = finished(&d, answer);
        assert!(!kept.parts[0].body.contains("wartet"), "{kept:?}");
    }

    #[test]
    fn a_part_nobody_chose_is_kept_only_when_they_asked_for_more() {
        let d = digest();
        let answer = "# Brief\n\n## A line of poetry\nHope is the thing with feathers.";
        let titles = |more| -> Vec<String> {
            let asked = Asked { more, manner: true, ..Asked::default() };
            finish(&mut d.clone(), parse(answer), asked)
                .parts
                .into_iter()
                .map(|x| x.title)
                .collect()
        };
        assert!(!titles(false).contains(&"A line of poetry".to_string()));
        assert!(titles(true).contains(&"A line of poetry".to_string()));
    }

    #[test]
    fn how_the_day_went_may_say_what_was_done() {
        let mut d = digest();
        d.extras = vec![BriefSection::Review];
        let answer =
            "# Brief\n\n## How today went {review}\nYou sent the numbers to Dana. You met Zelda.";
        let parts = finished(&d, answer).parts;
        let went = parts.iter().find(|p| p.section == Some(BriefSection::Review));
        assert_eq!(went.map(|p| p.body.as_str()), Some("You sent the numbers to Dana."));
    }

    #[test]
    fn a_few_things_with_nothing_before_them_are_not_after_anything() {
        let mut d = digest();
        d.day_kind = DayKind::Quiet;
        d.next = std::mem::take(&mut d.needs);
        let body = finished(&d, "# Brief").parts[0].body.clone();
        assert!(body.starts_with("On your list: "), "{body}");
    }

    #[test]
    fn who_waits_for_whom_is_never_turned_round() {
        let mut d = digest();
        let mut guest = BriefEntry::new(
            EntryKind::Nudge,
            "thread:9",
            "Yesenia Ocampo has not answered: Kofi is 5",
        );
        (guest.id, guest.who, guest.waits) = ("n3".into(), "Yesenia Ocampo".into(), true);
        guest.facts = vec!["They wrote: \u{201c}can your kiddo come on the 22nd?\u{201d}".into()];
        d.needs = vec![guest];
        let said = |line: &str| body(&finished(&d, &format!("# Brief\n\n- [n3] {line}")), None);
        let plain = said("**Tell Yesenia Ocampo whether Kofi can come.** She needs your answer.");
        assert!(plain.starts_with("1. **Yesenia Ocampo has not answered: Kofi is 5.**"), "{plain}");
        let plain = said("**Kofi is 5.** Yesenia needs your yes or no.");
        assert!(plain.starts_with("1. **Yesenia Ocampo has not answered"), "{plain}");
        let kept = said("**Ask Yesenia Ocampo again** whether they can come on the 22nd.");
        assert!(kept.starts_with("1. **Ask Yesenia Ocampo again**"), "{kept}");
    }

    #[test]
    fn a_wait_a_pronoun_and_an_empty_list_need_a_fact() {
        let mut d = digest();
        let mut task = BriefEntry::new(EntryKind::Task, "task:9", "Close Owen (offer dies Friday)");
        task.id = "n3".into();
        task.facts = vec!["Due Friday, November 20.".into()];
        let mut gift = BriefEntry::new(EntryKind::Occasion, "day:9", "Theo\u{2019}s birthday");
        gift.id = "n4".into();
        gift.facts = vec![format!("{ON_THEIR_LIST}Get Theo something, due Thursday")];
        d.needs = vec![task, gift];
        let said = |line: &str| body(&finished(&d, &format!("# Brief\n\n- {line}")), None);
        let plain = said("[n3] **Close Owen by Friday.** Owen is waiting on you for a yes.");
        assert!(!plain.contains("waiting on you"), "{plain}");
        let plain = said("[n3] **Close Owen by Friday.** He is the one to call.");
        assert!(!plain.contains("He is"), "{plain}");
        let kept = said("[n3] **Close Owen by Friday**, before the offer dies.");
        assert!(kept.contains("**Close Owen by Friday**, before"), "{kept}");
        let plain = said("[n4] **Get Theo something.** Nothing is on your list for it yet.");
        assert!(!plain.contains("Nothing is on your list"), "{plain}");
        // Whoever is a brother is a he.
        d.needs[0].facts.push("Owen is: Brother.".into());
        let said = |line: &str| body(&finished(&d, &format!("# Brief\n\n- {line}")), None);
        let kept = said("[n3] **Close Owen by Friday.** He is the one to call.");
        assert!(kept.contains("He is the one to call"), "{kept}");
    }

    #[test]
    fn a_line_tagged_one_off_is_of_the_entry_it_is_about() {
        let mut d = digest();
        let mut call = BriefEntry::new(EntryKind::Task, "task:3", "Call Amma");
        call.id = "n3".into();
        d.needs.push(call);
        let answer =
            "# Brief\n\n- [n2] **Call Amma today.**\n- [n3] **Send the load count, 4,200.**";
        let text = body(&finished(&d, answer), None);
        assert!(
            text.starts_with("1. **Call Amma today.**\n2. **Send the load count, 4,200.**"),
            "{text}"
        );
        // One word is shared with everything, and says nothing.
        assert_eq!(really_about("Answer the caterer.", "n1", &d), None);
    }

    #[test]
    fn an_hour_written_on_either_clock_is_the_same_hour() {
        assert_eq!(hours("Due today at 15:00"), hours("Due today at 3:00 pm"));
        assert!(!hours("15:00").is_empty());
    }

    #[test]
    fn a_free_hour_beside_a_taken_one_is_no_offer_of_it() {
        let own = Known::of(["2 pm to 3:15 pm, CE 231. TAKEN"], date(2026, 11, 17));
        assert!(
            offers_taken("2:00 is open", &own) && !offers_taken("take 3:30, which is open", &own)
        );
        let mut d = digest();
        d.needs[0].facts.push("They offer 5:30 pm.".into());
        let said = |line: &str| body(&finished(&d, &format!("# Brief\n\n- [n1] {line}")), None);
        let kept = said("**Answer Dana, and take 5:30, which is open.** 3:30 is an appointment.");
        assert!(kept.contains("take 5:30, which is open.** 3:30 is an appointment"), "{kept}");
    }

    #[test]
    fn a_guessed_he_is_told_by_name_and_what_does_not_hold_is_left_out_alone() {
        assert_eq!(
            by_name(
                "**Tell Marlene by Wednesday.** She needs it, and wants her figure.",
                "Marlene Getz"
            ),
            "**Tell Marlene by Wednesday.** Marlene needs it, and wants their figure."
        );
        assert_eq!(
            by_name("Ask her by Friday; she's away.", "Dr. Ana Ruiz"),
            "Ask them by Friday; Ana\u{2019}s away."
        );
        assert_eq!(
            by_name("Review Devon's change; he shows it.", ""),
            "Review Devon's change; he shows it."
        );
        assert!(
            by_name("Answer Paulo. His mother asks; she waits.", "Paulo Costa")
                .ends_with("she waits.")
        );

        assert_eq!(
            by_name(
                "Answer Marisa on the hearing. She also asks whether she will lose her home.",
                "Marisa Font"
            ),
            "Answer Marisa on the hearing. Marisa also asks whether they will lose their home."
        );
        let owen = by_name("Answer Owen by Friday. Linnea says yes; she is sure.", "Owen Reed");
        assert!(owen.ends_with("she is sure."), "it may be Linnea: {owen}");

        let mut d = digest();
        let mut reply = BriefEntry::new(EntryKind::Reply, "thread:9", "Answer Paulo Costa: Natal");
        (reply.id, reply.who) = ("n3".into(), "Paulo Costa".into());
        reply.quote = "Voc\u{ea}s v\u{ea}m no Natal?".into();
        reply.facts = vec!["Paulo Costa waits for an answer from them. Subject: Natal".into()];
        d.needs = vec![reply];
        let said = |line: &str| finished(&d, &format!("# Paulo at 4:00\n\n- [n3] {line}"));
        let kept = said("**Answer Paulo about Christmas.** He waits for it.");
        assert_eq!(
            body(&kept, None).lines().next(),
            Some("1. **Answer Paulo about Christmas.** Paulo waits for it.")
        );
        assert_eq!(sentences("Answer Dr. Pike on Ex. F. It is sealed.").len(), 2);
        // The hour is from nowhere, in the second sentence and in the headline.
        let kept = said("**Answer Paulo about Christmas.** The flight is at 4:00.");
        assert_eq!(
            body(&kept, None).lines().next(),
            Some(
                "1. **Answer Paulo about Christmas.** \u{201c}Voc\u{ea}s v\u{ea}m no Natal?\u{201d}"
            )
        );
        assert_eq!(kept.headline, "First: **Answer Paulo about Christmas.**");
    }

    #[test]
    fn each_of_several_days_is_told_with_its_own_hours() {
        let mut d = digest();
        (d.kind, d.off_until) = (BriefKind::Evening, Some(date(2026, 11, 19)));
        d.ahead = Some(date(2026, 11, 18));
        let on = |day: i8, fact: &str, plain: &str| BriefShape {
            day: Some(date(2026, 11, day)),
            fact: fact.into(),
            plain: plain.into(),
            must: false,
        };
        d.shape = vec![
            on(
                17,
                "Tonight: 5:00 pm to 10:00 pm, Dinner service",
                "Tonight: dinner service from 5 pm.",
            ),
            on(18, "Wednesday: 11:20 am, dentist", "**Wednesday.** Dentist at 11:20 am."),
            on(19, "Thursday: nothing is fixed; the day is open", "**Thursday.** The day is open."),
        ];
        let p = finished(
            &d,
            "# Two days off\n\n## Your days off {schedule}\n\
             - **Wednesday:** dentist at 11:20, then nothing.\n\
             - **Thursday:** dinner service from 5:00 to 10:00 pm.\n",
        );
        assert_eq!(
            body(&p, Some(BriefSection::Schedule)),
            "- Tonight: dinner service from 5 pm.\n\
             - **Wednesday:** dentist at 11:20, then nothing.\n\
             - **Thursday.** The day is open."
        );
    }

    #[test]
    fn sentences_end_where_they_end() {
        assert_eq!(
            sentences("- **Leave by 9 a.m. sharp.** Bring Dr. Owen\u{2019}s form. Then rest."),
            ["**Leave by 9 a.m. sharp.**", "Bring Dr. Owen\u{2019}s form.", "Then rest."]
        );
        assert_eq!(
            within("One two three. Four five six. Seven.", 6),
            "One two three. Four five six."
        );
    }

    #[test]
    fn a_weekend_is_called_one() {
        let mut d = digest();
        d.kind = BriefKind::Evening;
        d.day = Some(date(2026, 11, 13));
        d.ahead = Some(date(2026, 11, 14));
        d.off_until = Some(date(2026, 11, 15));
        d.day_kind = DayKind::Off;
        d.needs.clear();
        d.left_out = 0;
        d.shape = vec![
            BriefShape {
                day: d.ahead,
                fact: "Saturday 12 pm to 1 pm, Tasting with Meera".into(),
                plain: "Saturday: Tasting with Meera at 12 pm.".into(),
                must: false,
            },
            BriefShape {
                day: d.off_until,
                fact: "Sunday: nothing on".into(),
                plain: "Sunday is open.".into(),
                must: false,
            },
        ];
        let p = finished(&d, "# Brief");
        assert_eq!(p.headline, "The weekend is yours.");
        let part = p.parts.iter().find(|x| x.section == Some(BriefSection::Schedule)).unwrap();
        assert_eq!(part.title, "The weekend");
        assert_eq!(part.body, "- Saturday: Tasting with Meera at 12 pm.\n- Sunday is open.");
        assert!(body(&p, None).starts_with("Nothing from work needs you"));
    }
}
