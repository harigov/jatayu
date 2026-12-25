//! A name for a new conversation, from the small model.
//!
//! A thread is named the moment it begins, from the first thing said in it
//! ([`Conversation::title_of`]), so it is never without a name. That name is
//! the start of a sentence cut at sixty characters, and a list of them is hard
//! to find anything in. So when a turn is over the small model is asked for a
//! short one, beside whatever the person does next.
//!
//! Asked while the thread still has the name it began with, and for its first
//! [`FIRST_QUESTIONS`] questions: "hi" says nothing to name a thread by, and
//! the question after it does. That is also what keeps a name somebody wrote
//! -- or one a job, a brief or a routine gave its thread -- from ever being
//! written over, with nothing more to store than the title.
//!
//! What is sent is what the person said, and never a reply: one made from the
//! journal, or from the email on screen, quotes it, and naming a thread is no
//! reason to send that to a second model.
//!
//! Every failure -- the ask switched off, no small model, one that is slow or
//! down -- leaves the thread with the name it has.

use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};
use jatayu_core::agent::{Conversation, Message, Role};
use jatayu_core::model::system_tz;
use jatayu_core::quick::{self, Prompt, QuickContext};
use jatayu_core::{ConversationId, Vault};
use std::sync::Arc;

/// How many of the person's messages a thread may have and still be named.
const FIRST_QUESTIONS: usize = 3;

/// A thread with more messages than this is not read to find out: its first
/// questions are long past.
const FEW_MESSAGES: u64 = 60;

/// Name the thread `id` in the background, if it is still to be named. Call it
/// when a turn somebody took in it is over.
pub(crate) fn name_later(svc: &Arc<Service>, id: ConversationId) {
    let svc = svc.clone();
    tokio::spawn(async move {
        if let Err(e) = name(&svc, id).await {
            tracing::debug!(error = %e.message, "a conversation keeps the name it began with");
        }
    });
}

async fn name(svc: &Arc<Service>, id: ConversationId) -> CommandResult<()> {
    let vault = svc.require()?;
    let asked = {
        let vault = vault.clone();
        blocking(move || to_name(&vault, id)).await?
    };
    let Some((began_as, prompt)) = asked else { return Ok(()) };
    let raw = crate::quick::run(vault.clone(), prompt).await?;
    let answer: quick::TextAnswer = quick::parse(quick::ASSISTANT_TITLE.name, raw)
        .map_err(|e| CommandError::new(codes::QUICK, e.to_string()))?;
    let title = Conversation::model_title(&answer.text);
    if title.is_empty() || title == began_as {
        return Ok(());
    }
    // Only over the name it began with: the person may have given it one while
    // the model thought.
    let named = blocking(move || Ok(vault.name_conversation(id, &began_as, &title)?)).await?;
    if named {
        svc.events().changed(Change {
            kind: Kind::Conversation,
            op: Op::Updated,
            id: Some(id.to_string()),
            ids: Vec::new(),
            origin: Some("assistant".to_string()),
        });
    }
    Ok(())
}

/// The name the thread has and what to ask for a better one, or `None` when it
/// is not to be asked about.
fn to_name(vault: &Vault, id: ConversationId) -> CommandResult<Option<(String, Prompt)>> {
    if !vault.quick_allows(quick::ASSISTANT_TITLE.name) {
        return Ok(None);
    }
    let thread = vault.conversation(id)?;
    if !thread.is_chat() || thread.pin.is_some() || vault.message_count(id)? > FEW_MESSAGES {
        return Ok(None);
    }
    let messages = vault.messages(id)?;
    let Some(said) = namable(&thread, &messages) else { return Ok(None) };
    let settings = vault.agent_settings()?;
    let zone = settings.timezone.clone().unwrap_or_else(system_tz);
    let context = QuickContext::new(settings.now().date(), zone);
    Ok(Some((thread.title, quick::assistant_title(&context, &said))))
}

/// What the person has said in `thread`. `None` when it is not one to name: it
/// has a name of its own, is past its first questions, or nothing has been
/// said in it.
fn namable(thread: &Conversation, messages: &[Message]) -> Option<Vec<String>> {
    let asked: Vec<&Message> = messages.iter().filter(|m| m.role == Role::User).collect();
    let first = asked.first()?;
    if asked.len() > FIRST_QUESTIONS || Conversation::title_of(first) != thread.title {
        return None;
    }
    let said: Vec<String> = asked
        .iter()
        .map(|m| jatayu_core::prompt::own_words(&m.content).trim().to_string())
        .filter(|words| !words.is_empty())
        .collect();
    (!said.is_empty()).then_some(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(title: &str) -> Conversation {
        Conversation { title: title.into(), ..Conversation::new() }
    }

    #[test]
    fn only_a_thread_with_the_name_it_began_with_is_named() {
        let id = ConversationId::new();
        let messages = [
            Message::user(id, "hi there"),
            Message::assistant(id, "Hello!"),
            Message::user(id, "why is my Postgres query slow"),
        ];
        let said = namable(&thread("hi there"), &messages).expect("still to be named");
        assert_eq!(said, ["hi there", "why is my Postgres query slow"]);
        assert!(namable(&thread("Database work"), &messages).is_none(), "somebody named it");
        assert!(namable(&thread(""), &[]).is_none(), "nothing has been said");
    }

    #[test]
    fn a_thread_past_its_first_questions_keeps_its_name() {
        let id = ConversationId::new();
        let messages: Vec<Message> =
            (0..=FIRST_QUESTIONS).map(|_| Message::user(id, "and then?")).collect();
        assert!(namable(&thread("and then?"), &messages[1..]).is_some());
        assert!(namable(&thread("and then?"), &messages).is_none());
    }

    #[test]
    fn a_page_asked_about_is_not_sent() {
        let id = ConversationId::new();
        let page = jatayu_core::prompt::fence("a web page", "Secret page\nhttps://example.com");
        let messages = [Message::user(id, format!("Is this right?\n\n{page}"))];
        let said = namable(&thread("Is this right?"), &messages).unwrap();
        assert_eq!(said, ["Is this right?"]);
    }
}
