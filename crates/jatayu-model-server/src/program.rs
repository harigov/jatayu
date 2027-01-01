//! The model server on its own: what the container runs, and what Jatayu runs when it
//! is started as `jatayu model-server`.

use crate::pick::Defaults;
use crate::{Config, PORT, Server};
use jatayu_core::imagegen::LocalImageModel;
use jatayu_core::llm::LocalDecisionModel;
use jatayu_core::speech::{LocalVoice, SMALLEST, SpeechSize};
use jatayu_models::error::{CommandError, CommandResult, codes};
use jatayu_models::local::files::{self, ModelKind};
use jatayu_models::{blocking, downloads};
use std::io::{IsTerminal, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

/// Which models to have, by name: `small`, `medium` or `large`, or ids.
const MODELS: &str = "JATAYU_MODELS";
/// Where to listen, when not only this computer should reach it.
const LISTEN: &str = "JATAYU_MODELS_LISTEN";

const HELP: &str = "\
The models Jatayu runs on this computer, for other programs, over OpenAI's API.

  jatayu-model-server            start
  jatayu-model-server key        the key other programs send
  jatayu-model-server new-key    another key; the one before stops working
  jatayu-model-server models     the models there are, and which are downloaded
  jatayu-model-server health     whether one is running here

  JATAYU_MODELS          what to download and use: small, medium or large (a
                         recogniser and a voice that go together), or the names
                         `models` lists, with commas between. The first of each
                         kind answers for a name that is not here. Without it,
                         what is downloaded already, or small.
  JATAYU_MODELS_LISTEN   the address to listen on. 127.0.0.1:7396 without it,
                         which only this computer can reach.";

/// Run it with `args`, the program's own name not among them.
pub fn run(args: impl IntoIterator<Item = String>) -> ExitCode {
    let args: Vec<String> = args.into_iter().collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match words[..] {
        [] => serve(),
        ["key"] => crate::kept_key(&home()).map(|key| println!("{key}")),
        ["new-key"] => crate::new_key(&home()).map(|key| {
            println!("{key}");
            eprintln!("Restart the model server for it to take this one.");
        }),
        ["models"] => {
            list();
            Ok(())
        }
        ["health"] => return if answers() { ExitCode::SUCCESS } else { ExitCode::FAILURE },
        ["help" | "-h" | "--help"] => {
            println!("{HELP}");
            Ok(())
        }
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", e.message);
            ExitCode::FAILURE
        }
    }
}

/// Where the key is kept: with this computer's own settings, in no vault.
fn home() -> std::path::PathBuf {
    jatayu_core::dirs::config_dir()
}

fn listen() -> CommandResult<SocketAddr> {
    let Some(asked) = said(LISTEN) else {
        return Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), PORT));
    };
    asked.parse().map_err(|_| {
        invalid(format!("{LISTEN} is “{asked}”, which is not an address such as 0.0.0.0:{PORT}."))
    })
}

fn said(variable: &str) -> Option<String> {
    std::env::var(variable).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn invalid(why: String) -> CommandError {
    CommandError::new(codes::INVALID, why)
}

fn list() {
    let kinds = [
        ("Hears", ModelKind::Speech),
        ("Speaks", ModelKind::Voice),
        ("Decides", ModelKind::Decision),
        ("Paints", ModelKind::Image),
    ];
    for (what, kind) in kinds {
        println!("{what}");
        for spec in files::catalogue_of(kind).filter(|s| is_model(s)) {
            let here = files::status(spec.id).is_some_and(|s| s.installed);
            let (mark, mb) = (if here { "downloaded" } else { "" }, spec.bytes() / 1_000_000);
            println!("  {:<22} {:>6} MB  {:<32} {mark}", spec.id, mb, spec.name);
        }
    }
}

/// Whether a catalogue entry is a model by itself, and not something one needs.
fn is_model(spec: &files::ModelSpec) -> bool {
    !files::is_small_part(spec.id) && spec.id != files::SD_CLI_ID && spec.kind != ModelKind::Screen
}

/// Whether a server answers on this computer, for a container's health check.
fn answers() -> bool {
    let Ok(listen) = listen() else { return false };
    let here = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), listen.port());
    let wait = Duration::from_secs(3);
    let Ok(mut socket) = std::net::TcpStream::connect_timeout(&here, wait) else { return false };
    let _ = socket.set_read_timeout(Some(wait));
    let asked =
        socket.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    let mut answer = [0u8; 12];
    asked.is_ok() && socket.read_exact(&mut answer).is_ok() && answer.ends_with(b"200")
}

