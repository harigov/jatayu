//! Where this process's log goes, and what it says.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(not(target_os = "android"))]
mod other;
#[cfg(not(target_os = "android"))]
use other as platform;

/// What is shown by default: this app's and the core's info, and the
/// service's and the models' warnings too. Voice, calls and the assistant run there, and
/// without them a failure on a call or in voice mode left nothing behind to
/// read. And how long each stage of a spoken turn took, a line a turn, so that
/// a reply that came late says why.
const SHOWN: &str = "jatayu_app=info,jatayu_core=info,jatayu_assistant=info,jatayu_service=warn,\
                     jatayu_models=warn,jatayu_model_server=warn,\
                     jatayu_service::voice::session::stages=info";

/// Start logging. What is shown is chosen by `JATAYU_LOG`, or else is
/// [`SHOWN`].
pub(crate) fn init() {
    let log = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("JATAYU_LOG")
                .unwrap_or_else(|_| SHOWN.into()),
        )
        .with_target(false);
    platform::init(log);
}
