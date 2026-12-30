//! The local speech models: what can be downloaded, downloading it, and a
//! quick benchmark -- the speech card's half of Settings → Models, now that
//! how speech becomes text is the platform's choice rather than meeting
//! notes' (see `jatayu_core::speech`). See `local::files` and, for the
//! model-dependent commands, `speech::local` (feature `speech`).
//!
//! Still under the `Meetings` scope they were born in, so a client allowed
//! to set meeting notes up keeps the downloads it always had. Nothing here
//! touches a key or a setting, only files beside the vault.
//!
//! `speech_models` works, and answers truthfully, in a build without the
//! `speech` feature -- see `local::files`' own doc on why it is not
//! feature-gated. Only [`benchmark_speech_model`], which has to actually run
//! a recogniser, is feature-gated; the other writes here move files around
//! and need nothing sherpa-onnx provides.
//!
//! # Live refresh
//!
//! A model's directory lives beside vaults, not inside one, so none of
//! `events::Kind`'s existing variants is really "a model changed" --
//! [`crate::events::Kind::Settings`] is the closest fit, and what the
//! interface actually reloads off it (whether meeting notes are usable,
//! indirectly) is settings-shaped. The moment-to-moment progress bar
//! does not lean on this at all: the interface polls `speech_models` once a
//! second while a download is running, the same way `poll_auto_lock` is
//! polled rather than pushed. The `Settings` change exists so a *second*
//! window notices a download finished, or was deleted, without polling
//! forever.

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::local::files::{self as models, ModelKind};
use crate::service::Service;
use jatayu_core::meeting::LocalModel;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// `(name, TypeScript type, required)` args this domain reuses. See
/// `ui/src/lib/types.ts`'s `LocalModelInfo`, `ModelBenchmark`.
pub(crate) const MODEL_REF_SIG: &[(&str, &str, bool)] = &[("id", "string", true)];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub done: u64,
    pub total: u64,
}

/// One downloadable model on this computer, for the card that lists it --
/// the speech card's recognisers here, the decision card's models in
/// `domains::models`. Mirrors `LocalModelInfo` in `ui/src/lib/types.ts`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub languages: String,
    pub bytes: u64,
    pub installed: bool,
    /// The codes one of TinyASR's packs hears; absent on every other model,
    /// which is what tells a pack from a recogniser.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language_codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<DownloadProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A model on this computer's disk, as a settings row draws it.
pub fn info(spec: &models::ModelSpec) -> LocalModelInfo {
    let status = models::status(spec.id);
    LocalModelInfo {
        id: spec.id.to_string(),
        name: spec.name.to_string(),
        description: spec.description.to_string(),
        languages: spec.languages.to_string(),
        bytes: spec.bytes(),
        installed: status.as_ref().is_some_and(|s| s.installed),
        language_codes: models::pack(spec.id)
            .map(|pack| pack.languages.iter().map(|code| code.to_string()).collect()),
        progress: status
            .as_ref()
            .and_then(|s| s.progress)
            .map(|(done, total)| DownloadProgress { done, total }),
        error: status.and_then(|s| s.error),
    }
}

/// Mirrors `ModelBenchmark` in `ui/src/lib/types.ts`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelBenchmark {
    pub realtime_factor: f64,
    /// The graphics cards it ran on, by name; absent on the processor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRef {
    pub id: String,
}

/// `id`, when it is one of the speech models -- the catalogue holds
/// decision models too, which this pane has no business downloading.
fn speech_id(id: &str) -> CommandResult<&str> {
    match models::spec(id) {
        Some(spec) if spec.kind == ModelKind::Speech => Ok(id),
        _ => Err(CommandError::new(codes::INVALID, format!("{id} is not a speech model"))),
    }
}

fn parse_local_model(id: &str) -> CommandResult<LocalModel> {
    LocalModel::from_id(id)
        .ok_or_else(|| CommandError::new(codes::INVALID, format!("{id} is not a local recognizer")))
}

async fn speech_models(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: super::Nothing,
) -> CommandResult<Vec<LocalModelInfo>> {
    Ok(models::catalogue_of(ModelKind::Speech)
        .filter(|s| models::runs_here(s.id))
        .map(info)
        .collect())
}

