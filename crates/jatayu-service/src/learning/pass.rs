//! One pass over one prompt: the first look, the second, and keeping what
//! passed both until the person has been told. No lock is held while a model
//! thinks, and nothing of a case or a line is ever logged.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use jatayu_core::Vault;
use jatayu_core::id::{AccountId, LearningCaseId};
use jatayu_core::learning::pass::{self as first, Evidence, MAX_CASES};
use jatayu_core::learning::{CaseSource, Learnable, Learned, LearningCase, Rewrite, second};
use jatayu_core::llm::{ModelAccess, ModelTier};
use jiff::Timestamp;
use serde_json::Value;

use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};

/// How often the first model may be asked: once, and twice more for earlier
/// cases.
const ROUNDS: usize = 3;
/// How long one look may take. Nobody is waiting on it at night, and sixty
/// cases are a long read.
const TIMEOUT: Duration = Duration::from_secs(180);

/// What came of a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ran {
    /// There was nothing to think about, and no model was asked.
    Nothing,
    Thought,
}

/// Who may read a prompt's cases.
pub(super) struct Reader {
    access: ModelAccess,
    /// For mail, the accounts whose cases it may be shown.
    accounts: Option<HashSet<AccountId>>,
}

/// The model that would think `prompt` over, or why none may. Blocking.
pub(super) fn reader(vault: &Vault, prompt: Learnable) -> Result<Reader, String> {
    if prompt == Learnable::MailReplies {
        let (accounts, access) = crate::mail::voicelearn::readers(vault).map_err(|e| e.message)?;
        if accounts.is_empty() {
            return Err("no account allows writing help, so there is no mail to learn from".into());
        }
        return Ok(Reader { access, accounts: Some(accounts) });
    }
    if !vault.agent_settings().is_ok_and(|s| s.enabled) {
        return Err(
            "the assistant is off, so there is nothing to learn this with. Turn it on in Settings"
                .into(),
        );
    }
    let (_, access) = vault.agent_credentials(ModelTier::Large).map_err(|e| e.to_string())?;
    Ok(Reader { access, accounts: None })
}

struct Read {
    access: ModelAccess,
    learned: Learned,
    /// Oldest first, up to the cutoff.
    cases: Vec<LearningCase>,
    material: HashMap<LearningCaseId, String>,
    numbers: Option<String>,
}

/// Everything a pass starts from; `None` when there is nothing to think about.
/// `asked` is the person asking, who gets a look whether or not anything is
/// new. Blocking.
fn gathered(
    vault: &Vault,
    prompt: Learnable,
    cutoff: Timestamp,
    now: Timestamp,
    asked: bool,
) -> CommandResult<Option<Read>> {
    let Reader { access, accounts } =
        reader(vault, prompt).map_err(|why| CommandError::new(codes::INVALID, why))?;
    let learned = vault.learned(prompt)?;
    let mut cases = vault.learning_cases(prompt, None)?;
    cases.retain(|case| {
        case.at <= cutoff
            && accounts.as_ref().is_none_or(|allowed| {
                matches!(
                    case.source,
                    Some(CaseSource::Mail { account, .. }) if allowed.contains(&account)
                )
            })
    });
    let newest = cases.iter().map(|c| c.at).max();
    if learned.off || cases.is_empty() || !(asked || learned.has_news(newest)) {
        return Ok(None);
    }
    let material = match prompt {
        Learnable::MailReplies => {
            let from = cases.len().saturating_sub(MAX_CASES * ROUNDS);
            crate::mail::voicelearn::material(vault, &cases[from..])
        }
        _ => HashMap::new(),
    };
    let today = now.to_zoned(vault.zone());
    let numbers = match prompt {
        Learnable::DayPlan | Learnable::WeekPlan => vault.plan_numbers(today.date())?.render(),
        Learnable::Suggestions => jatayu_assistant::dream::suggestion_numbers(vault, &today),
        Learnable::MeetingSteps | Learnable::MailReplies => None,
    };
    Ok(Some(Read { access, learned, cases, material, numbers }))
}