/// What to have downloaded, and what answers when what is asked for is not here.
#[derive(Debug, Default, PartialEq)]
struct Wanted {
    ids: Vec<&'static str>,
    defaults: Defaults,
}

impl Wanted {
    /// What `named` says, in the order it says it.
    fn of(named: &str) -> CommandResult<Self> {
        let mut wanted = Self::default();
        for name in named.split([',', ' ', '\n']).map(str::trim).filter(|n| !n.is_empty()) {
            if let Some(size) = SpeechSize::named(name) {
                wanted.add(size.recogniser().id())?;
                wanted.add(size.voice().id())?;
            } else {
                wanted.add(name)?;
            }
        }
        Ok(wanted)
    }

    /// What is here already, and the smallest of what hears and what speaks if
    /// nothing does.
    fn already(installed: impl Fn(&str) -> bool) -> Self {
        let mut wanted = Self::default();
        let of = |kind| files::catalogue_of(kind).filter(|s| is_model(s));
        if !of(ModelKind::Speech).any(|s| installed(s.id)) {
            let _ = wanted.add(SMALLEST.recogniser().id());
        }
        if !of(ModelKind::Voice).any(|s| installed(s.id)) {
            let _ = wanted.add(SMALLEST.voice().id());
        }
        wanted
    }

    fn add(&mut self, name: &str) -> CommandResult<()> {
        // TinyASR is downloaded by the languages it hears, and English is the one to
        // start with.
        let id = match name.eq_ignore_ascii_case("tinyAsr") {
            true => files::pack_for("en").map_or(name, |pack| pack.id()),
            false => name,
        };
        let spec = files::catalogue()
            .find(|s| is_model(s) && s.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| {
                invalid(format!(
                    "{MODELS} names “{name}”, which is not a model. `models` lists those there are."
                ))
            })?;
        // What a model cannot do without.
        let needs = match spec.kind {
            ModelKind::Speech => Some(files::SPEECH_KIT_ID),
            ModelKind::Image => Some(files::SD_CLI_ID),
            ModelKind::Voice | ModelKind::Decision | ModelKind::Screen => None,
        };
        for id in needs.into_iter().chain([spec.id]) {
            if !self.ids.contains(&id) {
                self.ids.push(id);
            }
        }
        let first = &mut self.defaults;
        first.recogniser = first.recogniser.or_else(|| files::recogniser_of(spec.id));
        first.voice = first.voice.or_else(|| LocalVoice::from_id(spec.id));
        first.decider = first.decider.or_else(|| LocalDecisionModel::from_id(spec.id));
        first.painter = first.painter.or_else(|| LocalImageModel::from_id(spec.id));
        Ok(())
    }
}

fn serve() -> CommandResult<()> {
    // Ours alone: llama.cpp has a remark for each request.
    let filter = tracing_subscriber::EnvFilter::try_from_env("JATAYU_LOG")
        .unwrap_or_else(|_| "jatayu_model_server=info,jatayu_models=warn".into());
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(std::io::stdout().is_terminal())
        .with_target(false)
        .try_init();
    let listen = listen()?;
    let wanted = match said(MODELS) {
        Some(named) => Wanted::of(&named)?,
        None => Wanted::already(|id| files::status(id).is_some_and(|s| s.installed)),
    };
    let key = crate::kept_key(&home())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| CommandError::new(codes::IO, format!("Could not start: {e}.")))?;
    runtime.block_on(async move {
        let first = wanted.defaults;
        let defaults = Arc::new(move || first);
        let server =
            Server::start(Config { listen, key, defaults, looked_after_here: false }).await?;
        tokio::select! {
            () = have(&wanted.ids) => {}
            () = told_to_stop() => {}
        }
        server.stop().await;
        CommandResult::Ok(())
    })?;
    // A model in the middle of something is not waited for: a container is given a few
    // seconds to go.
    runtime.shutdown_background();
    Ok(())
}

/// What is to be done about a model that is wanted.
#[derive(Debug, PartialEq)]
enum Next {
    /// Nothing: it is here.
    Here,
    /// Nothing yet: so many percent of it are.
    Coming(u64),
    Start,
    /// Start again, this having gone wrong.
    Again(String),
    /// Nothing: somebody has stopped the download, or deleted it, in a Jatayu that uses
    /// this. It is fetched again when this is started again.
    Stopped,
}

