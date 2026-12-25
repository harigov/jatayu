//! The days and times a message names, worked out from its words.
//!
//! "Could you do Thursday at 2?" is a question about a calendar, and a small
//! model gets it wrong in two places: which date Thursday is, and whether a line
//! saying `13:30-15:00` covers two o'clock. Both are arithmetic. So the words are
//! read here ([`named`]), looked up by [`super::availability::Schedule`], and the
//! model is told the answer; and what it then writes is read the same way, so
//! that a yes to a time that is taken can be caught before anybody sees it.
//!
//! It reads the ordinary ways of saying a day and a time in the languages
//! [`super::frame`] knows, and nothing clever. What it does not recognise it
//! leaves out, which leaves a message as it was before there was this: the whole
//! calendar is in the prompt as well.

use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Time, Weekday};

use super::clocks::{self, OnClock};

/// A day somebody named, with a time when they gave one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// As it was written, in one line: "Thursday at 2".
    pub words: String,
    pub day: Date,
    pub from: Option<Time>,
    /// Only when they gave an end: "2-3pm", "between 10 and 12".
    pub until: Option<Time>,
    /// The same hour in the other half of the day, where nothing says which was
    /// meant: "7:15" alone is breakfast or dinner. Neither is to be called free. With
    /// its day, which on another clock may not be `day`.
    pub or_else: Option<DateTime>,
    /// Whose clock the time was said to be on.
    pub clock: OnClock,
    /// The time is a last one ("by 5"), which only [`with_limits`] gives.
    pub limit: bool,
    /// The sentence it stands in, for telling a yes from a no.
    pub sentence: String,
}

const WEEKDAYS: &[(Weekday, &[&str])] = &[
    (
        Weekday::Monday,
        &["monday", "mon", "mondays", "måndag", "montag", "lunes", "segunda", "lundi", "maandag"],
    ),
    (
        Weekday::Tuesday,
        &["tuesday", "tue", "tues", "tisdag", "dienstag", "martes", "terça", "mardi", "dinsdag"],
    ),
    (
        Weekday::Wednesday,
        &[
            "wednesday",
            "wed",
            "weds",
            "onsdag",
            "mittwoch",
            "miércoles",
            "quarta",
            "mercredi",
            "woensdag",
        ],
    ),
    (
        Weekday::Thursday,
        &[
            "thursday",
            "thu",
            "thur",
            "thurs",
            "torsdag",
            "donnerstag",
            "jueves",
            "quinta",
            "jeudi",
            "donderdag",
        ],
    ),
    (
        Weekday::Friday,
        &["friday", "fri", "fredag", "freitag", "viernes", "sexta", "vendredi", "vrijdag"],
    ),
    (
        Weekday::Saturday,
        &["saturday", "sat", "lördag", "samstag", "sábado", "samedi", "sabato", "zaterdag"],
    ),
    (
        Weekday::Sunday,
        &["sunday", "sun", "söndag", "sonntag", "domingo", "dimanche", "domenica", "zondag"],
    ),
];

const MONTHS: &[&[&str]] = &[
    &["january", "jan", "januari", "januar", "enero", "janeiro", "janvier", "gennaio"],
    &["february", "feb", "februari", "februar", "febrero", "fevereiro", "février", "febbraio"],
    &["march", "mar", "mars", "märz", "marzo", "março", "maart"],
    &["april", "apr", "abril", "avril", "aprile"],
    &["may", "maj", "mai", "mayo", "maio", "maggio", "mei"],
    &["june", "jun", "juni", "junio", "junho", "juin", "giugno"],
    &["july", "jul", "juli", "julio", "julho", "juillet", "luglio"],
    &["august", "aug", "augusti", "agosto", "août", "augustus"],
    &["september", "sep", "sept", "septiembre", "setembro", "septembre", "settembre"],
    &["october", "oct", "oktober", "okt", "octubre", "outubro", "octobre", "ottobre"],
    &["november", "nov", "noviembre", "novembro", "novembre"],
    &["december", "dec", "dezember", "dez", "diciembre", "dezembro", "décembre", "dicembre"],
];

const TODAY: &[&str] = &[
    "today",
    "tonight",
    "idag",
    "ikväll",
    "heute",
    "hoy",
    "hoje",
    "aujourd'hui",
    "oggi",
    "vandaag",
];
const TOMORROW: &[&str] =
    &["tomorrow", "tmrw", "imorgon", "morgen", "mañana", "amanhã", "demain", "domani"];

/// Words before a bare number that make it an hour: "at 2", "kl 14", "às 15".
const AT: &[&str] = &[
    "at", "from", "between", "around", "about", "say", "kl", "um", "ab", "gegen", "las", "às",
    "as", "à", "alle", "om", "@", "after",
];
/// What a number before it counts, so that it is no hour: "about 10 minutes", "after 2
/// days", "say 5 people".
const COUNTED: &[&str] = &[
    "minutes",
    "minute",
    "mins",
    "min",
    "hours",
    "hour",
    "hrs",
    "days",
    "day",
    "nights",
    "weeks",
    "week",
    "months",
    "month",
    "years",
    "year",
    "people",
    "persons",
    "guests",
    "adults",
    "kids",
    "children",
    "percent",
    "pages",
    "miles",
    "km",
    "times",
    "more",
    "others",
    "of",
    "minuter",
    "timmar",
    "dagar",
    "veckor",
    "personer",
    "minuten",
    "stunden",
    "tage",
    "tagen",
    "wochen",
    "monate",
    "personen",
    "minutos",
    "días",
    "dias",
    "semanas",
    "personas",
    "pessoas",
    "jours",
    "semaines",
    "mois",
    "personnes",
    "dagen",
    "weken",
];

/// Words that make a time a limit rather than a time to meet: "by 5".
const LIMIT: &[&str] = &["by", "before", "until", "till", "til", "senast", "bis", "antes", "avant"];

