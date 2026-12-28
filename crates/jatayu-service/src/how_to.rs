//! How a step of a session is done: what the exercise library says, and a
//! short video that shows it.
//!
//! Reading asks nobody ([`how_it_is_done`]). A video is looked for on YouTube
//! only when somebody presses for one ([`find_video`]); the one found is kept
//! in the vault's video book, and is there from then on on every device. What
//! YouTube is told is the name of the exercise, or the step's words.
//!
//! See `docs/plans/workouts-warm-ups-units.md`.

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
use crate::websearch::search_videos;

/// How many of what was found are asked about before giving up on one that
/// plays here.
const MAX_ASKED: usize = 4;

/// What is known of how a step is done.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HowTo {
    /// The exercise it is, with its cues and instructions.
    pub exercise: Option<ExerciseInfo>,
    /// The video found for it before.
    pub video: Option<LinkCard>,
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
    let shows = book.shows(&how_key(exercise.unwrap_or_default(), what));
    let video = shows.and_then(|s| book.find(&s.video)).cloned().map(links::kept_card);
    Ok(HowTo { exercise: known, video })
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
    let name = info.as_ref().map_or(what.as_str(), |i| i.name.as_str());
    let query = match exercise {
        Some(_) => videos::how_to_query(name, info.as_ref().is_some_and(|i| i.is_stretch())),
        None => videos::step_query(&what),
    };
    let (found, _) = search_videos(vault, &query, videos::MAX_VIDEOS as u32).await?;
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
        assert!(how_it_is_done(&vault, true, None, "Squat").unwrap().exercise.is_none());
    }
}
