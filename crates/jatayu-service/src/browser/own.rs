//! Asking the person's own browser to read a page.
//!
//! The last way to a page that refuses this application every other: the
//! browser the person is using, which sites already know. The extension they
//! installed in it (`extensions/browser`) opens the page in a background tab,
//! reads it, and closes it; it clicks and types nothing. The page opens as it
//! would for them, signed in if they are, which is why they are asked the
//! first time for each site (`ConfirmGate::own_browser_question`).
//!
//! Nothing here can call a browser. The extension asks, over and over, whether
//! there is a page to read ([`OwnBrowser::next`], held for a few seconds each
//! time), and brings back what it read ([`OwnBrowser::answer`]). So this is a
//! queue with a waiting room: a browser counts as connected while it is
//! asking, or did a moment ago.
//!
//! One per person, in [`crate::userstate::UserState`]: one person's pages are
//! never handed to another's browser. Emptied when their vault locks.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use jatayu_core::agent::sites;
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, oneshot};

use super::outline;
use crate::ctx::Caller;
use crate::webpage::refusal;
use crate::webpage::{self, Page};

/// How long after a browser last asked it still counts as connected. The
/// extension asks again at once, or within half a minute if the browser put
/// it to sleep.
const CONNECTED: Duration = Duration::from_secs(60);

/// How long a page may wait to be collected.
const COLLECTED: Duration = Duration::from_secs(40);

/// How long a browser has to read a page it collected.
const READ: Duration = Duration::from_secs(60);

/// The most pages waiting at once.
const MOST: usize = 8;

/// The most of an extension's error that is kept.
const MAX_ERROR_CHARS: usize = 300;

/// A page a browser is asked to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wanted {
    /// What the answer is given under. It cannot be guessed.
    pub id: String,
    pub url: String,
}

/// A page as the extension read it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Read {
    /// Where the tab ended up, by the browser's own account.
    pub url: String,
    #[serde(default)]
    pub title: String,
    /// The outline the extension writes, as it does for the panel beside a
    /// page.
    pub page: String,
    #[serde(default)]
    pub truncated: bool,
}

/// What a browser said of a page: what it read, or why it could not.
pub type Answer = Result<Read, String>;

/// What is said when no browser is there to ask.
pub const NOT_CONNECTED: &str =
    "Their browser is not connected just now, so it could not be asked.";

struct Asked {
    wanted: Wanted,
    /// The browser it was handed to. Nobody else's answer is taken.
    to: Option<Caller>,
    collected: Option<oneshot::Sender<()>>,
    answer: oneshot::Sender<Answer>,
}

#[derive(Default)]
struct Room {
    asked: VecDeque<Asked>,
    /// How many browsers are asking right now.
    asking: usize,
    /// When one last stopped.
    left: Option<Instant>,
}

/// See the module doc.
#[derive(Default)]
pub struct OwnBrowser {
    room: Mutex<Room>,
    /// Rung when there is a page to collect, or none any more.
    bell: Notify,
}

impl OwnBrowser {
    fn room(&self) -> MutexGuard<'_, Room> {
        self.room.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a browser would collect a page now.
    pub fn connected(&self) -> bool {
        let room = self.room();
        room.asking > 0 || room.left.is_some_and(|left| left.elapsed() < CONNECTED)
    }

    /// Have the person's browser read `address`. Giving up on the answer
    /// takes the page back.
    pub async fn read(self: &Arc<Self>, address: &str) -> Result<Page, String> {
        let url = website(address)?;
        let (collected, was_collected) = oneshot::channel();
        let (answer, answered) = oneshot::channel();
        let id = uuid::Uuid::new_v4().simple().to_string();
        {
            let mut room = self.room();
            if room.asked.len() >= MOST {
                return Err("Their browser still has other pages to read. Try again later.".into());
            }
            room.asked.push_back(Asked {
                wanted: Wanted { id: id.clone(), url: url.to_string() },
                to: None,
                collected: Some(collected),
                answer,
            });
        }
        let _placed = Placed { browser: self.clone(), id };
        self.bell.notify_waiters();
        match tokio::time::timeout(COLLECTED, was_collected).await {
            Ok(Ok(())) => {}
            _ => return Err(NOT_CONNECTED.into()),
        }
        let read = match tokio::time::timeout(READ, answered).await {
            Ok(Ok(answer)) => answer?,
            Ok(Err(_)) => return Err(NOT_CONNECTED.into()),
            Err(_) => return Err("Their browser took too long to read that page.".into()),
        };
        page_of(&url, read)
    }

