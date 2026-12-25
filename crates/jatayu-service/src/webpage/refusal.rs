//! Telling a page from a site's refusal to show it.
//!
//! A great many sites stand behind a service that decides, before anything is
//! sent, whether whoever is asking is a person at a browser. Its *no* comes
//! in every shape there is: a 403, a 401, a 405, a page titled "Just a
//! moment…" with a 200, or a page with nothing on it at all. Read as a page,
//! each of those tells the model something false -- that the article says
//! "verify you are human", or says nothing -- so each is recognised here, and
//! the page is asked for another way ([`super::ways`]) or said to be refused.
//!
//! Nothing here gets round a check. It only knows one when it sees one.

/// How a site would not show a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It said so with a status.
    Status(u16),
    /// It put a check for a person at a browser in the page's place.
    Check,
    /// It hung up, or never answered, after taking the connection.
    HungUp,
    /// It sent a page with nothing on it.
    Blank,
}

impl Refusal {
    /// The refusal as a sentence.
    pub fn words(self) -> String {
        match self {
            Refusal::Status(429) => "That site says it has been asked too often.".into(),
            Refusal::Status(status) => {
                format!("That site refused to show the page to this app ({status}).")
            }
            Refusal::Check => {
                "That site refused to show the page to this app: it put a check for robots in \
                 its place."
                    .into()
            }
            Refusal::HungUp => {
                "That site took the connection and then closed it or never answered, which is \
                 how some sites refuse an app."
                    .into()
            }
            Refusal::Blank => "That site sent a page with nothing on it.".into(),
        }
    }
}

/// The longest a check's page gets, in characters. Past this it is a page
/// that happens to be called what a check is called: an article titled
/// "Access Denied" is an article.
const LONGEST_CHECK: usize = 2_000;

/// How a check's page is titled, in lower case: how the title starts, or all
/// that is left of it once the site's name is off ([`says_check`]).
const TITLES: &[&str] = &[
    "access denied",
    "access to this page has been denied",
    "are you a robot",
    "are you human",
    "attention required!",
    "blocked - ",
    "bot verification",
    "captcha",
    "ddos-guard",
    "human verification",
    "pardon our interruption",
    "please verify you are a human",
    "prove your humanity",
    "robot or human",
    "robot check",
    "security check",
    "security checkpoint",
    "verify you are human",
    "vercel security checkpoint",
    "you have been blocked",
];

/// How a page is titled while a check decides by itself: it goes to the page,
/// or to a refusal, in a few seconds.
const PASSING: &[&str] = &[
    "checking your browser",
    "just a moment",
    "one moment, please",
    "please hold a moment",
    "please wait...",
    "verifying your browser",
    "verifying your connection",
];

/// What a check says, in lower case.
const PHRASES: &[&str] = &[
    "bot or not?",
    "checking if the site connection is secure",
    "click the button below to continue shopping",
    "complete the security check to access",
    "confirm you are a human",
    "enable javascript and cookies to continue",
    "needs to review the security of your connection",
    "our systems have detected unusual traffic",
    "please enable js and disable any ad blocker",
    "press & hold to confirm",
    "press and hold to confirm",
    "prove you're not a robot",
    "unusual activity from your computer network",
    "verify that you're not a robot",
    "verify you are a human",
    "verify you are human",
    "verifying you are human",
    "you have been blocked",
    "you've been blocked",
];

/// Where the checking services keep the checks they put in a frame. A page may
/// have one beside a form of its own, so a frame from here is a check only
/// where there is next to nothing else ([`LONGEST_ROUND_A_FRAME`]).
const FRAMES: &[&str] = &[
    "arkoselabs.com",
    "awswaf.com",
    "captcha-delivery.com",
    "challenges.cloudflare.com",
    "hcaptcha.com",
    "perimeterx.net",
    "px-cloud.net",
    "recaptcha.net",
];

/// The most a page says besides the check in its frame, in characters.
const LONGEST_ROUND_A_FRAME: usize = 200;

/// Whether a status is a site saying no to who is asking, rather than that
/// the page is not there or that the site is in trouble. 405 and 418 are how
/// two of the checking services say it, and 999 is LinkedIn's own.
pub fn is_no(status: u16) -> bool {
    matches!(status, 401 | 403 | 405 | 406 | 418 | 429 | 999)
}

