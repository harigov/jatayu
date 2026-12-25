//! How a mail to somebody opens and how it closes.
//!
//! A reply is finished when it can be sent without a touch, and what was most
//! often missing was not in the middle: no greeting, or no name at the end. A
//! prompt that says "use a greeting that fits" leaves it to the model, and a
//! small one forgets, or greets "Dr." by that name. So it is worked out here,
//! from what the person has really written, and a model is given the very lines
//! ([`Frame::rules`]). What it leaves out is put back ([`Frame::fit`]).
//!
//! Which lines: the ones they have used with this person before, in this
//! language; failing those, the ones they use with others; failing those, plain
//! ones. Whether: as they do with this person. Among the made-up people
//! (`docs/plans/evals.md`), nobody who had written to somebody twice without a
//! greeting ever began with one, 0 of 32, and 1 of 33 closed with a word where
//! they never had: "Sincerely, Tyler Nguyen" under a text to a teammate is the
//! plainest sign of a machine there is. With nothing to go by, a mail is
//! greeted and signed, since that is one line to delete and a mail that lacks it
//! has to be finished by hand. What they say in Settings comes before all of it
//! ([`Frame::of`]).
//!
//! No model and no vault: text in, text out.

/// The lines a mail opens and closes with. `None` is a mail that goes without.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frame {
    /// "Hi Dana,"
    pub opening: Option<String>,
    /// "Thanks,\nPriya", or "Thanks," alone where a signature gives the name.
    pub closing: Option<String>,
    /// They write to this person without a greeting. Not the same as having no
    /// `opening`, which may be a language nothing here knows.
    pub ungreeted: bool,
    /// They write to this person without a closing or a name.
    pub unsigned: bool,
    /// Whether a missing line is put back: not where the person has said
    /// something of their own about greetings or how they sign.
    pub kept: bool,
}

/// What a [`Frame`] is worked out from.
#[derive(Debug, Clone, Default)]
pub struct FrameOf<'a> {
    /// The other person's name as their mail gives it, or empty.
    pub to: &'a str,
    /// The names of anybody else it is to: they are greeted together.
    pub also: &'a [&'a str],
    /// The message being answered, its own words only. Its language is the
    /// reply's, and how its writer signs it is what they are called.
    pub answering: &'a str,
    /// What the person has written to them before, newest first.
    pub to_them: &'a [String],
    /// What they have written to anybody, newest first.
    pub to_others: &'a [String],
    /// What they last wrote in this same conversation, if that was within a
    /// day or so of now.
    pub just_wrote: Option<&'a str>,
    /// The name they go by, or empty.
    pub name: &'a str,
    /// What the account puts under the mail, as text, or empty.
    pub signature: &'a str,
    /// What they have said themselves about how they want to sound.
    pub instructions: &'a str,
}

/// A language's words for this: how a greeting may start, how a closing may
/// start, and a plain one of each for somebody who has shown neither.
struct Manners {
    code: &'static str,
    /// Words that say a text is in this language.
    common: &'static [&'static str],
    greetings: &'static [&'static str],
    closings: &'static [&'static str],
    hello: &'static str,
    bye: &'static str,
}

const MANNERS: &[Manners] = &[
    Manners {
        code: "en",
        common: &[
            "the", "and", "you", "to", "is", "for", "that", "have", "will", "with", "are", "this",
            "can", "be", "it", "of", "your", "we", "on", "at",
        ],
        greetings: &[
            "good morning",
            "good afternoon",
            "good evening",
            "hello",
            "hiya",
            "morning",
            "afternoon",
            "evening",
            "dear",
            "hey",
            "hi",
        ],
        closings: &[
            "many thanks",
            "thanks",
            "thank you",
            "thx",
            "best wishes",
            "best regards",
            "best",
            "cheers",
            "kind regards",
            "warm regards",
            "regards",
            "warmly",
            "sincerely",
            "yours sincerely",
            "yours",
            "all the best",
            "all my best",
            "take care",
            "love",
            "lots of love",
            "respectfully",
            "talk soon",
            "see you",
            "xo",
        ],
        hello: "Hi",
        bye: "Best,",
    },
    Manners {
        code: "sv",
        common: &[
            "och", "att", "det", "är", "jag", "på", "för", "med", "som", "inte", "har", "till",
            "vi", "kan", "du", "om", "av", "en",
        ],
        greetings: &["god morgon", "hejsan", "hallå", "tjena", "hej"],
        closings: &[
            "med vänlig hälsning",
            "med vänliga hälsningar",
            "vänliga hälsningar",
            "hälsningar",
            "hälsning",
            "mvh",
            "tack",
            "kram",
            "puss",
            "ha det",
            "hej då",
        ],
        hello: "Hej",
        bye: "Hälsningar,",
    },
    Manners {
        code: "de",
        common: &[
            "und", "der", "die", "das", "ist", "nicht", "ich", "mit", "für", "auf", "ein", "sie",
            "wir", "zu", "den", "von", "bitte", "uns",
        ],
        greetings: &[
            "sehr geehrte",
            "sehr geehrter",
            "guten morgen",
            "guten tag",
            "guten abend",
            "liebe",
            "lieber",
            "hallo",
            "moin",
        ],
        closings: &[
            "mit freundlichen grüßen",
            "freundliche grüße",
            "viele grüße",
            "beste grüße",
            "liebe grüße",
            "herzliche grüße",
            "grüße",
            "gruß",
            "danke",
            "vielen dank",
            "mfg",
            "lg",
        ],
        hello: "Hallo",
        bye: "Viele Grüße",
    },
    Manners {
        code: "es",
        common: &[
            "que", "los", "para", "con", "una", "por", "está", "las", "del", "pero", "como", "muy",
            "el", "la", "es", "si", "te", "lo", "mi",
        ],
        greetings: &[
            "buenos días",
            "buenas tardes",
            "buenas noches",
            "buenas",
            "estimado",
            "estimada",
            "querido",
            "querida",
            "hola",
        ],
        closings: &[
            "un abrazo",
            "abrazos",
            "saludos",
            "un saludo",
            "gracias",
            "muchas gracias",
            "besos",
            "un beso",
            "con cariño",
            "atentamente",
        ],
        hello: "Hola",
        bye: "Saludos,",
    },
    Manners {
        code: "pt",
        common: &[
            "que", "para", "com", "uma", "não", "está", "por", "os", "dos", "mas", "você", "é",
            "um", "eu", "se", "já", "da", "do",
        ],
        greetings: &[
            "bom dia",
            "boa tarde",
            "boa noite",
            "prezado",
            "prezada",
            "caro",
            "cara",
            "querido",
            "querida",
            "olá",
            "ola",
            "oi",
        ],
        closings: &[
            "um abraço",
            "abraço",
            "abraços",
            "obrigado",
            "obrigada",
            "beijo",
            "beijos",
            "beijinho",
            "cumprimentos",
            "atenciosamente",
            "saudações",
        ],
        hello: "Olá",
        bye: "Abraço,",
    },
    Manners {
        code: "fr",
        common: &[
            "les", "des", "est", "pas", "pour", "une", "vous", "nous", "dans", "que", "avec",
            "sur", "je", "et", "le", "la", "ce", "tu",
        ],
        greetings: &["bonjour", "bonsoir", "salut", "coucou", "chère", "cher"],
        closings: &[
            "bien cordialement",
            "cordialement",
            "bien à vous",
            "bien à toi",
            "merci",
            "bises",
            "bisous",
            "amicalement",
            "à bientôt",
        ],
        hello: "Bonjour",
        bye: "Cordialement,",
    },
    Manners {
        code: "it",
        common: &[
            "che", "per", "con", "una", "non", "sono", "della", "del", "come", "anche", "il", "di",
            "ti", "mi", "ci", "è",
        ],
        greetings: &["buongiorno", "buonasera", "gentile", "caro", "cara", "ciao", "salve"],
        closings: &["cordiali saluti", "un saluto", "saluti", "grazie", "un abbraccio", "a presto"],
        hello: "Ciao",
        bye: "Un saluto,",
    },
    Manners {
        code: "nl",
        common: &[
            "het", "een", "van", "niet", "ik", "je", "dat", "voor", "met", "zijn", "op", "aan",
            "ook", "maar", "we", "heb", "wij",
        ],
        greetings: &["goedemorgen", "goedemiddag", "beste", "hallo", "dag", "hoi"],
        closings: &[
            "met vriendelijke groet",
            "vriendelijke groet",
            "hartelijke groet",
            "groetjes",
            "groeten",
            "groet",
            "dank je",
            "bedankt",
            "liefs",
            "mvg",
        ],
        hello: "Hoi",
        bye: "Groet,",
    },
];

