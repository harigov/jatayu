//! Recognising the companies mail comes from, in the background.
//!
//! A message's pictures load by themselves when its sender is an established
//! company a model has recognised ([`crate::vouch`]). Opening a message asks
//! about its sender then and there ([`super::view::vouch_for_sender`]); this is
//! the same question put ahead of time, so that by the time most messages are
//! opened the answer is already kept.
//!
//! Each pass looks at the last few days' inbox mail that has remote pictures
//! and a sender domain nobody has judged, and asks about a handful of
//! domains, one question each. A domain judged is not asked about again for a
//! month at least ([`jatayu_core::vouch`]), so a busy inbox settles into asking
//! nothing. Only when the person has the switch on, and only as far as the
//! mail settings let a model read mail at all: the same gate sorting uses.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::id::MailMessageId;
use jatayu_core::llm::ModelTier;
use jatayu_core::mail::{MailAiFeature, mail_ai_allowed};
use jatayu_core::vouch::Purpose;
use jiff::{SignedDuration, Timestamp};

use crate::error::CommandResult;
use crate::service::{Service, blocking};

/// How far back a pass looks for mail whose sender is not yet known.
const LOOK_BACK: SignedDuration = SignedDuration::from_hours(3 * 24);
/// The most domains one pass asks about: a model call each, and a pass runs
/// every minute.
const DOMAINS_PER_PASS: usize = 5;
/// The most bodies one pass reads to see whether a message has pictures.
const BODIES_PER_PASS: usize = 40;
/// Messages found to have no pictures, so that they are not read again every
/// pass. Forgotten wholesale past [`MOST_LOOKED_AT`].
static NO_PICTURES: LazyLock<Mutex<HashSet<MailMessageId>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
const MOST_LOOKED_AT: usize = 5_000;

/// One pass over every mail account whose mail a model may read.
pub async fn recognise_tick(service: &Arc<Service>) {
    let Some(vault) = service.get() else { return };
    if !vault.is_unlocked() || !vault.is_writable() {
        return;
    }
    if !vault.remote_image_settings().is_ok_and(|s| s.automatic) {
        return;
    }
    let Ok(accounts) = vault.accounts() else { return };
    for account in accounts.iter().filter(|a| a.services.mail) {
        if !a_model_may_read(&vault, account) {
            continue;
        }
        if let Err(e) = recognise_account(&vault, account, service.now()).await {
            tracing::debug!(error = %e, account = %account.id, "recognising companies failed");
        }
    }
}

/// Whether a model the person's mail settings allow could be asked about this
/// account's mail: the decision model or the Small model, each under the
/// gate mail sorting uses.
fn a_model_may_read(vault: &Vault, account: &Account) -> bool {
    if let Ok(decision) = vault.decision_access()
        && decision.mail_allowed(account, MailAiFeature::Categorize).is_ok()
    {
        return true;
    }
    vault.model_access(ModelTier::Small).is_ok_and(|small| {
        mail_ai_allowed(account, &small.acknowledgement, MailAiFeature::Categorize).is_ok()
    })
}

/// Ask about the sender domains of `account`'s recent inbox mail that have
/// pictures and no verdict. Answers how many were asked about.
pub(crate) async fn recognise_account(
    vault: &Arc<Vault>,
    account: &Account,
    now: Timestamp,
) -> CommandResult<usize> {
    let v = vault.clone();
    let id = account.id;
    let own = crate::mail::address::own_mailboxes(account);
    let senders = blocking(move || senders_to_ask(&v, id, &own, now)).await?;
    let mut asked = 0;
    for address in senders {
        crate::vouch::sender(vault, account, &address).await;
        asked += 1;
    }
    Ok(asked)
}