async fn download_speech_model(_svc: Arc<Service>, ctx: Ctx, args: ModelRef) -> CommandResult<()> {
    crate::error::require_models_admin(&ctx)?;
    let id = speech_id(&args.id)?;
    if !models::runs_here(id) {
        return Err(CommandError::new(
            codes::UNSUPPORTED,
            format!("this copy of Jatayu cannot run {id}"),
        ));
    }
    models::start_download(id).map_err(|e| CommandError::new(codes::INVALID, e))
}

async fn cancel_speech_model_download(
    _svc: Arc<Service>,
    ctx: Ctx,
    args: ModelRef,
) -> CommandResult<()> {
    crate::error::require_models_admin(&ctx)?;
    // Nothing to stop is not a failure -- and a decision model's download is
    // not this pane's to stop.
    if speech_id(&args.id).is_ok() {
        models::cancel_download(&args.id);
    }
    Ok(())
}

async fn delete_speech_model(_svc: Arc<Service>, ctx: Ctx, args: ModelRef) -> CommandResult<()> {
    crate::error::require_models_admin(&ctx)?;
    let id = speech_id(&args.id)?;
    // On a server whose engines run in workers, a worker has the model's files
    // mapped: have it let go first, or the deletion fails on a busy file.
    // Nothing happens anywhere else, and no worker is started to be asked.
    #[cfg(feature = "speech")]
    {
        let what = id.to_string();
        crate::service::blocking(move || {
            crate::speech::local::release_in_workers(&what);
            Ok(())
        })
        .await?;
    }
    models::delete(id).map_err(|e| CommandError::new(codes::INVALID, e))
}

#[cfg(feature = "speech")]
async fn benchmark_speech_model(
    _svc: Arc<Service>,
    ctx: Ctx,
    args: ModelRef,
) -> CommandResult<ModelBenchmark> {
    crate::error::require_models_admin(&ctx)?;
    use crate::speech::local as speech;
    use jatayu_core::meeting::SAMPLE_RATE;

    let model = parse_local_model(&args.id)?;
    // What is timed below is noise, which TinyASR's own voice detector takes
    // for nothing to hear: the figure would say nothing of speech.
    if model == LocalModel::TinyAsr {
        return Err(CommandError::new(
            codes::UNSUPPORTED,
            "TinyASR is small enough to need no speed check",
        ));
    }
    let recogniser = speech::recogniser_async(model).await?;

    // Ten seconds of deterministic pseudo-noise. A recogniser's own forward
    // pass costs the same whether the audio is speech or not -- it is a
    // fixed amount of arithmetic over a fixed number of frames -- so this
    // measures real inference throughput without needing a bundled sample
    // clip, and the same seed gives the same number run to run. Qwen's time
    // goes mostly on writing what it heard, so `transcribe_timed` has it
    // write as much as ten seconds of talking would need.
    const SECONDS: u64 = 10;
    let n = (SECONDS * u64::from(SAMPLE_RATE)) as usize;
    let samples: Vec<i16> =
        (0..n).map(|i| ((i.wrapping_mul(2_654_435_761) % 2000) as i16) - 1000).collect();

    let (elapsed, gpu) = crate::service::blocking(move || {
        let started = std::time::Instant::now();
        recogniser.transcribe_timed(&samples)?;
        Ok((started.elapsed(), recogniser.gpu()))
    })
    .await?;

    let realtime_factor =
        if elapsed.as_secs_f64() > 0.0 { SECONDS as f64 / elapsed.as_secs_f64() } else { 0.0 };
    Ok(ModelBenchmark { realtime_factor, gpu })
}

#[cfg(not(feature = "speech"))]
async fn benchmark_speech_model(
    _svc: Arc<Service>,
    ctx: Ctx,
    args: ModelRef,
) -> CommandResult<ModelBenchmark> {
    crate::error::require_models_admin(&ctx)?;
    // Still validates `id`, so a caller gets `invalid` for a bad id and
    // `unsupported` only for the one reason this build genuinely cannot
    // answer -- the same distinction `download_speech_model` and friends
    // draw for a build without local speech, just here for the one command
    // that cannot even pretend to answer.
    parse_local_model(&args.id)?;
    Err(CommandError::new(codes::UNSUPPORTED, "this copy of Jatayu was built without local speech"))
}