/// Greetings that belong to an hour of the day, which the next mail may not
/// share.
const BY_THE_HOUR: &[&str] = &[
    "good morning",
    "good afternoon",
    "good evening",
    "morning",
    "afternoon",
    "evening",
    "god morgon",
    "guten morgen",
    "guten abend",
    "buenos días",
    "buenas tardes",
    "buenas noches",
    "bom dia",
    "boa tarde",
    "boa noite",
    "bonsoir",
    "buonasera",
    "goedemorgen",
    "goedemiddag",
];

/// Titles written before a name, which are not the name.
const TITLES: &[&str] = &[
    "dr",
    "prof",
    "professor",
    "mr",
    "mrs",
    "ms",
    "miss",
    "mx",
    "sir",
    "rev",
    "reverend",
    "pastor",
    "father",
    "fr",
    "sister",
    "inspector",
    "judge",
    "hon",
    "capt",
    "captain",
    "sgt",
    "officer",
    "herr",
    "frau",
    "señor",
    "señora",
    "sr",
    "sra",
];

/// Words that say a name is a place to write to, not a person.
const NOT_A_PERSON: &[&str] = &[
    "team",
    "support",
    "service",
    "services",
    "office",
    "admin",
    "billing",
    "accounts",
    "reservations",
    "info",
    "help",
    "desk",
    "helpdesk",
    "customer",
    "sales",
    "no-reply",
    "noreply",
    "notifications",
    "library",
    "clinic",
    "school",
    "department",
    "dept",
    "inc",
    "llc",
    "ltd",
    "gmbh",
    "ab",
    "co",
    "company",
    "group",
    "club",
    "committee",
    "the",
];

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase)
}

/// The language `text` is in, as a code, when its commonest words say so.
pub fn language(text: &str) -> Option<&'static str> {
    manners(text).map(|m| m.code)
}

fn manners(text: &str) -> Option<&'static Manners> {
    let all: Vec<String> = words(text).collect();
    let score = |m: &Manners| all.iter().filter(|w| m.common.contains(&w.as_str())).count();
    let best = MANNERS.iter().map(|m| (score(m), m)).max_by_key(|(n, _)| *n)?;
    let tied = MANNERS.iter().filter(|m| score(m) == best.0).count();
    (best.0 >= 2 && tied == 1).then_some(best.1)
}

/// Whether `lower` starts with the whole word or words `lead`.
fn led_by(lower: &str, lead: &str) -> bool {
    lower
        .strip_prefix(lead)
        .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric() && c != '\''))
}

/// The greeting `line` starts with, in any language here: its lead-in, and how
/// many bytes of the line it takes, up to and with the comma or dash after the
/// name. `None` when the line does not greet anybody.
fn greeting_in(line: &str) -> Option<(&str, usize)> {
    let lower = line.to_lowercase();
    // Lowercasing can move bytes in a few scripts; nothing here is worth that.
    if lower.len() != line.len() {
        return None;
    }
    let lead = MANNERS.iter().flat_map(|m| m.greetings).filter(|g| led_by(&lower, g));
    let lead = lead.max_by_key(|g| g.len())?;
    // "Hi Dana, yes" greets in two words; "Dear old Tom has left the firm" does
    // not greet at all, and "Morning works for me" is an answer.
    let rest = &line[lead.len()..];
    let end = rest.find([',', '!', ':', ';', '\u{2013}', '\u{2014}']).or_else(|| rest.find(" - "));
    let until = end.unwrap_or(rest.len());
    let names = rest[..until].split_whitespace().count();
    let whole_line = until == rest.len();
    let named = names <= 4
        && (!whole_line || names <= 2)
        && rest[..until]
            .split_whitespace()
            .all(|w| !w.contains(['.', '?']) || w.trim_end_matches('.').len() <= 5);
    if !named || (whole_line && names > 0 && BY_THE_HOUR.contains(lead)) {
        return None;
    }
    let mark = rest[until..].chars().next().map_or(0, char::len_utf8);
    Some((&line[..lead.len()], lead.len() + until + mark))
}