async fn ask(
    access: &ModelAccess,
    system: &str,
    user: &str,
    schema: Value,
) -> CommandResult<Value> {
    let client = crate::llm::client_for(access)
        .map_err(|e| CommandError::new(codes::QUICK, format!("could not reach the model: {e}")))?;
    crate::quick::run_prompt_within(client, &access.config.model, system, user, schema, TIMEOUT)
        .await
}

fn no_answer() -> CommandError {
    CommandError::new(codes::QUICK, crate::quick::NO_ANSWER)
}

/// Whether the section a pass started from is still the one stored. What the
/// person did meanwhile is newer than anything a model was shown.
fn unchanged(stored: &Learned, start: &Learned) -> bool {
    stored.lines == start.lines
        && stored.own == start.own
        && stored.struck == start.struck
        && stored.version == start.version
        && stored.off == start.off
        // Moved by Forget, which may leave all of the above as it was.
        && stored.through == start.through
}

/// Think `prompt` over, from the cases up to `cutoff`. Fails, and changes
/// nothing, when either look fails: nothing is offered that was not judged.
pub(super) async fn run(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    prompt: Learnable,
    cutoff: Timestamp,
    asked: bool,
) -> CommandResult<Ran> {
    let now = service.now();
    let read = blocking({
        let vault = vault.clone();
        move || gathered(&vault, prompt, cutoff, now, asked)
    })
    .await?;
    let Some(Read { access, learned, cases, material, numbers }) = read else {
        return Ok(Ran::Nothing);
    };
    let spec = prompt.spec();

    let mut from = cases.len().saturating_sub(MAX_CASES);
    let mut round = 1;
    let answer = loop {
        let sent = &cases[from..];
        let new_from = match learned.through {
            Some(through) => sent.iter().position(|c| c.at > through).unwrap_or(sent.len()),
            None => 0,
        };
        let more = from > 0 && round < ROUNDS;
        let user = first::user(&Evidence {
            spec,
            learned: &learned,
            cases: sent,
            new_from,
            material: &material,
            numbers: numbers.as_deref(),
            more,
        });
        let answer = ask(&access, &first::system(spec), &user, first::schema()).await?;
        if !first::wants_earlier(&answer) {
            break answer;
        }
        if !more {
            // Asked for what it was told there is none of, and said nothing.
            let empty =
                |key: &str| answer.get(key).and_then(Value::as_array).is_none_or(Vec::is_empty);
            if empty("lines") && empty("dropped") {
                return Err(no_answer());
            }
            break answer;
        }
        from = from.saturating_sub(MAX_CASES);
        round += 1;
    };
    let sent = &cases[from..];
    let through = sent.iter().map(|c| c.at).max();
    let draft = first::read(&answer, &learned, sent, service.now());
    let kinds = draft.kinds.clone();
    let rewrite = if draft.changes_something() {
        let user = second::user(&learned, &draft, sent, &draft.kinds);
        let answer = ask(&access, &second::system(spec), &user, second::schema()).await?;
        if !answer.get("verdicts").is_some_and(Value::is_array) {
            return Err(no_answer());
        }
        let verdicts = second::read(&answer, draft.differences.len());
        first::settle(draft, &verdicts, &learned, spec)
    } else {
        Rewrite { lines: learned.lines.clone(), ..Rewrite::default() }
    };

    let now = service.now();
    let stored = blocking({
        let vault = vault.clone();
        move || {
            // Read again, so that a case gone with its note or mail while the
            // model thought is not written back.
            for mut case in vault.learning_cases(prompt, None)? {
                if let Some(kind) = kinds.get(&case.id)
                    && case.facts.kind != Some(*kind)
                {
                    case.facts.kind = Some(*kind);
                    vault.update_case(&case)?;
                }
            }
            Ok(vault.change_learned(prompt, |stored| {
                if !unchanged(stored, &learned) {
                    return Ok(false);
                }
                stored.offer(rewrite, through, now);
                Ok(true)
            })?)
        }
    })
    .await?;
    if stored {
        service.events().changed(Change::new(Kind::Learned, Op::Updated));
    }
    Ok(Ran::Thought)
}