/// Words that say a sentence turns a time down, or is not offering it.
const NOT: &[&str] = &[
    "not",
    "no",
    "can't",
    "cannot",
    "cant",
    "won't",
    "wont",
    "don't",
    "doesn't",
    "isn't",
    "unable",
    "unfortunately",
    "booked",
    "busy",
    "conflict",
    "clash",
    "taken",
    "tied",
    "away",
    "unavailable",
    "except",
    "instead",
    "rather",
    "than",
    "miss",
    "already",
    "if",
    "check",
    "whether",
    "until",
    "before",
    "after",
    "inte",
    "tyvärr",
    "upptagen",
    "nicht",
    "leider",
    "kein",
    "keine",
    "ocupado",
    "ocupada",
    "não",
    "pas",
    "non",
    "niet",
    "geen",
    "helaas",
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut start = None;
    // A full stop or colon between two digits belongs to a number, and so does
    // the apostrophe in "can't" to its word.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (i, &(at, c)) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|j| chars[j].1);
        let after = chars.get(i + 1).map(|c| c.1);
        let digits = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        let inside = c.is_alphanumeric()
            || c == '@'
            || (matches!(c, ':' | '.') && digits(before) && digits(after))
            || (matches!(c, '\'' | '\u{2019}')
                && before.is_some_and(char::is_alphabetic)
                && after.is_some_and(char::is_alphabetic));
        // "2pm" and "14h" are one word; "2" and "-" and "3pm" are three.
        match (inside, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                out.push(Token { text: &text[from..at], start: from, end: at });
                start = None;
            }
            _ => {}
        }
        if matches!(c, '-' | '\u{2013}' | '\u{2014}') {
            out.push(Token { text: "-", start: at, end: at + c.len_utf8() });
        }
    }
    if let Some(from) = start {
        out.push(Token { text: &text[from..], start: from, end: text.len() });
    }
    out
}

/// Every day `text` names, seen from `written`, the day it was written on, in
/// the order they come. The same day and time said twice is given once.
pub fn named(text: &str, written: Date) -> Vec<Named> {
    read(text, written, false)
}

/// The same, with the times that are a limit and not a time to meet: "leave by 3",
/// "by noon on Friday".
pub fn with_limits(text: &str, written: Date) -> Vec<Named> {
    read(text, written, true)
}

fn read(text: &str, written: Date, limits: bool) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    let mut last_day: Option<Date> = None;
    for sentence in sentences(text) {
        let tokens = tokens(sentence);
        let lower: Vec<String> =
            tokens.iter().map(|t| t.text.to_lowercase().replace('\u{2019}', "'")).collect();
        let slashed: Vec<bool> =
            tokens.windows(2).map(|t| &sentence[t[0].end..t[1].start] == "/").collect();
        let days = days_in(&lower, &slashed, written);
        let times = times_in(&tokens, &lower, &days, limits);
        let words = |from: usize, to: usize| {
            sentence[tokens[from].start..tokens[to].end]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut push = |named: Named| {
            let same =
                |n: &Named| n.day == named.day && n.from == named.from && n.clock == named.clock;
            if !out.iter().any(same) {
                out.push(named);
            }
        };
        // "2pm Thursday", "3pm on Friday": with nothing else between them, not a comma.
        let right_after = |time: &TimeAt, day: &DayAt| {
            day.at > time.to
                && matches!(
                    sentence[tokens[time.to].end..tokens[day.at].start].trim(),
                    "" | "on" | "this" | "next" | "på" | "am" | "el" | "na" | "op"
                )
        };
        let mut timed: Vec<usize> = Vec::new();
        for time in &times {
            // The day it stands right after, or right before; else the nearest before
            // it in the sentence, else the first after, else the last one the message
            // spoke of ("Thursday? 2 or 3 would suit").
            let before = days.iter().rposition(|d| d.to < time.at);
            let i = before
                .filter(|&i| days[i].to + 1 == time.at)
                .or_else(|| days.iter().position(|d| right_after(time, d)))
                .or(before)
                .or_else(|| days.iter().position(|d| d.at > time.to));
            timed.extend(i);
            let day = i.map(|i| &days[i]);
            let Some(date) = day.map(|d| d.date).or(last_day) else { continue };
            let from = day.map_or(time.at, |d| d.at.min(time.at));
            let to = day.map_or(time.to, |d| d.to.max(time.to));
            // Far apart, the words between them would be the sentence again.
            let said = if to - from <= 6 {
                words(from, to)
            } else {
                format!(
                    "{} … {}",
                    words(day.map_or(from, |d| d.at), day.map_or(from, |d| d.to)),
                    words(time.at, time.to)
                )
            };
            push(Named {
                words: said,
                day: date,
                from: Some(time.from),
                until: time.until,
                or_else: time.or_else.map(|other| date.to_datetime(other)),
                clock: time.clock.clone(),
                limit: time.limit,
                sentence: sentence.trim().to_string(),
            });
        }
        for (i, day) in days.iter().enumerate() {
            // A day with a time of its own has been given with it.
            if !timed.contains(&i) {
                push(Named {
                    words: words(day.at, day.to),
                    day: day.date,
                    from: None,
                    until: None,
                    or_else: None,
                    clock: OnClock::Unsaid,
                    limit: false,
                    sentence: sentence.trim().to_string(),
                });
            }
        }
        last_day = days.last().map(|d| d.date).or(last_day);
    }
    out
}

impl Named {
    /// This, on one of the two halves of the day it may be in.
    pub(super) fn only(&self, half: DateTime) -> Named {
        Named { day: half.date(), from: Some(half.time()), or_else: None, ..self.clone() }
    }

    /// Whether the sentence it stands in turns it down or leaves it open, as far
    /// as words tell: "Thursday at 2 doesn't work", "if 2 is taken". Asking is
    /// neither: "Could we do Thursday at 2?" offers it.
    ///
    /// Not by every "no" and "if": "No problem, Thursday at 2 works", "Thursday at 2,
    /// if that still suits" and "How about Thursday at 2 instead?" all offer it.
    pub fn turned_down(&self) -> bool {
        const NO_TROUBLE: &[&str] =
            &["problem", "problems", "worries", "need", "rush", "trouble", "bother", "hurry"];
        let lower: Vec<String> = tokens(&self.sentence)
            .iter()
            .map(|t| t.text.to_lowercase().replace('\u{2019}', "'"))
            .collect();
        let word = |i: usize| lower.get(i).map_or("", String::as_str);
        let a_time = |i: usize| {
            let w = word(i);
            w.starts_with(|c: char| c.is_ascii_digit())
                || matches!(w, "noon" | "midday" | "the" | "then")
                || weekday(w).is_some()
                || TODAY.contains(&w)
                || TOMORROW.contains(&w)
        };
        lower.iter().enumerate().any(|(i, w)| {
            let next = word(i + 1);
            NOT.contains(&w.as_str())
                && match w.as_str() {
                    "no" => !NO_TROUBLE.contains(&next),
                    "not" => !(next == "a" && NO_TROUBLE.contains(&word(i + 2))),
                    "if" => !matches!(next, "that" | "it" | "this" | "you" | "you're"),
                    "instead" => next == "of",
                    "rather" => next == "than",
                    "before" | "after" | "until" => a_time(i + 1),
                    _ => true,
                }
        })
    }
}