/// The bytes at the start of `text` that open it as a mail: "Hi Dana,", or a
/// name alone and a comma ("Victor,"). Not "Thanks," and not "Sure,".
fn opening_at(text: &str) -> Option<&str> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    if let Some((_, end)) = greeting_in(line) {
        return Some(line[..end].trim());
    }
    // A name on a line of its own.
    let name = line.strip_suffix([',', ':'])?.trim();
    let looks = (1..=3).contains(&name.split_whitespace().count())
        && name.split_whitespace().all(|w| {
            w.chars().next().is_some_and(char::is_uppercase)
                && w.chars().all(|c| c.is_alphabetic() || matches!(c, '.' | '-' | '\''))
        })
        && !is_closing_word(name)
        && !NOT_A_NAME.contains(&name.to_lowercase().as_str());
    looks.then_some(line)
}

/// Single words that open a mail with a comma after them and are nobody's name.
const NOT_A_NAME: &[&str] = &[
    "yes",
    "no",
    "sure",
    "ok",
    "okay",
    "great",
    "perfect",
    "sorry",
    "right",
    "well",
    "so",
    "done",
    "agreed",
    "understood",
    "absolutely",
    "certainly",
    "actually",
    "all",
    "everyone",
    "team",
    "sim",
    "não",
    "sí",
    "ja",
    "nej",
    "nein",
    "bra",
    "claro",
];

/// Closings for somebody one is not close to: never brought from mail to other
/// people into one that is plainly casual.
const FORMAL: &[&str] = &[
    "best",
    "sincerely",
    "yours sincerely",
    "yours",
    "respectfully",
    "regards",
    "best regards",
    "kind regards",
    "warm regards",
];

/// Closings for the people one is closest to: never brought into a mail to
/// anybody they have not been used with.
const FOND: &[&str] = &[
    "love",
    "lots of love",
    "xo",
    "kram",
    "puss",
    "besos",
    "un beso",
    "beijo",
    "beijos",
    "beijinho",
    "bises",
    "bisous",
    "liefs",
];

/// What a parent or a grandparent signs as, which their address does not say.
const KIN: &[&str] = &[
    "mom", "mum", "mommy", "mummy", "mama", "ma", "dad", "daddy", "papa", "pa", "grandma",
    "grandpa", "granny", "gran", "nana", "grandad", "amma", "appa", "mamma", "pappa", "mormor",
    "farmor", "morfar", "farfar", "oma", "opa", "abuela", "abuelo", "mãe", "pai", "vó", "vô",
];

/// How many mails to somebody it takes to say how they are written to.
const SETTLED: usize = 2;

/// Whether a mail is one people dash off: nobody greeted, and no closing word.
fn is_casual(text: &str, from: &str) -> bool {
    let closed = closing_at(text, &own_names(from, &[])).is_some_and(|lines| {
        lines.iter().any(|l| is_closing_word(l.split([',', '!']).next().unwrap_or(l)))
    });
    !text.trim().is_empty() && !closed && opening_at(text).is_none()
}

fn is_closing_word(text: &str) -> bool {
    let text = text.trim().trim_end_matches([',', '.', '!']).to_lowercase();
    MANNERS.iter().flat_map(|m| m.closings).any(|c| *c == text)
}

/// The line or two at the end of `text` that close it: "Thanks,\nPriya",
/// "Regards, Grace", "Walt", "/Omar". `names` is what they may sign as,
/// lowercased.
fn closing_at<'a>(text: &'a str, names: &[String]) -> Option<Vec<&'a str>> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let last = *lines.last()?;
    if lines.len() < 2 && !is_signed(last, names) {
        return None;
    }
    if is_signed(last, names) {
        let before = (lines.len() > 2).then(|| lines[lines.len() - 2]);
        return Some(match before {
            Some(word) if is_closing_word(word) => vec![word, last],
            _ => vec![last],
        });
    }
    let short = last.split_whitespace().count() <= 4;
    (short && is_closing_word(last)).then(|| vec![last])
}

/// Whether a line is a name they sign with, alone or after a closing word:
/// "Priya", "- Priya", "/P", "Thanks, Priya".
fn is_signed(line: &str, names: &[String]) -> bool {
    let bare = line.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    if names.contains(&bare) {
        return true;
    }
    let Some((closing, name)) = line.rsplit_once([',', '!', '.', '-', '/', '\u{2014}']) else {
        // "Best Nadia"
        return names.iter().any(|n| {
            bare.strip_suffix(n.as_str()).is_some_and(|rest| is_closing_word(rest.trim()))
        });
    };
    let name = name.trim().trim_end_matches('.').to_lowercase();
    is_closing_word(closing) && names.contains(&name)
}