    /// The next page for `who`'s browser to read, waiting up to `within` for
    /// one.
    pub async fn next(self: &Arc<Self>, who: &Caller, within: Duration) -> Option<Wanted> {
        let _asking = Asking::here(self);
        let waiting = async {
            loop {
                // Listening before looking, so that a page asked for in
                // between is not missed.
                let rung = self.bell.notified();
                tokio::pin!(rung);
                rung.as_mut().enable();
                if let Some(wanted) = self.collect(who) {
                    return wanted;
                }
                rung.await;
            }
        };
        tokio::time::timeout(within, waiting).await.ok()
    }

    fn collect(&self, who: &Caller) -> Option<Wanted> {
        let mut room = self.room();
        let asked = room.asked.iter_mut().find(|asked| asked.to.is_none())?;
        asked.to = Some(who.clone());
        if let Some(collected) = asked.collected.take() {
            let _ = collected.send(());
        }
        Some(asked.wanted.clone())
    }

    /// `who`'s browser read the page `id`, or could not. Taken once; `false`
    /// when nobody is waiting for it, or it was not `who` that was asked.
    pub fn answer(&self, who: &Caller, id: &str, answer: Answer) -> bool {
        let asked = {
            let mut room = self.room();
            let at = room
                .asked
                .iter()
                .position(|asked| asked.wanted.id == id && asked.to.as_ref() == Some(who));
            at.and_then(|at| room.asked.remove(at))
        };
        asked.is_some_and(|asked| asked.answer.send(answer).is_ok())
    }

    /// The vault locked: forget what was asked, and any browser that was
    /// asking.
    pub fn on_lock(&self) {
        let forgotten = {
            let mut room = self.room();
            room.left = None;
            std::mem::take(&mut room.asked)
        };
        drop(forgotten);
    }
}

/// `address`, if it is on a website a person could allow by name
/// ([`sites::normalize_site`]). Not one on their computer or their own
/// network, which their browser reaches and this application stays off
/// everywhere else: no bare name, no `localhost`, no address in numbers. The
/// extension holds the same line for itself.
pub fn website(address: &str) -> Result<reqwest::Url, String> {
    let url = webpage::parse(address)?;
    let inside = webpage::literal_ip(&url).is_some()
        || url.host_str().is_none_or(jatayu_core::is_private_network_host);
    if inside || sites::site_of(url.as_str()).is_none() {
        return Err("Only a website can be read in their browser, and that address is not \
                    one."
            .into());
    }
    Ok(url)
}

/// Whether going to `url` reads as doing something rather than reading
/// something: `/orders/cancel?id=5`, `?action=logout`. Sites should not act on
/// an address alone, and some do -- as whoever is signed in. A yes to a site
/// is a yes to reading it, so such an address is asked about every time. The
/// extension has a shorter list of its own, for a link it opens beside a page
/// (`actsAddress` in `actlib.js`).
///
/// The plainest of these words count wherever they are. The others
/// ([`names_a_deed`]) are in too many headlines for that.
pub fn acts(url: &reqwest::Url) -> bool {
    const ONE: [&str; 13] = [
        "approve",
        "cancel",
        "confirm",
        "deactivate",
        "delete",
        "logoff",
        "logout",
        "remove",
        "revoke",
        "signoff",
        "signout",
        "unsubscribe",
        "unsub",
    ];
    const TWO: [[&str; 2]; 4] = [["log", "off"], ["log", "out"], ["sign", "off"], ["sign", "out"]];
    let query = url
        .query_pairs()
        .fold(String::new(), |all, (name, value)| all + " " + &name + " " + &value);
    let words = words_of(&format!("{} {query}", webpage::percent_decoded(url.path())));
    words.iter().any(|word| ONE.contains(&word.as_str()))
        || words.windows(2).any(|two| TWO.iter().any(|t| t[0] == two[0] && t[1] == two[1]))
        || names_a_deed(url)
}