/// Whether `text`, written on `written`, says something else on a later `today`: it
/// says "tomorrow", or names a day that has come. "Thursday at 2" is good until
/// Thursday, and "this week" until the week is over.
pub fn out_of_date(text: &str, written: Date, today: Date) -> bool {
    const RELATIVE: &[&str] = &["yesterday", "tonight", "igår", "gestern", "ayer", "ontem", "hier"];
    if today <= written {
        return false;
    }
    let week = |day: Date| (day.iso_week_date().year(), day.iso_week_date().week());
    // "this morning", "later this week"
    let over = |what: &str| match what {
        "morning" | "afternoon" | "evening" => true,
        "week" | "weekend" => week(today) != week(written),
        "month" => today.first_of_month() != written.first_of_month(),
        _ => false,
    };
    let lower: Vec<String> = tokens(text).iter().map(|t| t.text.to_lowercase()).collect();
    let relative = lower.iter().enumerate().any(|(i, word)| {
        let word = word.as_str();
        [RELATIVE, TODAY, TOMORROW].iter().any(|of| of.contains(&word))
            || (word == "this" && lower.get(i + 1).is_some_and(|w| over(w)))
    });
    relative || named(text, written).iter().any(|n| n.day <= today)
}

/// Every time of day `text` gives, with a day or without: what a time in an
/// answer can have come from.
pub fn clock_times(text: &str) -> Vec<Time> {
    clocked(text).into_iter().flat_map(|t| [Some(t.from), t.until]).flatten().collect()
}

/// The same, with the times that are a limit: "by noon", "until 5".
pub fn clock_times_and_limits(text: &str) -> Vec<Time> {
    let mut out = Vec::new();
    for sentence in sentences(text) {
        let tokens = tokens(sentence);
        let lower: Vec<String> = tokens.iter().map(|t| t.text.to_lowercase()).collect();
        for time in times_in(&tokens, &lower, &[], true) {
            out.push(time.from);
            out.extend(time.until);
        }
    }
    out
}

/// A time of day, with a day or without, and whose clock it was said to be on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clocked {
    /// As it was written: "1:05 your time" gives "1:05".
    pub words: String,
    pub from: Time,
    pub until: Option<Time>,
    pub clock: OnClock,
    /// Which sentence of the text it stands in.
    pub sentence: usize,
}

/// Every time of day `text` gives, in the order they come.
pub fn clocked(text: &str) -> Vec<Clocked> {
    let mut out = Vec::new();
    for (i, sentence) in sentences(text).into_iter().enumerate() {
        let tokens = tokens(sentence);
        let lower: Vec<String> = tokens.iter().map(|t| t.text.to_lowercase()).collect();
        for time in times_in(&tokens, &lower, &[], false) {
            // Without the "at" before it.
            let first = time.at + usize::from(AT.contains(&lower[time.at].as_str()));
            out.push(Clocked {
                words: sentence[tokens[first].start..tokens[time.to].end].to_string(),
                from: time.from,
                until: time.until,
                clock: time.clock,
                sentence: i,
            });
        }
    }
    out
}

/// The figures in `text` that somebody must have been told: sums of money,
/// percentages and numbers of three digits or more, as bare digits. Small counts
/// and times of day are left out ("two of us", "in 20 minutes"), and years.
pub fn figures(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        let digit = |j: usize| chars.get(j).is_some_and(char::is_ascii_digit);
        while digit(i) || (matches!(chars.get(i), Some('.' | ',' | ':')) && digit(i + 1)) {
            i += 1;
        }
        let whole: String = chars[from..i].iter().collect();
        if whole.contains(':') {
            continue;
        }
        // "2,173.00" and "2173" are one figure; "2.5" is another than "25".
        let cents = whole.rfind(['.', ',']).filter(|at| whole.len() - at == 3);
        let (units, rest) = cents.map_or((whole.as_str(), ""), |at| whole.split_at(at));
        let rest = rest.trim_start_matches(['.', ',']);
        let mut bare: String = if units.matches(['.', ',']).count() == 1
            && units.rsplit(['.', ',']).next().is_some_and(|tail| tail.len() != 3)
        {
            units.replace(',', ".")
        } else {
            units.replace(['.', ','], "")
        };
        if rest.chars().any(|c| c != '0') {
            bare = format!("{bare}.{rest}");
        }
        let before = chars[..from].iter().rev().find(|c| !c.is_whitespace());
        let after: String = chars[i..].iter().skip_while(|c| **c == ' ').take(4).collect();
        let money = before.is_some_and(|c| "$€£¥₹".contains(*c))
            || after.starts_with(['%', '€', '£'])
            || after.starts_with("kr")
            || after.starts_with("dol")
            || after.starts_with("eur");
        let digits = bare.chars().filter(char::is_ascii_digit).count();
        let year = digits == 4 && (bare.starts_with("19") || bare.starts_with("20")) && !money;
        // "14.00" and "10.30" are hours in half of Europe, and "19.11" is a day.
        let two = |s: &str| s.parse::<u8>().ok().filter(|_| s.len() <= 2);
        let hour = !money
            && whole.split_once('.').is_some_and(|(a, b)| match (two(a), two(b)) {
                (Some(a), Some(b)) => {
                    (a <= 23 && b <= 55 && b % 5 == 0)
                        || ((1..=31).contains(&a) && (1..=12).contains(&b))
                }
                _ => false,
            });
        if (money || digits >= 3) && !year && !hour && !out.contains(&bare) {
            out.push(bare);
        }
    }
    out
}

/// The sentences of `text`, a new line ending one as a full stop does. A point
/// inside a number or after a single letter does not.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    let bytes = text.as_bytes();
    for (at, c) in text.char_indices() {
        let ends = match c {
            '\n' => true,
            '.' | '!' | '?' => bytes.get(at + 1).is_none_or(|b| b.is_ascii_whitespace()),
            _ => false,
        };
        // "a.m." and "p.m." have a stop and are not the end.
        let abbreviated = c == '.'
            && at >= 3
            && text.is_char_boundary(at - 3)
            && matches!(text[at - 3..at].to_lowercase().as_str(), "a.m" | "p.m");
        // Nor is the one of "St. Isabel's".
        let before = text[..at].rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or_default();
        let named = c == '.'
            && matches!(before, "St" | "Dr" | "Mr" | "Mrs" | "Ms" | "Prof")
            && text[at + 1..].trim_start_matches(' ').starts_with(char::is_alphabetic);
        if ends && !abbreviated && !named {
            let end = at + c.len_utf8();
            out.push(&text[from..end]);
            from = end;
        }
    }
    out.push(&text[from..]);
    out.into_iter().filter(|s| !s.trim().is_empty()).collect()
}

