//! This phone's notifications, the parts that need no phone.
//!
//! The person's switch and what the computer was last told live in
//! `phone.json` ([`NotifyConfig`]); what the settings page is shown is
//! [`PhoneNotify`]; and the rules -- when to tell the computer about this
//! phone again, which address a tap may open -- are plain functions here, so
//! they are tested on a desktop. The commands, and everything that reaches the
//! plugin or the computer, are `notify_shell`. See
//! `docs/plans/phone-notifications.md`.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// How long the computer's note of this phone is trusted before it is
/// written again. Apple can change a device token without a word, and a
/// computer that lost its list is put right by the next pass.
pub(crate) const RENEW_SECONDS: i64 = 24 * 60 * 60;

/// The most a notification's address may be: it comes from a push, which is
/// somebody else's data until it has been looked at.
const MAX_URL_CHARS: usize = 512;

/// What the computer was last told, and by whom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Registered {
    /// The device token it was given, which is how it lists this phone.
    pub token: String,
    /// The pairing it was told on (a connection's id, as `PhoneConfig::server`).
    pub server: String,
    /// When.
    pub at: Timestamp,
    /// The id the computer gave this phone in its list, which is how the
    /// settings page says which row is this one.
    #[serde(default)]
    pub phone: Option<String>,
}

impl Registered {
    /// The same entry on the same computer, whenever it was written.
    fn same(&self, other: &Registered) -> bool {
        self.server == other.server && self.token == other.token
    }
}

/// `phone.json`'s part for notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct NotifyConfig {
    /// The person's switch. On until they say otherwise.
    pub on: bool,
    /// What the computer holds for this phone, when it holds anything.
    pub registered: Option<Registered>,
    /// Computers that still list this phone and are to be told it has left:
    /// they could not be reached when it did. Told when they can be.
    pub leaving: Vec<Registered>,
    /// Why the last attempt to get notifications going failed, in a sentence
    /// for a person; empty when it did not.
    pub problem: String,
}

impl Default for NotifyConfig {
    fn default() -> Self {
        Self { on: true, registered: None, leaving: Vec::new(), problem: String::new() }
    }
}

impl NotifyConfig {
    /// The computer on pairing `server` holds this phone.
    pub(crate) fn registered_on(&self, server: &str) -> bool {
        self.registered.as_ref().is_some_and(|r| r.server == server)
    }

    /// This phone takes no more notifications where it is registered: that
    /// computer is to be told.
    pub(crate) fn part(&mut self) {
        if let Some(held) = self.registered.take() {
            self.leaving.retain(|l| !l.same(&held));
            self.leaving.push(held);
        }
    }

    /// A computer took this phone as `now`. One that held it before -- another
    /// computer, or this one by a token Apple has replaced -- is to be told
    /// it has left.
    pub(crate) fn hold(&mut self, now: Registered) {
        if self.registered.as_ref().is_some_and(|held| !held.same(&now)) {
            self.part();
        }
        self.leaving.retain(|l| !l.same(&now));
        self.registered = Some(now);
    }

    /// `left`'s computer no longer lists this phone.
    pub(crate) fn told(&mut self, left: &Registered) {
        self.leaving.retain(|l| !l.same(left));
    }
}

/// Whether the computer on `server` is to be told this phone's `token`: it
/// has not been, it was told another one or on another pairing, or it was
/// told a day ago or more.
pub(crate) fn must_tell(
    kept: Option<&Registered>,
    token: &str,
    server: &str,
    now: Timestamp,
) -> bool {
    match kept {
        None => true,
        Some(kept) => {
            kept.token != token
                || kept.server != server
                || now.as_second().saturating_sub(kept.at.as_second()) >= RENEW_SECONDS
        }
    }
}

/// `PhoneNotify` in `ui/src/lib/types.ts`: what the settings page and the
/// notification service are shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhoneNotify {
    /// This phone can show the system's notifications at all.
    pub supported: bool,
    /// A closed app can be reached: Apple's push (iPhone). Android shows
    /// notifications only while the app runs.
    pub push: bool,
    /// `granted`, `denied`, `ask` or `unsupported`.
    pub permission: &'static str,
    /// The person's switch.
    pub on: bool,
    /// The computer holds this phone, for a push to reach.
    pub registered: bool,
    /// The computer's id for this phone in its list; none when it holds none.
    pub phone: Option<String>,
    /// What is wrong, in a sentence for a person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// Where a tap may go. The address of a push or of a page's notification is
