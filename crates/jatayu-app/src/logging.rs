//! Where this process's log goes, and what it says.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(not(target_os = "android"))]
mod other;
#[cfg(not(target_os = "android"))]
use other as platform;

/// Start logging. What is shown is chosen by `JATAYU_LOG`, and by default is
/// this app's and the core's info, and the service's warnings too: voice,
/// calls and the assistant run there, and without them a failure on a call
/// or in voice mode left nothing behind to read.
pub(crate) fn init() {
    let log = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("JATAYU_LOG").unwrap_or_else(
            |_| {
                "jatayu_app=info,jatayu_core=info,jatayu_assistant=info,jatayu_service=warn,\
                 jatayu_models=warn,jatayu_model_server=warn"
                    .into()
            },
        ))
        .with_target(false);
    platform::init(log);
}
