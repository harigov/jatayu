//! The ways a notice reaches the person, built on the paths that already
//! exist: the event sink for the desktop, the voice sessions `reach` keeps,
//! the panel's question cards, the phone's pushes and email.
//!
//! Each answers whether it took the notice, and a few words on what came of
//! it, for the log. None of these is used for a notice its own path already
//! delivered on the same channel: [`jatayu_core::notice::plan`] leaves those
//! out.
//!
//! # Things decided here
//!
//! - **A lock screen is shown no private words.** The desktop notification
//!   carries the notice's line only when its domain is not private: mail,
//!   health, money and accounts are not, and neither is a notice nobody
//!   classified (or one that mixes several, like a batch or "while you were
//!   out") -- the rule `reach` and `scheduler::announce` keep for theirs.
//! - **The panel only takes a notice with answers**: a card with nothing to
//!   press is a notification, and the desktop has those. A desk that does
//!   not put the question (the person sends questions elsewhere) leaves it
//!   to the app on their phone, or by email when an account is chosen; no
//!   desk at all -- gone since the plan, which picks the panel only while
//!   there is one ([`jatayu_core::notice::PersonNow::panel`]) -- leaves it to
//!   the desktop.
//! - **Nothing a phone does not take is lost**: a push not taken falls back
//!   to email when a mail account is chosen, else to the desktop.

use std::sync::Arc;

use jatayu_core::Message;
use jatayu_core::notice::{Channel, Notice, Urgency, mail_text, spoken_line, with_from};

use crate::asking::DeskAsk;
use crate::ctx::Scope;
use crate::events::{Change, Kind, Level, Notification, Op};
use crate::push::CallDelivered;
use crate::reach::FromRun;
use crate::service::{Service, blocking};

/// What the log says of a notice put on the panel; how [`super::run::answer`]
/// knows there is a card to take down when it is answered elsewhere.
pub(crate) const PUT_ON_PANEL: &str = "put on the panel";

/// The domains whose words never go on a lock screen.
///
/// The assistant's own (`agent`) is among them: a job's update and a
/// routine's announcement keep their words off a lock screen today, and a
/// helper's news -- what it built, for whom -- is the same kind of thing.
const PRIVATE_DOMAINS: &[&str] = &["mail", "health", "money", "accounts", "agent"];

/// Deliver `notice` on `channel`. `quiet`: without a sound, where the channel
/// can -- it is their quiet hours, and this can wait for the morning. `(took
/// it, what came of it)`.
pub(crate) async fn deliver(
    service: &Arc<Service>,
    notice: &Notice,
    channel: Channel,
    quiet: bool,
) -> (bool, String) {
    match channel {
        Channel::Desktop => desktop(service, notice),
        Channel::Panel => panel(service, notice, quiet),
        Channel::Voice => voice(service, notice),
        Channel::Call => call(service, notice).await,
        Channel::Thread => thread(service, notice).await,
        Channel::Push => push(service, notice, quiet).await,
        Channel::Email => email(service, notice).await,
        Channel::Brief => {
            service.router().shared.update(notice.id, |n| n.held = true);
            (true, "kept for the brief".into())
        }
    }
}

/// Whether a notice in `domain` may show its words on a lock screen.
pub(crate) fn may_show_words(domain: Option<&str>) -> bool {
    match domain {
        Some(domain) => domain != "all" && !PRIVATE_DOMAINS.contains(&domain),
        None => false,
    }
}

/// The router's own desktop notification for `notice`, keyed `notice:{id}`
/// so the sink hands it on without recording it again.
pub(crate) fn notification_for(notice: &Notice) -> Notification {
    let mut notification = Notification::new(Level::Info, notice.title.clone())
        .for_user()
        .key(format!("{}{}", super::sink::OWN_KEY_PREFIX, notice.id))
        .opens(with_from(&notice.address(), notice.id));
    if may_show_words(notice.domain.as_deref()) {
        notification = notification.body(notice.text.clone());
    } else if let Some(line) = roundup_line(notice) {
        notification = notification.body(line);
    }
    if let Some(scope) = notice.domain.as_deref().and_then(Scope::parse) {
        notification = notification.domain(scope);
    }
    notification
}

/// Of a roundup the router made, where its notices came from: our words, so
/// they may be shown where the notices' own may not. Only of the router's own
/// note: somebody else's title may read like a roundup's.
fn roundup_line(notice: &Notice) -> Option<&str> {
    let roundup = super::is_own_note(notice) && super::run::is_roundup(&notice.title);
    (roundup && !notice.about.is_empty()).then_some(notice.about.as_str())
}

