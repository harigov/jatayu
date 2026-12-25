//! **The people already on the phone**: whether they are sent to the Contacts
//! shelf, and what the vault last took of them
//! (`docs/plans/phone-contacts.md`).
//!
//! One switch, unlike the calendars' list: the person agrees to all of them,
//! and an iPhone lets them give only some. Only a word for what was sent is
//! kept in `phone.json`, never a contact. The parts that need no phone are
//! here, where a desktop's tests reach them; `contacts_shell` asks the phone
//! and the vault.

use std::hash::{DefaultHasher, Hash, Hasher};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::config::Outcome;

/// Contacts in one `record_phone_contacts` call: the most the vault takes.
pub(crate) const CHUNK: usize = 500;

/// `contacts` in `phone.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ContactsConfig {
    /// The person turned it on here.
    pub on: bool,
    /// The contacts the vault last took whole, as [`digest`] says them.
    pub sent: Option<String>,
    /// How many there were.
    pub count: u32,
    /// How many times the vault said cards were taken away
    /// (`PhoneBook::cleared`) when it took them.
    pub cleared: u32,
    /// What became of the last sync.
    pub last: Outcome,
}

impl ContactsConfig {
    /// The word to keep for `contacts` when they are to be sent, and nothing
    /// when the vault has them as they are. An empty read sends nothing
    /// either: the vault takes nobody away, so there is nothing to tell it.
    pub(crate) fn to_send(&self, contacts: &[Value]) -> Option<String> {
        if contacts.is_empty() {
            return None;
        }
        let digest = digest(contacts);
        (self.sent.as_ref() != Some(&digest)).then_some(digest)
    }

    /// The vault took all `count` contacts that `digest` says. `cleared` is
    /// what it answered to the first of the calls: cards taken away on
    /// another phone between two calls are sent again next time.
    pub(crate) fn took(&mut self, digest: String, count: usize, cleared: u32) {
        self.sent = Some(digest);
        self.count = u32::try_from(count).unwrap_or(u32::MAX);
        self.cleared = cleared;
    }
}

/// What `phone_contacts` answers: `PhoneContactsStatus` in
/// `ui/src/lib/types/phone.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhoneContactsStatus {
    /// This phone's contacts can be read at all: an iPhone's and an Android's
    /// both can.
    pub available: bool,
    /// `"granted"`, `"limited"`, `"ask"` or `"denied"`.
    pub access: &'static str,
    pub on: bool,
    pub count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl PhoneContactsStatus {
    pub(crate) fn new(access: &'static str, config: &ContactsConfig) -> Self {
        Self {
            available: true,
            access,
            on: config.on,
            count: config.count,
            last_at: config.last.at,
            last_error: (!config.last.error.is_empty()).then(|| config.last.error.clone()),
        }
    }
}

/// A word for `contacts` that changes when any of them does, and not when the
/// phone lists them in another order, which it is free to. Only ever compared
/// with another made by this phone, and one that comes out differently after
/// an update costs the contacts sent once more.
pub(crate) fn digest(contacts: &[Value]) -> String {
    let mut all: Vec<(&str, String)> = contacts
        .iter()
        .map(|c| (c.get("id").and_then(Value::as_str).unwrap_or_default(), c.to_string()))
        .collect();
    all.sort_unstable();
    let mut hasher = DefaultHasher::new();
    all.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn someone(id: &str, name: &str) -> Value {
        json!({ "id": id, "name": name })
    }

    #[test]
    fn the_digest_changes_with_any_contact_and_not_with_their_order() {
        let (ann, ben) = (someone("1", "Ann"), someone("2", "Ben"));
        let both = digest(&[ann.clone(), ben.clone()]);
        assert_eq!(both, digest(&[ben.clone(), ann.clone()]));
        assert_ne!(both, digest(&[ann.clone(), someone("2", "Benjamin")]));
        assert_ne!(both, digest(std::slice::from_ref(&ann)));
    }

    #[test]
    fn only_contacts_that_changed_are_sent_and_an_empty_read_sends_nothing() {
        let mut config = ContactsConfig::default();
        let one = [someone("1", "Ann")];
        let digest = config.to_send(&one).expect("never sent");
        config.took(digest, one.len(), 2);
        assert_eq!((config.count, config.cleared), (1, 2));
        assert_eq!(config.to_send(&one), None);
        assert!(config.to_send(&[someone("1", "Anne")]).is_some());
        assert_eq!(config.to_send(&[]), None);
        assert_eq!(ContactsConfig::default().to_send(&[]), None);
    }

    #[test]
    fn the_status_is_the_shape_the_interface_reads() {
        let config = ContactsConfig {
            on: true,
            sent: Some("d1".into()),
            count: 3,
            cleared: 0,
            last: Outcome {
                at: Some("2026-12-25T10:00:00Z".parse().unwrap()),
                error: String::new(),
            },
        };
        assert_eq!(
            serde_json::to_value(PhoneContactsStatus::new("limited", &config)).unwrap(),
            json!({
                "available": true,
                "access": "limited",
                "on": true,
                "count": 3,
                "lastAt": "2026-12-25T10:00:00Z",
            })
        );
    }
}