/// Whether `url` names something to do where a site would put it, and not
/// merely somewhere in its words: as one whole part of the path
/// (`/cart/add/5`, `/vote.php`), as what a query is called (`?add-to-cart=5`),
/// or as what one that says what to do is set to (`?action=transfer`). So
/// `/how-to-buy-a-house`, `/transfer-news` and `?q=vote` only show something.
fn names_a_deed(url: &reqwest::Url) -> bool {
    const DEEDS: [&str; 40] = [
        "accept",
        "activate",
        "add",
        "add to bag",
        "add to basket",
        "add to cart",
        "authorise",
        "authorize",
        "buy",
        "buy now",
        "decline",
        "deposit",
        "destroy",
        "disable",
        "donate",
        "downvote",
        "enable",
        "enroll",
        "follow",
        "invite",
        "join",
        "leave",
        "like",
        "pay",
        "pay now",
        "place order",
        "publish",
        "purchase",
        "redeem",
        "reject",
        "reset",
        "reset password",
        "send",
        "send money",
        "subscribe",
        "transfer",
        "unfollow",
        "upvote",
        "vote",
        "withdraw",
    ];
    /// What a query that says what to do is called.
    const SAYS_WHAT: [&str; 9] =
        ["act", "action", "cmd", "command", "do", "method", "op", "operation", "task"];
    // With a number in it, it is the name of something: `/vote-2026`.
    let deed = |text: &str| {
        !text.contains(|c: char| c.is_ascii_digit())
            && DEEDS.contains(&words_of(text).join(" ").as_str())
    };
    let in_path = webpage::percent_decoded(url.path()).split('/').any(|part| {
        // `vote.php`: what comes after the dot is how the site is made.
        deed(part.split_once('.').map_or(part, |(name, _)| name))
    });
    in_path
        || url.query_pairs().any(|(name, value)| {
            deed(&name) || (SAYS_WHAT.contains(&name.to_lowercase().as_str()) && deed(&value))
        })
}

/// The words in part of an address, in lower case: split at anything that is
/// not a letter and inside `cancelOrder`.
fn words_of(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut lower = false;
    for c in text.chars() {
        if !c.is_alphabetic() || (c.is_uppercase() && lower) {
            words.push(String::new());
        }
        if c.is_alphabetic() {
            words.last_mut().expect("never empty").extend(c.to_lowercase());
        }
        lower = c.is_lowercase();
    }
    words.retain(|word| !word.is_empty());
    words
}

/// What the extension read of `asked`, as a page.
///
/// The site must be the one that was asked for, which is the one the person
/// allowed: a page that sent the tab somewhere else -- a sign-in, another
/// site they never agreed to -- is not handed over.
fn page_of(asked: &reqwest::Url, read: Read) -> Result<Page, String> {
    let landed = webpage::parse(&read.url)?;
    let site = |url: &reqwest::Url| {
        let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
        host.strip_prefix("www.").unwrap_or(&host).to_string()
    };
    if site(&landed) != site(asked) {
        return Err(format!(
            "That page sent their browser on to {}, which they were not asked about, so it was \
             not read.",
            site(&landed)
        ));
    }
    let (text, cut) = webpage::tidy(&outline::without_refs(&read.page), webpage::MAX_PAGE_CHARS);
    let title = super::action::flat(&read.title, 200);
    if refusal::is_check(&title, &text) {
        return Err("That site put a check for robots in front of the page in their own browser \
                    too. They can open it themselves and pass the check."
            .into());
    }
    if text.is_empty() {
        return Err("There was nothing on that page in their browser either.".into());
    }
    Ok(Page { url: landed.to_string(), title, text, truncated: read.truncated || cut })
}

/// The answer in a body from the extension, whose words may be long.
pub fn error_of(words: &str) -> String {
    words.trim().chars().take(MAX_ERROR_CHARS).collect()
}

/// A page on the list, taken off it on every way out: read, given up on, or
/// the turn stopped.
struct Placed {
    browser: Arc<OwnBrowser>,
    id: String,
}

impl Drop for Placed {
    fn drop(&mut self) {
        self.browser.room().asked.retain(|asked| asked.wanted.id != self.id);
    }
}

/// A browser asking, counted for as long as it does.
struct Asking(Arc<OwnBrowser>);