/// A day found in a sentence, and the tokens it takes up.
struct DayAt {
    date: Date,
    at: usize,
    to: usize,
}

fn weekday(word: &str) -> Option<Weekday> {
    WEEKDAYS.iter().find(|(_, names)| names.contains(&word)).map(|(day, _)| *day)
}

fn month(word: &str) -> Option<i8> {
    MONTHS.iter().position(|names| names.contains(&word)).map(|i| i as i8 + 1)
}

/// "19", "19th", "1st".
fn day_number(word: &str) -> Option<i8> {
    let digits = word.trim_end_matches(|c: char| c.is_alphabetic());
    let suffix = &word[digits.len()..];
    if !matches!(suffix, "" | "st" | "nd" | "rd" | "th" | "e" | "er") || digits.len() > 2 {
        return None;
    }
    digits.parse().ok().filter(|n| (1..=31).contains(n))
}

/// The next `day` of `month` from `written` on, or the last if that is near:
/// a message in November that says 3 October means the one that was.
fn dated(month: i8, day: i8, written: Date) -> Option<Date> {
    let this = Date::new(written.year(), month, day).ok()?;
    let days = (this - written).get_days();
    if days < -180 { Date::new(written.year() + 1, month, day).ok() } else { Some(this) }
}

/// The days a sentence names. `slashed` is whether a "/" stands after each word.
fn days_in(lower: &[String], slashed: &[bool], written: Date) -> Vec<DayAt> {
    let mut out = Vec::new();
    let word = |i: usize| lower.get(i).map_or("", String::as_str);
    let mut i = 0;
    while i < lower.len() {
        let before = i.checked_sub(1).map_or("", |j| lower[j].as_str());
        // "19 November", "19th of November", "Nov 19".
        let a_date = |i: usize| -> Option<(Date, usize)> {
            if let Some(m) = month(word(i)) {
                let n = day_number(word(i + 1))?;
                // "in May 10 of us": a number that is an hour or a count is rare enough.
                return Some((dated(m, n, written)?, i + 1));
            }
            let n = day_number(word(i))?;
            let link = usize::from(matches!(word(i + 1), "of" | "de"));
            let m = month(word(i + 1 + link))?;
            Some((dated(m, n, written)?, i + 1 + link))
        };
        if let Some((date, to)) = a_date(i) {
            out.push(DayAt { date, at: i, to });
            i = to + 1;
            continue;
        }
        // "once you've sat down with Denise", "an hour in the sun".
        let no_day = match word(i) {
            "sat" => {
                matches!(word(i + 1), "down" | "with" | "through" | "there" | "beside")
                    || matches!(before, "i" | "we" | "you" | "he" | "she" | "they" | "who")
            }
            "sun" => before == "the",
            _ => false,
        };
        if let Some(day) = weekday(word(i)).filter(|_| !no_day) {
            // Portuguese "segunda-feira"; and "Thursday 19 November", "Thursday,
            // Nov 19", "Thursday the 19th" are the date they give.
            let feira = if word(i + 1) == "-" && word(i + 2) == "feira" { 2 } else { 0 };
            let the =
                usize::from(matches!(word(i + 1 + feira), "the" | "den" | "der" | "el" | "dia"));
            let after = i + 1 + feira + the;
            if let Some((date, to)) = a_date(after) {
                out.push(DayAt { date, at: i, to });
                i = to + 1;
                continue;
            }
            // "Sun 11/29", "Sun 29/11": the way round that is a Sunday.
            let pair = day_number(word(after)).zip(day_number(word(after + 1)));
            if let Some((a, b)) = pair.filter(|_| slashed.get(after) == Some(&true))
                && let Some(date) = [(a, b), (b, a)]
                    .into_iter()
                    .filter_map(|(month, n)| dated(month, n, written))
                    .find(|d| d.weekday() == day)
            {
                out.push(DayAt { date, at: i, to: after + 1 });
                i = after + 2;
                continue;
            }
            let mut date = written;
            while date.weekday() != day || date == written {
                let Ok(next) = date.tomorrow() else { break };
                date = next;
            }
            // "Thursday the 19th", when that is a Thursday; and "Sun 29", where the number
            // is past any that is an hour of the clock.
            let number = day_number(word(after)).filter(|n| {
                let an_hour = matches!(
                    word(after + 1),
                    "-" | "to"
                        | "till"
                        | "til"
                        | "until"
                        | "bis"
                        | "tot"
                        | "h"
                        | "uhr"
                        | "uur"
                        | "o'clock"
                );
                the == 1 || (*n > 12 && !an_hour)
            });
            if let Some(n) = number
                && let Some(named) = the_nth(n, written).filter(|d| d.weekday() == day)
            {
                out.push(DayAt { date: named, at: i, to: after });
                i = after + 1;
                continue;
            }
            // "next Thursday" is the one in the week after this.
            if matches!(before, "next" | "nästa" | "nächsten" | "nächste" | "próximo" | "próxima")
                && same_week(date, written)
            {
                date = date.checked_add(7.days()).unwrap_or(date);
            }
            // One that was: "since Thursday", "last Friday".
            if !matches!(before, "last" | "since" | "every" | "i" | "förra" | "letzten" | "pasado")
            {
                out.push(DayAt { date, at: i, to: i + feira });
            }
            i += feira + 1;
            continue;
        }
        if TODAY.contains(&word(i)) {
            out.push(DayAt { date: written, at: i, to: i });
        } else if TOMORROW.contains(&word(i))
            // "guten Morgen", "am Morgen", "por la mañana" are the time of day.
            && !matches!(before, "guten" | "am" | "jeden" | "la" | "goede")
            && let Ok(date) = written.tomorrow()
        {
            out.push(DayAt { date, at: i, to: i });
        } else if before == "the"
            && word(i).ends_with(|c: char| c.is_alphabetic())
            && let Some(date) = day_number(word(i)).and_then(|n| the_nth(n, written))
        {
            out.push(DayAt { date, at: i, to: i });
        }
        i += 1;
    }
    out
}

