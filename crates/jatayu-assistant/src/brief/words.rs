//! The words that say how much something weighs, what kind of day it is, and
//! whether it can be put off.
//!
//! Short lists of plain words, because this is what the choosing goes by and it has
//! to be seen to be fair: a list can be read and argued with. They decide what comes
//! first, never what is true.

use jatayu_core::text::one_line;

/// Whether `text` says any of `wanted`, each a word or several, as whole words.
fn says(text: &str, wanted: &[&str]) -> bool {
    let text = format!(" {} ", spaced(text));
    wanted.iter().any(|w| text.contains(&format!(" {w} ")))
}

/// Words alone, in lower case, with one space between them.
fn spaced(text: &str) -> String {
    let words: String = text
        .to_lowercase()
        .replace('\u{2019}', "'")
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' })
        .collect();
    one_line(&words)
}

/// What cannot be undone when it is missed.
const LEGAL: &[&str] = &[
    "court",
    "hearing",
    "subpoena",
    "visa",
    "immigration",
    "citizenship",
    "passport",
    "permit",
    "license",
    "licence",
    "inspection",
    "re inspection",
    "notary",
    "notarized",
    "lease",
    "eviction",
    "custody",
    "home study",
    "police certificate",
    "declaration",
    "affidavit",
    "motion to",
    "opposition to",
];
const HEALTH: &[&str] = &[
    "doctor",
    "clinic",
    "hospital",
    "surgery",
    "surgeon",
    "biopsy",
    "prescription",
    "refill",
    "pharmacy",
    "insulin",
    "vaccine",
    "vaccination",
    "pediatrician",
    "cardiologist",
    "oncology",
    "mammogram",
    "blood pressure",
    "blood thinner",
    "medication",
    "ct scan",
    "mri",
    "scan results",
    "test results",
    "medicare",
];
const MONEY: &[&str] = &[
    "rent",
    "mortgage",
    "tax",
    "taxes",
    "payroll",
    "overdraft",
    "overdrawn",
    "penalty",
    "late fee",
    "past due",
    "final notice",
    "premium",
    "insurance",
    "tuition",
    "financial aid",
    "shut off",
    "shutoff",
    "property tax",
    "sales tax",
];
const CHILD: &[&str] = &[
    "school",
    "daycare",
    "teacher",
    "permission slip",
    "permission slips",
    "field trip",
    "kindergarten",
    "school pickup",
    "conference week",
    "conferences",
    "conference time",
    "conference times",
    "parent teacher",
    "babysitter",
    "nanny",
    "school office",
];

/// What is offered once, and closes.
const CHANCES: &[&str] = &[
    "application",
    "scholarship",
    "job offer",
    "interview",
    "expires",
    "expire",
    "renews",
    "auto renew",
    "auto renews",
    "let it renew",
    "written notice",
    "offer closes",
    "registration opens",
    "registration closes",
];

/// Whether missing it cannot be undone: the law, somebody's health, money that costs
/// more late, a child, a chance that closes.
pub(super) fn is_weighty(text: &str) -> bool {
    is_grave(text) || says(text, CHANCES)
}

/// The same without the chances, which mail sent to many is full of.
pub(super) fn is_grave(text: &str) -> bool {
    [LEGAL, HEALTH, MONEY, CHILD].iter().any(|list| says(text, list))
}

/// Whether a bill or a renewal sees to itself.
pub(super) fn sees_to_itself(text: &str) -> bool {
    says(
        text,
        &[
            "autopay",
            "auto pay",
            "automatic payment",
            "automatically",
            "no action",
            "nothing to do",
            "for your records",
            "no response is required",
        ],
    )
}

/// Whether whoever wrote `text` says that nobody has to answer it.
pub(super) fn needs_no_answer(text: &str) -> bool {
    says(
        text,
        &[
            "no response is required",
            "no response required",
            "no response needed",
            "no reply needed",
            "no reply is needed",
            "no reply necessary",
            "no need to reply",
            "no need to respond",
            "no need to answer",
            "no action needed",
            "no action is needed",
            "no action required",
            "no action is required",
        ],
    )
}

/// What closes or lapses at a time, and is not something that takes place then.
pub(super) fn lapses(text: &str) -> bool {
    says(
        text,
        &[
            "expires", "expire", "expiring", "closes", "cutoff", "cut off", "deadline", "due",
            "runs out", "last day", "opens", "dies",
        ],
    )
}

