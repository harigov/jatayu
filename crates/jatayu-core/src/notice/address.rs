//! Where a tap on a notification goes: the address in the app that shows what
//! the notification is about.
//!
//! Every notification has one. A question opens the question; something said
//! in a chat opens the chat; a reminder opens its task, a new mail its
//! conversation, an event its event -- the record itself, not the app it is
//! in -- and whatever is about no record opens the page that has it, or the
//! list of recent notifications ([`RECENT`]), where it is written down. A
//! notification that opened the app on whatever was there before said, in
//! effect, "something happened, guess what".
//!
//! The addresses are the page's own (`ui/src/lib/shell/open-address.ts`
//! reads them, and makes the same ones for what the page posts itself):
//!
//! | Address | Opens |
//! |---|---|
//! | `/?conversation={id}` | a chat |
//! | `/?notice={id}` | one notification, in Settings → Activity |
//! | `/?app={section}` | an app |
//! | `/?app={section}&item={what}` | something in it: see [`address_for_key`] |
//! | `/?settings={page}`, `&part={tab}` | a page of Settings |
//!
//! A page too old to know an `item` opens the app without it, and one that
//! does not know `settings` opens nothing, as it did before.
//!
//! `tests/fixtures/notice_addresses.json` is the table both sides are tested
//! against.

use super::sources::{app_for_key, key_prefix};
use super::{Notice, Reply};
use crate::id::NoticeId;

/// The list of recent notifications: where a tap goes when there is nothing
/// better to open, so that no tap opens the app on nothing.
pub const RECENT: &str = "/?settings=activity&part=recent";

/// What Jatayu changed on its own, with Undo beside each.
pub const CHANGES: &str = "/?settings=activity&part=changes";

/// The longest address a phone takes (`clean_url` in the app's shell).
const MAX_ADDRESS: usize = 500;

/// `text` as `encodeURIComponent` writes it, so that the page makes the same
/// address from the same key.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(char::from(byte)),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A chat, at its newest message.
pub fn chat_address(conversation: crate::ConversationId) -> String {
    format!("/?conversation={conversation}")
}

/// An app, by its section id.
pub fn app_address(app: &str) -> String {
    format!("/?app={app}")
}

/// Something in an app, in the words [`address_for_key`] lists. One too long
/// to send opens the app.
pub fn item_address(app: &str, item: &str) -> String {
    let address = format!("/?app={app}&item={}", encode(item));
    if address.len() > MAX_ADDRESS { app_address(app) } else { address }
}

/// `address` saying which notice a tap on it came from, so that the page can
/// say why it opened what it did. Left as it is when it opens the notice or
/// Activity already, says so already, or would be too long for a phone to
/// take. An older build ignores the addition.
pub fn with_from(address: &str, id: NoticeId) -> String {
    let explains_itself = address.starts_with("/?notice=")
        || address.starts_with("/?settings=activity")
        || address.starts_with("/?from=")
        || address.contains("&from=");
    if explains_itself || !address.starts_with("/?") {
        return address.to_string();
    }
    let longer = format!("{address}&from={id}");
    if longer.len() > MAX_ADDRESS { address.to_string() } else { longer }
}

/// The address of what the notification under `key`, about `domain`, is
/// about; `None` when neither says.
///
/// What an `item` can be, app by app:
///
/// | App | `item` |
/// |---|---|
/// | `todo` | a task's id |
/// | `practice` | a case's, card's or round's id |
/// | `mail` | `message:{id}`, `draft:{id}` |
/// | `calendar` | `uid:{calendar}:{uid}`, `event:{id}`, `block:{id}` |
/// | `notes` | `recording:{id}`, `note:{id}` |
/// | `health` | `medications`, `body`, `sources` |
/// | `money` | `accounts`, `subscriptions`, `stock:{id}` |
/// | `feed` | `source:{id}` |
/// | `assistant` | `job:{id}`, `routine:{id}` |
pub fn address_for_key(key: Option<&str>, domain: Option<&str>) -> Option<String> {
    let whole = key.unwrap_or("").trim();
    let prefix = key_prefix(key);
    let rest = whole.strip_prefix(prefix).unwrap_or("").strip_prefix(':').unwrap_or("");
    // The id a key goes on with, up to the next colon.
    let id = rest.split(':').next().unwrap_or("");
    let item = |app: &str, what: &str, id: &str| {
        Some(if id.is_empty() {
            app_address(app)
        } else {
            item_address(app, &format!("{what}{id}"))
        })
    };
    match prefix {
        "notice" if !id.is_empty() => return Some(format!("/?notice={}", encode(id))),
        "mail" => return item("mail", "message:", id),
        "mail-send" | "mail-ask" => return item("mail", "draft:", id),
        // A deadline found in a mail is a task by the time it is told.
        "mail-deadline" | "reminder" | "deadline" => return item("todo", "", id),
        // The calendar's id, then a uid that may hold colons of its own.
        "event-new" | "event-soon" if rest.contains(':') => return item("calendar", "uid:", rest),
        "event-new" | "event-soon" | "calendar-new" | "calendars" | "feed" => {
            return Some(app_address("calendar"));
        }
        "dose" => return item("health", "", "medications"),
        "body-checkin" => return item("health", "", "body"),
        "health-stale" => return item("health", "", "sources"),
        p if p.starts_with("health-connector-") => return item("health", "", "sources"),
        "meeting" | "meeting-expiry" => return item("notes", "recording:", id),
        "practice" => return item("practice", "", id),
        "news" => return item("feed", "source:", id),
        "money" => {
            return match id {
                "" => Some(app_address("money")),
                "subscription" => item("money", "", "subscriptions"),
                "stock" => item("money", "stock:", rest.split(':').nth(1).unwrap_or_default()),
                "prices-key" => Some("/?settings=money".into()),
                _ => item("money", "", "accounts"),
            };
        }
        "job" => return item("assistant", "job:", id),
        // A watch with no job of its own is keyed by its name.
        "update" if id.parse::<uuid::Uuid>().is_ok() => return item("assistant", "job:", id),
        "update" => return Some(app_address("assistant")),
        "routine" => return item("assistant", "routine:", id),
        "schedule" => return Some(CHANGES.into()),
        "account" => return Some("/?settings=accounts".into()),
        "backup" => return Some("/?settings=backup".into()),
        "app-version" => return Some("/?settings=general".into()),
        "browser-extension" => return Some("/?settings=connections&part=browser".into()),
        _ => {}
    }
    app_for_key(key, domain).map(app_address)
}

