//! The models that are downloaded, wherever they run: whether one is there,
//! fetching it, deleting it.
//!
//! [`crate::local::files`] is about this computer's disk. This asks a model server
//! instead when one is in use ([`crate::place`]), and is what Settings and
//! everything that needs to know "is it downloaded" ask, so that none of them has
//! to know which. What a server has not said yet is taken to be there: the request
//! for it says what is wrong, where "not downloaded" would be a guess.

use crate::error::{CommandError, CommandResult, codes};
use crate::local::decide;
use crate::local::files::{self, ModelKind};
use crate::place;
use crate::remote::wire::ModelStatus;
use jatayu_core::imagegen::LocalImageModel;
use jatayu_core::llm::LocalDecisionModel;
use jatayu_core::meeting::LocalModel;
use jatayu_core::speech::LocalVoice;

/// Whether `id` is there, its progress if it is downloading, and its last error if
/// that failed. `None` when it is not in the catalogue.
pub fn status(id: &str) -> Option<files::Status> {
    let Some(server) = place::server_of(id) else { return files::status(id) };
    files::spec(id)?;
    let known = server.model(id);
    Some(files::Status {
        // For a page that lists them: what is not known is not there to delete.
        installed: known.as_ref().is_some_and(|m| m.installed),
        progress: known.as_ref().and_then(|m| m.progress),
        error: known.and_then(|m| m.error),
    })
}

/// Have [`status`] be true of now rather than of a moment ago. Before listing
/// models; an error is a server that does not answer.
pub async fn refresh() -> CommandResult<()> {
    match place::server() {
        Some(server) => server.refresh().await.map(drop),
        None => Ok(()),
    }
}

/// Whether the model `id` can be run where it would run.
pub fn runs(id: &str) -> bool {
    match place::server_of(id) {
        Some(server) => server.model(id).is_none_or(|m| m.runs),
        None => files::runs_here(id),
    }
}

/// Whether the file of catalogue entry `id` is where the model runs.
fn there(id: &str, here: impl FnOnce() -> bool) -> bool {
    match place::server_of(id) {
        Some(server) => server.model(id).is_none_or(|m| m.installed),
        None => here(),
    }
}

/// Whether the recogniser `model` can hear `language`, or anything at all when none
/// is named: TinyASR is downloaded by the group of languages.
pub fn recogniser_installed(model: LocalModel, language: Option<&str>) -> bool {
    if model == LocalModel::TinyAsr && place::server().is_some() {
        return match language.map(files::pack_for) {
            Some(pack) => pack.is_some_and(|pack| there(pack.id(), || false)),
            None => files::PACKS.iter().any(|pack| there(pack.id(), || false)),
        };
    }
    there(model.id(), || files::installed_for(model, language))
}

pub fn voice_installed(voice: LocalVoice) -> bool {
    there(voice.id(), || files::voice_installed(voice))
}

pub fn decision_installed(model: LocalDecisionModel) -> bool {
    there(model.id(), || files::decision_installed(model))
}

/// Whether `model` can paint: its weights are there, and the engine that runs them.
pub fn painter_installed(model: LocalImageModel) -> bool {
    there(model.id(), || {
        files::image_paths(model).is_some() && crate::images::local::engine_present()
    })
}

/// Start `id` downloading. Nothing to do when it is there or on its way.
pub async fn start(id: &str) -> CommandResult<()> {
    if let Some(server) = place::server_of(id) {
        return server.download(id).await;
    }
    if !files::runs_here(id) {
        return Err(CommandError::new(
            codes::UNSUPPORTED,
            format!("this copy of Jatayu cannot run {id}"),
        ));
    }
    files::start_download(id).map_err(|e| CommandError::new(codes::INVALID, e))?;
    if let Some(model) = LocalDecisionModel::from_id(id) {
        // A copy that failed to load is not held against the new one.
        crate::blocking(move || {
            decide::unload(model);
            Ok(())
        })
        .await?;
    }
    Ok(())
}

/// Stop `id`'s download. Nothing to stop is not a failure.
pub async fn cancel(id: &str) -> CommandResult<()> {
    match place::server_of(id) {
        Some(server) => server.cancel(id).await,
        None => {
            files::cancel_download(id);
            Ok(())
        }
    }
}

/// Delete `id`, let go of first: one still loaded has its files open, which on
/// Windows keeps them from being deleted. A decision model that is answering is
/// refused, and can be deleted a moment later.
pub async fn delete(id: &str) -> CommandResult<()> {
    if let Some(server) = place::server_of(id) {
        return server.delete(id).await;
    }
    let id = id.to_string();
    crate::blocking(move || {
        if let Some(model) = LocalDecisionModel::from_id(&id) {
            if !decide::unload(model) {
                return Err(CommandError::new(
                    codes::BUSY,
                    format!("{} is in use right now; try again in a moment", model.name()),
                ));
            }
        } else {
            #[cfg(feature = "speech")]
            crate::speech::local::release(&id);
        }
        files::delete(&id).map_err(|e| CommandError::new(codes::INVALID, e))
    })
    .await
}

/// Let go of every large model in this process's memory, and answer whether that was
/// all there were: one that somebody holds stays. Blocking.
pub(crate) fn let_go_of_large() -> bool {
    #[allow(unused_mut)]
    let mut all = true;
    #[cfg(feature = "decisions")]
    for model in LocalDecisionModel::ALL {
        all &= decide::run::unload(model);
    }
    #[cfg(feature = "speech")]
    {
        for model in LocalModel::ALL {
            all &= crate::speech::local::unload(model.id());
        }
        for voice in LocalVoice::ALL {
            all &= crate::speech::local::unload(voice.id());
        }
    }
    all
}

/// Every model as it is in this process, for a model server to tell a Jatayu
/// that uses it.
pub fn here() -> Vec<ModelStatus> {
    files::catalogue()
        .map(|spec| {
            let status = files::status(spec.id);
            let mut model = ModelStatus {
                id: spec.id.to_string(),
                runs: files::runs_here(spec.id) && place::can_run(spec.kind),
                installed: status.as_ref().is_some_and(|s| s.installed),
                progress: status.as_ref().and_then(|s| s.progress),
                error: status.and_then(|s| s.error),
                loaded: loaded_here(spec.id, spec.kind),
                ..ModelStatus::default()
            };
            if let Some(decider) = LocalDecisionModel::from_id(spec.id) {
                model.busy = model.loaded && !decide::idle(decider);
                model.ms_per_message = decide::ms_per_message(decider);
                if model.installed && model.runs {
                    model.failed = decide::not_ready(decider);
                }
            }
            model
        })
        .collect()
}

fn loaded_here(id: &str, kind: ModelKind) -> bool {
    match kind {
        ModelKind::Decision => LocalDecisionModel::from_id(id).is_some_and(decide::resident),
        #[cfg(feature = "speech")]
        ModelKind::Speech => {
            files::recogniser_of(id).is_some_and(crate::speech::local::recogniser_loaded)
        }
        #[cfg(feature = "speech")]
        ModelKind::Voice => {
            LocalVoice::from_id(id).is_some_and(crate::speech::synth::local::loaded)
        }
        // A picture's weights are read for each picture.
        _ => false,
    }
}