fn desktop(service: &Arc<Service>, notice: &Notice) -> (bool, String) {
    service.events().notify(notification_for(notice));
    (true, "shown on the desktop".into())
}

/// Put a notice with answers on the panel, and wait for the answer on a
/// task of its own: the person may take minutes, and the loop goes on.
fn panel(service: &Arc<Service>, notice: &Notice, quiet: bool) -> (bool, String) {
    if notice.answers.is_empty() {
        return (false, "the panel takes only a notice with answers".into());
    }
    let Some(desk) = service.desk_asker_any() else {
        // The plan only picks the panel while there is one, so its desk
        // went in the moment since: shown on the desktop rather than
        // nowhere, and written down as such.
        let (ok, detail) = desktop(service, notice);
        let now = service.now();
        service
            .router()
            .shared
            .update(notice.id, |n| n.delivered(Channel::Desktop, ok, detail, now));
        return (false, "there is no panel to put it on".into());
    };
    let ask = DeskAsk {
        id: format!("{}{}", super::sink::OWN_KEY_PREFIX, notice.id),
        from: notice.title.clone(),
        question: notice.text.clone(),
        choices: notice.answers.iter().map(|a| a.label.clone()).collect(),
        conversation: None,
        ends: false,
    };
    let (service, notice) = (service.clone(), notice.clone());
    tokio::spawn(async move {
        match desk.ask(ask).await {
            Some(Some(answer)) => {
                if let Err(why) = service.answer_notice(notice.id, &answer, Channel::Panel).await {
                    tracing::info!(notice = %notice.id, %why, "an answer on the panel was not taken");
                }
            }
            // Taken down, or dismissed: answered elsewhere, or not wanted.
            Some(None) => {}
            // Not put after all: their phone's app, then, else email, else
            // the desktop.
            None => {
                let (channel, (ok, detail)) = if service.has_phone_app().await {
                    (Channel::Push, push(&service, &notice, quiet).await)
                } else if Channel::Email.carries(&notice) && email_account(&service).await.is_ok() {
                    (Channel::Email, email(&service, &notice).await)
                } else {
                    (Channel::Desktop, desktop(&service, &notice))
                };
                let now = service.now();
                service
                    .router()
                    .shared
                    .update(notice.id, |n| n.delivered(channel, ok, detail, now));
                // Not counted against the hourly limit again: the panel
                // delivery this stands in for already was, if the router
                // chose it on its own account.
            }
        }
    });
    (true, PUT_ON_PANEL.into())
}

/// How long a push service holds a notice for a phone that is off: past
/// this it is old news, and the app has it anyway.
const PUSH_TTL_SECONDS: u32 = 6 * 60 * 60;

/// The push a notice is: its title, its line where a lock screen may show
/// it (the rule the desktop's own notification keeps) and a phrase of ours
/// ([`Notice::lock_words`]) where it may not, so that no push has an empty
/// body; tagged with its key so a newer one replaces it on the phone -- and so
/// the page's own notification for the same thing, when the app is open in the
/// background, is the same notification rather than a second.
///
/// A tap opens [`Notice::address`]: the question, what the notice says it
/// opens, its chat, the record its key names, or itself -- saying which
/// notice it came from ([`with_from`]).
pub(crate) fn push_payload(notice: &Notice) -> crate::push::Payload {
    let says_more = !notice.text.trim().is_empty() && notice.text.trim() != notice.title.trim();
    let words = says_more && may_show_words(notice.domain.as_deref());
    let body = if words {
        notice.text.clone()
    } else {
        roundup_line(notice).unwrap_or_else(|| notice.lock_words()).to_string()
    };
    crate::push::Payload {
        kind: crate::push::PayloadKind::Notice,
        title: notice.title.clone(),
        body: Some(body),
        tag: notice.key.clone().unwrap_or_else(|| format!("notice-{}", notice.id)),
        url: with_from(&notice.address(), notice.id),
        call: None,
        token: None,
        conversation: notice.conversation,
        notice: Some(notice.id),
        full: (says_more && !words).then(|| notice.text.clone()),
        stands_for: Vec::new(),
    }
}

/// Push the notice to every phone that can take it: the app, and browsers
/// with the web app's notifications on. How many took it, or why none did.
/// `quiet`: to the app alone, with no sound. `stands_for`: the reminders it is,
/// so a phone that shows them by itself is not sent it.
pub(crate) async fn push_once(
    service: &Arc<Service>,
    notice: &Notice,
    quiet: bool,
    stands_for: Vec<crate::push::HeldReminder>,
) -> Result<usize, String> {
    let urgency = if quiet {
        crate::push::Urgency::Quiet
    } else if notice.urgency >= Urgency::High {
        crate::push::Urgency::High
    } else {
        crate::push::Urgency::Normal
    };
    let payload = crate::push::Payload { stands_for, ..push_payload(notice) };
    service.push_to_phones(&payload, PUSH_TTL_SECONDS, urgency, None, None).await
}

