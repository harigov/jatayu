//! How the steps of a session are done, looked up before anybody asks.
//!
//! When a session is saved or started, by somebody ([`look_up`]) or by the
//! assistant ([`look_up_recent`]), each step nothing is kept for is looked at
//! once, off the command's path: an exercise of the library gets a video, and
//! for any other step the Fast model is asked, in one question for all of them,
//! for a few lines on how it is done and for what a video of it would be looked
//! for by. A step that needs neither is kept as such, and is not asked about
//! again.
//!
//! YouTube is told the library's name for an exercise, or those search words,
//! and never what the step says: a step can be anything somebody has to do. The
//! model is told to give none for what is personal, and what looks like an
//! address or a number is thrown away here whatever it says ([`search_words`]).
//! Without a Fast model the other steps are left alone.
//!
//! Only while [`AgentSettings::step_help`], and only where this process keeps
//! the vault current (`Service::start_refreshers`), so that a test never asks.
//!
//! [`AgentSettings::step_help`]: jatayu_core::agent::AgentSettings::step_help

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use jatayu_core::Vault;
use jatayu_core::health::training;
use jatayu_core::prompt::fence;
use jatayu_core::sitting::{SavedSession, ToShow, cut};
use jatayu_core::websearch::video_book::{StepHelp, VideoBook};
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

use super::{Ask, find};
use crate::error::{CommandResult, codes};
use crate::service::{Service, blocking};
use crate::session_asks::ask;

/// The most steps one session has written about.
const MAX_WRITTEN: usize = 40;
/// The most videos looked for at a time. The rest come with the next start.
const MAX_LOOKED_FOR: usize = 12;
/// How long a saved session goes unchanged before it is looked up.
const SETTLED: Duration = Duration::from_secs(20);
/// How far back the assistant may have saved one: a long turn.
const RECENT: SignedDuration = SignedDuration::from_mins(15);
/// Between two searches, so that YouTube is not asked a dozen things at once.
const BETWEEN: Duration = Duration::from_secs(1);
/// How long both are left alone once one of them would not answer.
const REST: Duration = Duration::from_secs(15 * 60);
/// How long before YouTube is asked again for what it did not have.
const ASK_AGAIN: SignedDuration = SignedDuration::from_hours(24 * 30);

const MAX_LINES: usize = 4;
const MAX_LINE_CHARS: usize = 110;
const MAX_SEARCH_CHARS: usize = 80;

const SYSTEM: &str = "\
Somebody is about to go through a list of steps, one at a time. You are given the steps, \
numbered. For each one decide two things.

lines: how it is done, for a step that somebody may not know how to do or may do wrong: an \
exercise, a stretch, a way of breathing, a practical job with a knack to it. At most four lines, \
in the order they are done, each under 90 characters and starting with a verb. Say only what you \
are sure of. Give no lines for a step that says all there is to know, such as \"Drink a glass of \
water\", \"Pack the socks\" or \"Reply to the landlord\", or whose how already says it.

search: the words to look for a short video that shows it, as they would follow \"how to\": \
\"hold a low plank\", \"descale an espresso machine\". Leave it empty when nobody would need to \
see it done. Leave it empty too for anything personal: a step that names a person, a pet, an \
employer, a place or an account, or is about somebody's health, medicine, money, work or \
relationships. Write it in general words of your own, and never copy a name or a number into it.

For medical, electrical, gas, chemical or similar hazards, give no lines and no search.";

/// What is being looked up for one person, and when it may be again.
#[derive(Default)]
pub struct Ahead {
    on: AtomicBool,
    /// By [`ToShow::key`].
    looking: Mutex<HashSet<String>>,
    /// How many times at this moment the vault is read for what to look up, so
    /// that whoever asks meanwhile asks again.
    finding: AtomicUsize,
    resting: Mutex<Option<Instant>>,
    /// One session's at a time.
    turn: tokio::sync::Mutex<()>,
}

impl Ahead {
    /// From now on sessions are looked up.
    pub fn switch_on(&self) {
        self.on.store(true, Ordering::Release);
    }

    pub fn is_looking(&self, key: &str) -> bool {
        self.finding.load(Ordering::Acquire) > 0
            || self.looking.lock().unwrap_or_else(PoisonError::into_inner).contains(key)
    }

    /// The vault locked: a step's words are its words.
    pub fn on_lock(&self) {
        self.looking.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    fn rest(&self) {
        *self.resting.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + REST);
    }

    fn is_resting(&self) -> bool {
        let until = *self.resting.lock().unwrap_or_else(PoisonError::into_inner);
        until.is_some_and(|until| until > Instant::now())
    }
}