/// The names somebody called `name` may sign with, and any they have been seen
/// to sign with that are not in it ("Dad", "Abuela"): a last line of one or two
/// words that ends at least two of their mails.
fn own_names(name: &str, past: &[&[String]]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let name = name.trim().to_lowercase();
    if let Some(first) = name.split_whitespace().next() {
        out.extend([name.clone(), first.to_string()]);
        out.extend(first.chars().next().map(String::from));
    }
    let mut seen: Vec<(String, u32)> = Vec::new();
    for text in past.iter().flat_map(|p| p.iter()) {
        let Some(last) = text.lines().map(str::trim).rfind(|l| !l.is_empty()) else { continue };
        if text.lines().filter(|l| !l.trim().is_empty()).count() < 2 {
            continue;
        }
        let tail = last.rsplit(',').next().unwrap_or(last).trim();
        let tail = tail.trim_matches(|c: char| !c.is_alphanumeric());
        let plausible = (1..=2).contains(&tail.split_whitespace().count())
            && tail.chars().next().is_some_and(char::is_uppercase)
            && tail.chars().all(|c| c.is_alphabetic() || c == ' ')
            && !last.ends_with(['?', '!'])
            && !is_closing_word(tail);
        // "Love, Dad" says so by itself; "Dad" alone has to come back.
        let led = last.rsplit_once(',').is_some_and(|(word, _)| is_closing_word(word));
        if plausible {
            let tail = tail.to_lowercase();
            let by = if led { 2 } else { 1 };
            match seen.iter_mut().find(|(t, _)| *t == tail) {
                Some(entry) => entry.1 += by,
                None => seen.push((tail, by)),
            }
        }
    }
    out.extend(seen.into_iter().filter(|(_, n)| *n >= 2).map(|(t, _)| t));
    out.dedup();
    out
}

/// `name` when it is somebody's, and nothing when it is a firm's writing from
/// its own address: "Jump Barn" at `parties@jumpbarn.example` was greeted "Hi
/// Jump,". Somebody with a domain of their own still writes as themselves.
pub fn person_name<'a>(name: &'a str, email: &str) -> &'a str {
    let Some((mailbox, domain)) = email.split_once('@') else { return name };
    let plain = |text: &str| -> String {
        text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
    };
    let (mailbox, site) = (plain(mailbox), plain(domain.split('.').next().unwrap_or(domain)));
    let first = plain(name.split_whitespace().next().unwrap_or_default());
    let firm = first.chars().count() >= 4 && site.contains(&first) && !mailbox.contains(&first);
    if firm { "" } else { name }
}

/// What to call somebody: how they sign the message being answered when that is
/// a name, else the first name in their address, titles left out. The second
/// answer is a title and a surname, for somebody who goes by one ("Dr. Moreau").
fn called(display: &str, answering: &str) -> (Option<String>, Option<String>) {
    let display = display.trim().trim_matches('"');
    let turned = match display.split_once(',') {
        // "Moreau, Anil"
        Some((last, first)) if !first.trim().is_empty() => {
            format!("{} {}", first.trim(), last.trim())
        }
        _ => display.to_string(),
    };
    let tokens: Vec<&str> = turned.split_whitespace().collect();
    let plain = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let person = !tokens.is_empty()
        && !display.contains('@')
        && !display.chars().any(|c| c.is_ascii_digit())
        && !tokens.iter().any(|w| NOT_A_PERSON.contains(&plain(w).as_str()));

    let titled = tokens.iter().take_while(|w| TITLES.contains(&plain(w).as_str())).count();
    let name = |w: &str| w.trim_matches(|c: char| !c.is_alphabetic()).to_string();
    let formal = (person && titled > 0 && tokens.len() > titled)
        .then(|| format!("{} {}", tokens[0], name(tokens[tokens.len() - 1])));
    let first = person
        .then(|| tokens.iter().skip(titled).map(|w| name(w)).find(|w| w.chars().count() > 1))
        .flatten();

    // How they sign: a last line of one or two words, after a closing word or
    // starting the way their name does.
    let lines: Vec<&str> = answering.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let kin = lines.last().filter(|_| lines.len() > 1).and_then(|last| {
        let tail = last.rsplit([',', ' ']).next().unwrap_or(last);
        let tail = tail.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase();
        let short = last.split_whitespace().count() <= 3;
        (short && KIN.contains(&tail.as_str())).then(|| capital(&tail))
    });
    let signed = lines.last().filter(|_| lines.len() > 1).and_then(|last| {
        let after = last.rsplit_once(',').filter(|(word, _)| is_closing_word(word));
        let on_its_own = lines.len() > 2 && is_closing_word(lines[lines.len() - 2]);
        let tail = after.map_or(*last, |(_, name)| name).trim().trim_end_matches('.');
        let tail = tail.trim_start_matches(['-', '/', '\u{2014}', ' ']);
        let a_name = (1..=2).contains(&tail.split_whitespace().count())
            && tail.split_whitespace().all(|w| {
                w.chars().next().is_some_and(char::is_uppercase)
                    && w.chars().all(|c| c.is_alphabetic() || c == '-' || c == '\'')
            })
            && tail.chars().count() > 1
            && !is_closing_word(tail);
        let theirs = tokens.iter().any(|w| plain(w) == plain(tail.split(' ').next().unwrap_or("")));
        (a_name && (theirs || after.is_some() || on_its_own)).then(|| {
            // "Dana Kowalczyk" under a mail is still Dana.
            tail.split_whitespace().next().unwrap_or(tail).to_string()
        })
    });
    (kin.or(signed).or(first), formal)
}

/// The commonest of `lines`, the newest of them where two are level.
fn commonest(lines: impl Iterator<Item = String>) -> Option<(String, u32)> {
    let mut counted: Vec<(String, u32)> = Vec::new();
    for line in lines {
        match counted.iter_mut().find(|(l, _)| *l == line) {
            Some(entry) => entry.1 += 1,
            None => counted.push((line, 1)),
        }
    }
    let most = counted.iter().map(|(_, n)| *n).max()?;
    counted.into_iter().find(|(_, n)| *n == most)
}

/// Whether they have said something of their own about greetings or signing,
/// which these lines must not argue with.
fn speaks_of_it(instructions: &str) -> bool {
    const ABOUT: &[&str] = &[
        "greet",
        "greeting",
        "greetings",
        "salutation",
        "hello",
        "hi",
        "hey",
        "dear",
        "sign",
        "signs",
        "signed",
        "signature",
        "sign-off",
        "signoff",
        "name",
        "open",
        "opening",
        "close",
        "closing",
        "regards",
        "cheers",
    ];
    words(instructions).any(|w| ABOUT.contains(&w.as_str()))
}

