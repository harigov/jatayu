//! The people already on a phone, sent here by the Jatayu app on it.
//!
//! The same shape as the phone's calendars ([`crate::phonecal`]): the app
//! reads them with the person's permission and decides when to send them, and
//! nothing here can ask for them or write back. What becomes of each is
//! [`jatayu_core::phonebook`]'s.

use crate::ctx::Ctx;
use crate::domains::Nothing;
use crate::error::{CommandError, CommandResult, codes};
use crate::phonecal::phone_of;
use crate::service::{Service, blocking};
use jatayu_core::phonebook::{PhoneContact, PhoneContactsReport};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The most contacts one call takes. A phone sends an address book in pieces.
const MAX_CONTACTS: usize = 500;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordPhoneContacts {
    pub contacts: Vec<PhoneContact>,
}

/// How many cards turning contacts off took away.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedContacts {
    pub removed: u32,
}

fn not_a_phone() -> CommandError {
    CommandError::new(codes::FORBIDDEN, "only the phone app sends a phone’s own contacts")
}

/// Put what this phone sent on the Contacts shelf.
pub(crate) async fn record(
    svc: Arc<Service>,
    ctx: Ctx,
    args: RecordPhoneContacts,
) -> CommandResult<PhoneContactsReport> {
    phone_of(&ctx).ok_or_else(not_a_phone)?;
    if args.contacts.len() > MAX_CONTACTS {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            format!("at most {MAX_CONTACTS} contacts at a time"),
        ));
    }
    let now = svc.now();
    let vault = svc.require_unlocked()?;
    blocking(move || Ok(vault.record_phone_contacts(&args.contacts, now)?)).await
}

/// Take away the cards a phone added that nobody has touched.
pub(crate) async fn remove(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: Nothing,
) -> CommandResult<RemovedContacts> {
    phone_of(&ctx).ok_or_else(not_a_phone)?;
    let vault = svc.require_unlocked()?;
    blocking(move || Ok(RemovedContacts { removed: vault.remove_phone_contacts()? })).await
}