/// A hold on one step, given back on drop.
struct Claim {
    key: String,
    step: ToShow,
    of: Arc<Ahead>,
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.of.looking.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.key);
    }
}

/// Look up what is not known of `steps`, soon. Returns at once.
pub(crate) fn look_up(svc: &Arc<Service>, steps: Vec<ToShow>) {
    let ahead = &svc.state.how_to;
    if !ahead.on.load(Ordering::Acquire) || ahead.is_resting() {
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
    let claims: Vec<Claim> = {
        let mut looking = ahead.looking.lock().unwrap_or_else(PoisonError::into_inner);
        let free = steps.into_iter().map(|step| (step.key(), step));
        free.filter(|(key, _)| looking.insert(key.clone()))
            .map(|(key, step)| Claim { key, step, of: ahead.clone() })
            .collect()
    };
    if claims.is_empty() {
        return;
    }
    let svc = svc.clone();
    runtime.spawn(async move {
        let _turn = svc.state.how_to.turn.lock().await;
        if let Err(e) = run(&svc, claims).await
            && e.code != codes::LOCKED
        {
            tracing::info!(code = %e.code, "the steps of a session were not all looked up");
            svc.state.how_to.rest();
        }
    });
}

/// Look up a session that was saved, once it has been left alone for a while:
/// it is saved as it is typed, and half a word is nothing to look up.
pub(crate) fn look_up_saved(svc: &Arc<Service>, saved: &SavedSession) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
    if !svc.state.how_to.on.load(Ordering::Acquire) {
        return;
    }
    let (svc, id, at) = (svc.clone(), saved.id, saved.updated_at);
    runtime.spawn(async move {
        tokio::time::sleep(SETTLED).await;
        let Ok(vault) = svc.require_unlocked() else { return };
        let Ok(all) = blocking(move || Ok(vault.saved_sessions()?)).await else { return };
        if let Some(saved) = all.iter().find(|s| s.id == id && s.updated_at == at) {
            look_up(&svc, saved.to_show());
        }
    });
}

/// Counted in [`Ahead::finding`] until it is dropped.
struct Finding(Arc<Ahead>);

impl Finding {
    fn begin(ahead: &Arc<Ahead>) -> Self {
        ahead.finding.fetch_add(1, Ordering::AcqRel);
        Self(ahead.clone())
    }
}

