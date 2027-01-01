//! How a step of a session is done: what the exercise library says, or a few
//! lines from the Fast model where it says nothing, and a short video that
//! shows it.
//!
//! Reading asks nobody ([`how_it_is_done`]). The lines are written and a video
//! is found when a session is saved or started ([`ahead`]), or the video when
//! somebody presses for one ([`find_video`]). Both are kept in the vault's video
//! book, and are there from then on on every device. What YouTube is told is
//! the name of the exercise; for any other step what the Fast model put in its
//! place, or the step's own words where somebody pressed.
//!
//! See `docs/plans/step-help.md`.

pub mod ahead;

use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::agent::LinkCard;
use jatayu_core::health::training::{self, ExerciseInfo};
use jatayu_core::sitting::{MAX_WHAT_CHARS, cut};
use jatayu_core::websearch::video_book::how_key;
use jatayu_core::websearch::videos;
use serde::Serialize;

use crate::error::{CommandError, CommandResult, codes};
use crate::links;
use crate::service::blocking;
use crate::websearch::{search_videos, videos_on_youtube};

/// How many of what was found are asked about before giving up on one that
/// plays here.
const MAX_ASKED: usize = 4;

/// What is known of how a step is done.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HowTo {
    /// The exercise it is, with its cues and instructions.
    pub exercise: Option<ExerciseInfo>,
    /// How it is done in a few lines, where the library has nothing.
    pub lines: Vec<String>,
    /// The video found for it before.
    pub video: Option<LinkCard>,
    /// What a video of it is looked for by.
    pub search: String,
    /// Its lines are being written or its video looked for now.
    pub looking: bool,
}

/// How `what` is done. `exercise` is its id where it is an exercise, empty for
/// one with none, and nothing for any other step. `health` is whether this
/// caller may have Health's records, which somebody's own exercises are.
pub fn how_it_is_done(
    vault: &Vault,
    health: bool,
    exercise: Option<&str>,
    what: &str,
) -> jatayu_core::Result<HowTo> {
    let known = match exercise {
        Some(id) if health => vault.exercise_known(id, what)?,
        Some(id) => training::exercise(id),
        None => None,
    };
    let book = vault.video_book()?;
    let key = how_key(exercise.unwrap_or_default(), what);
    let video = book.video_of(&key).cloned().map(links::kept_card);
    // An id that is not the library's is somebody's own exercise, and what was
    // written of it is Health's as it is.
    let theirs = exercise.is_some_and(|id| !id.is_empty() && training::exercise(id).is_none());
    let help = book.help(&key).filter(|_| health || !theirs).cloned().unwrap_or_default();
    let search = match &known {
        Some(known) if !known.own => known.name.clone(),
        _ if help.search.is_empty() => what.trim().to_string(),
        _ => help.search,
    };
    Ok(HowTo { exercise: known, lines: help.lines, video, search, looking: false })
}

/// Who is asked for a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// YouTube, and the person's own web search if it will not answer: somebody
    /// pressed, and is waiting.
    Anybody,
    /// YouTube alone.
    YouTube,
}

/// A video that shows how `what` is done: the one kept for it, or, with none or
/// when `another` is wanted, the best of those YouTube has that nobody has
/// passed over yet.
pub async fn find_video(
    vault: &Arc<Vault>,
    exercise: Option<&str>,
    what: &str,
    another: bool,
) -> CommandResult<LinkCard> {
    find(vault, exercise, what, another, Ask::Anybody).await
}

