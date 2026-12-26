//! Prompts that learn: the nightly pass over each, and telling the person.
//! What is learned, and every rule about it, is [`jatayu_core::learning`];
//! here are the clock, the models and the notice. See
//! `docs/plans/learned-prompts.md`.
//!
//! The tick's sweep does two things: says what has waited a day untold
//! ([`tell`]), and for each prompt whose night has come gathers its evidence
//! ([`evidence`]) and thinks it over ([`pass`]). A night begins at
//! [`NIGHT_PASS_HOUR`] in the person's zone, and takes what happened up to
//! then; what happens after waits for the next one.

mod evidence;
mod pass;
pub(crate) mod tell;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jatayu_core::Vault;
use jatayu_core::learning::Learnable;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use self::pass::Ran;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};

/// When a night's passes come due, on the person's clock.
const NIGHT_PASS_HOUR: i8 = 2;
/// How long a pass that failed, or could not be made, is left before it is
/// tried again.
const AGAIN_AFTER: SignedDuration = SignedDuration::from_hours(1);
/// How often a night's pass is tried. A model that cannot answer is not asked
/// again all day: what it was to read is still there the next night.
const TRIES: u8 = 3;

/// What one person's sweep remembers between ticks. Forgotten with the vault:
/// what matters is kept in it, so this only saves asking again every minute.
#[derive(Default)]
pub(crate) struct Marks {
    /// Held while a pass is made, so that there are never two at once.
    passes: Arc<tokio::sync::Mutex<()>>,
    looked: Mutex<Looked>,
}

#[derive(Default)]
struct Looked {
    /// The night each prompt's evidence was last gathered for.
    gathered: HashMap<Learnable, Timestamp>,
    /// The night each prompt was found to have nothing new in.
    nothing: HashMap<Learnable, Timestamp>,
    /// Not to be tried before.
    not_before: HashMap<Learnable, Timestamp>,
    /// The night a prompt's pass last failed in, and how often it has.
    failed: HashMap<Learnable, (Timestamp, u8)>,
    /// The night old cases were last let go.
    purged: Option<Timestamp>,
}

impl Looked {
    fn fail(&mut self, prompt: Learnable, night: Timestamp, now: Timestamp) {
        self.not_before.insert(prompt, now + AGAIN_AFTER);
        let failed = self.failed.entry(prompt).or_insert((night, 0));
        *failed = if failed.0 == night { (night, failed.1 + 1) } else { (night, 1) };
    }

    /// Whether `prompt` is done with, or to be left for now, on `night`.
    fn rests(&self, prompt: Learnable, night: Timestamp, now: Timestamp) -> bool {
        self.nothing.get(&prompt) == Some(&night)
            || self.not_before.get(&prompt).is_some_and(|at| now < *at)
            || self.failed.get(&prompt).is_some_and(|f| *f == (night, TRIES))
    }
}

impl Marks {
    fn looked(&self) -> MutexGuard<'_, Looked> {
        self.looked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn reset(&self) {
        *self.looked() = Looked::default();
    }
}

/// One tick. Cheap when nothing is due; a pass goes off beside the tick.
pub(crate) async fn sweep(service: &Arc<Service>, vault: &Arc<Vault>) {
    let now = service.now();
    tell::overdue(service, vault, now).await;
    let Ok(one) = service.state.sched.learning.passes.clone().try_lock_owned() else { return };
    let night = night_of(now, &service.zone());
    let due = blocking({
        let (service, vault) = (service.clone(), vault.clone());
        move || Ok(due(&service, &vault, now, night))
    })
    .await
    .unwrap_or_default();
    if due.is_empty() {
        return;
    }
    let (svc, vault) = (service.clone(), vault.clone());
    service.detach_run(None, async move {
        let _one = one;
        for prompt in due {
            if let Err(e) = think(&svc, &vault, prompt, night).await {
                svc.state.sched.learning.looked().fail(prompt, night, svc.now());
                // The code only: a provider's words may repeat the request.
                tracing::warn!(prompt = prompt.as_str(), code = %e.code, "a learning pass failed");
            }
        }
    });
}