impl Drop for Finding {
    fn drop(&mut self) {
        self.0.finding.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Look up what the assistant has just started, changed or saved: its tools
/// write the vault and name no session here, so it is read for what is under
/// way and for the saved ones changed in the last while. Those wait as ever:
/// somebody may be typing in one.
pub(crate) fn look_up_recent(svc: &Arc<Service>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
    if !svc.state.how_to.on.load(Ordering::Acquire) {
        return;
    }
    let svc = svc.clone();
    let finding = Finding::begin(&svc.state.how_to);
    runtime.spawn(async move {
        let _finding = finding;
        let Ok(vault) = svc.require_unlocked() else { return };
        let read = blocking(move || Ok((vault.open_sittings()?, vault.saved_sessions()?)));
        let Ok((open, saved)) = read.await else { return };
        look_up(&svc, open.iter().flat_map(|s| s.to_show()).collect());
        let since = svc.now() - RECENT;
        saved.iter().filter(|s| s.updated_at >= since).for_each(|s| look_up_saved(&svc, s));
    });
}

/// What one step still wants.
#[derive(Debug, PartialEq)]
enum Wants {
    /// The Fast model to say how, and whether a video would help.
    Words,
    Video,
    Nothing,
}

fn wants(book: &VideoBook, step: &ToShow, library: bool, now: Timestamp) -> Wants {
    let key = step.key();
    let help = book.help(&key);
    if help.is_none() && !library {
        return Wants::Words;
    }
    let asked = help.and_then(|h| h.none_found);
    let lately = asked.is_some_and(|at| now.duration_since(at) < ASK_AGAIN);
    let searched = library || help.is_some_and(|h| !h.search.is_empty());
    if book.video_of(&key).is_some() || lately || !searched { Wants::Nothing } else { Wants::Video }
}

/// Whether the library says how `step` is done.
fn in_library(step: &ToShow) -> bool {
    step.exercise.as_deref().is_some_and(|id| match id {
        "" => {
            training::names_an_exercise(&step.what) && training::best_exercise(&step.what).is_some()
        }
        id => training::exercise(id).is_some(),
    })
}

async fn run(svc: &Arc<Service>, claims: Vec<Claim>) -> CommandResult<()> {
    let vault = svc.require_unlocked()?;
    let now = svc.now();
    let book = {
        let vault = vault.clone();
        blocking(move || {
            Ok(match vault.agent_settings()?.step_help {
                true => Some(vault.video_book()?),
                false => None,
            })
        })
        .await?
    };
    let Some(mut book) = book else { return Ok(()) };
    let wanted =
        |book: &VideoBook, claim: &Claim| wants(book, &claim.step, in_library(&claim.step), now);
    // What wants nothing is let go of at once: somebody may be looking at it.
    let claims: Vec<Claim> =
        claims.into_iter().filter(|c| wanted(&book, c) != Wants::Nothing).collect();

    let (new, known): (Vec<Claim>, Vec<Claim>) =
        claims.into_iter().partition(|c| wanted(&book, c) == Wants::Words);
    // A video of an exercise doesn't wait for a model that may be slow.
    let mut left = MAX_LOOKED_FOR;
    videos(&vault, known, &mut left, now).await?;
    if new.is_empty() {
        return Ok(());
    }
    let new: Vec<Claim> = new.into_iter().take(MAX_WRITTEN).collect();
    let Some(written) = write(&vault, &new).await? else { return Ok(()) };
    written.iter().for_each(|help| book.write_help(help.clone()));
    {
        let vault = vault.clone();
        blocking(move || Ok(vault.write_step_help(written)?)).await?;
    }
    let shown = new.into_iter().filter(|c| wanted(&book, c) == Wants::Video).collect();
    videos(&vault, shown, &mut left, now).await
}

/// Find a video for each, as far as `left` goes.
async fn videos(
    vault: &Arc<Vault>,
    claims: Vec<Claim>,
    left: &mut usize,
    now: Timestamp,
) -> CommandResult<()> {
    for claim in claims {
        if *left == 0 {
            break;
        }
        *left -= 1;
        let ToShow { exercise, what, .. } = &claim.step;
        match find(vault, exercise.as_deref(), what, false, Ask::YouTube).await {
            Ok(_) => {}
            Err(e) if e.code == codes::NOT_FOUND => {
                let (vault, key) = (vault.clone(), claim.key.clone());
                blocking(move || Ok(vault.no_video_found(&key, now)?)).await?;
            }
            Err(e) => return Err(e),
        }
        drop(claim);
        tokio::time::sleep(BETWEEN).await;
    }
    Ok(())
}

/// What the Fast model says of each step, or nothing with no such model.
async fn write(vault: &Arc<Vault>, claims: &[Claim]) -> CommandResult<Option<Vec<StepHelp>>> {
    let small = {
        let vault = vault.clone();
        blocking(move || Ok(vault.model_access(jatayu_core::llm::ModelTier::Small).is_ok())).await?
    };
    if !small {
        return Ok(None);
    }
    let listed: Vec<Value> = claims
        .iter()
        .enumerate()
        .map(|(at, claim)| {
            let step = &claim.step;
            let mut said = json!({ "step": at + 1, "what": step.what });
            if !step.how.is_empty() {
                said["how"] = step.how.clone().into();
            }
            if step.exercise.is_some() {
                said["exercise"] = true.into();
            }
            said
        })
        .collect();
    let user = fence("the steps", &Value::Array(listed).to_string());
    let answer = ask(vault.clone(), SYSTEM, &user, schema()).await?;
    Ok(Some(read(&answer, claims.iter().map(|c| c.key.as_str()))))
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "steps": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "step": { "type": "integer" },
                        "lines": { "type": "array", "items": { "type": "string" } },
                        "search": { "type": "string" },
                    },
                    "required": ["step", "lines", "search"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["steps"],
        "additionalProperties": false,
    })
}

/// The answer for the step kept under each of `keys`. One it left out is not
/// there, and is asked about again another time.
fn read<'a>(answer: &Value, keys: impl Iterator<Item = &'a str>) -> Vec<StepHelp> {
    let said = answer["steps"].as_array().map(Vec::as_slice).unwrap_or_default();
    let of = |at: usize| said.iter().find(|s| s["step"].as_u64() == Some(at as u64 + 1));
    keys.enumerate()
        .filter_map(|(at, key)| {
            let said = of(at)?;
            let lines = said["lines"].as_array().into_iter().flatten().filter_map(Value::as_str);
            let lines = lines.map(|l| cut(l, MAX_LINE_CHARS)).filter(|l| !l.is_empty());
            Some(StepHelp {
                what: key.to_string(),
                lines: lines.take(MAX_LINES).collect(),
                search: search_words(said["search"].as_str().unwrap_or_default()),
                none_found: None,
            })
        })
        .collect()
}

