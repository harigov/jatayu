//! Every model that runs on a computer: what there is to download, loading
//! one, keeping it while it is used, and asking it.
//!
//! ```text
//!   local     the catalogue and its files, a loaded model kept in memory,
//!             llama.cpp, and the decision models
//!   speech    the recognisers and voices, and the small audio parts they
//!             need: where speech starts and ends, who is talking, the wake
//!             word, the microphone's filters
//!   images    the picture models
//!   reading   the words in a picture of a screen
//!   infer     a household server's workers, which run these in processes of
//!             their own
//!   place     where a model runs: here, in a worker, or on a model server
//!   remote    a model server, asked
//!   downloads what is downloaded, wherever it runs
//! ```
//!
//! What must never be here: a vault, a command, a feature (mail, meetings, the
//! assistant), or a provider's service. Two programs are built on this, and
//! neither knows more of a model than the other: Jatayu, and
//! `jatayu-model-server`, which lets other tools use the same models.
//! `jatayu-service` re-exports the modules under the paths they had there.
//! See `docs/plans/model-server.md`, and *A provider of a model* in
//! `docs/plans/adding-things.md` for adding one.
//!
//! Nothing needs the features `speech` and `decisions` to be asked about: a
//! build without them still says what a model would need, and refuses to run
//! one in a sentence.

pub use jatayu_service_base::{blocking, capabilities, decision, error, http};

pub mod downloads;
pub mod images;
pub mod infer;
pub mod local;
pub mod place;
#[cfg(feature = "reading")]
pub mod reading;
pub mod remote;
pub mod speech;