/// The start of the night `now` is in or after: the last [`NIGHT_PASS_HOUR`].
fn night_of(now: Timestamp, zone: &TimeZone) -> Timestamp {
    let today = now.to_zoned(zone.clone()).date();
    let start = |day: jiff::civil::Date| {
        let at = day.at(NIGHT_PASS_HOUR, 0, 0, 0).to_zoned(zone.clone());
        at.ok().map(|at| at.timestamp())
    };
    match start(today) {
        Some(at) if at <= now => at,
        _ => today.yesterday().ok().and_then(start).unwrap_or(now),
    }
}

/// The prompts a pass may be owed tonight, and, once a night, the letting go
/// of what is past its year. Blocking.
fn due(service: &Service, vault: &Vault, now: Timestamp, night: Timestamp) -> Vec<Learnable> {
    let marks = &service.state.sched.learning;
    if marks.looked().purged != Some(night) {
        marks.looked().purged = Some(night);
        if let Err(e) = vault.purge_learning(now) {
            tracing::debug!(error = %e, "could not let go of old cases");
        }
    }
    let mut out = Vec::new();
    for prompt in Learnable::ALL {
        if marks.looked().rests(prompt, night, now) {
            continue;
        }
        let Ok(learned) = vault.learned(prompt) else { continue };
        // One still waiting is told first: a pass every night would otherwise
        // replace it before it had ever waited a day.
        if learned.off
            || learned.waiting.is_some()
            || learned.last_pass.is_some_and(|at| at >= night)
        {
            continue;
        }
        if cannot_learn(vault, prompt).is_some() {
            marks.looked().not_before.insert(prompt, now + AGAIN_AFTER);
            continue;
        }
        out.push(prompt);
    }
    out
}

/// One prompt's night: its evidence, once, and then the pass.
async fn think(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    prompt: Learnable,
    night: Timestamp,
) -> CommandResult<()> {
    let marks = &service.state.sched.learning;
    let gathered = marks.looked().gathered.get(&prompt) == Some(&night);
    if !gathered {
        evidence::gather(service, vault, prompt).await?;
        marks.looked().gathered.insert(prompt, night);
    }
    if pass::run(service, vault, prompt, night, false).await? == Ran::Nothing {
        marks.looked().nothing.insert(prompt, night);
    }
    Ok(())
}

/// The same pass now, asked for by the person, over everything up to now. What
/// it writes waits to be told like any other.
pub async fn learn_now(service: &Arc<Service>, prompt: Learnable) -> CommandResult<()> {
    let vault = service.require_unlocked()?;
    let _one = service.state.sched.learning.passes.clone().lock_owned().await;
    let (off, cannot) = blocking({
        let vault = vault.clone();
        move || Ok((vault.learned(prompt)?.off, cannot_learn(&vault, prompt)))
    })
    .await?;
    if off {
        return Err(CommandError::new(
            codes::INVALID,
            "learning is switched off for this; switch it on first",
        ));
    }
    if let Some(why) = cannot {
        return Err(CommandError::new(codes::INVALID, why));
    }
    evidence::gather(service, &vault, prompt).await?;
    match pass::run(service, &vault, prompt, service.now(), true).await? {
        Ran::Nothing => {
            Err(CommandError::new(codes::INVALID, "there is nothing to learn from yet"))
        }
        Ran::Thought => Ok(()),
    }
}

/// Why nothing can be learned for `prompt`, as a sentence for its page; `None`
/// when it can. The same checks a pass makes. Blocking.
pub(crate) fn cannot_learn(vault: &Vault, prompt: Learnable) -> Option<String> {
    pass::reader(vault, prompt).err().map(|why| sentence(&why))
}

fn sentence(text: &str) -> String {
    let text = text.trim();
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return String::new() };
    let mut out = first.to_uppercase().collect::<String>() + chars.as_str();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}