/// `search`, unless it has in it what no general words have: an address, or a
/// number long enough to be somebody's.
fn search_words(search: &str) -> String {
    let words = cut(&search.split_whitespace().collect::<Vec<_>>().join(" "), MAX_SEARCH_CHARS);
    let digits = words.chars().filter(char::is_ascii_digit).count();
    let words = words.strip_prefix("how to ").unwrap_or(&words);
    if digits > 3 || words.contains('@') || words.contains('/') {
        return String::new();
    }
    words.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::websearch::video_book::KnownVideo;

    fn step(exercise: Option<&str>, what: &str) -> ToShow {
        ToShow { exercise: exercise.map(str::to_string), what: what.into(), how: String::new() }
    }

    #[test]
    fn a_step_is_asked_about_once_and_an_exercise_of_the_library_only_for_its_video() {
        let now = Timestamp::now();
        let mut book = VideoBook::default();
        let squat = step(Some(""), "Squat");
        assert!(in_library(&squat));
        assert_eq!(wants(&book, &squat, true, now), Wants::Video);

        let descale = step(None, "Descale the machine");
        assert!(!in_library(&descale) && !in_library(&step(None, "Squat")));
        assert_eq!(wants(&book, &descale, false, now), Wants::Words);
        let help = StepHelp { what: descale.key(), ..StepHelp::default() };
        book.write_help(help.clone());
        assert_eq!(wants(&book, &descale, false, now), Wants::Nothing, "it needs none");

        book.write_help(StepHelp { search: "descale a machine".into(), ..help.clone() });
        assert_eq!(wants(&book, &descale, false, now), Wants::Video);
        book.show(&descale.key(), "a");
        book.keep(KnownVideo { id: "a".into(), ..KnownVideo::default() });
        assert_eq!(wants(&book, &descale, false, now), Wants::Nothing, "there is one");

        // Nothing was found: not asked again at every start, and not for ever.
        let none = StepHelp { what: squat.key(), none_found: Some(now), ..StepHelp::default() };
        book.write_help(none);
        assert_eq!(wants(&book, &squat, true, now), Wants::Nothing);
        assert_eq!(wants(&book, &squat, true, now + ASK_AGAIN), Wants::Video);
    }

    #[test]
    fn what_the_model_answers_is_kept_to_what_was_asked() {
        let long = "x".repeat(500);
        let answer = json!({ "steps": [
            { "step": 3, "lines": [], "search": "call 0161 496 0000" },
            { "step": 1, "lines": ["Brace", " ", long, "a", "b", "c"], "search": "how to  plank" },
            { "step": 9, "lines": ["Never asked"], "search": "x" },
        ]});
        let read = read(&answer, ["plank", "left out", "ring them"].into_iter());
        assert_eq!(read.len(), 2, "the one it left out is asked about again");
        assert_eq!((read[0].what.as_str(), read[0].search.as_str()), ("plank", "plank"));
        assert_eq!(read[0].lines.len(), MAX_LINES);
        assert!(read[0].lines.iter().all(|l| l.chars().count() <= MAX_LINE_CHARS));
        assert_eq!((read[1].what.as_str(), read[1].search.as_str()), ("ring them", ""));
        assert_eq!(search_words("write to ana@example.com"), "");
        assert_eq!(search_words("do 3 rounds of box breathing"), "do 3 rounds of box breathing");
    }

    #[tokio::test]
    async fn nothing_is_looked_up_where_the_vault_is_not_kept_current() {
        let svc = Arc::new(Service::new());
        look_up(&svc, vec![step(None, "Plank")]);
        assert!(!svc.state.how_to.is_looking("plank"));
        svc.state.how_to.switch_on();
        look_up(&svc, vec![step(None, "Plank")]);
        assert!(svc.state.how_to.is_looking("plank"), "before the command has answered");
        svc.state.how_to.on_lock();
        assert!(!svc.state.how_to.is_looking("plank"));
    }

    #[tokio::test]
    async fn what_the_assistant_started_is_looked_up_and_said_to_be_from_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let svc = Arc::new(Service::new());
        svc.set(jatayu_vault::create(dir.path(), Default::default()).unwrap());
        svc.state.how_to.switch_on();
        look_up_recent(&svc);
        assert!(svc.state.how_to.is_looking("anything"), "until it is known what there is");
        while svc.state.how_to.is_looking("anything") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}