impl Frame {
    /// How a mail to this person opens and closes. See the module docs.
    pub fn of(it: &FrameOf<'_>) -> Frame {
        let tongue = manners(it.answering).or_else(|| it.to_them.iter().find_map(|t| manners(t)));
        let same = |text: &&String| match (tongue, manners(text)) {
            (Some(a), Some(b)) => a.code == b.code,
            _ => true,
        };
        let names = own_names(it.name, &[it.to_them, it.to_others]);
        let kept = !speaks_of_it(it.instructions);

        // They have just written here themselves, and how they did it stands.
        let bare = |opened: bool| {
            it.just_wrote.is_some_and(|text| {
                if opened { opening_at(text).is_none() } else { closing_at(text, &names).is_none() }
            })
        };
        // Nor have they ever, with this person. Somebody who has said how they
        // want to greet or sign is not told that they do not.
        let never = |has: &dyn Fn(&str) -> bool| {
            let before: Vec<&String> = it.to_them.iter().filter(&same).collect();
            kept && it.also.is_empty()
                && before.len() >= SETTLED
                && before.iter().all(|text| !has(text))
        };
        let ungreeted = bare(true) || never(&|text| opening_at(text).is_some());
        let unsigned = bare(false) || never(&|text| closing_at(text, &names).is_some());
        Frame {
            opening: (!ungreeted).then(|| opening(it, tongue, &same)).flatten(),
            closing: (!unsigned).then(|| closing(it, tongue, &same, &names)).flatten(),
            ungreeted,
            unsigned,
            kept,
        }
    }

    /// The lines as a prompt gives them. Empty when the mail goes without both.
    pub fn rules(&self) -> String {
        let quoted = |text: &str| text.replace('\n', "\n  ");
        let mut out = String::new();
        if let Some(opening) = &self.opening {
            out.push_str(&format!(
                "- Open with this greeting, on a line of its own:\n  {}\n",
                quoted(opening)
            ));
        }
        if let Some(closing) = &self.closing {
            out.push_str(&format!(
                "- Close with this, on {} own, after a blank line:\n  {}\n",
                if closing.contains('\n') { "lines of their" } else { "a line of its" },
                quoted(closing)
            ));
        }
        if self.ungreeted {
            out.push_str(
                "- No greeting and no name at the top: they write to this person without one. \
                 Start with the first sentence.\n",
            );
        }
        if self.unsigned {
            out.push_str(
                "- No closing word and no name at the end: they do not sign to this person. Stop \
                 after the last sentence.\n",
            );
        }
        out.trim_end().to_string()
    }

    /// `text`, a whole message a model wrote, laid out as a mail: the greeting
    /// on a line of its own, a blank line after it and before the closing, and
    /// either put in where it is missing. A greeting or closing of the model's
    /// own is left as it is, unless it greets a placeholder or nobody, or they
    /// write to this person without one.
    pub fn fit(&self, text: &str, name: &str) -> String {
        let mut body = text.trim().to_string();
        if body.is_empty() {
            return body;
        }
        let mut names = own_names(name, &[]);
        // And the name in the closing it was told to use: "Love, Dad" is signed.
        let signed = self.closing.as_deref().and_then(|c| c.lines().last()).map(|last| {
            let tail = last.rsplit(',').next().unwrap_or(last);
            tail.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
        });
        names.extend(signed.filter(|n| !n.is_empty() && !is_closing_word(n)));

        // The greeting.
        let first = body.lines().next().unwrap_or_default().to_string();
        let opened = opening_at(&body).map(str::to_string);
        let mut opening = None;
        match (&opened, &self.opening) {
            (Some(theirs), ours) if first.trim_start().starts_with(theirs.as_str()) => {
                let start = body.find(theirs.as_str()).unwrap_or(0);
                let rest = body[start + theirs.len()..].trim_start().to_string();
                if rest.is_empty() {
                    return body;
                }
                let wrong = greets_nobody(theirs);
                if !(self.ungreeted && self.kept) {
                    opening = Some(match ours {
                        Some(ours) if wrong && self.kept => ours.clone(),
                        _ => theirs.clone(),
                    });
                }
                body = capitalised_like(&rest, !starts_lower(&first, theirs));
            }
            (None, Some(ours)) if self.kept => opening = Some(ours.clone()),
            _ => {}
        }

        // "Hey Phil," and then "Phil, just a word about": greeted once is enough.
        if let Some(line) = &opening {
            let named: Vec<String> = words(line).collect();
            if let Some((again, rest)) = body.split_once(',')
                && !again.contains(char::is_whitespace)
                && named.contains(&again.to_lowercase())
                && rest.starts_with(' ')
            {
                body = capitalised_like(
                    rest.trim_start(),
                    again.chars().next().is_some_and(char::is_uppercase),
                );
            }
        }

        // The closing.
        let mut closing = None;
        match closing_at(&body, &names) {
            Some(lines) => {
                let own = lines.join("\n");
                let at = lines.first().and_then(|l| body.rfind(l)).unwrap_or(body.len());
                let before = body[..at].trim_end().to_string();
                // A mail that is nothing but its closing has no middle to part it from.
                if !before.is_empty() {
                    // "Thanks," with no name under it, where one belongs.
                    let named = lines.iter().any(|l| is_signed(l, &names));
                    let wants = self.closing.as_deref().and_then(|c| c.lines().nth(1));
                    // "Best," and a name, where they never sign. "Thanks!" is a
                    // thing people say.
                    let stiff = named
                        || lines.iter().any(|l| {
                            FORMAL.contains(&l.trim_end_matches([',', '.']).to_lowercase().as_str())
                        });
                    if !(self.unsigned && self.kept && stiff) {
                        closing = Some(match wants {
                            Some(name) if !named && self.kept => format!("{own}\n{name}"),
                            _ => own,
                        });
                    }
                    body = before;
                }
            }
            None if self.kept => closing = self.closing.clone(),
            None => {}
        }

        [opening, Some(body), closing].into_iter().flatten().collect::<Vec<_>>().join("\n\n")
    }
}

/// Whether a greeting's first line began the sentence after it in lowercase
/// because it ran on ("Hi Dana, yes it works").
fn starts_lower(first: &str, greeting: &str) -> bool {
    // On its own line, the next line's case is its writer's.
    first.trim() == greeting.trim()
}