/// [`push_once`], and what to do when nothing took it. In quiet hours
/// (`quiet`) with the app reachable it is sent quietly; a browser cannot take
/// one silently, so with no app it goes as it always did.
async fn push(service: &Arc<Service>, notice: &Notice, quiet: bool) -> (bool, String) {
    let hushed = quiet && service.has_phone_app().await;
    let stands_for = notice.key.as_deref().map(|key| service.phones.raised(key));
    let stands_for = stands_for.unwrap_or_default();
    let (ok, detail) = match push_once(service, notice, hushed, stands_for).await {
        Ok(0) => (false, "no phone has notifications turned on".to_string()),
        Ok(1) => (true, "on your phone".to_string()),
        Ok(n) => (true, format!("on {n} of your phones and browsers")),
        Err(why) => (false, why),
    };
    // What today's path put on the desktop already, carried on to the phone
    // without a sound for the morning, is not worth another word in the
    // middle of the night.
    if ok || (hushed && notice.legacy) {
        return (ok, detail);
    }
    // Not taken -- a push service refusing, a phone gone -- by email when a
    // mail account is chosen, else on the desktop, written down as such (as
    // the panel falls back to the desktop).
    let (channel, (sent, said)) =
        if Channel::Email.carries(notice) && email_account(service).await.is_ok() {
            (Channel::Email, email(service, notice).await)
        } else {
            (Channel::Desktop, desktop(service, notice))
        };
    let now = service.now();
    service.router().shared.update(notice.id, |n| n.delivered(channel, sent, said, now));
    (ok, detail)
}

/// The mail account notices are emailed from, or why there is none: the one
/// chosen in the settings, still in the vault and still able to send.
async fn email_account(service: &Arc<Service>) -> Result<jatayu_core::AccountId, String> {
    let Some(vault) = service.get() else { return Err("no vault is open".into()) };
    let read = blocking(move || {
        let settings = vault.notice_settings()?;
        let Some(id) = settings.email_from else {
            return Err(crate::error::CommandError::new(
                crate::error::codes::INVALID,
                "no mail account is chosen for notices",
            ));
        };
        let account = vault.account(id).map_err(|_| {
            crate::error::CommandError::new(
                crate::error::codes::INVALID,
                "the mail account chosen for notices is gone",
            )
        })?;
        if !account.services.mail {
            return Err(crate::error::CommandError::new(
                crate::error::codes::INVALID,
                format!("mail is off for {}", account.address),
            ));
        }
        Ok(id)
    })
    .await;
    read.map_err(|e| e.message)
}

/// Email the notice from the account chosen for it to that account's own
/// address. Private words are left out; the title and how to open Jatayu are
/// all a lock-screen-safe mail carries.
async fn email(service: &Arc<Service>, notice: &Notice) -> (bool, String) {
    if !Channel::Email.carries(notice) {
        return (false, "a mail that could not be sent is not told by mail".into());
    }
    let account = match email_account(service).await {
        Ok(account) => account,
        Err(why) => return (false, why),
    };
    let Some(vault) = service.get() else { return (false, "no vault is open".into()) };
    let title = notice.title.trim();
    let subject = if title.is_empty() { "Jatayu".to_string() } else { title.to_string() };
    let body = if may_show_words(notice.domain.as_deref()) {
        mail_text(notice)
    } else if title.is_empty() {
        "Open Jatayu to see it.".to_string()
    } else {
        format!("{title}\n\nOpen Jatayu to see it.")
    };
    match crate::delivery::email_self(
        service,
        &vault,
        account,
        jatayu_core::mail::Origin::Rule { rule: "notice".into() },
        &subject,
        &body,
        Vec::new(),
    )
    .await
    {
        Ok(address) => (true, address),
        Err(why) => (false, why),
    }
}

/// Say the notice in every open voice session. Quiet hours were weighed by
/// the plan already.
fn voice(service: &Arc<Service>, notice: &Notice) -> (bool, String) {
    if service.speak_in_open_voices(&spoken_line(notice)) {
        (true, "said in your voice session".into())
    } else {
        (false, "no voice session is open".into())
    }
}