fn next(now: files::Status, started: bool) -> Next {
    match (now.installed, now.progress, now.error) {
        (true, ..) => Next::Here,
        (_, Some((done, total)), _) => Next::Coming(100 * done / total.max(1)),
        (_, _, Some(why)) => Next::Again(why),
        _ if started => Next::Stopped,
        _ => Next::Start,
    }
}

/// Have the models called `ids` downloaded, saying how far along they are, and try
/// again when one fails: a container is often started before the network is there.
async fn have(ids: &[&'static str]) {
    let (mut started, mut done) = (Vec::new(), Vec::new());
    loop {
        for &id in ids {
            if done.contains(&id) {
                continue;
            }
            let Ok(Some(now)) = blocking(move || Ok(files::status(id))).await else { continue };
            let name = files::spec(id).map_or(id, |s| s.name);
            match next(now, started.contains(&id)) {
                Next::Here => {
                    tracing::info!("{name} is downloaded");
                    done.push(id);
                    continue;
                }
                Next::Coming(percent) => {
                    tracing::info!("{name}: {percent}% downloaded");
                    continue;
                }
                Next::Stopped => {
                    tracing::info!("{name}: its download was stopped");
                    done.push(id);
                    continue;
                }
                Next::Again(why) => {
                    tracing::warn!("{name} could not be downloaded, trying again: {why}");
                }
                Next::Start => {}
            }
            started.push(id);
            if let Err(e) = downloads::start(id).await {
                tracing::warn!("{name} cannot be downloaded: {}", e.message);
                done.push(id);
            }
        }
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}

async fn told_to_stop() {
    let interrupted = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminated) = signal(SignalKind::terminate()) {
            tokio::select! {
                () = interrupted => {}
                _ = terminated.recv() => {}
            }
            return;
        }
    }
    interrupted.await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::meeting::LocalModel;

    #[test]
    fn a_size_is_a_recogniser_and_a_voice_with_what_they_need() {
        let small = Wanted::of("small").unwrap();
        assert_eq!(small.ids[0], files::SPEECH_KIT_ID);
        assert_eq!(small.defaults.recogniser, Some(LocalModel::TinyAsr));
        assert_eq!(small.defaults.voice, Some(LocalVoice::Phonon));
        assert_eq!(small.ids.len(), 3);
    }

    #[test]
    fn the_first_of_each_kind_answers_for_what_is_not_here() {
        let wanted = Wanted::of("kokoro, Phonon d3Nano,zImageTurboQ4").unwrap();
        assert_eq!(wanted.ids, ["kokoro", "phonon", "d3Nano", files::SD_CLI_ID, "zImageTurboQ4"]);
        assert_eq!(wanted.defaults.voice, Some(LocalVoice::Kokoro));
        assert_eq!(wanted.defaults.decider, Some(LocalDecisionModel::D3Nano));
        assert_eq!(wanted.defaults.painter, Some(LocalImageModel::ZImageTurboQ4));
        assert_eq!(wanted.defaults.recogniser, None);
    }

    #[test]
    fn a_download_that_failed_is_tried_again_and_one_that_was_stopped_is_not() {
        let now = |progress, error: Option<&str>| files::Status {
            installed: false,
            progress,
            error: error.map(Into::into),
        };
        assert_eq!(next(now(None, None), false), Next::Start);
        assert_eq!(next(now(Some((1, 4)), None), true), Next::Coming(25));
        assert_eq!(next(now(None, Some("offline")), true), Next::Again("offline".into()));
        assert_eq!(next(now(None, None), true), Next::Stopped);
        let here = files::Status { installed: true, progress: None, error: None };
        assert_eq!(next(here, true), Next::Here);
    }

    #[test]
    fn a_name_that_is_not_a_model_is_said_when_it_starts() {
        for not_one in ["whisper-9", "small, whisper-9", files::SD_CLI_ID] {
            assert!(Wanted::of(not_one).is_err(), "{not_one}");
        }
    }

    #[test]
    fn with_nothing_said_what_is_here_is_used_and_what_is_not_is_small() {
        let nothing = Wanted::already(|_| false);
        assert_eq!(nothing.ids, Wanted::of("small").unwrap().ids);
        let kokoro = Wanted::already(|id| id == "kokoro");
        assert!(!kokoro.ids.contains(&"phonon"));
        assert_eq!(Wanted::already(|_| true), Wanted::default());
    }
}
