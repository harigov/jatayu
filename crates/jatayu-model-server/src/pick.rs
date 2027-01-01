//! Which model answers.
//!
//! A program is set up with the name of somebody else's model -- `whisper-1`,
//! `tts-1` -- and often cannot be told another. So a name that is not one of ours,
//! or is one that is not downloaded, gets the default of its kind without a word:
//! the one the person chose, or the first there is. Which it was is in the
//! [`wire::MODEL`](jatayu_models::remote::wire::MODEL) header. A Jatayu is
//! [exact](jatayu_models::remote::wire::EXACT): it is told, and never given another.

use crate::refuse::{Answer, Refused};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use jatayu_core::imagegen::LocalImageModel;
use jatayu_core::llm::LocalDecisionModel;
use jatayu_core::meeting::LocalModel;
use jatayu_core::speech::LocalVoice;
use jatayu_models::error::codes;
use jatayu_models::local::files::{self, ModelKind};
use jatayu_models::remote::wire;
use serde::{Deserialize, Serialize};

/// The model of each kind that stands in for one that is not here. One that is not
/// said, or is not downloaded, is the first that is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Defaults {
    pub recogniser: Option<LocalModel>,
    pub voice: Option<LocalVoice>,
    /// Which of that voice's speakers.
    pub speaker: Option<u32>,
    pub decider: Option<LocalDecisionModel>,
    pub painter: Option<LocalImageModel>,
}

/// One kind of model, as it is picked.
pub(crate) trait Kind: Copy + PartialEq + 'static {
    const KIND: ModelKind;
    /// What one is called, in a sentence.
    const WHAT: &'static str;
    const ALL: &'static [Self];
    fn id(self) -> &'static str;
    fn name(self) -> &'static str;
    fn default_of(defaults: &Defaults) -> Option<Self>;
    /// Whether it is downloaded, and can hear `language` where that is a question.
    fn installed(self, language: Option<&str>) -> bool;
    /// By its id or its name, in any case.
    fn named(asked: &str) -> Option<Self> {
        let asked = asked.trim();
        let same =
            |m: &Self| m.id().eq_ignore_ascii_case(asked) || m.name().eq_ignore_ascii_case(asked);
        Self::ALL.iter().copied().find(same)
    }
}

impl Kind for LocalModel {
    const KIND: ModelKind = ModelKind::Speech;
    const WHAT: &'static str = "speech recogniser";
    const ALL: &'static [Self] = &LocalModel::ALL;
    fn id(self) -> &'static str {
        LocalModel::id(self)
    }
    fn name(self) -> &'static str {
        self.as_str()
    }
    fn default_of(defaults: &Defaults) -> Option<Self> {
        defaults.recogniser
    }
    fn installed(self, language: Option<&str>) -> bool {
        files::installed_for(self, language)
    }
    fn named(asked: &str) -> Option<Self> {
        let asked = asked.trim();
        let same =
            |m: &Self| m.id().eq_ignore_ascii_case(asked) || m.as_str().eq_ignore_ascii_case(asked);
        // TinyASR's packs have ids of their own.
        Self::ALL.iter().copied().find(same).or_else(|| files::recogniser_of(asked))
    }
}

impl Kind for LocalVoice {
    const KIND: ModelKind = ModelKind::Voice;
    const WHAT: &'static str = "voice";
    const ALL: &'static [Self] = &LocalVoice::ALL;
    fn id(self) -> &'static str {
        LocalVoice::id(self)
    }
    fn name(self) -> &'static str {
        LocalVoice::name(self)
    }
    fn default_of(defaults: &Defaults) -> Option<Self> {
        defaults.voice
    }
    fn installed(self, _: Option<&str>) -> bool {
        files::voice_installed(self)
    }
}

impl Kind for LocalDecisionModel {
    const KIND: ModelKind = ModelKind::Decision;
    const WHAT: &'static str = "decision model";
    const ALL: &'static [Self] = &LocalDecisionModel::ALL;
    fn id(self) -> &'static str {
        LocalDecisionModel::id(self)
    }
    fn name(self) -> &'static str {
        LocalDecisionModel::name(self)
    }
    fn default_of(defaults: &Defaults) -> Option<Self> {
        defaults.decider
    }
    fn installed(self, _: Option<&str>) -> bool {
        files::decision_installed(self)
    }
}

impl Kind for LocalImageModel {
    const KIND: ModelKind = ModelKind::Image;
    const WHAT: &'static str = "picture model";
    const ALL: &'static [Self] = &LocalImageModel::ALL;
    fn id(self) -> &'static str {
        LocalImageModel::id(self)
    }
    fn name(self) -> &'static str {
        LocalImageModel::name(self)
    }
    fn default_of(defaults: &Defaults) -> Option<Self> {
        defaults.painter
    }
    fn installed(self, _: Option<&str>) -> bool {
        jatayu_models::downloads::painter_installed(self)
    }
}

/// Whether the one who asks wants the model it names and no other.
pub(crate) fn is_exact(headers: &HeaderMap) -> bool {
    headers.get(wire::EXACT).is_some_and(|v| v == "1")
}

