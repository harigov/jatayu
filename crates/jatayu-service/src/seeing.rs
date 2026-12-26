//! Asking a model about a picture: which of the person's models is asked, and
//! which next when that one cannot see.
//!
//! A person chooses a model for each kind of work and seldom knows which of
//! them can look at pictures. [`ask`] tries the ones it is given in turn, passes
//! over one that has refused a picture before, and says so only when none is
//! left.
//!
//! # Where a picture may go
//!
//! To the providers chosen in Settings -> Models and nobody else. With
//! [`Question::keep_in`], a picture whose first choice is a model on this
//! computer goes to no model on the internet instead, since that would send
//! out what the person kept in.
//!
//! Not for a photograph of somebody's body or a page of lab results: those keep to
//! their one model (`health::body`, `health::extract`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jatayu_core::Vault;
use jatayu_core::llm::{ModelAccess, ModelTier};
use serde_json::Value;

use crate::error::{CommandError, CommandResult, codes};
use crate::pictures::Prepared;
use crate::service::blocking;

/// Said when no model chosen can look at pictures. The files queue treats the
/// `unsupported` code of it as "wait", not as a failure of the picture.
pub(crate) const NO_SEEING_MODEL: &str =
    "No model chosen in Settings → Models can look at pictures.";

/// How long a refusal is believed. A model that cannot see will not start to,
/// but one odd error must not switch pictures off until a restart, so the
/// model is asked again after this.
const REFUSAL_LASTS: Duration = Duration::from_secs(30 * 60);

/// Models, by endpoint and name, that refused to be shown a picture, and when.
static CANNOT_SEE: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

fn key_of(access: &ModelAccess) -> String {
    format!("{}|{}", access.config.connection.endpoint(), access.config.model.model)
}

/// Whether this model refused a picture a little while ago.
pub(crate) fn cannot_see(access: &ModelAccess) -> bool {
    refused_within(&key_of(access), Instant::now())
}

/// Remember that it did.
pub(crate) fn remember_cannot_see(access: &ModelAccess) {
    remember_refusal(key_of(access), Instant::now());
}

fn refused_within(key: &str, now: Instant) -> bool {
    CANNOT_SEE
        .lock()
        .expect("the refusals are never poisoned")
        .as_ref()
        .and_then(|seen| seen.get(key))
        .is_some_and(|at| now.saturating_duration_since(*at) < REFUSAL_LASTS)
}

fn remember_refusal(key: String, at: Instant) {
    CANNOT_SEE
        .lock()
        .expect("the refusals are never poisoned")
        .get_or_insert_with(HashMap::new)
        .insert(key, at);
}

/// What is asked about the pictures.
pub(crate) struct Question<'a> {
    pub system: &'a str,
    pub text: &'a str,
    pub pictures: &'a [Prepared],
    pub schema: Value,
    pub within: Duration,
    /// Stay on this computer when the first model asked is on it.
    pub keep_in: bool,
}

/// An answer, and the name of the model that gave it.
pub(crate) struct Answered {
    pub answer: Value,
    pub by: String,
}

/// Ask the first of `tiers` whose model can see, in order. A model that
/// refuses pictures, or answers with nothing that can be read, gives way to the
/// next; one that cannot be reached, is out of its share or took too long is
/// the answer, since the next would only make the person wait again.
pub(crate) async fn ask(
    vault: &Arc<Vault>,
    tiers: &[ModelTier],
    question: Question<'_>,
) -> CommandResult<Answered> {
    let mut asked: Vec<String> = Vec::new();
    let mut first_local = None;
    let mut not_set_up = None;
    let mut unread = None;
    for (place, tier) in tiers.iter().enumerate() {
        let access = {
            let (vault, tier) = (vault.clone(), *tier);
            blocking(move || {
                vault.model_access(tier).map_err(|e| CommandError::new(codes::QUICK, e.to_string()))
            })
            .await
        };
        let access = match access {
            Ok(access) => access,
            Err(e) => {
                // Nothing to ask until a model is chosen, as when none can see.
                not_set_up.get_or_insert((place, CommandError::new(codes::UNSUPPORTED, e.message)));
                continue;
            }
        };
        let local = access.config.connection.is_local();
        if !may_ask(question.keep_in && *first_local.get_or_insert(local), local) {
            continue;
        }
        // One model may answer for two tiers.
        let key = key_of(&access);
        if asked.contains(&key) {
            continue;
        }
        asked.push(key);
        if cannot_see(&access) {
            continue;
        }
        let client = crate::llm::client_for(&access).map_err(|e| {
            CommandError::new(codes::UNREACHABLE, format!("couldn’t reach your AI provider: {e}"))
        })?;
        let answered = crate::quick::run_prompt_with_pictures(
            client,
            &access.config.model,
            question.system,
            question.text,
            question.pictures,
            question.schema.clone(),
            question.within,
        )
        .await;
        match answered {
            Ok(answer) => return Ok(Answered { answer, by: access.config.model.model }),
            Err(e) if crate::quick::refused_pictures(&e) => remember_cannot_see(&access),
            Err(e) if e.message == crate::quick::NO_ANSWER => unread = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(why_not(unread, not_set_up, !asked.is_empty()))
}

/// Why no model answered. `not_set_up` is the first tier that could not be
/// asked, by its place in the order. The first choice's own error is said even
/// when another was asked and could not see, and any tier's when none was asked.
fn why_not(
    unread: Option<CommandError>,
    not_set_up: Option<(usize, CommandError)>,
    asked: bool,
) -> CommandError {
    let not_set_up = not_set_up.filter(|(place, _)| *place == 0 || !asked).map(|(_, e)| e);
    unread.or(not_set_up).unwrap_or_else(|| CommandError::new(codes::UNSUPPORTED, NO_SEEING_MODEL))
}

/// Whether a model that is `local` or not may be shown a picture that is to be
/// `kept_in` this computer or not.
fn may_ask(kept_in: bool, local: bool) -> bool {
    local || !kept_in
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_believed_for_a_while_and_then_asked_about_again() {
        let now = Instant::now();
        let key = "http://seeing.test|blind".to_string();
        assert!(!refused_within(&key, now));
        remember_refusal(key.clone(), now);
        assert!(refused_within(&key, now));
        assert!(refused_within(&key, now + REFUSAL_LASTS - Duration::from_secs(1)));
        assert!(!refused_within(&key, now + REFUSAL_LASTS));
    }

    #[test]
    fn the_first_choice_that_could_not_be_asked_says_why() {
        let no_key = || CommandError::new(codes::UNSUPPORTED, "no key");
        assert_eq!(why_not(None, Some((0, no_key())), true).message, "no key");
        assert_eq!(why_not(None, Some((0, no_key())), false).message, "no key");
        assert_eq!(why_not(None, Some((2, no_key())), false).message, "no key");
        assert_eq!(why_not(None, Some((2, no_key())), true).message, NO_SEEING_MODEL);
        assert_eq!(why_not(None, None, true).message, NO_SEEING_MODEL);
        let unread = CommandError::new(codes::QUICK, "no answer");
        assert_eq!(why_not(Some(unread), Some((0, no_key())), true).message, "no answer");
    }

    #[test]
    fn a_picture_kept_on_this_computer_is_not_sent_out_by_a_fallback() {
        assert!(may_ask(true, true));
        assert!(!may_ask(true, false), "the first choice was a model here");
        assert!(may_ask(false, false));
        assert!(may_ask(false, true));
    }
}
