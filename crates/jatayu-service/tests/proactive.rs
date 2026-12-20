//! The assistant's body against a real vault: a contact is recorded as held while
//! reaching out is off, a contact goes to the desk in the day's thread and is
//! charged, the daily limit refuses the next one but not a daily conversation,
//! and a reply in the thread settles it.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use futures::future::BoxFuture;
use jatayu_core::agent::proactive::{Channel, ContactOutcome, ContactRequest, Floor};
use jatayu_core::{AgentSettings, Message};
use jatayu_service::Service;
use jatayu_service::agent::ConfirmAnswer;
use jatayu_service::agent::proactive::{DeskNow, Presence, contact};
use jatayu_service::asking::{DeskAsk, DeskAsker, DeskQuestion};

/// A panel that puts every question and never answers: the contact stays sent
/// on the desk's card, which is enough for what the book and the thread do.
struct WaitingDesk;

impl DeskAsker for WaitingDesk {
    fn confirm(&self, _: DeskQuestion) -> BoxFuture<'static, Option<ConfirmAnswer>> {
        Box::pin(std::future::pending())
    }
    fn ask(&self, _: DeskAsk) -> BoxFuture<'static, Option<Option<String>>> {
        Box::pin(std::future::pending())
    }
    fn withdraw(&self, _: &str) {}
}

/// A desktop with somebody active at it.
struct AtDesk;

impl Presence for AtDesk {
    fn desk(&self) -> DeskNow {
        DeskNow { idle_seconds: Some(30), ..DeskNow::default() }
    }
}

fn request(text: &str, channel: Option<Channel>, floor: Option<Floor>) -> ContactRequest {
    ContactRequest {
        channel,
        text: text.into(),
        spoken: None,
        choices: vec![],
        why_now: "a test asked".into(),
        expects_reply: true,
        about: None,
        floor,
    }
}

fn env(reach_out: bool, max_contacts: u32) -> (Arc<Service>, tempfile::TempDir) {
    let (svc, dir) = support::vault::service(None);
    let vault = svc.get().unwrap();
    let mut settings = AgentSettings { enabled: true, ..Default::default() };
    settings.timezone = Some("UTC".into());
    settings.name = "Robin".into();
    settings.dreaming = true;
    settings.reach_out = reach_out;
    settings.max_contacts = max_contacts;
    // These run at whatever time it is: the owner's night (which holds every
    // contact back while nobody has been seen) is not what they are about.
    // Quiet hours that cover no time at all leave no night to be in.
    settings.quiet_hours = jatayu_core::agent::QuietHours {
        enabled: true,
        start: "04:00".into(),
        end: "04:00".into(),
    };
    vault.save_agent_settings(&settings).unwrap();
    svc.set_desk_asker(Arc::new(WaitingDesk));
    svc.set_presence(Arc::new(AtDesk));
    (svc, dir)
}

#[tokio::test]
async fn with_reaching_out_off_a_contact_is_held_and_nothing_is_sent() {
    let (svc, _dir) = env(false, 8);
    let vault = svc.get().unwrap();

    let made = contact::reach(&svc, &vault, request("How did it go?", Some(Channel::Phone), None))
        .await
        .unwrap();
    assert_eq!(made.outcome, ContactOutcome::Held);

    let book = vault.assistant_book().unwrap();
    assert_eq!(book.contacts.len(), 1);
    assert_eq!(book.contacts[0].outcome, ContactOutcome::Held);
    assert_eq!(book.contacts[0].text, "How did it go?");
    assert_eq!(book.spent.contacts, 0, "a held contact costs nothing");
}

#[tokio::test]
async fn a_contact_goes_to_the_desk_in_todays_thread_and_the_limit_holds() {
    let (svc, _dir) = env(true, 1);
    let vault = svc.get().unwrap();

    let first = contact::reach(&svc, &vault, request("Morning. One thing today?", None, None))
        .await
        .unwrap();
    assert_eq!(first.channel, Channel::Desktop, "at the desk, no voice: the desk");
    assert_eq!(first.outcome, ContactOutcome::Sent);

    let book = vault.assistant_book().unwrap();
    let thread = book.thread.clone().expect("the day's thread was made").conversation;
    assert_eq!(book.spent.contacts, 1);
    let messages = vault.messages(thread).unwrap();
    assert!(messages.iter().any(|m| m.content == "Morning. One thing today?"));

    // Over the day's limit.
    let over = contact::reach(&svc, &vault, request("And another", None, None)).await;
    assert!(over.is_err(), "{over:?}");
    // A daily conversation is not counted.
    let floor =
        contact::reach(&svc, &vault, request("Evening.", None, Some(Floor::End))).await.unwrap();
    assert_eq!(floor.floor, Some(Floor::End));
    assert_eq!(vault.assistant_book().unwrap().spent.contacts, 1);
    assert_eq!(
        vault.assistant_book().unwrap().thread.unwrap().conversation,
        thread,
        "one thread a day"
    );

    // A reply in the thread does not settle a card on the desk: the panel
    // does.
    vault.save_message(&Message::user(thread, "Finish the proposal")).unwrap();
    contact::settle_replies(&svc, &vault);
    let book = vault.assistant_book().unwrap();
    let c = book.contacts.iter().find(|c| c.id == first.id).unwrap();
    assert_eq!(c.outcome, ContactOutcome::Sent, "still waiting on the panel");
}