/// The model that answers `asked`. See this module's doc.
pub(crate) fn pick<M: Kind>(
    asked: Option<&str>,
    exact: bool,
    language: Option<&str>,
    defaults: &Defaults,
) -> Answer<M> {
    let picked = choose(asked, exact, M::default_of(defaults), |m: M| m.installed(language))?;
    // Downloaded by another program, and this one not built for it.
    let spec = files::catalogue_of(M::KIND).find(|s| s.id == picked.id());
    if spec.is_some_and(|s| !files::runs_here(s.id)) {
        return Err(Refused::new(
            StatusCode::NOT_IMPLEMENTED,
            codes::UNSUPPORTED,
            format!("This model server was not built to run {}.", picked.name()),
        ));
    }
    Ok(picked)
}

fn choose<M: Kind>(
    asked: Option<&str>,
    exact: bool,
    default: Option<M>,
    here: impl Fn(M) -> bool,
) -> Answer<M> {
    let named = asked.and_then(M::named);
    if exact {
        let Some(model) = named else {
            return Err(Refused::no_model("The model server has no model of that name."));
        };
        if !here(model) {
            return Err(Refused::no_model(format!(
                "{} is not downloaded on the model server. Download it in Settings → Models.",
                model.name()
            )));
        }
        return Ok(model);
    }
    let first = M::ALL.iter().copied();
    named.into_iter().chain(default).chain(first).find(|m| here(*m)).ok_or_else(none_here::<M>)
}

/// Nothing of a kind is downloaded: how far along the first is, if one is coming.
fn none_here<M: Kind>() -> Refused {
    let coming = files::catalogue_of(M::KIND)
        .find_map(|spec| files::progress(spec.id).map(|(done, total)| (spec.name, done, total)));
    match coming {
        Some((name, done, total)) => Refused::later(
            StatusCode::SERVICE_UNAVAILABLE,
            codes::BUSY,
            format!("{name} is still being downloaded: {}%.", 100 * done / total.max(1)),
            10,
        ),
        None => Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            codes::NOT_FOUND,
            format!("No {} is downloaded here yet.", M::WHAT),
        ),
    }
}

/// `model`, in the header that says which it was.
pub(crate) fn answered_by<M: Kind>(model: M) -> [(&'static str, HeaderValue); 1] {
    [(wire::MODEL, HeaderValue::from_static(model.id()))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use LocalVoice::{ChatterboxTurbo, Kokoro, Phonon};

    fn voice(
        asked: Option<&str>,
        exact: bool,
        default: Option<LocalVoice>,
        here: &[LocalVoice],
    ) -> Result<LocalVoice, StatusCode> {
        choose(asked, exact, default, |v| here.contains(&v))
            .map_err(|refused| axum::response::IntoResponse::into_response(refused).status())
    }

    #[test]
    fn a_model_that_is_here_answers_to_its_name() {
        let here = [Phonon, Kokoro];
        assert_eq!(voice(Some("kokoro"), false, Some(Phonon), &here), Ok(Kokoro));
        assert_eq!(voice(Some(" Kokoro "), false, Some(Phonon), &here), Ok(Kokoro));
        assert_eq!(voice(Some("kokoro"), true, Some(Phonon), &here), Ok(Kokoro));
    }

    #[test]
    fn a_name_that_is_not_here_gets_the_default_without_an_error() {
        let here = [Phonon, Kokoro];
        for asked in [Some("tts-1"), Some(""), None, Some("chatterboxTurbo")] {
            assert_eq!(voice(asked, false, Some(Kokoro), &here), Ok(Kokoro), "{asked:?}");
        }
        // Nobody chose one, or what they chose is gone: the first there is.
        assert_eq!(voice(Some("tts-1"), false, None, &here), Ok(Phonon));
        assert_eq!(voice(Some("tts-1"), false, Some(ChatterboxTurbo), &[Kokoro]), Ok(Kokoro));
    }

    #[test]
    fn a_jatayu_is_told_and_never_given_another() {
        let here = [Phonon];
        assert_eq!(voice(Some("kokoro"), true, Some(Phonon), &here), Err(StatusCode::NOT_FOUND));
        assert_eq!(voice(Some("tts-1"), true, Some(Phonon), &here), Err(StatusCode::NOT_FOUND));
        assert_eq!(voice(None, true, Some(Phonon), &here), Err(StatusCode::NOT_FOUND));
    }

    #[test]
    fn there_is_an_error_when_nothing_of_the_kind_is_here() {
        assert_eq!(voice(Some("tts-1"), false, None, &[]), Err(StatusCode::SERVICE_UNAVAILABLE));
    }

    /// Adding a model is one row in the catalogue. This is what fails when the API
    /// could not name it, or when a Jatayu could not ask for it.
    #[test]
    fn every_model_of_the_catalogue_can_be_asked_for_by_its_id() {
        fn named<M: Kind>(id: &str) -> bool {
            M::named(id).is_some()
        }
        let parts = |id| files::is_small_part(id) || id == files::SD_CLI_ID;
        let ours = |s: &&files::ModelSpec| !parts(s.id) && s.kind != ModelKind::Screen;
        for spec in files::catalogue().filter(ours) {
            let found = match spec.kind {
                ModelKind::Speech => named::<LocalModel>(spec.id),
                ModelKind::Voice => named::<LocalVoice>(spec.id),
                ModelKind::Decision => named::<LocalDecisionModel>(spec.id),
                ModelKind::Image => named::<LocalImageModel>(spec.id),
                ModelKind::Screen => unreachable!("what reads the screen is not served"),
            };
            assert!(found, "{} cannot be asked for", spec.id);
        }
    }
}