/// "the 19th": this month's if it is still ahead, or next month's.
fn the_nth(n: i8, written: Date) -> Option<Date> {
    let this = Date::new(written.year(), written.month(), n).ok();
    match this.filter(|d| *d >= written) {
        Some(date) => Some(date),
        None => {
            let next = written.first_of_month().checked_add(1.month()).ok()?;
            Date::new(next.year(), next.month(), n).ok()
        }
    }
}

fn same_week(a: Date, b: Date) -> bool {
    let monday =
        |d: Date| d.checked_sub(i64::from(d.weekday().to_monday_zero_offset()).days()).unwrap_or(d);
    monday(a) == monday(b)
}

/// A time found in a sentence, and the tokens it takes up.
struct TimeAt {
    from: Time,
    until: Option<Time>,
    /// See [`Named::or_else`].
    or_else: Option<Time>,
    /// Nothing beside it says which half of the day it is in.
    unsaid: bool,
    clock: OnClock,
    /// See [`Named::limit`].
    limit: bool,
    at: usize,
    to: usize,
}

/// An hour as written: "2", "2:30", "14.00", "2pm", "14h".
#[derive(Clone, Copy)]
struct Clock {
    hour: i8,
    minute: i8,
    /// Said to be before or after noon.
    pm: Option<bool>,
    /// Only the nought in front says that it is before noon: "02:00", which in
    /// "02:00 - 04:00 PM" it is not.
    led: bool,
    /// Written as only a time is: with minutes, or am or pm, or an h.
    plain: bool,
    /// Tokens it took.
    used: usize,
}

fn clock(lower: &[String], i: usize) -> Option<Clock> {
    let word = lower.get(i)?.as_str();
    if matches!(word, "noon" | "midday") {
        return Some(Clock {
            hour: 12,
            minute: 0,
            pm: Some(true),
            led: false,
            plain: true,
            used: 1,
        });
    }
    let split = word.find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '.'));
    let (digits, suffix) = word.split_at(split.unwrap_or(word.len()));
    let (hour, minute) = match digits.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (h.parse().ok()?, Some(m.parse().ok()?)),
        Some(_) => return None,
        None => (digits.parse().ok()?, None),
    };
    let half = |s: &str| match s {
        "am" | "a" => Some(false),
        "pm" | "p" => Some(true),
        _ => None,
    };
    let mut used = 1;
    // "07:15" is off a clock of twenty-four hours.
    let mut led = half(suffix).is_none() && digits.starts_with('0') && hour > 0;
    let mut pm = half(suffix).or_else(|| led.then_some(false));
    let mut plain = minute.is_some() || half(suffix).is_some() || (suffix == "h" && hour >= 7);
    let next = lower.get(i + 1).map_or("", String::as_str);
    if suffix.is_empty() {
        if matches!(next, "am" | "pm") {
            pm = half(next);
            (plain, used, led) = (true, 2, false);
        } else if matches!(next, "a" | "p") && lower.get(i + 2).is_some_and(|m| m == "m") {
            pm = half(next);
            (plain, used, led) = (true, 3, false);
        } else if matches!(next, "o'clock" | "uhr" | "uur") {
            (plain, used) = (true, 2);
        }
    } else if half(suffix).is_none() && suffix != "h" {
        return None;
    }
    let minute = minute.unwrap_or(0);
    ((0..=23).contains(&hour) && (0..=59).contains(&minute)).then_some(Clock {
        hour,
        minute,
        pm,
        led,
        plain,
        used,
    })
}

impl Clock {
    /// The time of day meant. With nothing to say which half of the day, one to
    /// seven is the afternoon: nobody proposes three in the morning.
    fn time(self, pm: Option<bool>) -> Option<Time> {
        let hour = match self.pm.or(pm) {
            Some(true) if self.hour < 12 => self.hour + 12,
            Some(false) if self.hour == 12 => 0,
            None if (1..=7).contains(&self.hour) => self.hour + 12,
            _ => self.hour,
        };
        Time::new(hour, self.minute, 0, 0).ok()
    }
}