async fn find(
    vault: &Arc<Vault>,
    exercise: Option<&str>,
    what: &str,
    another: bool,
    ask: Ask,
) -> CommandResult<LinkCard> {
    let what = cut(what, MAX_WHAT_CHARS);
    if what.is_empty() {
        return Err(CommandError::new(codes::INVALID, "say what to look for"));
    }
    let key = how_key(exercise.unwrap_or_default(), &what);
    let book = {
        let vault = vault.clone();
        blocking(move || Ok(vault.video_book()?)).await?
    };
    let kept = book.shows(&key).cloned().unwrap_or_default();
    if !another && let Some(known) = book.find(&kept.video) {
        return Ok(links::kept_card(known.clone()));
    }
    let info = exercise.and_then(training::exercise);
    let written = book.help(&key).map(|h| h.search.as_str()).filter(|s| !s.is_empty());
    let name = info.as_ref().map(|i| i.name.as_str()).or(written).unwrap_or(&what);
    let query = match exercise {
        Some(_) => videos::how_to_query(name, info.as_ref().is_some_and(|i| i.is_stretch())),
        None => videos::step_query(name),
    };
    let found = match ask {
        Ask::Anybody => search_videos(vault, &query, videos::MAX_VIDEOS as u32).await?.0,
        Ask::YouTube => videos_on_youtube(&query).await?,
    };
    let any = !found.is_empty();
    // The one kept may be gone from the book, and is as good as it was.
    let fresh = videos::best_to_show(name, found)
        .into_iter()
        .filter(|v| !(another && v.id == kept.video) && !kept.passed.contains(&v.id));
    // One that plays here before one that opens YouTube.
    let mut elsewhere = None;
    let mut failed = None;
    for video in fresh.take(MAX_ASKED) {
        let id = video.id.clone();
        match links::found_card(vault, video).await {
            Ok(card) if card.video.is_some() => {
                keep(vault, key, id).await?;
                return Ok(card);
            }
            Ok(card) => elsewhere = elsewhere.or(Some((id, card))),
            Err(e) => failed = Some(e),
        }
    }
    if let Some((id, card)) = elsewhere {
        keep(vault, key, id).await?;
        return Ok(card);
    }
    Err(match failed {
        Some(e) if e.code != codes::NOT_FOUND => e,
        _ if any && another => {
            CommandError::new(codes::NOT_FOUND, "YouTube has no other video of this.")
        }
        _ => CommandError::new(codes::NOT_FOUND, "No video of this was found on YouTube."),
    })
}

async fn keep(vault: &Arc<Vault>, what: String, video: String) -> CommandResult<()> {
    let vault = vault.clone();
    blocking(move || Ok(vault.show_how(&what, &video)?)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::health::{RoutineItem, TrainingRoutine};
    use jatayu_core::websearch::video_book::StepHelp;

    #[test]
    fn reading_how_a_thing_is_done_asks_nobody_and_keeps_healths_records_to_health() {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig { password: None, ..Default::default() };
        let vault = jatayu_vault::create(dir.path(), config).unwrap();
        let known = how_it_is_done(&vault, true, Some(""), "Squat").unwrap().exercise.unwrap();
        assert!(!known.cues.is_empty());
        let video = how_it_is_done(&vault, true, Some(&known.id), "Squat").unwrap().video;
        assert!(video.is_none(), "nobody has looked for one");

        let item = RoutineItem {
            exercise: String::new(),
            name: "Zercher shrug hold".into(),
            sets: 1,
            reps: None,
            weight_kg: None,
            seconds: Some(30.0),
            rest_seconds: None,
            step_kg: None,
            warmup_sets: None,
        };
        let routine = TrainingRoutine { id: String::new(), name: "Mine".into(), items: vec![item] };
        let own = vault.save_training_routine(&routine).unwrap().items.remove(0).exercise;
        let ask = |health| how_it_is_done(&vault, health, Some(&own), "").unwrap().exercise;
        assert!(ask(true).is_some());
        assert!(ask(false).is_none(), "somebody’s own exercises are Health’s");

        // A step that is no exercise is looked for by its words alone.
        let step = how_it_is_done(&vault, true, None, " Squat ").unwrap();
        assert!(step.exercise.is_none());
        assert_eq!(step.search, "Squat");

        // What was written of each goes where the thing itself may.
        let help = |what: &str| StepHelp {
            what: what.into(),
            lines: vec!["Hold the bar in the crook of the elbows".into()],
            search: "zercher hold".into(),
            none_found: None,
        };
        vault.write_step_help(vec![help(&own), help("squat")]).unwrap();
        let step = how_it_is_done(&vault, false, None, "Squat").unwrap();
        assert_eq!((step.lines.len(), step.search.as_str()), (1, "zercher hold"));
        assert_eq!(how_it_is_done(&vault, true, Some(&own), "").unwrap().lines.len(), 1);
        let hidden = how_it_is_done(&vault, false, Some(&own), "").unwrap();
        assert!(hidden.lines.is_empty() && hidden.search.is_empty());
    }
}
