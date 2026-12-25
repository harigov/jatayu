//! **The people on the phone**, read through `CNContactStore` on an iPhone and
//! `ContactsContract` on Android, with the person's permission. Read only:
//! nothing here can change one (docs/plans/phone-contacts.md).
//!
//! The shell reads them all and sends them on; what [`Phone::contacts_read`]
//! answers is the `PhoneContact` list the service's `record_phone_contacts`
//! takes. A computer answers [`Error::Unsupported`](crate::Error::Unsupported).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::Runtime;

use crate::{NO_ARGS, Phone, Result};

/// Whether the person lets the app read their contacts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContactsAccess {
    Granted,
    /// Only the people they chose can be read (an iPhone from iOS 18).
    Limited,
    /// Not asked yet, or (Android) refused once and may be asked again:
    /// [`Phone::contacts_allow`] shows the system's question.
    #[default]
    Ask,
    /// Refused, and the system will not ask again, so the way back is the
    /// app's page in the phone's settings.
    Denied,
}

#[derive(Deserialize)]
struct Access {
    access: ContactsAccess,
}

#[derive(Deserialize)]
struct Contacts {
    contacts: Vec<Value>,
}

impl<R: Runtime> Phone<R> {
    /// Whether the contacts may be read, asking the person nothing.
    pub async fn contacts(&self) -> Result<ContactsAccess> {
        let answer: Access = self.run("contacts", NO_ARGS).await?;
        Ok(answer.access)
    }

    /// Show the system's question, when it can still be asked, and answer as
    /// [`Phone::contacts`] does afterwards.
    pub async fn contacts_allow(&self) -> Result<ContactsAccess> {
        let answer: Access = self.run("contactsAllow", NO_ARGS).await?;
        Ok(answer.access)
    }

    /// Every person the app may read, each a `PhoneContact` as JSON. Refused,
    /// never empty, when they may not be read or could not be: an empty list
    /// means an empty address book.
    pub async fn contacts_read(&self) -> Result<Vec<Value>> {
        let read: Contacts = self.run("contactsRead", NO_ARGS).await?;
        Ok(read.contacts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_phones_answers_read_as_the_access_and_the_people() {
        for (word, access) in [
            ("granted", ContactsAccess::Granted),
            ("limited", ContactsAccess::Limited),
            ("ask", ContactsAccess::Ask),
            ("denied", ContactsAccess::Denied),
        ] {
            let answer: Access = serde_json::from_value(json!({ "access": word })).unwrap();
            assert_eq!(answer.access, access);
        }
        let read: Contacts = serde_json::from_value(json!({
            "contacts": [{
                "id": "A", "name": "Asha Rao", "nicknames": [], "emails": ["asha@example.com"],
                "phones": [], "company": "", "address": "", "url": "", "birthday": null,
                "dates": [{ "label": "Anniversary", "date": "06-01" }],
            }],
        }))
        .unwrap();
        assert_eq!(read.contacts[0]["name"], "Asha Rao");
        assert!(serde_json::from_value::<Contacts>(json!({})).is_err());
    }
}