/// data, not code: only a path with a query inside the app (`/?notice=...`),
/// short, and with no control characters, is passed on.
pub(crate) fn clean_url(url: &str) -> Option<String> {
    let fine = url.starts_with("/?")
        && url.chars().count() <= MAX_URL_CHARS
        && !url.chars().any(char::is_control);
    fine.then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn told(token: &str, server: &str, when: &str) -> Registered {
        Registered { token: token.into(), server: server.into(), at: at(when), phone: None }
    }

    #[test]
    fn only_a_short_path_with_a_query_inside_the_app_is_followed() {
        assert_eq!(clean_url("/?notice=n_1").as_deref(), Some("/?notice=n_1"));
        assert_eq!(clean_url("/?call=c1&x=y").as_deref(), Some("/?call=c1&x=y"));
        for bad in [
            "",
            "/",
            "https://evil.example/?x=1",
            "//evil.example/?x",
            "jatayu://x/?a=1",
            "javascript:alert(1)",
            "/?a=1\nb",
            "?notice=1",
        ] {
            assert_eq!(clean_url(bad), None, "{bad:?}");
        }
        let longest = format!("/?{}", "a".repeat(510));
        assert_eq!(clean_url(&longest).as_deref(), Some(longest.as_str()));
        assert_eq!(clean_url(&format!("{longest}a")), None);
    }

    #[test]
    fn the_computer_is_told_again_when_something_changed_or_a_day_has_gone() {
        let kept = told("aa", "dev-1", "2026-12-12T08:00:00Z");
        let soon = at("2026-12-12T20:00:00Z");
        assert!(must_tell(None, "aa", "dev-1", soon), "never told");
        assert!(!must_tell(Some(&kept), "aa", "dev-1", soon), "same, and recent");
        assert!(must_tell(Some(&kept), "bb", "dev-1", soon), "Apple gave another token");
        assert!(must_tell(Some(&kept), "aa", "dev-2", soon), "another computer");
        assert!(!must_tell(Some(&kept), "aa", "dev-1", at("2026-12-13T07:59:59Z")));
        assert!(must_tell(Some(&kept), "aa", "dev-1", at("2026-12-13T08:00:00Z")));
        // A clock that went back is not a day.
        assert!(!must_tell(Some(&kept), "aa", "dev-1", at("2026-12-12T07:00:00Z")));
    }

    #[test]
    fn a_computer_that_holds_this_phone_is_owed_word_until_it_has_had_it() {
        let when = "2026-12-12T08:00:00Z";
        let mut config = NotifyConfig::default();
        config.hold(told("aa", "home", when));
        config.hold(told("aa", "home", "2026-12-13T08:00:00Z"));
        assert!(config.leaving.is_empty(), "the same entry, told again");
        // Another computer: the first still lists this phone.
        config.hold(told("aa", "work", when));
        assert!(config.registered_on("work"));
        assert_eq!(
            config.leaving,
            [told("aa", "home", when)].map(|mut r| {
                r.at = at("2026-12-13T08:00:00Z");
                r
            })
        );
        // Apple gave another token.
        config.hold(told("bb", "work", when));
        assert_eq!(config.leaving.len(), 2);
        // Back on the first, which then holds it again.
        config.hold(told("aa", "home", when));
        assert_eq!(config.leaving.iter().filter(|l| l.server == "home").count(), 0);
        // Switched off: the last one is to be told as well, once.
        config.part();
        config.part();
        assert!(config.registered.is_none());
        let owed = config.leaving.clone();
        assert_eq!(owed.len(), 3);
        for left in &owed {
            config.told(left);
        }
        assert!(config.leaving.is_empty());
    }

    #[test]
    fn notifications_are_on_until_the_person_says_otherwise() {
        let config: NotifyConfig = serde_json::from_str("{}").unwrap();
        assert!(config.on && config.registered.is_none() && config.problem.is_empty());
        let off: NotifyConfig = serde_json::from_str(r#"{"on":false}"#).unwrap();
        assert!(!off.on);
        let registered = Some(told("aa", "dev-1", "2026-12-12T08:00:00Z"));
        let held = NotifyConfig { registered, ..Default::default() };
        assert!(held.registered_on("dev-1") && !held.registered_on("dev-2"));
    }

    #[test]
    fn the_page_is_shown_the_shape_it_expects() {
        let shown = PhoneNotify {
            supported: true,
            push: true,
            permission: "granted",
            on: true,
            registered: false,
            phone: None,
            problem: None,
        };
        assert_eq!(
            serde_json::to_value(&shown).unwrap(),
            serde_json::json!({
                "supported": true, "push": true, "permission": "granted",
                "on": true, "registered": false, "phone": null
            })
        );
    }
}