/// `rest` with its first letter raised when it had run on from a greeting.
fn capitalised_like(rest: &str, raise: bool) -> String {
    let mut chars = rest.chars();
    match chars.next() {
        Some(c) if raise && c.is_lowercase() => c.to_uppercase().chain(chars).collect(),
        _ => rest.to_string(),
    }
}

/// "Hi [Name],", "Dear Dr.,", "Hi there,".
fn greets_nobody(greeting: &str) -> bool {
    if greeting.contains(['[', '{', '<']) {
        return true;
    }
    let Some((lead, _)) = greeting_in(greeting) else { return false };
    let rest: Vec<String> = words(&greeting[lead.len()..]).collect();
    rest.is_empty() || (rest.len() == 1 && TITLES.contains(&rest[0].as_str()))
}

fn opening(
    it: &FrameOf<'_>,
    tongue: Option<&'static Manners>,
    same: &dyn Fn(&&String) -> bool,
) -> Option<String> {
    let (name, formal) = called(it.to, it.answering);
    if !it.also.is_empty() {
        return greeting_for_several(it, tongue?, name);
    }
    // What they have really opened with to this person, whole: "Victor,", "Hi
    // Mom,". A greeting for an hour of the day is not one to repeat.
    let by_the_hour = |line: &str| {
        greeting_in(line)
            .is_some_and(|(lead, _)| BY_THE_HOUR.contains(&lead.to_lowercase().as_str()))
    };
    let theirs: Vec<String> = it
        .to_them
        .iter()
        .filter(same)
        .filter_map(|t| opening_at(t))
        .filter(|line| !by_the_hour(line))
        .map(str::to_string)
        .collect();
    if let Some((line, count)) = commonest(theirs.into_iter()) {
        // Theirs if it names them or was said twice; "Hi both," said once was
        // for somebody else as well.
        let named: Vec<String> =
            words(it.to).chain(name.iter().map(|n| n.to_lowercase())).collect();
        if count >= 2 || words(&line).any(|w| named.contains(&w)) {
            return Some(on_a_line(&line));
        }
    }
    // How they greet others, with this name in it.
    let lead = commonest(
        it.to_others
            .iter()
            .filter(same)
            .filter_map(|t| opening_at(t))
            .filter(|line| !by_the_hour(line))
            .filter_map(|line| greeting_in(line).map(|(lead, _)| capital(lead)))
            .filter(|lead| !lead.eq_ignore_ascii_case("dear")),
    )
    .map(|(lead, _)| lead);
    let manners = tongue?;
    let lead = lead
        .filter(|l| manners.greetings.contains(&l.to_lowercase().as_str()))
        .unwrap_or_else(|| manners.hello.to_string());
    match (name, formal) {
        // Somebody never written to who goes by a title is addressed by it.
        (_, Some(formal)) if it.to_them.is_empty() && manners.code == "en" => {
            Some(format!("Dear {formal},"))
        }
        (Some(name), _) => Some(format!("{lead} {name},")),
        (None, _) => Some(format!("{lead},")),
    }
}

/// "Hi Dana and Sam,", "Hi all,", and in a language whose word for either is not
/// here, the greeting alone.
fn greeting_for_several(
    it: &FrameOf<'_>,
    manners: &Manners,
    first: Option<String>,
) -> Option<String> {
    if manners.code != "en" {
        return Some(format!("{},", manners.hello));
    }
    let second = it.also.first().and_then(|name| called(name, "").0);
    Some(match (first, second) {
        (Some(first), Some(second)) if it.also.len() == 1 => {
            format!("{} {first} and {second},", manners.hello)
        }
        _ => format!("{} all,", manners.hello),
    })
}

fn closing(
    it: &FrameOf<'_>,
    tongue: Option<&'static Manners>,
    same: &dyn Fn(&&String) -> bool,
    names: &[String],
) -> Option<String> {
    let signature: Vec<&str> =
        it.signature.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    // The signature closes the mail by itself: "Best,\nSam Weatherby".
    if signature
        .first()
        .is_some_and(|l| is_closing_word(l) || is_signed(l, names) && l.contains(','))
    {
        return None;
    }
    let first = it.name.split_whitespace().next().map(str::to_string);
    let closings = |texts: &[String], fits: &dyn Fn(&str) -> bool| -> Option<String> {
        commonest(
            texts
                .iter()
                .filter(same)
                .filter_map(|t| closing_at(t, names))
                .filter(|lines| {
                    let word = lines[0].split([',', '!', '.']).next().unwrap_or(lines[0]);
                    fits(&word.trim().to_lowercase())
                })
                .map(|lines| lines.join("\n")),
        )
        .map(|(line, _)| line)
    };
    let mut theirs = closings(it.to_them, &|_| true);
    if theirs.is_none() {
        // How they close to others is how they close to a stranger, and stiff
        // under a line to a friend: that gets the name and nothing else.
        let titled = called(it.to, it.answering).1.is_some();
        let casual =
            !titled && (it.to_them.iter().any(|t| same(&t)) || is_casual(it.answering, it.to));
        if casual {
            return first.filter(|_| signature.is_empty());
        }
        theirs = closings(it.to_others, &|word| !FOND.contains(&word));
    }
    // A signature gives the name, so only the word is wanted above it.
    if !signature.is_empty() {
        let word = theirs
            .as_deref()
            .and_then(|c| c.split(['\n', ',']).next())
            .filter(|w| is_closing_word(w))
            .map(|w| format!("{},", w.trim_end_matches(['.', '!'])));
        return word.or_else(|| tongue.map(|m| m.bye.to_string()));
    }
    match theirs {
        // "Thanks," with no name is how some people stop; a finished mail has one.
        Some(line) if is_closing_word(&line) => {
            Some(first.map_or(line.clone(), |name| format!("{line}\n{name}")))
        }
        Some(line) => Some(line),
        None => match (tongue, first) {
            (Some(m), Some(name)) => Some(format!("{}\n{name}", m.bye)),
            (None, Some(name)) => Some(name),
            (_, None) => None,
        },
    }
}

