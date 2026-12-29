//! This phone's notifications, the parts that need no phone.
//!
//! The person's switch and what the computer was last told live in
//! `phone.json` ([`NotifyConfig`]); what the settings page is shown is
//! [`PhoneNotify`]; and the rules -- when to tell the computer about this
//! phone again, which address a tap may open -- are plain functions here, so
//! they are tested on a desktop. The commands, and everything that reaches the
//! plugin or the computer, are `notify_shell`. See
//! `docs/plans/phone-notifications.md`.

use jatayu_core::notice::{LOCK_WORDS, RECENT, address_for_key};
use jatayu_service::push::relay::Pass;
use jatayu_service::push::{HIDDEN_TITLE, HIDDEN_WORDS, HeldReminder, MAX_TOLD, Preview};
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
    /// The computer reaches it through the relay.
    #[serde(default)]
    pub relayed: bool,
    /// The PushKit VoIP token it was last given, on an iPhone, so that a
    /// changed token reaches the computer too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voip: Option<String>,
}

impl Registered {
    /// The same entry on the same computer, whenever it was written.
    fn same(&self, other: &Registered) -> bool {
        self.server == other.server && self.token == other.token
    }
}

/// How long before it stops working a pass is replaced, in seconds: longer
/// than a phone is usually left unopened.
const PASS_SPARE_SECONDS: i64 = 60 * 24 * 60 * 60;

/// A pass written before platform names were kept was for Apple's alert
/// pushes.
fn apple_platform() -> String {
    "ios".to_string()
}

/// The relay's pass for this phone, and what it was given for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeptPass {
    pub relay: String,
    /// `ios`, `ios-voip` or `android`: the platform the pass was given for.
    #[serde(default = "apple_platform")]
    pub platform: String,
    pub token: String,
    pub sandbox: bool,
    pub pass: Pass,
}

impl KeptPass {
    /// Whether it works for `token` on `platform` at `relay`.
    pub(crate) fn works(
        &self,
        relay: &str,
        platform: &str,
        token: &str,
        sandbox: bool,
        now: Timestamp,
    ) -> bool {
        self.relay == relay
            && self.platform == platform
            && self.token == token
            && self.sandbox == sandbox
            && self.pass.expires > now.as_second()
    }