fn times_in(tokens: &[Token<'_>], lower: &[String], days: &[DayAt], limits: bool) -> Vec<TimeAt> {
    let mut out: Vec<TimeAt> = Vec::new();
    let word = |i: usize| lower.get(i).map_or("", String::as_str);
    let mut i = 0;
    while i < lower.len() {
        // Not the 19 of "19 November".
        if days.iter().any(|d| (d.at..=d.to).contains(&i)) {
            i += 1;
            continue;
        }
        let Some(mut first) = clock(lower, i) else {
            i += 1;
            continue;
        };
        let before = i.checked_sub(1).map_or("", |j| lower[j].as_str());
        let mut end = i + first.used;
        // "2-3pm", "10 to 12", "between 10 and 12".
        let ranged = matches!(
            word(end),
            "-" | "to" | "and" | "until" | "till" | "til" | "bis" | "och" | "y" | "e" | "a" | "und"
        );
        let mut second = ranged
            .then(|| clock(lower, end + 1))
            .flatten()
            .filter(|s| s.plain || first.plain || AT.contains(&before) || word(end) == "-");
        // In a range, a half that is said wins over one a nought in front suggests.
        if let Some(second) = &mut second {
            if first.led && !second.led && second.pm.is_some() {
                first.pm = None;
            } else if second.led && (!first.led || second.hour < first.hour) {
                second.pm = None;
            }
        }
        // As written, for "ET" is a clock and "et" is French.
        let after = end + second.map_or(0, |s| 1 + s.used);
        let after: Vec<&str> = tokens.iter().skip(after).take(4).map(|t| t.text).collect();
        let on = clocks::said_after(&after);
        let counts = after.first().is_some_and(|w| COUNTED.contains(&w.to_lowercase().as_str()));
        let limit = LIMIT.contains(&before);
        let is_time = first.plain
            || ((AT.contains(&before) || (limit && first.hour <= 12)) && !counts)
            // "6 your time", but "2 for you" is two of something.
            || (on != OnClock::Unsaid && !after[0].eq_ignore_ascii_case("for"))
            // "Thursday 2-3pm", "Thursday 2 or 3pm"
            || second.is_some_and(|s| s.plain)
            || (matches!(before, "or" | "and" | "eller" | "oder" | "ou" | "o")
                && out.last().is_some_and(|t| t.to + 2 == i));
        if !is_time || (limit && !limits) {
            i += 1;
            continue;
        }
        let from = first.time(second.and_then(|s| s.pm));
        // "11-1pm" runs from before noon.
        let until = second.and_then(|s| s.time(None));
        let from = match (from, until, first.pm) {
            (Some(from), Some(until), None) if from >= until => first.time(Some(false)),
            (from, _, _) => from,
        };
        let Some(from) = from else {
            i += 1;
            continue;
        };
        if let Some(second) = second {
            end += 1 + second.used;
        }
        let at = if AT.contains(&before) { i - 1 } else { i };
        // "between 10 and 12" is a stretch; "at 10 and 12" would be two times, and
        // a stretch covers both.
        let until = until.filter(|u| *u > from);
        let unsaid = first.pm.is_none()
            && second.is_none_or(|s| s.pm.is_none())
            && (1..=7).contains(&first.hour)
            && from.hour() == first.hour + 12;
        out.push(TimeAt { from, until, or_else: None, unsaid, clock: on, limit, at, to: end - 1 });
        i = end;
    }
    which_half(&mut out, lower);
    out
}

/// Which half of the day an hour from one to seven is in, where the hour does not
/// say and has been taken for the afternoon. A school run at "7:15 from the lot, back
/// about 4:30" was looked up at a quarter past seven in the evening.
///
/// What leaves before it is back leaves in the morning. Else the words around it say,
/// evening ones first ("the school concert is at 7"); and where none do, six and seven
/// could be either, and are given as both.
fn which_half(times: &mut [TimeAt], lower: &[String]) {
    const BACK: &[&str] = &[
        "back",
        "home",
        "until",
        "till",
        "done",
        "finish",
        "finished",
        "finishes",
        "ends",
        "end",
        "over",
        "return",
        "returning",
        "returns",
        "through",
        "tillbaka",
        "zurück",
        "vuelta",
        "volta",
        "retour",
    ];
    const EVENING: &[&str] = &[
        "evening",
        "evenings",
        "tonight",
        "night",
        "dinner",
        "supper",
        "drinks",
        "drink",
        "concert",
        "recital",
        "show",
        "movie",
        "film",
        "play",
        "party",
        "reservation",
        "table",
        "doors",
        "bedtime",
        "sunset",
        "late",
        "kväll",
        "ikväll",
        "middag",
        "abend",
        "abends",
        "abendessen",
        "noche",
        "cena",
        "cenar",
        "noite",
        "jantar",
        "soir",
        "soirée",
        "dîner",
        "avond",
    ];
    const MORNING: &[&str] = &[
        "morning",
        "mornings",
        "breakfast",
        "sunrise",
        "dawn",
        "morgon",
        "frukost",
        "früh",
        "morgens",
        "frühstück",
        "desayuno",
        "madrugada",
        "manhã",
        "matin",
        "ochtend",
        "ontbijt",
    ];
    // What mostly begins at six or seven of a morning, and can be at five of an afternoon.
    const USUALLY: &[&str] = &["early", "wake", "waking", "commute", "bus", "run", "jog", "swim"];
    // Where mornings begin at seven, and parents are asked to come at six.
    const PLACES: &[&str] = &["school"];
    // "Good morning Anna, would Thursday at 5 work?" says nothing of the five.
    const GREETS: &[&str] = &["good", "god", "guten", "goede"];
    /// How many words off a word may be and still be about the time.
    const NEAR: usize = 4;
    let greeted = lower
        .windows(2)
        .any(|w| GREETS.contains(&w[0].as_str()) && MORNING.contains(&w[1].as_str()));
    let morning = |t: &TimeAt| Time::new(t.from.hour() - 12, t.from.minute(), 0, 0).ok();
    let says = |of: &[&str]| lower.iter().any(|w| of.contains(&w.as_str()));
    let beside = |of: &[&str], at: usize, to: usize| {
        (at.saturating_sub(NEAR)..(to + 1 + NEAR).min(lower.len())).any(|i| {
            let greets = i > 0 && GREETS.contains(&lower[i - 1].as_str());
            of.contains(&lower[i].as_str()) && !greets
        })
    };
    let evening = says(EVENING);
    for i in 0..times.len() {
        if !times[i].unsaid || times[i].until.is_some() {
            continue;
        }
        let returns = times.get(i + 1).is_some_and(|next| {
            next.from <= times[i].from
                && lower[times[i].to + 1..next.at].iter().any(|w| BACK.contains(&w.as_str()))
        });
        let Some(early_one) = morning(&times[i]) else { continue };
        let near = |of: &[&str]| beside(of, times[i].at, times[i].to);
        let hour = early_one.hour();
        // "School is out Tuesday at 2:50" is about a morning place and not a morning.
        let early =
            near(MORNING) && hour >= 5 || near(USUALLY) && hour >= 6 || near(PLACES) && hour == 7;
        // A word further off, or one that is not sure, leaves it at both.
        let perhaps = hour >= 6 || hour == 5 && (near(USUALLY) || says(MORNING) && !greeted);
        if returns || early && !evening {
            times[i].from = early_one;
        } else if !evening && perhaps {
            times[i].or_else = Some(early_one);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::{date, time};

    /// Written on Tuesday 17 November 2026.
    fn read(text: &str) -> Vec<(String, Option<String>, Option<String>)> {
        named(text, date(2026, 11, 17))
            .into_iter()
            .map(|n| {
                let clock = |t: Time| t.strftime("%H:%M").to_string();
                (n.day.strftime("%a %-d %b").to_string(), n.from.map(clock), n.until.map(clock))
            })
            .collect()
    }

    fn one(day: &str, from: &str) -> Vec<(String, Option<String>, Option<String>)> {
        vec![(day.into(), Some(from.into()), None)]
    }

    #[test]
    fn the_ordinary_ways_of_saying_when() {
        assert_eq!(read("Could you do Thursday at 2?"), one("Thu 19 Nov", "14:00"));
        assert_eq!(read("Does 10:30am tomorrow work"), one("Wed 18 Nov", "10:30"));
        assert_eq!(read("Friday, Nov 20 at 9 a.m. at the clinic."), one("Fri 20 Nov", "09:00"));
        assert_eq!(read("the 24th at noon"), one("Tue 24 Nov", "12:00"));
        assert_eq!(read("next Tuesday at 4 pm"), one("Tue 24 Nov", "16:00"));
        assert_eq!(read("next Thursday at 11"), one("Thu 26 Nov", "11:00"));
        assert_eq!(read("3 December, 14:15"), one("Thu 3 Dec", "14:15"));
        assert_eq!(read("Can we talk Friday?"), vec![("Fri 20 Nov".into(), None, None)]);
        assert_eq!(read("Back Sun 29, lands 7:55pm"), one("Sun 29 Nov", "19:55"));
        assert_eq!(read("Fri 4-6pm")[0].0, "Fri 20 Nov");
    }

    #[test]
    fn a_half_that_is_said_wins_over_a_nought_in_front() {
        let range = |text: &str| {
            let n = named(text, date(2026, 11, 17)).remove(0);
            (n.from.map(|t| t.hour()), n.until.map(|t| t.hour()))
        };
        assert_eq!(range("Thursday 02:00 - 04:00 PM"), (Some(14), Some(16)));
        assert_eq!(range("Thursday 09:00 - 05:00 PM"), (Some(9), Some(17)));
        assert_eq!(range("Thursday 02:00 PM - 04:00"), (Some(14), Some(16)));
        assert_eq!(range("Thursday 07:15 - 08:30"), (Some(7), Some(8)));
    }

    #[test]
    fn somebody_who_sat_down_did_not_do_it_on_a_saturday() {
        let days = |text: &str| named(text, date(2026, 11, 17)).len();
        assert_eq!(days("once you've sat down with Denise"), 0);
        assert_eq!(days("an hour in the sun"), 0);
        assert_eq!(days("Sat at 9 or Sun with Jo"), 2);
    }

    #[test]
    fn an_hour_after_a_weekday_is_no_date() {
        // Wednesday the 18th is a day too, and is not what is asked.
        let asked = |text: &str| {
            let n = named(text, date(2026, 11, 2)).remove(0);
            (n.day, n.from.map(|t| t.hour()))
        };
        assert_eq!(asked("Passt Mittwoch 18 Uhr?"), (date(2026, 11, 4), Some(18)));
        assert_eq!(asked("Woensdag 18 uur?"), (date(2026, 11, 4), Some(18)));
    }

    #[test]
    fn a_date_with_a_slash_is_the_one_on_that_weekday() {
        let days = |text: &str| -> Vec<String> {
            let say = |n: Named| {
                let from = n.from.map(|t| t.strftime(" %H:%M").to_string());
                format!("{}{}", n.day.strftime("%-d %b"), from.unwrap_or_default())
            };
            named(text, date(2026, 11, 16)).into_iter().map(say).collect()
        };
        assert_eq!(
            days("Sat 11/21, 12-4 pm or Sun 11/29, 5-9 pm"),
            ["21 Nov 12:00", "29 Nov 17:00"]
        );
        assert_eq!(days("Sun 29/11 suits us"), ["29 Nov"]);
        // No Sunday either way round, so only the weekday is believed.
        assert_eq!(days("Sunday 3/4 of us are away"), ["22 Nov"]);
    }

    #[test]
    fn a_saint_does_not_end_a_sentence() {
        let said =
            named("Mass on Friday at St. Isabel's, leave at 9:00. Lu comes.", date(2026, 11, 17));
        assert_eq!(said[0].sentence, "Mass on Friday at St. Isabel's, leave at 9:00.");
        assert_eq!(sentences("He is on Main St. at last. Go.").len(), 2);
    }

    #[test]
    fn a_time_that_starts_after_its_own_end_is_in_the_morning() {
        let halves = |text: &str| -> Vec<(String, Option<String>)> {
            let clock = |t: Time| t.strftime("%H:%M").to_string();
            named(text, date(2026, 11, 17))
                .into_iter()
                .filter_map(|n| Some((clock(n.from?), n.or_else.map(|o| clock(o.time())))))
                .collect()
        };
        let only = |times: &[&str]| -> Vec<(String, Option<String>)> {
            times.iter().map(|t| (t.to_string(), None)).collect()
        };
        assert_eq!(
            halves("Same times on Saturday, 7:15 from the lot, back about 4:30."),
            only(&["07:15", "16:30"])
        );
        // The words around it say, and an evening's before a morning's.
        assert_eq!(halves("Breakfast on Friday at 7?"), only(&["07:00"]));
        assert_eq!(halves("The bus leaves Friday at 6:50"), only(&["06:50"]));
        assert_eq!(halves("Dinner Thursday at 7?"), only(&["19:00"]));
        assert_eq!(halves("The school concert is Friday at 7."), only(&["19:00"]));
        assert_eq!(halves("School starts Friday at 7:30"), only(&["07:30"]));
        assert_eq!(
            halves("The college meeting is Friday at 6 at the school."),
            vec![("18:00".into(), Some("06:00".into()))]
        );
        assert_eq!(halves("Friday 07:15"), only(&["07:15"]));
        // A morning word that is about something else says nothing of the time.
        assert_eq!(halves("Could we talk early next week, say Friday at 5?"), only(&["17:00"]));
        assert_eq!(halves("Good morning Anna, would Friday at 5 work?"), only(&["17:00"]));
        assert_eq!(halves("Friday morning at 5"), only(&["05:00"]));
        assert_eq!(halves("A run on Friday at 5?"), vec![("17:00".into(), Some("05:00".into()))]);
        assert_eq!(halves("Friday at 7 pm"), only(&["19:00"]));
        // Nothing says: both.
        assert_eq!(halves("Friday at 7 then?"), vec![("19:00".into(), Some("07:00".into()))]);
        // Three in the morning is nobody's first thought.
        assert_eq!(halves("Friday at 3?"), only(&["15:00"]));
        assert_eq!(halves("Friday between 2 and 4"), only(&["14:00"]));
        assert_eq!(halves("School is out Friday at 2:50"), only(&["14:50"]));
    }

    #[test]
    fn a_limit_is_read_only_where_it_is_asked_for() {
        let limits = |text: &str| -> Vec<(i8, String, bool)> {
            with_limits(text, date(2026, 11, 13))
                .into_iter()
                .filter_map(|n| Some((n.day.day(), n.from?.strftime("%H:%M").to_string(), n.limit)))
                .collect()
        };
        assert_eq!(
            limits("Wednesday 18: results at 3:30. Leave by 3."),
            [(18, "15:30".to_string(), false), (18, "15:00".to_string(), true)]
        );
        assert_eq!(
            limits("The form is due by noon on Thursday"),
            [(19, "12:00".to_string(), true)]
        );
        assert_eq!(limits("On Friday, by 3 people at the most"), []);
        let hours = |text| clock_times_and_limits(text).len();
        assert_eq!((hours("Leave by 11:20."), clock_times("Leave by 11:20.").len()), (1, 0));
    }

    #[test]
    fn a_stretch_of_time_has_an_end() {
        let stretch = |day: &str, from: &str, until: &str| {
            vec![(day.to_string(), Some(from.to_string()), Some(until.to_string()))]
        };
        assert_eq!(read("Thursday 2-3pm"), stretch("Thu 19 Nov", "14:00", "15:00"));
        assert_eq!(read("Friday between 10 and 12"), stretch("Fri 20 Nov", "10:00", "12:00"));
        assert_eq!(read("Friday 11-1pm"), stretch("Fri 20 Nov", "11:00", "13:00"));
    }

    #[test]
    fn several_choices_are_several_times() {
        assert_eq!(
            read("I can do Wednesday at 3 or Friday at 10:00."),
            [one("Wed 18 Nov", "15:00"), one("Fri 20 Nov", "10:00")].concat()
        );
        assert_eq!(
            read("Thursday at 2 or 4?"),
            [one("Thu 19 Nov", "14:00"), one("Thu 19 Nov", "16:00")].concat()
        );
        // A time in the next sentence belongs to the day before it.
        assert_eq!(
            read("Are you in on Thursday? 2pm would suit.")[1],
            one("Thu 19 Nov", "14:00")[0]
        );
    }

    #[test]
    fn other_languages() {
        assert_eq!(read("Kan vi ses på torsdag kl 14?"), one("Thu 19 Nov", "14:00"));
        assert_eq!(read("Passt Ihnen Freitag um 10 Uhr?"), one("Fri 20 Nov", "10:00"));
        assert_eq!(read("¿Puedes el jueves a las 4?"), one("Thu 19 Nov", "16:00"));
        assert_eq!(read("Pode ser quinta-feira às 15h?"), one("Thu 19 Nov", "15:00"));
        assert_eq!(read("Guten Morgen zusammen"), vec![]);
    }

    #[test]
    fn a_day_said_after_its_time_is_the_day_of_it() {
        let two = [one("Thu 19 Nov", "14:00"), one("Fri 20 Nov", "15:00")].concat();
        assert_eq!(read("I can do 2pm Thursday or 3pm Friday"), two);
        assert_eq!(read("2pm on Thursday, or 3pm on Friday"), two);
        assert_eq!(read("Thursday at 2, Friday at 3"), two);
        assert_eq!(read("Thursday 2pm or Friday 3pm"), two);
    }

    #[test]
    fn a_number_of_something_is_no_time() {
        assert_eq!(clock_times("It should take about 10 minutes."), vec![]);
        assert_eq!(clock_times("Back after 2 days, say 5 people."), vec![]);
        let friday = vec![("Fri 20 Nov".to_string(), None, None)];
        assert_eq!(read("Call me Friday, it takes about 5 minutes"), friday);
        assert_eq!(read("Friday at 5 for 10 minutes"), one("Fri 20 Nov", "17:00"));
    }

    #[test]
    fn numbers_and_limits_are_not_times_to_meet() {
        assert_eq!(read("We need 12 chairs and 3 tables."), vec![]);
        assert_eq!(read("The price is 14.50 for two"), vec![]);
        assert_eq!(read("Send it by 5pm on Friday"), vec![("Fri 20 Nov".into(), None, None)]);
        assert_eq!(read("I have been ill since Thursday"), vec![]);
        assert_eq!(read("call me at 555-0142"), vec![]);
    }

    #[test]
    fn a_time_offered_is_told_from_one_turned_down() {
        let down = |text: &str| named(text, date(2026, 11, 17))[0].turned_down();
        assert!(!down("Thursday at 2 works for me."));
        assert!(!down("Could we do Thursday at 2?"));
        assert!(down("I can't do Thursday at 2."));
        assert!(down("Unfortunately Thursday at 2 is taken."));
        assert!(down("Let me check whether Thursday at 2 works."));
        assert!(!down("No problem, Thursday at 2 works for me."));
        assert!(!down("Not a problem: Thursday at 2."));
        assert!(!down("Thursday at 2 works, if that still suits you."));
        assert!(!down("How about Thursday at 2 instead?"));
        assert!(!down("Thursday at 2, right after lunch?"));
        assert!(down("Friday instead of Thursday at 2?"));
        assert!(down("Any time after 2 on Thursday."));
    }

    #[test]
    fn figures_are_what_somebody_must_have_been_told() {
        let read = |text: &str| figures(text).join(" ");
        assert_eq!(read("The rent goes to $2,173.00 from 1 February 2027."), "2173");
        assert_eq!(read("Lane 12 did 14 pallets, 340 all told, or 87%."), "340 87");
        assert_eq!(read("At 14.00 or 2:30, for 45 minutes, 2 of us."), "");
        assert_eq!(read("Torsdag 19.11 kl 10.30, eller 14.15"), "");
        assert_eq!(read("It came to 14.37, or $10.30"), "14.37 10.30");
        assert_eq!(read("Room 214, invoice 10482, 1.5 % and 12 kr"), "214 10482 1.5 12");
        assert_eq!(figures("EUR 1.250,50 or €1250.50"), ["1250.50"]);
    }

    #[test]
    fn a_day_later_some_things_no_longer_hold() {
        let stale = |text: &str, today: Date| out_of_date(text, date(2026, 11, 17), today);
        let (same, next, friday) = (date(2026, 11, 17), date(2026, 11, 18), date(2026, 11, 20));
        assert!(!stale("See you tomorrow at 2.", same));
        assert!(stale("See you tomorrow at 2.", next));
        assert!(stale("I'll send it this afternoon.", next));
        assert!(!stale("Thursday at 2 works.", next));
        assert!(stale("Thursday at 2 works.", friday));
        assert!(!stale("Thanks, that's a great help.", friday));
        // A Tuesday's "this week" is Friday's too, and not Monday's.
        assert!(!stale("Not this week, sorry.", friday));
        assert!(stale("Not this week, sorry.", date(2026, 11, 23)));
        assert!(!stale("Any day this month.", date(2026, 11, 30)));
        assert!(stale("Any day this month.", date(2026, 12, 1)));
    }

    #[test]
    fn every_time_of_day_is_read() {
        let read = clock_times("Doors at 18:30, over by 9pm. I land at 7.");
        assert!(
            read.contains(&time(18, 30, 0, 0)) && read.contains(&time(19, 0, 0, 0)),
            "{read:?}"
        );
    }
}
