//! Practice: everything about it that needs a model.
//!
//! What a card is, when it comes back and what a session asks are in
//! [`jatayu_core::practice`], and none of that asks a model anything. This is
//! the rest:
//!
//! - [`task`]: the background pass that takes items with
//!   [`work`](jatayu_core::practice::PracticeItem::work) on them, one at a
//!   time, and does it. Started with the vault's other refreshers and woken by
//!   whatever leaves work behind.
//! - [`prepare`]: writing a card's questions, a case, or a round of questions.
//! - [`import`]: reading a chapter into cards or cases.
//! - [`sets`]: planning, writing and reviewing a set of cards, a step at a
//!   time.
//! - [`decks`]: bringing in a deck another program made. No model has a part
//!   in it.
//! - [`draw`]: the page a card or a case asked for, once its words are in use.
//! - [`mark`]: marking a finished case.
//! - [`live`]: what somebody is waiting for on the screen: comparing an answer
//!   with its guide, playing a case, and questions afterwards.
//! - [`prompts`]: what each of them is told, and the shape of what it answers.
//!
//! # Which model
//!
//! Writing, marking and answering for a marked case go to Large: a question is
//! written once and asked for years, and a mark is the thing somebody came
//! for. What happens while somebody waits goes to Medium, and so do the cards
//! of a set, which Large has planned line by line and looks over afterwards.
//!
//! # No tools
//!
//! Every one of these is a single question with a structured answer
//! ([`crate::quick`]), never an agent's turn. A case may be written from
//! somebody else's words, and played for days; a model with nothing to call
//! has nothing that those words could make it do.

pub mod decks;
pub mod draw;
pub mod import;
pub mod live;
pub mod mark;
pub mod prepare;
pub mod prompts;
pub mod sets;
pub mod task;

use std::sync::Arc;
use std::time::Duration;

use jatayu_core::Vault;
use jatayu_core::llm::ModelTier;
use jatayu_core::practice::{PracticeItem, PracticeTopic};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{CommandError, CommandResult, codes};
use crate::service::blocking;
use crate::speech::transcribe::BoxFuture;

/// How long a model has to write or mark something in the background.
pub const BACKGROUND: Duration = Duration::from_secs(5 * 60);
/// How long somebody is left waiting for an answer on the screen.
pub const WAITING: Duration = Duration::from_secs(45);

/// Whatever answers a prompt with JSON of the shape it was given. A trait so
/// that a test can stand in for the model.
pub trait Asker: Send + Sync {
    fn ask<'a>(
        &'a self,
        tier: ModelTier,
        prompt: Prompt,
        within: Duration,
    ) -> BoxFuture<'a, CommandResult<Value>>;
}

/// One question for a model: what it is told, what it is given, and the shape
/// of its answer.
#[derive(Debug, Clone)]
pub struct Prompt {
    pub system: &'static str,
    pub user: String,
    pub schema: Value,
}

/// The vault's own models.
pub struct Models {
    vault: Arc<Vault>,
}

impl Models {
    pub fn of(vault: &Arc<Vault>) -> Self {
        Self { vault: vault.clone() }
    }
}

impl Asker for Models {
    fn ask<'a>(
        &'a self,
        tier: ModelTier,
        prompt: Prompt,
        within: Duration,
    ) -> BoxFuture<'a, CommandResult<Value>> {
        Box::pin(async move {
            let vault = self.vault.clone();
            let access = blocking(move || Ok(vault.model_access(tier)?)).await?;
            let client = crate::llm::client_for(&access).map_err(|e| {
                CommandError::new(codes::QUICK, format!("couldn’t reach your AI provider: {e}"))
            })?;
            crate::quick::run_prompt_within(
                client,
                &access.config.model,
                prompt.system,
                &prompt.user,
                prompt.schema,
                within,
            )
            .await
        })
    }
}

/// Ask, and read the answer as a `T`. An answer that is not one is asked for
/// once more, since the next is usually right; an error is the caller's to
/// weigh, because only it knows whether anybody is waiting.
pub async fn ask_for<T: DeserializeOwned>(
    asker: &dyn Asker,
    tier: ModelTier,
    prompt: Prompt,
    within: Duration,
) -> CommandResult<T> {
    let first = asker.ask(tier, prompt.clone(), within).await?;
    if let Ok(answer) = serde_json::from_value(first) {
        return Ok(answer);
    }
    let second = asker.ask(tier, prompt, within).await?;
    serde_json::from_value(second).map_err(|e| {
        tracing::debug!(error = %e, "practice: an answer that could not be read");
        CommandError::new(codes::QUICK, "couldn’t read the answer; try again")
    })
}

/// An item and the topic it is in, which is what every prompt is made from.
#[derive(Debug, Clone)]
pub struct Subject {
    pub item: PracticeItem,
    pub topic: Option<PracticeTopic>,
}

impl Subject {
    /// Read both. Blocking.
    pub fn read(vault: &Vault, id: jatayu_core::PracticeItemId) -> CommandResult<Self> {
        let item = vault.practice_item(id)?;
        let topic = match item.topic_id {
            Some(id) => match vault.practice_topic(id) {
                Ok(topic) => Some(topic),
                Err(jatayu_core::Error::NotFound { .. }) => None,
                Err(e) => return Err(e.into()),
            },
            None => None,
        };
        Ok(Self { item, topic })
    }

    /// The skills its topic's cases are judged on.
    pub fn skills(&self) -> &[String] {
        self.topic.as_ref().map_or(&[], |topic| &topic.skills)
    }
}