/// Whether something to do is an answer to somebody.
pub(super) fn is_an_answer(title: &str) -> bool {
    let first = title.split_whitespace().next().unwrap_or_default().to_lowercase();
    matches!(
        first.as_str(),
        "answer" | "reply" | "tell" | "respond" | "write" | "email" | "text" | "confirm" | "give"
    ) || says(title, &["get back to"])
}

/// Whether a task is to get something out of `who`: it is not theirs to do. Getting the
/// children out of school is.
pub(super) fn is_a_chase(title: &str, who: &str) -> bool {
    let words = spaced(title);
    let first = words.split(' ').next().unwrap_or_default();
    let name = who.split_whitespace().next().unwrap_or_default().to_lowercase();
    matches!(first, "chase" | "remind" | "nudge" | "waiting")
        || first == "get"
            && !name.is_empty()
            && format!("{words} ").contains(&format!(" out of {name} "))
}

/// Whether the note on a task says that they asked somebody for it: "Asked Thursday". It
/// does not when they were asked: "Asked by Brenda".
pub(super) fn was_asked_for(note: &str) -> bool {
    note.split(['.', '\n', ';']).any(|sentence| {
        let said = spaced(sentence);
        let mut words = said.split(' ').filter(|w| !w.is_empty());
        words.next() == Some("asked")
            && !matches!(words.next(), Some("by" | "me" | "to" | "for" | "if" | "whether"))
    })
}

/// Whether mail from a stranger is after a password or a fee, as a fraud is and a brief is
/// not the place to look into.
pub(super) fn wants_too_much(text: &str) -> bool {
    says(
        text,
        &[
            "password",
            "processing fee",
            "gift card",
            "gift cards",
            "wire transfer",
            "verify your account",
            "verify your identity",
            "confirm your account",
            "social security number",
        ],
    )
}

/// Whether a task is to get something to somebody, or to tell them.
pub(super) fn is_theirs_to_do(title: &str) -> bool {
    let first = title.split_whitespace().next().unwrap_or_default().to_lowercase();
    is_an_answer(title)
        || matches!(first.as_str(), "send" | "sign" | "pay" | "call" | "decide" | "share" | "show")
}

/// Whether whoever wrote `text` takes back what they asked: "Never mind, Ravi has it".
/// "Disregard this if you have paid" takes nothing back.
pub(super) fn is_taken_back(text: &str) -> bool {
    let start = spaced(&text.chars().take(80).collect::<String>());
    ["never mind", "nevermind", "nvm", "scratch that", "disregard my", "ignore my last"]
        .iter()
        .any(|w| format!(" {start} ").contains(&format!(" {w} ")))
}

/// A meeting that is there every week, by what it is called.
pub(super) fn is_usual(title: &str) -> bool {
    says(
        title,
        &[
            "stand up",
            "standup",
            "1 1",
            "one on one",
            "sync",
            "check in",
            "all hands",
            "retro",
            "scrum",
            "huddle",
            "team meeting",
            "gym",
            "run",
            "sleep",
        ],
    )
}

/// A day with one of these on it is a hard one.
const HARD: &[&str] = &[
    "funeral",
    // "Memorial Day" and "wake at 5:30" are ordinary.
    "memorial service",
    "memorial for",
    "wake for",
    "burial",
    "cremation",
    "shiva",
    "hospice",
    "biopsy",
    "surgery",
    "operation at",
    "chemo",
    "chemotherapy",
    "radiation",
    "miscarriage",
    "oncology",
    "oncologist",
    "scattering",
    "mass for",
    "anniversary of his death",
    "anniversary of her death",
    "passed away",
];

pub(super) fn is_hard(text: &str) -> bool {
    says(text, HARD)
}

/// An all-day event of their own by one of these names is a day off.
const OFF: &[&str] = &[
    "vacation",
    "pto",
    "day off",
    "annual leave",
    "on leave",
    "out of office",
    "ooo",
    "holiday",
    "holidays",
    "closed",
    "offsite holiday",
    "semester break",
    "winter break",
    "spring break",
];

