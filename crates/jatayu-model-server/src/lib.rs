//! The models that run on this computer, for other programs, over the API that
//! OpenAI has made everybody's. See `docs/plans/model-server.md`.
//!
//! ```text
//!   guard      who is let in: the key, and no web page
//!   key        where the key is kept
//!   pick       which model answers, when the one asked for is not here
//!   line       how many may wait
//!   hear       POST /v1/audio/transcriptions
//!   captions   what was heard, in the forms it is asked for in
//!   say        POST /v1/audio/speech
//!   choose     POST /v1/decisions
//!   paint      POST /v1/images/generations
//!   models     GET /v1/models, and what OpenAI's API has no word for: /v1/jatayu
//!   refuse     what is said when something cannot be done
//!   program    the program round it, for Docker and a computer without Jatayu
//! ```
//!
//! A library first. Jatayu mounts it in its own process ([`Server::start`]), so that
//! other programs use the models it has loaded already; the program is the same
//! listener with nothing else round it. It runs no model itself and has no list of
//! them: that is `jatayu-models`, and a model added there is here as well.
//!
//! Nothing that was said, heard, asked or painted is logged, and no file's name:
//! only which model, how long and what came of it.

mod captions;
mod choose;
mod guard;
mod hear;
mod key;
mod line;
mod models;
mod paint;
mod pick;
pub mod program;
mod refuse;
mod say;

pub use jatayu_models::remote::wire::PORT;
pub use key::{kept_key, new_key};
pub use pick::Defaults;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};
use jatayu_models::error::{CommandError, CommandResult, codes};
use line::Lines;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::{oneshot, watch};

/// The most of a request that is read, but for an upload to be heard: a long text,
/// or a decision with everything it is about.
const MAX_REQUEST: usize = 4 * 1024 * 1024;

/// How to start one.
pub struct Config {
    pub listen: SocketAddr,
    /// What a program has to send. See [`kept_key`].
    pub key: String,
    /// Which model of each kind stands in for one that is not here. Asked for each
    /// request, and so never one the person has since stopped using. It may block.
    pub defaults: Arc<dyn Fn() -> Defaults + Send + Sync>,
    /// Whether the models are looked after by the program this is in, and so not
    /// downloaded or deleted by who uses them.
    pub looked_after_here: bool,
}

/// What every route shares.
struct Shared {
    key: RwLock<String>,
    /// Whether only this computer can reach it, and so what it may be called.
    only_here: bool,
    looked_after_here: bool,
    defaults: Arc<dyn Fn() -> Defaults + Send + Sync>,
    lines: Lines,
    /// Whether it has stopped, for what is still being answered.
    stopped: watch::Sender<bool>,
}

impl Shared {
    /// Returns when the server has stopped and nothing more is to be answered.
    async fn stopped(&self) {
        let _ = self.stopped.subscribe().wait_for(|stopped| *stopped).await;
    }

    async fn defaults(&self) -> Defaults {
        let ask = self.defaults.clone();
        jatayu_models::blocking(move || Ok(ask())).await.unwrap_or_default()
    }
}

/// A server that is answering. Dropping it stops it.
pub struct Server {
    pub address: SocketAddr,
    shared: Arc<Shared>,
    stop: Option<oneshot::Sender<()>>,
    serving: tokio::task::JoinHandle<()>,
}

impl Server {
    /// Start answering, on the runtime this is called in.
    pub async fn start(config: Config) -> CommandResult<Self> {
        let listen = config.listen;
        let listener = tokio::net::TcpListener::bind(listen).await.map_err(|e| {
            let why = match e.kind() {
                std::io::ErrorKind::AddrInUse => "another program is using that port".to_string(),
                _ => e.to_string(),
            };
            CommandError::new(codes::IO, format!("Could not listen on {listen}: {why}."))
        })?;
        let address = listener
            .local_addr()
            .map_err(|e| CommandError::new(codes::IO, format!("Could not listen: {e}.")))?;
        let shared = Arc::new(Shared {
            key: RwLock::new(config.key),
            only_here: address.ip().is_loopback(),
            looked_after_here: config.looked_after_here,
            defaults: config.defaults,
            lines: Lines::default(),
            stopped: watch::Sender::new(false),
        });
        let (stop, stopped) = oneshot::channel::<()>();
        let app = router(shared.clone());
        let serving = tokio::spawn(async move {
            let served = axum::serve(listener, app).with_graceful_shutdown(async {
                let _ = stopped.await;
            });
            if let Err(e) = served.await {
                tracing::warn!(error = %e, "the model server stopped");
            }
        });
        tracing::info!(%address, "other programs can use the models on this computer");
        Ok(Self { address, shared, stop: Some(stop), serving })
    }

    /// Take `key` and no other from now on.
    pub fn set_key(&self, key: String) {
        *self.shared.key.write().unwrap_or_else(|e| e.into_inner()) = key;
    }

    /// Stop answering. What is being answered now has a moment to finish, and is then
    /// given up: nothing a program sent is worked on once this returns, which is what
    /// lets Jatayu go over to a model server without sending it there. The port is free
    /// as well.
    pub async fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if tokio::time::timeout(GRACE, &mut self.serving).await.is_ok() {
            return;
        }
        self.shared.stopped.send_replace(true);
        if tokio::time::timeout(Duration::from_secs(1), &mut self.serving).await.is_err() {
            self.serving.abort();
        }
    }
}

/// How long what is being answered has to finish when the server stops.
const GRACE: Duration =
    if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(3) };

fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/v1/models", get(models::list))
        .route("/v1/models/{id}", get(models::one))
        .route(
            "/v1/audio/transcriptions",
            post(hear::transcribe).layer(DefaultBodyLimit::max(hear::MAX_UPLOAD)),
        )
        .route("/v1/audio/speech", post(say::speak))
        .route("/v1/decisions", post(choose::decide))
        .route("/v1/images/generations", post(paint::generate))
        .route("/v1/jatayu/status", get(models::status))
        .route("/v1/jatayu/models/{id}", axum::routing::delete(models::delete))
        .route("/v1/jatayu/models/{id}/load", post(models::load))
        .route("/v1/jatayu/models/{id}/download", post(models::download).delete(models::cancel))
        .route("/health", get(async || "ok"))
        .fallback(async || refuse::Refused::no_such_route())
        .method_not_allowed_fallback(async || refuse::Refused::no_such_route())
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .layer(middleware::from_fn_with_state(shared.clone(), guard::guard))
        .with_state(shared)
}

#[cfg(test)]
mod tests;