/// Whether a page called `title`, saying `text`, is a check and not a page.
pub fn is_check(title: &str, text: &str) -> bool {
    if text.chars().take(LONGEST_CHECK + 1).count() > LONGEST_CHECK {
        return false;
    }
    let title = title.trim().to_lowercase();
    let text = text.to_lowercase().replace('\u{2019}', "'");
    is_passing(&title)
        || says_check(&title)
        || PHRASES.iter().any(|p| text.contains(p))
        || (text.chars().count() <= LONGEST_ROUND_A_FRAME
            && FRAMES.iter().any(|service| text.contains(service)))
}

/// Whether `title`, in lower case, is what a check is called: "Access denied",
/// or "Reddit - Prove your humanity".
fn says_check(title: &str) -> bool {
    TITLES.iter().any(|t| title.starts_with(t))
        || [" - ", " | "].iter().any(|between| {
            title
                .split(between)
                .any(|part| TITLES.contains(&part.trim().trim_end_matches(['?', '!', '.'])))
        })
}

/// Whether a page called `title` is a check still making up its mind.
pub fn is_passing(title: &str) -> bool {
    let title = title.trim().to_lowercase();
    PASSING.iter().any(|t| title.starts_with(t))
}

/// The headers the checking services mark their answers with: Cloudflare,
/// Amazon and DataDome.
pub fn is_marked(headers: &reqwest::header::HeaderMap) -> bool {
    let says = |name: &str, value: &str| {
        headers.get(name).and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains(value))
    };
    says("cf-mitigated", "challenge")
        || says("x-amzn-waf-action", "challenge")
        || says("x-amzn-waf-action", "captcha")
        || headers.contains_key("x-dd-b")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checks_met_in_the_wild_are_known() {
        for (title, text) in [
            ("Just a moment...", "Enable JavaScript and cookies to continue"),
            ("Attention Required! | Cloudflare", "Sorry, you have been blocked"),
            ("Access Denied", "You don't have permission to access this server."),
            ("Access to this page has been denied", "Press & Hold to confirm you are"),
            (
                "Bloomberg - Are you a robot?",
                "We've detected unusual activity from your computer network",
            ),
            ("yelp.com", "Please enable JS and disable any ad blocker"),
            (
                "Robot or human?",
                "Activate and hold the button to confirm that you\u{2019}re human.",
            ),
            (
                "Reddit - Prove your humanity",
                "We\u{2019}re committed to safety and security. But not for bots.",
            ),
            ("Amazon.com", "Click the button below to continue shopping"),
            ("Pardon Our Interruption", "As you were browsing something about your browser"),
            ("reuters.com", "(a frame from geo.captcha-delivery.com, not shown)"),
        ] {
            assert!(is_check(title, text), "{title}: {text}");
        }
    }

    #[test]
    fn a_page_about_a_check_is_a_page() {
        let article = "How the web learned to ask whether you are a robot, and why. ".repeat(60);
        assert!(!is_check("Access Denied: a history of the CAPTCHA", &article));
        assert!(!is_check("Just a moment - a novel", &article));
        assert!(!is_check("Example Domain", "This domain is for use in examples."));
        assert!(!is_check("Moments", "Just a moment of your time"));
        assert!(!is_check("Airport news - Security checks to take longer", "From Monday."));
        let form = "Tell the harbour office what you need and somebody will write back. ".repeat(4);
        let form = form + "(a frame from challenges.cloudflare.com, not shown)";
        assert!(!is_check("Write to us", &form), "a form with a check beside it");
    }

    #[test]
    fn a_status_that_is_not_about_who_asks_is_not_a_refusal() {
        for status in [401, 403, 405, 429, 999] {
            assert!(is_no(status), "{status}");
        }
        for status in [200, 301, 404, 410, 451, 500, 502, 503] {
            assert!(!is_no(status), "{status}");
        }
    }

    #[test]
    fn only_a_check_still_deciding_is_worth_waiting_for() {
        assert!(is_passing("Just a moment..."));
        assert!(!is_passing("Attention Required! | Cloudflare"));
        assert!(!is_passing("The Atlantic"));
    }

    #[test]
    fn a_check_marked_by_whoever_made_it_is_known_by_its_mark() {
        let marked = |name: &'static str, value: &str| {
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert(name, value.parse().unwrap());
            is_marked(&headers)
        };
        assert!(marked("cf-mitigated", "challenge"));
        assert!(marked("x-amzn-waf-action", "captcha"));
        assert!(marked("x-dd-b", "1"));
        // On every page of a site DataDome guards, shown or not.
        assert!(!marked("x-datadome", "protected"));
        assert!(!marked("server", "cloudflare"));
    }
}