/// Ring the person on the app on their phone ([`Service::call_owner`]). The
/// call carries on in the notice's conversation, so what they ask on it is
/// about what they were told.
async fn call(service: &Arc<Service>, notice: &Notice) -> (bool, String) {
    let from = FromRun {
        routine: notice.title.clone(),
        conversation: notice.conversation,
        job: notice.job,
    };
    match service.call_owner(from, spoken_line(notice)).await {
        CallDelivered::PickedUp => (true, "they picked up".into()),
        // Reached: they saw it ringing and said not now. Not rung again.
        CallDelivered::Declined => (true, "they declined the call".into()),
        // On their phone, where the missed call is.
        CallDelivered::LeftOnPhone { why } => (false, why),
        CallDelivered::NotRung { why } => (false, why),
    }
}

/// A system line in the notice's conversation, for the model to read next
/// turn there; the conversation's change is raised as `reach` raises it.
///
/// Not in a pinned chat, unless it is news of a job started there: nothing
/// else was asked for in it.
async fn thread(service: &Arc<Service>, notice: &Notice) -> (bool, String) {
    let Some(conversation) = notice.conversation else {
        return (false, "it belongs to no conversation".into());
    };
    let Some(vault) = service.get() else {
        return (false, "no vault is open".into());
    };
    let line = crate::reach::thread_line(&notice.title, &notice.text);
    let of_a_job = notice.source == "jobs";
    let saved = blocking(move || {
        if vault.conversation(conversation)?.pin.is_some() && !of_a_job {
            return Ok(false);
        }
        vault.save_message(&Message::system(conversation, line))?;
        Ok(true)
    })
    .await;
    match saved {
        Ok(false) => (false, "its chat is pinned, and kept for its own subject".into()),
        Ok(true) => {
            service.events().changed(Change {
                kind: Kind::Conversation,
                op: Op::Updated,
                id: Some(conversation.to_string()),
                ids: Vec::new(),
                origin: Some("assistant".to_string()),
            });
            (true, "written in its conversation".into())
        }
        Err(e) => (false, e.message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::notice::Reply;

    fn notice(domain: &str, key: Option<&str>) -> Notice {
        let now = jiff::Timestamp::from_second(1_800_000_000).unwrap();
        let n = Notice::new("mail", "Ana Costa", "Lunch on Friday?", Urgency::Normal, now)
            .with_domain(Some(domain));
        match key {
            Some(key) => n.with_key(key.to_string()),
            None => n,
        }
    }

    #[test]
    fn a_question_opens_its_notice_and_never_shows_its_words_on_the_lock_screen() {
        let question = notice("mail", Some("question:q1"))
            .with_reply(Reply::Ask { id: "q1".into(), words: false });
        let payload = push_payload(&question);
        assert_eq!(payload.body.as_deref(), Some("Needs your answer."));
        assert_eq!(payload.url, format!("/?notice={}", question.id));
        // Nothing to answer, and a conversation to carry on: that opens.
        let conversation = jatayu_core::ConversationId::new();
        let talk = notice("calendars", None).with_conversation(Some(conversation));
        assert_eq!(
            push_payload(&talk).url,
            format!("/?conversation={conversation}&from={}", talk.id)
        );
        // Neither: the record its key names, or the app it is about, and for
        // one about neither, itself.
        for (domain, key, address) in [
            ("mail", "mail:42", "/?app=mail&item=message%3A42"),
            ("mail", "mail-new:1", "/?app=mail"),
            ("tasks", "reminder:t1", "/?app=todo&item=t1"),
        ] {
            let told = notice(domain, Some(key));
            assert_eq!(push_payload(&told).url, format!("{address}&from={}", told.id));
        }
        let other = notice("all", None);
        assert_eq!(push_payload(&other).url, format!("/?notice={}", other.id));
    }

    #[test]
    fn a_push_keeps_private_words_off_the_lock_screen_as_the_desktop_does() {
        let mail = push_payload(&notice("mail", Some("mail:42")));
        assert_eq!(mail.title, "Ana Costa");
        assert_eq!(
            mail.body.as_deref(),
            Some("New message."),
            "a mail's words never go on a lock screen"
        );
        assert_eq!(mail.tag, "mail:42", "tagged by its key, as the page's own notification is");
        let calendar = push_payload(&notice("calendars", None));
        assert_eq!(calendar.body.as_deref(), Some("Lunch on Friday?"));
        assert!(calendar.tag.starts_with("notice-"));
        // Nobody classified it: no words either.
        assert_eq!(push_payload(&notice("all", None)).body.as_deref(), Some("New message."));
        // Nothing more than the title to say: still not an empty body.
        let mut bare = notice("calendars", None);
        bare.source = "calendar".into();
        bare.text = bare.title.clone();
        assert_eq!(push_payload(&bare).body.as_deref(), Some(jatayu_core::notice::LOCK_WORDS));
    }
}