/// One address for each sender domain worth asking about, newest mail first.
fn senders_to_ask(
    vault: &Vault,
    account: jatayu_core::id::AccountId,
    own: &HashSet<String>,
    now: Timestamp,
) -> CommandResult<Vec<String>> {
    let mut messages =
        vault.mail_between(account, now - LOOK_BACK, now + SignedDuration::from_hours(24))?;
    messages.sort_by_key(|m| std::cmp::Reverse(m.date));
    // Read once for the pass: it is sealed whole, and there may be hundreds of messages.
    let book = vault.vouch_book()?;
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut bodies = 0;
    for message in messages {
        if found.len() >= DOMAINS_PER_PASS || bodies >= BODIES_PER_PASS {
            break;
        }
        let address = &message.from.email;
        if message.flags.draft
            || message.flags.deleted
            || message.authenticated == Some(false)
            || crate::mail::address::is_own(address, own)
        {
            continue;
        }
        let Some(domain) = crate::vouch::sender_to_vet(address) else { continue };
        if seen.contains(&domain)
            || book.known(Purpose::Sender, &domain, now).is_some()
            || NO_PICTURES.lock().unwrap().contains(&message.id)
        {
            continue;
        }
        let mut in_inbox = false;
        for (mailbox, _) in vault.mail_message_locations(message.id)? {
            in_inbox |= crate::arrivals::in_inbox(vault.mailbox(mailbox)?.role, &message.labels);
        }
        if !in_inbox {
            continue;
        }
        bodies += 1;
        // A body not fetched yet says nothing, and is looked at again.
        let Ok(body) = vault.body(message.id) else { continue };
        if body.remote_images.is_empty() {
            let mut none = NO_PICTURES.lock().unwrap();
            if none.len() >= MOST_LOOKED_AT {
                none.clear();
            }
            none.insert(message.id);
            continue;
        }
        seen.insert(domain);
        found.push(address.clone());
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::id::{PackId, ThreadId};
    use jatayu_core::mail::{
        Address, Body, CategorySource, Mailbox, MailboxRole, Message, MessageFlags, RemoteImage,
    };
    use jatayu_core::packstore::PackRef;
    use jatayu_core::store::mail::IngestMessage;

    fn message(account: &Account, from: &str, minutes_ago: i64) -> Message {
        let id = MailMessageId::new();
        Message {
            id,
            account_id: account.id,
            thread_id: ThreadId::new(),
            message_id_header: format!("<{id}@companies.example>"),
            date: Timestamp::now() - SignedDuration::from_mins(minutes_ago),
            from: Address::bare(from),
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: Vec::new(),
            subject: "Hello".into(),
            snippet: String::new(),
            flags: MessageFlags::default(),
            labels: Vec::new(),
            has_attachments: false,
            size: 0,
            category: None,
            category_source: CategorySource::Rules,
            pack: PackRef {
                account: account.id.to_string(),
                pack: PackId::new(),
                offset: 0,
                len: 0,
            },
            gmail: None,
            invite: None,
            unsubscribe: None,
            authenticated: None,
        }
    }

    fn store(vault: &Vault, account: &Account, role: MailboxRole, m: Message, pictures: usize) {
        let mailbox = Mailbox::new(account.id, "Box", role);
        vault.save_mailbox(&mailbox).unwrap();
        vault
            .ingest_mail(
                account.id,
                vec![IngestMessage { message: m.clone(), mailbox: mailbox.id, uid: 1 }],
            )
            .unwrap();
        let remote_images = (0..pictures)
            .map(|n| RemoteImage {
                original_url: format!("https://img.example/{n}.png"),
                token: format!("t{n}"),
                cached_blob: None,
            })
            .collect();
        vault
            .save_body(&Body {
                message_id: m.id,
                html_sanitised: String::new(),
                text: String::new(),
                quoted_ranges: Vec::new(),
                signature_range: None,
                parts: Vec::new(),
                remote_images,
            })
            .unwrap();
    }

    #[tokio::test]
    async fn a_pass_asks_about_each_company_with_pictures_once_and_nobody_else() {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig { password: None, ..Default::default() };
        let vault = Arc::new(jatayu_vault::create(dir.path(), config).unwrap());
        let account = Account::new(jatayu_core::account::Provider::Custom, "me@mine.example");
        vault.save_account(&account).unwrap();
        let inbox = MailboxRole::Inbox;
        store(&vault, &account, inbox, message(&account, "a@mail.shop.example", 5), 2);
        store(&vault, &account, inbox, message(&account, "b@shop.example", 6), 1);
        store(&vault, &account, inbox, message(&account, "a@plain.example", 7), 0);
        store(&vault, &account, inbox, message(&account, "a@gmail.com", 8), 3);
        store(&vault, &account, inbox, message(&account, "me@mine.example", 9), 3);
        store(&vault, &account, MailboxRole::Sent, message(&account, "a@sent.example", 10), 3);
        let mut forged = message(&account, "a@forged.example", 11);
        forged.authenticated = Some(false);
        store(&vault, &account, inbox, forged, 3);
        let mut old = message(&account, "a@old.example", 60 * 24 * 10);
        old.date = Timestamp::now() - SignedDuration::from_hours(24 * 10);
        store(&vault, &account, inbox, old, 3);

        crate::vouch::testing::set(Ok(true));
        let asked = recognise_account(&vault, &account, Timestamp::now()).await.unwrap();
        assert_eq!(
            asked, 1,
            "one company, with pictures, in the inbox, lately, from somebody else"
        );
        assert_eq!(crate::vouch::testing::asked(), ["shop.example"]);

        let again = recognise_account(&vault, &account, Timestamp::now()).await.unwrap();
        assert_eq!(again, 0, "a company judged is not asked about again");
        assert_eq!(crate::vouch::testing::asked(), ["shop.example"]);
    }

    #[tokio::test]
    async fn a_pass_asks_about_a_handful_of_companies_at_most() {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig { password: None, ..Default::default() };
        let vault = Arc::new(jatayu_vault::create(dir.path(), config).unwrap());
        let account = Account::new(jatayu_core::account::Provider::Custom, "me@mine.example");
        vault.save_account(&account).unwrap();
        for n in 0..DOMAINS_PER_PASS + 3 {
            let from = format!("a@company{n}.example");
            store(&vault, &account, MailboxRole::Inbox, message(&account, &from, n as i64 + 1), 1);
        }
        crate::vouch::testing::set(Ok(false));
        let asked = recognise_account(&vault, &account, Timestamp::now()).await.unwrap();
        assert_eq!(asked, DOMAINS_PER_PASS);
        let rest = recognise_account(&vault, &account, Timestamp::now()).await.unwrap();
        assert_eq!(rest, 3, "the next pass takes the others");
    }
}
