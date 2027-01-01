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
use tokio::sync::oneshot;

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
}

impl Shared {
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

    /// Stop answering, and wait a little for what is being answered now. The port is
    /// free once this returns.
    pub async fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let wait = std::time::Duration::from_secs(3);
        if tokio::time::timeout(wait, &mut self.serving).await.is_err() {
            self.serving.abort();
        }
    }
}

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