impl Asking {
    fn here(browser: &Arc<OwnBrowser>) -> Self {
        browser.room().asking += 1;
        Self(browser.clone())
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        let mut room = self.0.room();
        room.asking = room.asking.saturating_sub(1);
        room.left = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: Duration = Duration::from_millis(50);

    fn read(url: &str, page: &str) -> Read {
        Read { url: url.into(), title: "News".into(), page: page.into(), truncated: false }
    }

    #[tokio::test]
    async fn a_page_goes_to_a_browser_that_asks_and_its_answer_to_whoever_wanted_it() {
        let own = Arc::new(OwnBrowser::default());
        assert!(!own.connected());
        let me = Caller::Device("me".into());
        let wanting = tokio::spawn({
            let own = own.clone();
            async move { own.read("https://www.example.com/a").await }
        });
        let wanted = own.next(&me, Duration::from_secs(5)).await.unwrap();
        assert_eq!(wanted.url, "https://www.example.com/a");
        assert!(own.connected());
        // Handed out once, and answered only by the browser it went to.
        assert_eq!(own.next(&me, SOON).await, None);
        let page = read("https://example.com/a", "# News\n[e4] link \u{201c}More\u{201d}\nWords.");
        assert!(!own.answer(&Caller::Device("other".into()), &wanted.id, Ok(page.clone())));
        assert!(own.answer(&me, &wanted.id, Ok(page.clone())));
        assert!(!own.answer(&me, &wanted.id, Ok(page)));
        let page = wanting.await.unwrap().unwrap();
        assert_eq!(page.text, "# News\nlink \u{201c}More\u{201d}\nWords.");
    }

    #[tokio::test]
    async fn a_page_asked_for_while_a_browser_waits_is_handed_over_at_once() {
        let own = Arc::new(OwnBrowser::default());
        let me = Caller::Device("me".into());
        let asking = tokio::spawn({
            let (own, me) = (own.clone(), me.clone());
            async move { own.next(&me, Duration::from_secs(5)).await }
        });
        tokio::time::sleep(SOON).await;
        assert!(own.connected());
        let wanting = tokio::spawn({
            let own = own.clone();
            async move { own.read("https://example.com/").await }
        });
        let wanted = asking.await.unwrap().unwrap();
        // A turn that is stopped takes its page back.
        wanting.abort();
        let _ = wanting.await;
        assert!(!own.answer(&me, &wanted.id, Err("too late".into())));
    }

    #[tokio::test]
    async fn locking_forgets_the_pages_and_the_browser() {
        let own = Arc::new(OwnBrowser::default());
        let me = Caller::Device("me".into());
        assert_eq!(own.next(&me, SOON).await, None);
        assert!(own.connected());
        let wanting = tokio::spawn({
            let own = own.clone();
            async move { own.read("https://example.com/").await }
        });
        tokio::time::sleep(SOON).await;
        own.on_lock();
        assert!(wanting.await.unwrap().is_err());
        assert!(!own.connected());
    }

    #[test]
    fn only_the_site_that_was_allowed_is_handed_over() {
        let asked = webpage::parse("https://www.example.com/story").unwrap();
        assert!(page_of(&asked, read("https://example.com/story?x=1", "Words.")).is_ok());
        for elsewhere in ["https://login.example.com/", "https://evil.example/", "http://[::1]/"] {
            assert!(page_of(&asked, read(elsewhere, "Words.")).is_err(), "{elsewhere}");
        }
        assert!(page_of(&asked, read("https://example.com/", "  \n")).is_err());
        let check = read("https://example.com/", "Verify you are human by completing this.");
        assert!(page_of(&asked, check).unwrap_err().contains("check for robots"));
    }

    #[test]
    fn an_address_that_does_something_is_told_from_one_that_shows_something() {
        let acts = |address: &str| acts(&webpage::parse(address).unwrap());
        for address in [
            "https://shop.example/orders/cancel?id=5",
            "https://shop.example/orders/cancelOrder/5",
            "https://shop.example/account?action=log-out",
            "https://shop.example/LogOut",
            "https://shop.example/do%5Fdelete/5",
            "https://list.example/u/unsubscribe?u=1",
            "https://bank.example/transfer?to=5512&amount=900",
            "https://bank.example/pay/5512",
            "https://shop.example/cart/add/5",
            "https://shop.example/gp/cart/add.html?id=5",
            "https://shop.example/?add-to-cart=5",
            "https://shop.example/addToCart?id=5",
            "https://news.example/vote?id=5&how=up",
            "https://news.example/vote.php?id=5",
            "https://news.example/index.php?action=subscribe&list=2",
            "https://team.example/invites/5/accept",
        ] {
            assert!(acts(address), "{address}");
        }
        for address in [
            "https://news.example/2026/shop-cancels-its-sale",
            "https://news.example/story?id=5",
            "https://shop.example/orders",
            "https://shop.example/confirmation-bias",
            "https://news.example/how-to-buy-a-house",
            "https://news.example/sport/football/transfer-news",
            "https://news.example/2026/who-to-vote-for",
            "https://news.example/elections/vote-2026",
            "https://news.example/search?q=vote",
            "https://news.example/search?q=how+to+send+money&sort=new",
            "https://shop.example/c/add-ons?order=price",
            "https://forum.example/r/rust/comments/1abcde/follow_up_question/",
        ] {
            assert!(!acts(address), "{address}");
        }
    }

    #[test]
    fn only_a_website_is_read_there() {
        assert!(website("https://www.example.com/a?b=c").is_ok());
        for address in [
            "http://localhost/",
            "http://192.168.1.1/",
            "http://0x7f.1/",
            "http://8.8.8.8/",
            "http://[::1]/",
            "http://router/",
            "http://nas.local/",
            "http://tv.lan/",
            "http://box.tail1234.ts.net/",
            "https://name:word@example.com/",
            "ftp://example.com/",
        ] {
            assert!(website(address).is_err(), "{address}");
        }
    }
}