/// A greeting that ran on into a sentence, as a line of its own ends.
fn on_a_line(greeting: &str) -> String {
    let line = greeting.trim_end_matches([' ', '-', '\u{2013}', '\u{2014}']).trim_end();
    if line.ends_with([',', '!', ':']) { line.to_string() } else { format!("{line},") }
}

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn past(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|t| t.to_string()).collect()
    }

    fn lines(frame: &Frame) -> (Option<&str>, Option<&str>) {
        (frame.opening.as_deref(), frame.closing.as_deref())
    }

    const ASKED: &str = "Hi Priya,\n\nCan you send the figures for the board? I have to print them \
        on Thursday.\n\nThanks,\nPeg";

    #[test]
    fn what_they_have_said_to_this_person_comes_first() {
        let to_them = past(&["Victor,\n\nI have your request.\n\nRegards, Grace"]);
        let to_others = past(&["Hi Ben,\n\nBy noon, please.\n\nThank you,\nGrace"; 3]);
        let frame = Frame::of(&FrameOf {
            to: "Victor Lanza",
            answering: "Will you consent to the extension? I would like to have it for the court.",
            to_them: &to_them,
            to_others: &to_others,
            name: "Grace Liu",
            ..FrameOf::default()
        });
        assert_eq!(lines(&frame), (Some("Victor,"), Some("Regards, Grace")));
    }

    #[test]
    fn a_stranger_gets_what_they_say_to_others_and_nobody_goes_without() {
        let to_others = past(&["Hey Sam,\n\nIt is in the van.\n\nCheers,\nWalt"; 2]);
        let of = |to_others: &[String]| {
            Frame::of(&FrameOf {
                to: "Peg Doyle",
                answering: ASKED,
                to_others,
                name: "Walt Brand",
                ..FrameOf::default()
            })
        };
        assert_eq!(lines(&of(&to_others)), (Some("Hey Peg,"), Some("Cheers,\nWalt")));
        // Somebody who greets nobody and signs nothing still sends a finished mail.
        let bare = past(&["Yes to that.", "Rent them. Today.", "6:40. Aisle."]);
        assert_eq!(lines(&of(&bare)), (Some("Hi Peg,"), Some("Best,\nWalt")));
        assert_eq!(lines(&of(&[])), (Some("Hi Peg,"), Some("Best,\nWalt")));
    }

    #[test]
    fn a_quick_exchange_stays_as_they_began_it() {
        let of = |just_wrote| {
            Frame::of(&FrameOf {
                to: "Jo",
                answering: "and what time is it on? I have the car until six",
                just_wrote,
                name: "Grace Liu",
                ..FrameOf::default()
            })
        };
        assert_eq!(lines(&of(Some("Thursday, I think."))), (None, None));
        let rules = of(Some("Thursday, I think.")).rules();
        assert!(rules.contains("No greeting") && rules.contains("No closing"), "{rules}");
        assert_eq!(
            lines(&of(Some("Hi Jo,\n\nThursday.\n\nGrace"))),
            (Some("Hi Jo,"), Some("Grace"))
        );
    }

    /// "Sincerely, Tyler Nguyen" is for professors, and was put under every text
    /// to his friends.
    #[test]
    fn a_friend_is_not_signed_to_as_a_professor_is() {
        let to_others = past(
            &["Dear Professor Ek,\n\nThank you for the notes on it.\n\nSincerely,\nTyler Nguyen";
                3],
        );
        let of = |to_them: &[&str], answering| {
            Frame::of(&FrameOf {
                to: "Drew Salter",
                answering,
                to_them: &past(to_them),
                to_others: &to_others,
                name: "Tyler Nguyen",
                ..FrameOf::default()
            })
        };
        let text = "you in for thursday? we have ten and the canoe guys have a full side";
        // Twice is how he writes to Drew, and a mail to him has neither.
        let settled = of(&["ya im in", "cant, got lab til 5. next week tho"], text);
        assert_eq!(lines(&settled), (None, None));
        assert!(settled.ungreeted && settled.unsigned);
        let fit = |text| settled.fit(text, "Tyler Nguyen");
        assert_eq!(fit("Hey Drew,\n\nya im in\n\nBest,\nTyler"), "ya im in");
        assert_eq!(fit("ya im in\n\nThanks!"), "ya im in\n\nThanks!");
        // Once, or never, is not enough to leave a mail bare by.
        assert_eq!(lines(&of(&["ya im in"], text)), (Some("Hi Drew,"), Some("Tyler")));
        assert_eq!(lines(&of(&[], text)), (Some("Hi Drew,"), Some("Tyler")));
        // Somebody who writes him a letter gets one.
        assert_eq!(of(&[], ASKED).closing.as_deref(), Some("Sincerely,\nTyler Nguyen"));
    }

    #[test]
    fn love_is_not_sent_to_a_stranger() {
        let to_others = past(&["Hi Mom,\n\nWe land at four on Friday.\n\nLove,\nWalt"; 4]);
        let closing = |to_others: &[String]| {
            Frame::of(&FrameOf {
                to: "Peg Doyle",
                answering: ASKED,
                to_others,
                name: "Walt Brand",
                ..FrameOf::default()
            })
            .closing
        };
        assert_eq!(closing(&to_others).as_deref(), Some("Best,\nWalt"));
    }

    #[test]
    fn several_people_are_greeted_together() {
        let of = |also: &[&str], answering| {
            Frame::of(&FrameOf { to: "Dana Ek", also, answering, name: "Al", ..FrameOf::default() })
                .opening
        };
        let unsigned =
            "Could you both say whether the invoice is with you? I sent it on the third.";
        assert_eq!(of(&["Sam Roe"], unsigned).as_deref(), Some("Hi Dana and Sam,"));
        assert_eq!(of(&["Sam Roe", "Lee Poe"], ASKED).as_deref(), Some("Hi all,"));
        let swedish = "Hej! Kan du skicka det till oss i dag? Det är bråttom och vi väntar på det.";
        assert_eq!(of(&["Sam Roe"], swedish).as_deref(), Some("Hej,"));
    }

    #[test]
    fn a_title_is_not_a_first_name() {
        let opening = |to: &str, answering: &str| {
            Frame::of(&FrameOf { to, answering, name: "Al Ray", ..FrameOf::default() }).opening
        };
        let ask = "Could you say whether the invoice is with you? I sent it on the third.";
        assert_eq!(opening("Dr. Anil Bose", ask).as_deref(), Some("Dear Dr. Bose,"));
        assert_eq!(opening("Bose, Anil", ask).as_deref(), Some("Hi Anil,"));
        // How they sign is what they are called.
        let signed = format!("{ask}\n\nBest,\nLiz");
        assert_eq!(opening("Elizabeth Moore", &signed).as_deref(), Some("Hi Liz,"));
        assert_eq!(
            opening("Linda Ray", &format!("{ask}\n\nLove, Mom")).as_deref(),
            Some("Hi Mom,")
        );
        assert_eq!(opening("Linda Ray", &format!("{ask}\n\nmom")).as_deref(), Some("Hi Mom,"));
        // Nor is a firm, unless it is somebody's own.
        assert_eq!(person_name("Jump Barn", "parties@jumpbarn.example"), "");
        assert_eq!(person_name("Imani Grant", "imani@imanigrant.example"), "Imani Grant");
        assert_eq!(person_name("Marlene Getz", "marlene@getzaccounting.example"), "Marlene Getz");
        // A desk is not a person, and nor is an address.
        assert_eq!(opening("Harbor Library Desk", ask).as_deref(), Some("Hi,"));
        assert_eq!(opening("peg@example.com", ask).as_deref(), Some("Hi,"));
    }

    #[test]
    fn the_language_is_the_messages_own() {
        let to_others =
            past(&["Hi Tom,\n\nThe price is the one we have.\n\nBest regards,\nIngrid"; 3]);
        let frame = Frame::of(&FrameOf {
            to: "Lars Ek",
            answering: "Hej Ingrid, har du tid att titta på det här? Jag kan inte öppna filen.",
            to_others: &to_others,
            name: "Ingrid Lind",
            ..FrameOf::default()
        });
        assert_eq!(lines(&frame), (Some("Hej Lars,"), Some("Hälsningar,\nIngrid")));
        assert_eq!(language("ok"), None);
        // Nothing to tell it by: the model is left to see.
        let unknown = Frame::of(&FrameOf { to: "Lars Ek", answering: "??", ..FrameOf::default() });
        assert_eq!(unknown.opening, None);
        assert!(!unknown.ungreeted, "nothing to tell by is not a habit");
    }

    #[test]
    fn a_signature_gives_the_name() {
        let of = |signature| {
            Frame::of(&FrameOf {
                to: "Peg Doyle",
                answering: ASKED,
                to_them: &past(&["Hi Peg,\n\nIt is on the way to you.\n\nRegards, Priya"]),
                name: "Priya Raman",
                signature,
                ..FrameOf::default()
            })
            .closing
        };
        assert_eq!(of("Priya Raman\nChief Operating Officer").as_deref(), Some("Regards,"));
        assert_eq!(of("Best,\nPriya"), None, "it closes the mail by itself");
    }

    #[test]
    fn a_family_name_for_themselves_is_a_name() {
        let to_them = past(&["Hi sweetheart,\n\nWe will be there by four.\n\nLove, Dad"; 2]);
        let frame = Frame::of(&FrameOf {
            to: "Kayla Brand",
            answering: "are you driving down on Wednesday or is it Thursday now",
            to_them: &to_them,
            name: "Walt Brand",
            ..FrameOf::default()
        });
        assert_eq!(lines(&frame), (Some("Hi sweetheart,"), Some("Love, Dad")));
        // Signed as it was told to be, it is signed, and not once more.
        let whole = "Hi sweetheart,\n\nWednesday, after lunch.\n\nLove, Dad";
        assert_eq!(frame.fit(whole, "Walt Brand"), whole);
        assert_eq!(
            frame.fit("Wednesday, after lunch.\n\nLove,\nDad", "Walt Brand").matches("Dad").count(),
            1
        );
        assert_eq!(frame.fit("Wednesday, after lunch.", "Walt Brand"), whole);
    }

    #[test]
    fn what_a_model_leaves_out_is_put_back() {
        let frame = Frame {
            opening: Some("Hi Peg,".into()),
            closing: Some("Thanks,\nPriya".into()),
            kept: true,
            ..Frame::default()
        };
        let fit = |text| frame.fit(text, "Priya Raman");
        let whole = "Hi Peg,\n\nThey are with Ines now.\n\nThanks,\nPriya";
        assert_eq!(fit("They are with Ines now."), whole);
        assert_eq!(fit(whole), whole);
        assert_eq!(fit("Hi Peg, they are with Ines now.\nThanks,\nPriya"), whole);
        assert_eq!(fit("Hi [Name],\nThey are with Ines now.\n\nThanks,"), whole);
        // What the model chose instead stands.
        let own = "Hello Peg,\n\nThey are with Ines now.\n\nMany thanks,\nPriya";
        assert_eq!(fit(own), own);
        assert_eq!(fit("Peg, they are with Ines now."), whole);
        assert_eq!(fit("Hi Peg,\n\nPeg, they are with Ines now.\n\nThanks,\nPriya"), whole);
        // Nothing here is a greeting or a closing, and a word of thanks at the
        // top is not a name.
        assert!(
            fit("Thanks, got them.\n\nMorning works.").starts_with("Hi Peg,\n\nThanks, got them.")
        );
        assert_eq!(fit("  "), "");
    }

    #[test]
    fn somebody_who_has_said_how_they_sign_is_left_alone() {
        let of = |instructions| {
            Frame::of(&FrameOf {
                to: "Peg",
                answering: ASKED,
                name: "Walt",
                instructions,
                ..FrameOf::default()
            })
        };
        assert!(of("Keep it plain.").kept);
        assert!(!of("No greetings, ever.").kept);
        assert_eq!(of("No greetings, ever.").fit("It is in the van.", "Walt"), "It is in the van.");
    }
}