    /// Whether it is to be replaced, if the relay can be reached.
    pub(crate) fn ending(&self, now: Timestamp) -> bool {
        self.pass.expires - now.as_second() <= PASS_SPARE_SECONDS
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
    /// How much of a notification this phone shows.
    pub preview: Preview,
    /// The relay's pass, when this build uses one.
    pub pass: Option<KeptPass>,
    /// The relay's pass for this iPhone's VoIP pushes, when it uses one.
    #[serde(default)]
    pub voip_pass: Option<KeptPass>,
    /// The person wants reminders and events shown by this phone itself, with
    /// the computer off too. On until they say otherwise.
    pub reminders: bool,
    /// Those it has scheduled, and those it has shown lately.
    pub held: Vec<HeldReminder>,
}

impl Default for NotifyConfig {
    fn default() -> Self {
        Self {
            on: true,
            registered: None,
            leaving: Vec::new(),
            problem: String::new(),
            preview: Preview::default(),
            pass: None,
            voip_pass: None,
            reminders: true,
            held: Vec::new(),
        }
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

/// How long a reminder this phone has shown stays on its list, in seconds: the
/// computer may come to it days late, after a weekend asleep.
const SHOWN_SECONDS: i64 = 3 * 24 * 60 * 60;

/// What the computer may be told at each step of changing which reminders this
/// phone holds from `before` to `next`, so that none is ever held by nobody.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Holding {
    /// To be told before the phone lets go of any; none when it does not.
    pub first: Option<Vec<HeldReminder>>,
    /// All of them from now on: those to come, then those shown lately.
    pub after: Vec<HeldReminder>,
}

pub(crate) fn holding(before: &[HeldReminder], next: &[HeldReminder], now: Timestamp) -> Holding {
    let mut shown: Vec<HeldReminder> = before
        .iter()
        .filter(|h| h.at <= now && now.as_second() - h.at.as_second() < SHOWN_SECONDS)
        .cloned()
        .collect();
    // The latest first: the oldest are what there may be no room for.
    shown.sort_by_key(|h| std::cmp::Reverse(h.at));
    let with_shown = |mut coming: Vec<HeldReminder>| {
        coming.extend(shown.iter().filter(|s| !next.contains(s)).cloned());
        coming.truncate(MAX_TOLD);
        coming
    };
    let kept: Vec<_> = before.iter().filter(|h| h.at > now && next.contains(h)).cloned().collect();
    let lets_go = before.iter().any(|h| h.at > now && !next.contains(h));
    Holding { first: lets_go.then(|| with_shown(kept)), after: with_shown(next.to_vec()) }
}

/// Whether the computer on `server` is to be told this phone's `token` (and
/// its `voip` token, on an iPhone): it has not been, it was told another one
/// or on another pairing, or it was told a day ago or more.
pub(crate) fn must_tell(
    kept: Option<&Registered>,
    token: &str,
    voip: Option<&str>,
    server: &str,
    now: Timestamp,
) -> bool {
    match kept {
        None => true,
        Some(kept) => {
            kept.token != token
                || kept.voip.as_deref() != voip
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
    /// A closed app can be reached: Apple's push on an iPhone, Google's FCM
    /// on Android.
    pub push: bool,
    /// `granted`, `denied`, `ask` or `unsupported`.
    pub permission: &'static str,
    /// The person's switch.
    pub on: bool,
    /// The computer holds this phone, for a push to reach.
    pub registered: bool,
    /// The computer's id for this phone in its list; none when it holds none.
    pub phone: Option<String>,
    /// How much of a notification it shows.
    pub preview: Preview,
    /// Reminders and events are shown by the phone itself.
    pub reminders: bool,
    /// The vault is this phone's own, so there is no computer to push.
    pub own: bool,
    /// The computer reaches it through the relay -- or, before it holds this
    /// phone, is expected to -- so nobody need add a key of Apple's.
    pub relayed: bool,
    /// What is wrong, in a sentence for a person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// Whether the phone, holding `held`, shows by itself the notification `key`:
/// the reminder set for `at`, or, where the moment is not known, one whose
/// moment was just now.
pub(crate) fn shows(
    held: &[HeldReminder],
    key: &str,
    at: Option<Timestamp>,
    now: Timestamp,
) -> bool {
    match at {
        Some(at) => held.iter().any(|h| h.key == key && h.at == at),
        None => held.iter().any(|h| h.just_shown(key, now)),
    }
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

/// `title` and `body` as a phone with `preview` shows what it posts itself:
/// both, the title and [`LOCK_WORDS`] where the words are `private` and its
/// person asked for care or there are none, or only that there is something.
/// The body is never empty.
pub(crate) fn words(preview: Preview, title: &str, body: &str, private: bool) -> (String, String) {
    match preview {
        Preview::Hidden => (HIDDEN_TITLE.into(), HIDDEN_WORDS.into()),
        Preview::Careful if private => (title.into(), LOCK_WORDS.into()),
        _ if body.trim().is_empty() => (title.into(), LOCK_WORDS.into()),
        Preview::Full | Preview::Careful => (title.into(), body.into()),
    }
}

/// Where a tap on a notification this shell posts goes: `url` when it is one
/// of the app's, else what `key` names, else the list of recent
/// notifications, so that no tap opens the app on whatever was there before
/// (`docs/plans/notifications-that-open.md`).
pub(crate) fn tap_address(url: Option<&str>, key: &str) -> String {
    url.and_then(clean_url)
        .or_else(|| address_for_key(Some(key), None))
        .unwrap_or_else(|| RECENT.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_notification_keeps_its_words_back_under_the_careful_setting() {
        let shown = |preview, private| words(preview, "Dr. Rao", "Your results are in.", private);
        let whole = ("Dr. Rao".to_string(), "Your results are in.".to_string());
        assert_eq!(shown(Preview::Careful, true), ("Dr. Rao".to_string(), LOCK_WORDS.into()));
        assert_eq!(shown(Preview::Careful, false), whole);
        assert_eq!(shown(Preview::Full, true), whole);
        assert_eq!(shown(Preview::Hidden, false), (HIDDEN_TITLE.into(), HIDDEN_WORDS.into()));
        let none = words(Preview::Full, "Dr. Rao", " ", false);
        assert_eq!(none, ("Dr. Rao".to_string(), LOCK_WORDS.into()), "never an empty body");
    }

    #[test]
    fn a_pass_is_kept_while_it_is_for_this_phone_and_has_months_left() {
        let now = Timestamp::from_second(1_800_000_000).unwrap();
        let expires = now.as_second() + PASS_SPARE_SECONDS + 1;
        let kept = KeptPass {
            relay: "https://relay".into(),
            platform: "ios".into(),
            token: "ab".into(),
            sandbox: false,
            pass: Pass { pass: "p".into(), expires },
        };
        assert!(kept.works("https://relay", "ios", "ab", false, now) && !kept.ending(now));
        assert!(!kept.works("https://other", "ios", "ab", false, now));
        assert!(!kept.works("https://relay", "ios", "cd", false, now));
        assert!(!kept.works("https://relay", "ios", "ab", true, now));
        assert!(!kept.works("https://relay", "ios-voip", "ab", false, now));
        let later = Timestamp::from_second(now.as_second() + 1).unwrap();
        assert!(kept.ending(later) && kept.works("https://relay", "ios", "ab", false, later));
        let over = Timestamp::from_second(expires).unwrap();
        assert!(!kept.works("https://relay", "ios", "ab", false, over));
    }

    #[test]
    fn a_voip_pass_is_kept_for_its_own_token() {
        let now = Timestamp::from_second(1_800_000_000).unwrap();
        let expires = now.as_second() + PASS_SPARE_SECONDS + 1;
        let kept = KeptPass {
            relay: "https://relay".into(),
            platform: "ios-voip".into(),
            token: "voip-aa".into(),
            sandbox: false,
            pass: Pass { pass: "p".into(), expires },
        };
        assert!(kept.works("https://relay", "ios-voip", "voip-aa", false, now));
        assert!(!kept.works("https://relay", "ios-voip", "voip-bb", false, now));
        assert!(!kept.works("https://relay", "ios", "voip-aa", false, now));
    }

    #[test]
    fn an_older_pass_reads_as_apple_alerts() {
        let pass: KeptPass = serde_json::from_str(
            r#"{"relay":"https://relay","token":"ab","sandbox":false,"pass":{"pass":"p","expires":1}}"#,
        )
        .unwrap();
        assert_eq!(pass.platform, "ios");
    }

    #[test]
    fn a_reminder_is_never_held_by_nobody_and_one_just_shown_is_still_held() {
        let now = Timestamp::from_second(1_800_000_000).unwrap();
        let of = |key: &str, after: i64| HeldReminder {
            key: key.into(),
            at: Timestamp::from_second(now.as_second() + after).unwrap(),
        };
        let before = [of("old", -SHOWN_SECONDS), of("shown", -5), of("done", 60), of("stays", 90)];
        let next = [of("stays", 90), of("new", 120)];
        assert_eq!(
            holding(&before, &next, now),
            Holding {
                first: Some(vec![of("stays", 90), of("shown", -5)]),
                after: vec![of("stays", 90), of("new", 120), of("shown", -5)],
            }
        );
        // Nothing let go of: one word to the computer is enough.
        assert_eq!(holding(&before[..2], &next, now).first, None);
        // Switched off: the computer has them all back first.
        assert_eq!(holding(&before, &[], now).first, Some(vec![of("shown", -5)]));
    }

    #[test]
    fn a_reminder_is_known_by_its_moment_however_late_it_comes_round() {
        let moment = at("2026-12-12T08:00:00Z");
        let held = [HeldReminder { key: "reminder:t1".into(), at: moment }];
        let hours_on = at("2026-12-12T13:00:00Z");
        assert!(shows(&held, "reminder:t1", Some(moment), hours_on));
        assert!(!shows(&held, "reminder:t1", Some(hours_on), hours_on), "another moment");
        assert!(!shows(&held, "reminder:t2", Some(moment), hours_on));
        assert!(shows(&held, "reminder:t1", None, at("2026-12-12T08:01:00Z")));
        assert!(!shows(&held, "reminder:t1", None, hours_on));
    }

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn told(token: &str, server: &str, when: &str) -> Registered {
        Registered {
            token: token.into(),
            server: server.into(),
            at: at(when),
            phone: None,
            relayed: false,
            voip: None,
        }
    }

    #[test]
    fn only_a_short_path_with_a_query_inside_the_app_is_followed() {
        assert_eq!(clean_url("/?notice=n_1").as_deref(), Some("/?notice=n_1"));
        assert_eq!(clean_url("/?call=c1&x=y").as_deref(), Some("/?call=c1&x=y"));
        for address in ["/?app=calendar&item=uid%3Aabc", "/?settings=activity&part=recent"] {
            assert_eq!(clean_url(address).as_deref(), Some(address));
        }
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
    fn a_tap_always_has_somewhere_to_go() {
        assert_eq!(tap_address(Some("/?notice=n_1"), "reminder:t1"), "/?notice=n_1");
        assert_eq!(tap_address(None, "reminder:t1"), "/?app=todo&item=t1");
        assert_eq!(tap_address(Some("/"), "mail:m1"), "/?app=mail&item=message%3Am1");
        assert_eq!(tap_address(None, "plain:0"), RECENT);
    }

    #[test]
    fn the_computer_is_told_again_when_something_changed_or_a_day_has_gone() {
        let kept = told("aa", "dev-1", "2026-12-12T08:00:00Z");
        let soon = at("2026-12-12T20:00:00Z");
        assert!(must_tell(None, "aa", None, "dev-1", soon), "never told");
        assert!(!must_tell(Some(&kept), "aa", None, "dev-1", soon), "same, and recent");
        assert!(must_tell(Some(&kept), "bb", None, "dev-1", soon), "Apple gave another token");
        assert!(must_tell(Some(&kept), "aa", None, "dev-2", soon), "another computer");
        assert!(!must_tell(Some(&kept), "aa", None, "dev-1", at("2026-12-13T07:59:59Z")));
        assert!(must_tell(Some(&kept), "aa", None, "dev-1", at("2026-12-13T08:00:00Z")));
        // A clock that went back is not a day.
        assert!(!must_tell(Some(&kept), "aa", None, "dev-1", at("2026-12-12T07:00:00Z")));
    }

    #[test]
    fn a_changed_voip_token_tells_the_computer_again() {
        let mut kept = told("aa", "dev-1", "2026-12-12T08:00:00Z");
        kept.voip = Some("voip-aa".into());
        let soon = at("2026-12-12T20:00:00Z");
        assert!(!must_tell(Some(&kept), "aa", Some("voip-aa"), "dev-1", soon));
        assert!(must_tell(Some(&kept), "aa", Some("voip-bb"), "dev-1", soon));
        assert!(must_tell(Some(&kept), "aa", None, "dev-1", soon));
        kept.voip = None;
        assert!(must_tell(Some(&kept), "aa", Some("voip-aa"), "dev-1", soon));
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
            preview: Preview::Careful,
            reminders: true,
            own: false,
            relayed: false,
            problem: None,
        };
        assert_eq!(
            serde_json::to_value(&shown).unwrap(),
            serde_json::json!({
                "supported": true, "push": true, "permission": "granted",
                "on": true, "registered": false, "phone": null,
                "preview": "careful", "reminders": true, "own": false, "relayed": false
            })
        );
    }
}
