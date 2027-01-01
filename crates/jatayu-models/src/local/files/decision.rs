//! Sorting mail: the [`LocalDecisionModel`]s. Their entries, and where their
//! files are.

use super::download::is_installed;
use super::{ModelFile, ModelKind, ModelSpec, Source, spec};
use jatayu_core::llm::LocalDecisionModel;
use std::path::PathBuf;

/// What a decision model's one file is called inside its directory.
pub(super) const DECISION_MODEL_FILE: &str = "model.gguf";

pub(super) const D3_LITE: ModelSpec = ModelSpec {
    id: "d3Lite",
    kind: ModelKind::Decision,
    name: "d3-lite",
    description: "The smallest and quickest, and the least sure: in testing it put about one plain message in ten in the wrong category.",
    languages: "English, best",
    sources: D3_LITE_SOURCES,
};

/// The decision models are one GGUF each of vLLM Semantic Router's Decision
/// 3.0 models (Apache-2.0). The revision in each URL is that repository's
/// commit on the day it was pinned; the SHA-256 is Hugging Face's own LFS
/// object id for the file, checked against a download of it. d3-lite and
/// d3-mini are llama.cpp's own conversions (`ggml-org/vllm-d3-*-GGUF`):
/// d3-lite 8-bit, as llama.cpp publishes nothing smaller for it, d3-mini
/// 4-bit, its smallest, at little cost to its answers.
const D3_LITE_SOURCES: &[Source] = &[Source::File {
    url: "https://huggingface.co/ggml-org/vllm-d3-lite-GGUF/resolve/0d544132bc35075d6346013f56454ea6dc19e640/vllm-d3-lite-Q8_0.gguf",
    file: ModelFile {
        dest: DECISION_MODEL_FILE,
        sha256: "14e1d3ad398bdc245b5afe42e4e2a90e12b17fac699d3ab28c3b7632aaacc827",
        bytes: 1_082_017_408,
    },
}];

pub(super) const D3_NANO: ModelSpec = ModelSpec {
    id: "d3Nano",
    kind: ModelKind::Decision,
    name: "d3-nano",
    description: "Recommended. As good as d3-mini in testing, in about two thirds of the time and under half the memory.",
    languages: "English, best",
    sources: D3_NANO_SOURCES,
};

/// d3-nano at 4 bits (Q4_K_M), 1.6 GB, where llama.cpp publishes only its
/// 8-bit 2.6 GB copy: about 0.7 GB less of a graphics card, which the
/// desktop shares. The file is `prithivMLmods/d3-nano-GGUF`'s, Apache-2.0
/// as the model is, and all but the same as llama.cpp's own quantization of
/// the official weights: quantizing ggml-org's BF16 conversion
/// (`ggml-org/vllm-d3-nano-GGUF` at `f2256dfa`) with the `llama-quantize` of
/// the llama.cpp this build links (`d8123504`) gave a file matching 319 of
/// its 321 tensors byte for byte, and the other two (`blk.{1,6}.ssm_a`,
/// sixteen floats each) within 1e-7. On 82 clear-cut test messages it got
/// 76 right to the 8-bit copy's 77, with the same first choice on 83 of 86
/// questions: two near-ties between Notifications and Sign-in codes went
/// the other way, and one the 8-bit copy got wrong came out right (Dec
/// 2026; see docs/plans/mail-sorting.md).
///
/// The 8-bit copy downloaded before is still installed (see
/// `EARLIER_RELEASES` in `download`); deleting d3-nano and downloading it
/// again is what trades it for this one.
const D3_NANO_SOURCES: &[Source] = &[Source::File {
    url: "https://huggingface.co/prithivMLmods/d3-nano-GGUF/resolve/3f954716e41522cb56da01a31ba405b407c300d1/d3-nano.Q4_K_M.gguf",
    file: ModelFile {
        dest: DECISION_MODEL_FILE,
        sha256: "486a4e37ca49b78e1e4fc68be0f4e1f0ced860fb6eb0ab213d84e10e56c246c6",
        bytes: 1_560_462_944,
    },
}];

pub(super) const D3_MINI: ModelSpec = ModelSpec {
    id: "d3Mini",
    kind: ModelKind::Decision,
    name: "d3-mini",
    description: "The largest and most accurate, and the slowest: several seconds a message on most computers.",
    languages: "English, best",
    sources: D3_MINI_SOURCES,
};

const D3_MINI_SOURCES: &[Source] = &[Source::File {
    url: "https://huggingface.co/ggml-org/vllm-d3-mini-GGUF/resolve/8b29fd3b87373ea85fa59cc2f26251c1591d771a/vllm-d3-mini-Q4_K_M.gguf",
    file: ModelFile {
        dest: DECISION_MODEL_FILE,
        sha256: "1e5e5a87dd6903b6d8585331eee94a2f01d5069e369b143e1dceb9de51ba2902",
        bytes: 3_707_523_584,
    },
}];

/// This decision model's file, downloaded and checked.
pub fn decision_installed(model: LocalDecisionModel) -> bool {
    spec(model.id()).is_some_and(is_installed)
}

/// Where this decision model's GGUF is, once [`decision_installed`].
pub fn decision_model_path(model: LocalDecisionModel) -> Option<PathBuf> {
    let spec = spec(model.id())?;
    is_installed(spec).then(|| spec.dir().join(DECISION_MODEL_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::files::catalogue_of;

    #[test]
    fn every_local_decision_model_has_a_catalogue_entry_of_its_kind() {
        for model in LocalDecisionModel::ALL {
            let spec = spec(model.id()).unwrap_or_else(|| panic!("{} is missing", model.id()));
            assert_eq!(spec.kind, ModelKind::Decision);
            assert_eq!(spec.name, model.name());
        }
        assert_eq!(catalogue_of(ModelKind::Decision).count(), LocalDecisionModel::ALL.len());
        assert!(catalogue_of(ModelKind::Speech).all(|s| spec(s.id).is_some()));
    }
}