/// Whether a word is a month's or a weekday's, which says nothing of what is on.
pub(super) fn is_of_the_calendar(word: &str) -> bool {
    const DAYS: &[&str] = &[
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
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    // Shortened as `stems` leaves it, or as people do.
    word.chars().count() >= 3 && DAYS.iter().any(|day| day.starts_with(word))
}

/// Whether a word is one that every birthday shares with the next.
pub(super) fn is_of_every_birthday(word: &str) -> bool {
    ["birthd", "annive", "party", "parti"].iter().any(|start| word.starts_with(start))
}

/// Whether `text`, the beginning of a message, reads as an answer to something.
pub(super) fn answers_something(text: &str) -> bool {
    const ANSWERS: &[&str] = &[
        "yes",
        "yep",
        "yeah",
        "no",
        "nope",
        "sure",
        "ok",
        "okay",
        "of course",
        "got your",
        "attached",
        "here is",
        "here are",
        "here's",
        "as you asked",
        "to answer",
        "will do",
        "done",
        "sorry",
    ];
    says(text, ANSWERS)
}

/// Whether something on a school's or somebody else's calendar is time off.
pub(super) fn is_a_break(title: &str) -> bool {
    says(title, OFF)
}

/// Whether an all-day event called `title` is time off of whoever goes by `first`. One
/// that names somebody else of `others` is that person's, and on a calendar that is not
/// `mine` one has to be plain about whose it is: "Dana PTO" is on many a team's.
pub(super) fn is_off(title: &str, first: &str, others: &[String], mine: bool) -> bool {
    let text = spaced(title);
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    let Some((at, len)) = OFF.iter().find_map(|phrase| {
        let phrase: Vec<&str> = phrase.split(' ').collect();
        let at = words.windows(phrase.len()).position(|w| w == phrase)?;
        Some((at, phrase.len()))
    }) else {
        return false;
    };
    let whose = |w: &str| w.strip_suffix("'s").unwrap_or(w).to_string();
    let named = |i: &usize| {
        let with = *i > 0 && matches!(words[i - 1], "with" | "and");
        !with && others.contains(&whose(words[*i]))
    };
    if (0..words.len()).any(|i| named(&i)) {
        return false;
    }
    let plain = |w: &&str| {
        whose(w) == first
            || matches!(
                *w,
                "my" | "our"
                    | "the"
                    | "a"
                    | "half"
                    | "full"
                    | "day"
                    | "days"
                    | "all"
                    | "office"
                    | "company"
                    | "work"
                    | "family"
                    | "summer"
                    | "winter"
                    | "spring"
                    | "fall"
                    | "public"
                    | "bank"
                    | "national"
            )
    };
    let before = words[..at].iter().all(plain);
    if words[at] == "closed" || !mine {
        let after = words.get(at + len).is_none_or(|w| {
            plain(w) || matches!(*w, "in" | "at" | "to" | "with" | "from" | "until" | "for" | "and")
        });
        return before && after;
    }
    true
}

/// Whether a sentence leaves it open: an offer, a thought, a maybe.
pub(super) fn is_open(sentence: &str) -> bool {
    says(
        sentence,
        &[
            "or",
            "could",
            "maybe",
            "might",
            "if",
            "either",
            "possibly",
            "tentative",
            "proposed",
            "offered",
            "suggested",
            "options",
            "ideally",
            "would",
            "was",
            "were",
            "last",
            "canceled",
            "cancelled",
            "postponed",
            "called off",
        ],
    )
}

/// Whether it is when to set off that is said.
pub(super) fn is_leaving(sentence: &str) -> bool {
    says(sentence, &["leave", "leaving", "set off", "head out", "out by", "out of the door"])
}

/// What a message that wants something says.
const ASKS: &[&str] = &[
    "please",
    "could you",
    "can you",
    "would you",
    "will you",
    "are you able",
    "let me know",
    "let us know",
    "need you",
    "need your",
    "need a",
    "need the",
    "we need",
    "i need",
    "need to know",
    "waiting for",
    "waiting on",
    "confirm",
    "rsvp",
    "sign",
    "approve",
    "reply",
    "send me",
    "send us",
    "send it",
    "get back to",
    "your call",
    "your decision",
    "decide",
    "tell me",
    "due",
    "deadline",
    "by the end",
    "expires",
    "required",
];

pub(super) fn asks(text: &str) -> bool {
    text.contains('?') || says(text, ASKS)
}

/// What says that a day named after it is the last one: "by Friday", "due the 30th".
const DEADLINE: &[&str] = &[
    "by",
    "due",
    "before",
    "deadline",
    "until",
    "expires",
    "expire",
    "closes",
    "close",
    "no later than",
    "latest",
    "ends",
    "cutoff",
    "cut off",
    "last day",
    "runs out",
    "renews",
];

pub(super) fn is_deadline(sentence: &str) -> bool {
    says(sentence, DEADLINE)
}

/// What a task that gets an occasion started begins with or is about.
const STARTS: &[&str] = &[
    "book",
    "order",
    "buy",
    "present",
    "gift",
    "flight",
    "flights",
    "renew",
    "register",
    "registration",
    "rsvp",
    "invite",
    "invites",
    "invitations",
    "cake",
    "table",
    "reserve",
    "reservation",
    "ship",
    "mail",
    "post",
    "pack",
    "party",
    "dinner",
    "tickets",
    "ticket",
    "hotel",
    "caterer",
    "flowers",
    "card",
    "smog",
    "emissions",
    "inspection",
    "passport",
    "enroll",
    "enrollment",
    "enrolment",
    "pie",
    "menu",
    "costume",
];

pub(super) fn starts_something(title: &str) -> bool {
    says(title, STARTS)
}

/// What says that something has been seen to.
const SETTLED: &[&str] = &[
    "booked",
    "ordered",
    "bought",
    "reserved",
    "arrived",
    "confirmed",
    "sent",
    "paid",
    "renewed",
    "shipped",
    "posted",
    "picked up",
    "all set",
];

pub(super) fn is_settled(text: &str) -> bool {
    says(text, SETTLED)
}

/// Areas, projects and cards that are about work.
const WORK: &[&str] = &[
    "work",
    "payroll",
    "hiring",
    "job",
    "business",
    "career",
    "client",
    "clients",
    "company",
    "colleague",
    "coworker",
    "manager",
    "boss",
    "firm",
    "customer",
    "vendor",
    "supplier",
    "team",
    "school work",
    "study",
    "classes",
    "coursework",
    "startup",
    "restaurant",
    "shop",
    "practice",
    "hospital",
    "office",
    "professional",
    "assistant",
    "partner at",
    "investor",
    "employee",
];

pub(super) fn is_work(text: &str) -> bool {
    says(text, WORK)
}

/// Who somebody is to them, and what is theirs at home.
const LIFE: &[&str] = &[
    "wife",
    "husband",
    "partner",
    "mother",
    "father",
    "mom",
    "mum",
    "dad",
    "amma",
    "appa",
    "mama",
    "baba",
    "parent",
    "sister",
    "brother",
    "son",
    "daughter",
    "aunt",
    "aunty",
    "uncle",
    "tia",
    "tio",
    "cousin",
    "grandmother",
    "grandfather",
    "grandma",
    "grandpa",
    "niece",
    "nephew",
    "friend",
    "neighbor",
    "neighbour",
    "family",
    "home",
    "kids",
    "children",
    "health",
    "dentist",
    "doctor",
    "flu shot",
    "birthday",
    "anniversary",
    "present",
    "gift",
    "library",
    "groceries",
    "school",
    "vet",
    "garden",
    "car",
    "fitness",
    "gym",
    "in law",
    "godmother",
    "godfather",
    "faith",
    "church",
    "roommate",
];

pub(super) fn is_life(text: &str) -> bool {
    says(text, LIFE)
}

/// Who is family, from a card's "relationship".
const FAMILY: &[&str] = &[
    "wife",
    "husband",
    "partner",
    "spouse",
    "fiancé",
    "fiancée",
    "girlfriend",
    "boyfriend",
    "mother",
    "father",
    "mom",
    "mum",
    "dad",
    "parent",
    "sister",
    "brother",
    "son",
    "daughter",
    "aunt",
    "uncle",
    "cousin",
    "grandmother",
    "grandfather",
    "grandson",
    "granddaughter",
    "niece",
    "nephew",
];

pub(super) fn is_family(relationship: &str) -> bool {
    says(relationship, FAMILY) && !says(relationship, &["business partner", "partner at"])
}

/// Whoever they share their life with.
pub(super) fn is_spouse(relationship: &str) -> bool {
    const SPOUSE: &[&str] =
        &["wife", "husband", "partner", "spouse", "fiancé", "fiancée", "girlfriend", "boyfriend"];
    says(relationship, SPOUSE) && is_family(relationship)
}

/// Whether somebody is who they answer to.
pub(super) fn is_in_charge(relationship: &str) -> bool {
    says(
        relationship,
        &["boss", "manager", "my manager", "chair", "supervisor", "advisor", "head of"],
    )
}

/// Festivals with a date of their own, which no calendar is needed for. The ones that
/// move are read from a calendar that has them.
const FIXED: &[(&str, i8, i8)] = &[
    ("Valentine\u{2019}s Day", 2, 14),
    ("Halloween", 10, 31),
    ("Christmas Eve", 12, 24),
    ("Christmas", 12, 25),
    ("New Year\u{2019}s Eve", 12, 31),
    ("New Year\u{2019}s Day", 1, 1),
];

/// The month and day of a festival by this name, where it has one.
pub(super) fn fixed_festival(name: &str) -> Option<(&'static str, i8, i8)> {
    let name = spaced(name);
    FIXED.iter().find(|(n, _, _)| spaced(n) == name).copied()
}

/// What each kind of thing coming up is called, by the words in its title.
pub(super) fn is_trip(text: &str) -> bool {
    says(
        text,
        &[
            "flight",
            "flights",
            "fly",
            "flying",
            "trip",
            "travel",
            "train to",
            "visit to",
            "wedding",
            "cruise",
            "road trip",
        ],
    )
}

pub(super) fn is_party(text: &str) -> bool {
    says(
        text,
        &[
            "party",
            "birthday",
            "anniversary",
            "wedding",
            "shower",
            "dinner for",
            "reunion",
            "housewarming",
            "graduation",
        ],
    )
}

/// A festival with presents in it, which wants more time than a dinner does.
pub(super) fn is_giving(festival: &str) -> bool {
    says(festival, &["christmas", "hanukkah", "eid", "diwali"])
}

/// A calendar of holidays, by its name.
pub(super) fn is_holidays(calendar: &str) -> bool {
    says(calendar, &["holidays", "holiday", "festivals", "observances"])
}

pub(super) fn is_school(text: &str) -> bool {
    says(
        text,
        &[
            "concert",
            "conference",
            "conferences",
            "recital",
            "winter break",
            "spring break",
            "no school",
            "picture day",
            "field trip",
            "play",
            "graduation",
            "exam",
            "exams",
            "finals",
            "regionals",
            "tournament",
            "open house",
            "book fair",
            "essay",
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_a_whole_word_whatever_stands_round_it() {
        assert!(is_weighty("Sign the lease, by Friday"));
        assert!(!is_weighty("Please release the build"));
        assert!(is_hard("Mass for Dad, 9:30") && !is_hard("A massive release"));
        assert!(is_family("Sister") && !is_family("Business partner"));
        assert_eq!(fixed_festival("new year's eve").map(|f| (f.1, f.2)), Some((12, 31)));
        assert_eq!(fixed_festival("Diwali"), None);
    }

    #[test]
    fn a_task_to_get_something_out_of_somebody_is_a_chase() {
        assert!(is_a_chase("Get the lane numbers out of Terrence", "Terrence Boyle"));
        assert!(is_a_chase("Chase the plumber", ""));
        assert!(!is_a_chase("Get the kids out of school at 2", ""));
        assert!(!is_a_chase("Get Kofi out of daycare early", "Kofi Mensah"));
    }

    #[test]
    fn a_colleague_s_time_off_is_not_theirs() {
        let others = ["dana".to_string()];
        let off = |title: &str, mine: bool| is_off(title, "sam", &others, mine);
        assert!(off("Vacation", false) && off("Sam's PTO", false) && off("Office closed", false));
        assert!(off("Vacation in Maine with Dana", false) && off("Hawaii vacation", true));
        assert!(!off("Dana PTO", true) && !off("PTO: Dana", false) && !off("Priyanka OOO", false));
        assert!(!off("Gym closed", true) && !off("Team sync", true));
    }

    #[test]
    fn a_holiday_and_an_early_start_are_not_hard() {
        assert!(!is_hard("Memorial Day") && !is_hard("Thursday: wake at 5:30, leave by 6"));
        assert!(is_hard("Memorial service for Ed") && is_hard("Wake for Ed, 6 pm"));
    }

    #[test]
    fn a_note_says_who_was_asked() {
        assert!(was_asked_for("Asked Thursday 12th. He said tonight on Monday's call."));
        assert!(!was_asked_for("Asked by Brenda to have it ready."));
        assert!(!was_asked_for("Brenda asked on Thursday."));
    }

    #[test]
    fn a_stranger_after_a_password_or_a_fee_is_known_for_it() {
        assert!(wants_too_much("Sign in with your work email password to review the document"));
        assert!(wants_too_much("A one time processing fee of $49.99 secures your spot"));
        assert!(!wants_too_much("Could you sign the permission slip by Friday?"));
    }

    #[test]
    fn only_what_they_asked_is_taken_back() {
        assert!(is_taken_back("Never mind, Ravi already got the room."));
        assert!(!is_taken_back("Please disregard this if you have paid. It is due Friday."));
    }
}