/// The owner's recorded voice, for a desktop that is a client of this vault:
/// its isolation filter takes other voices out against it, and Settings shows
/// whether one is recorded. It is biometric, so it goes only to a desk of the
/// owner's own -- this process's windows and a paired desktop
/// ([`Ctx::is_present`]) -- never to a token, a phone or the web.
async fn owner_voice(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: super::Nothing,
) -> CommandResult<Option<crate::speech::owner::OwnerVoice>> {
    if !ctx.is_present() {
        return Err(CommandError::new(
            codes::FORBIDDEN,
            "the owner’s recorded voice only goes to a desk of their own",
        ));
    }
    #[cfg(feature = "speech")]
    {
        svc.owner_voice().await
    }
    #[cfg(not(feature = "speech"))]
    {
        let _ = svc;
        Ok(None)
    }
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "speech_models", scope: Meetings, effect: Read,
        args: super::Nothing, returns: "LocalModelInfo[]", signature: &[],
        run: speech_models,
    },
    command! {
        name: "download_speech_model", scope: Meetings, effect: Write,
        change: Settings / Updated,
        args: ModelRef, returns: "void", signature: MODEL_REF_SIG,
        run: download_speech_model,
    },
    command! {
        name: "cancel_speech_model_download", scope: Meetings, effect: Write,
        change: Settings / Updated,
        args: ModelRef, returns: "void", signature: MODEL_REF_SIG,
        run: cancel_speech_model_download,
    },
    command! {
        name: "delete_speech_model", scope: Meetings, effect: Destructive,
        change: Settings / Deleted,
        unrecorded: "a downloaded file that can be downloaded again",
        args: ModelRef, returns: "void", signature: MODEL_REF_SIG,
        run: delete_speech_model,
    },
    command! {
        name: "owner_voice", scope: Meetings, effect: Read,
        args: super::Nothing, returns: "OwnerVoice | null", signature: &[],
        run: owner_voice,
    },
    command! {
        name: "benchmark_speech_model", scope: Meetings, effect: Read,
        args: ModelRef, returns: "ModelBenchmark", signature: MODEL_REF_SIG,
        run: benchmark_speech_model,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_copy_with_llama_cpp_offers_the_recognisers_on_it() {
        assert!(models::runs_here(models::SPEECH_KIT_ID));
        assert!(models::runs_here("parakeetV3") && models::runs_here("whisperTurbo"));
        for model in LocalModel::ALL.into_iter().filter(LocalModel::on_llama) {
            assert_eq!(models::runs_here(model.id()), cfg!(feature = "decisions"));
        }
    }

    /// The interface hides the llama.cpp recognisers in a copy without
    /// llama.cpp by a flag of its own; it must flag the same ones.
    #[test]
    fn the_interface_flags_the_same_recognisers_as_on_llama_cpp() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/lib/meetings/meetings-format.ts");
        let text = std::fs::read_to_string(&path).expect("meetings-format.ts is in the tree");
        let start = text.find("export const LOCAL_RECOGNISERS").expect("LOCAL_RECOGNISERS");
        let list = &text[start..start + text[start..].find("\n]").expect("the list ends")];
        for model in LocalModel::ALL {
            let id = model.id();
            let at = list.find(&format!("id: '{id}'")).unwrap_or_else(|| panic!("{id} unlisted"));
            let entry = &list[at..list[at..].find('}').map_or(list.len(), |end| at + end)];
            assert_eq!(entry.contains("llama: true"), model.on_llama(), "{id}");
        }
    }

    /// The interface spells the providers' addresses itself, in one table; a
    /// key is filed under an address, so it must spell them as this does.
    #[test]
    fn the_interface_spells_the_providers_addresses_as_the_service_does() {
        use jatayu_core::llm::{DecisionApi, Provider};
        use jatayu_core::speech::GOOGLE_ENDPOINT;
        // The quoted address of `const {name} = '...'`, wherever the formatter
        // put the line break.
        fn listed<'a>(text: &'a str, name: &str) -> &'a str {
            let at = text.find(&format!("const {name} =")).unwrap_or_else(|| panic!("no {name}"));
            text[at..].split('\'').nth(1).unwrap_or_else(|| panic!("{name} has no address"))
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/lib/models/vendors.ts");
        let text = std::fs::read_to_string(&path).expect("vendors.ts is in the tree");
        assert_eq!(listed(&text, "OPENAI_BASE_URL"), Provider::OpenAi.default_base_url());
        assert_eq!(Some(listed(&text, "OPENAI_DECISIONS_URL")), DecisionApi::OpenAi.default_url());
        assert_eq!(listed(&text, "GOOGLE_API_URL"), GOOGLE_ENDPOINT);
        assert_eq!(
            Some(listed(&text, "TYPESAFE_DECISIONS_URL")),
            DecisionApi::TypeSafe.default_url()
        );
    }
}
