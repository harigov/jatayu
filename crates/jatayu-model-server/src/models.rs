//! Which models there are. `/v1/models` is OpenAI's, and lists what is downloaded;
//! `/v1/jatayu` is for a Jatayu that runs its models here, which also downloads and
//! deletes them from its own Settings.

use crate::Shared;
use crate::pick::{Defaults, Kind};
use crate::refuse::{Answer, Refused};
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use jatayu_core::imagegen::LocalImageModel;
use jatayu_core::llm::LocalDecisionModel;
use jatayu_core::meeting::LocalModel;
use jatayu_core::speech::LocalVoice;
use jatayu_models::error::codes;
use jatayu_models::local::files;
use jatayu_models::remote::wire::{Load, Loaded, Status};
use jatayu_models::{blocking, downloads};
use serde_json::{Value, json};
use std::sync::Arc;

/// What is downloaded and can be run, each kind's default first.
fn listed(defaults: &Defaults) -> Vec<Value> {
    fn of<M: Kind>(what: &str, defaults: &Defaults) -> Vec<Value> {
        let here = |m: &M| m.installed(None) && downloads::runs(m.id());
        let first = M::default_of(defaults).filter(here);
        let rest = M::ALL.iter().copied().filter(here).filter(|m| Some(*m) != first);
        let list = first.into_iter().chain(rest).enumerate();
        list.map(|(i, m)| {
            json!({
                "id": m.id(),
                "object": "model",
                "created": 0,
                "owned_by": "jatayu",
                "name": m.name(),
                "kind": what,
                "default": i == 0,
            })
        })
        .collect()
    }
    [
        of::<LocalModel>("transcription", defaults),
        of::<LocalVoice>("speech", defaults),
        of::<LocalDecisionModel>("decision", defaults),
        of::<LocalImageModel>("image", defaults),
    ]
    .concat()
}

pub(crate) async fn list(State(shared): State<Arc<Shared>>) -> Answer<Json<Value>> {
    let defaults = shared.defaults().await;
    let data = blocking(move || Ok(listed(&defaults))).await?;
    let id = |model: Option<&Value>| model.map(|m| m["id"].clone());
    let (first, last) = (id(data.first()), id(data.last()));
    Ok(Json(json!({
        "object": "list", "data": data, "first_id": first, "last_id": last, "has_more": false,
    })))
}

pub(crate) async fn one(
    State(shared): State<Arc<Shared>>,
    Path(id): Path<String>,
) -> Answer<Json<Value>> {
    let defaults = shared.defaults().await;
    let data = blocking(move || Ok(listed(&defaults))).await?;
    data.into_iter()
        .find(|m| m["id"].as_str().is_some_and(|known| known.eq_ignore_ascii_case(&id)))
        .map(Json)
        .ok_or_else(|| {
            Refused::no_model(
                "No model of that name is here. Ask for it anyway, and the default of its kind \
                 answers.",
            )
        })
}

pub(crate) async fn status() -> Answer<Json<Status>> {
    let models = blocking(|| Ok(downloads::here())).await?;
    Ok(Json(Status { version: env!("CARGO_PKG_VERSION").into(), models }))
}

fn known(id: &str) -> Answer<&'static files::ModelSpec> {
    files::spec(id).ok_or_else(|| Refused::no_model("The model server has no model of that name."))
}

/// Have a model in memory before it is asked. A picture model is not kept there.
pub(crate) async fn load(
    Path(id): Path<String>,
    load: Result<Json<Load>, JsonRejection>,
) -> Answer<Json<Loaded>> {
    // With nothing sent, as with nothing in it.
    let speaker = load.map(|Json(load)| load.speaker).unwrap_or_default();
    if let Some(model) = LocalDecisionModel::from_id(&id) {
        return Ok(Json(Loaded { gpu: jatayu_models::local::decide::load(model).await? }));
    }
    #[cfg(feature = "speech")]
    {
        use jatayu_models::speech::{local, synth};
        if let Some(model) = files::recogniser_of(&id) {
            return Ok(Json(Loaded { gpu: local::recogniser_async(model).await?.gpu() }));
        }
        if let Some(voice) = LocalVoice::from_id(&id) {
            synth::local::build(voice, speaker, 1.0).await?;
            return Ok(Json(Loaded::default()));
        }
    }
    let _ = speaker;
    known(&id)?;
    Ok(Json(Loaded::default()))
}

/// Only where models are for a Jatayu elsewhere to look after. In the app, they are
/// looked after in its own Settings, and no other program has any business with them.
fn may_change(shared: &Shared) -> Answer<()> {
    if shared.looked_after_here {
        return Err(Refused::new(
            StatusCode::FORBIDDEN,
            codes::FORBIDDEN,
            "These models are downloaded and deleted in Jatayu, in Settings → Models.",
        ));
    }
    Ok(())
}

pub(crate) async fn download(
    State(shared): State<Arc<Shared>>,
    Path(id): Path<String>,
) -> Answer<Json<Value>> {
    may_change(&shared)?;
    downloads::start(known(&id)?.id).await?;
    Ok(Json(json!({ "id": id })))
}

pub(crate) async fn cancel(
    State(shared): State<Arc<Shared>>,
    Path(id): Path<String>,
) -> Answer<Json<Value>> {
    may_change(&shared)?;
    downloads::cancel(known(&id)?.id).await?;
    Ok(Json(json!({ "id": id })))
}

pub(crate) async fn delete(
    State(shared): State<Arc<Shared>>,
    Path(id): Path<String>,
) -> Answer<Json<Value>> {
    may_change(&shared)?;
    downloads::delete(known(&id)?.id).await?;
    Ok(Json(json!({ "id": id, "deleted": true })))
}