/// The app an address opens something in: the other way round from
/// [`address_for_key`] and [`app_address`]. `None` for one that names no app
/// -- a chat, a notification, a page of Settings.
pub fn app_of_address(address: &str) -> Option<&str> {
    address
        .strip_prefix("/?")?
        .split('&')
        .find_map(|part| part.strip_prefix("app="))
        .filter(|app| !app.is_empty())
}

impl Notice {
    /// Whether it takes an answer where it is read, rather than only telling.
    pub fn asks(&self) -> bool {
        !self.answers.is_empty() || matches!(self.reply, Reply::Ask { .. })
    }

    /// Where a tap on it goes: itself when it takes an answer; else what it
    /// says it opens ([`Notice::opens`]), the chat it was said in, or the
    /// record its key names; else itself, in the list, which has its words.
    pub fn address(&self) -> String {
        if !self.asks() {
            if let Some(opens) = &self.opens {
                return opens.clone();
            }
            if let Some(conversation) = self.conversation {
                return chat_address(conversation);
            }
            if let Some(address) = address_for_key(self.key.as_deref(), self.domain.as_deref()) {
                return address;
            }
        }
        format!("/?notice={}", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice::{NoticeAnswer, Urgency};
    use jiff::Timestamp;

    #[derive(serde::Deserialize)]
    struct Row {
        key: Option<String>,
        domain: Option<String>,
        address: Option<String>,
    }

    #[test]
    fn every_key_opens_what_the_shared_table_says() {
        let rows: Vec<Row> =
            serde_json::from_str(include_str!("../../tests/fixtures/notice_addresses.json"))
                .unwrap();
        assert!(rows.len() > 30);
        for row in rows {
            assert_eq!(
                address_for_key(row.key.as_deref(), row.domain.as_deref()),
                row.address,
                "{:?} in {:?}",
                row.key,
                row.domain
            );
        }
    }

    #[test]
    fn the_app_is_read_back_from_every_address_in_the_table() {
        let rows: Vec<Row> =
            serde_json::from_str(include_str!("../../tests/fixtures/notice_addresses.json"))
                .unwrap();
        for address in rows.into_iter().filter_map(|row| row.address) {
            match app_of_address(&address) {
                Some(app) => {
                    let opens = app_address(app);
                    assert!(
                        address == opens || address.starts_with(&format!("{opens}&")),
                        "{address}"
                    );
                }
                None => assert!(!address.starts_with("/?app="), "{address}"),
            }
        }
        let told = with_from("/?app=todo&item=t1", NoticeId::new());
        assert_eq!(app_of_address(&told), Some("todo"));
        assert_eq!(app_of_address(&item_address("mail", "message:a&app=x")), Some("mail"));
        let chat = chat_address(crate::ConversationId::new());
        for none in [chat.as_str(), RECENT, CHANGES, "/?notice=n1", "/?app=", "app=todo", ""] {
            assert_eq!(app_of_address(none), None, "{none}");
        }
    }

    #[test]
    fn an_address_too_long_to_send_opens_the_app() {
        let uid = "x".repeat(600);
        assert_eq!(
            address_for_key(Some(&format!("event-new:cal:{uid}")), None).as_deref(),
            Some("/?app=calendar")
        );
    }

    #[test]
    fn an_address_says_which_notice_it_came_from_where_that_helps() {
        let id = NoticeId::new();
        let task = "/?app=todo&item=t1";
        let said = with_from(task, id);
        assert_eq!(said, format!("{task}&from={id}"));
        assert_eq!(with_from(&said, NoticeId::new()), said, "once");
        let itself = format!("/?notice={id}");
        for address in [itself.as_str(), RECENT, CHANGES] {
            assert_eq!(with_from(address, id), address);
        }
        let long = format!("/?app=mail&item={}", "x".repeat(470));
        assert_eq!(with_from(&long, id), long, "too long to send with it");
    }

    #[test]
    fn a_tap_opens_the_question_then_the_chat_then_the_record() {
        let new = || Notice::new("jobs", "Done", "Done", Urgency::Normal, Timestamp::UNIX_EPOCH);
        let conversation = crate::id::ConversationId::new();
        let plain = new();
        assert_eq!(plain.address(), format!("/?notice={}", plain.id));
        assert_eq!(new().with_key("reminder:t1").address(), "/?app=todo&item=t1");
        let told = new().with_key("reminder:t1").with_conversation(Some(conversation));
        assert_eq!(told.address(), format!("/?conversation={conversation}"));
        assert_eq!(told.with_opens(CHANGES).address(), CHANGES);
        let asked = new()
            .with_conversation(Some(conversation))
            .with_opens(CHANGES)
            .with_answers(vec![NoticeAnswer::new("Yes", "yes")], None);
        assert_eq!(asked.address(), format!("/?notice={}", asked.id));
    }
}
