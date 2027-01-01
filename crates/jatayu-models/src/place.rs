//! Where a model runs, decided here and nowhere else.
//!
//! ```text
//!   Here      in this process: Jatayu on somebody's own computer, and a model
//!             server itself
//!   Worker    in a process of its own, on a server holding several people
//!             (`infer`)
//!   Server    on a model server, in a container or another Jatayu (`remote`)
//! ```
//!
//! The **large models** -- recognisers, voices, decision models, picture models --
//! go wherever [`large`] says. The **small audio parts** -- where speech starts
//! and ends, who is talking, the wake word, the microphone's filters -- are needed
//! many times a second beside the microphone, or cost less to run than to send for,
//! so they never go to a model server: [`small`].
//!
//! What asks for a model does not ask this. It asks for the recogniser
//! ([`crate::speech::local::recogniser`]), the voice
//! ([`crate::speech::synth::local::build`]), a decision
//! ([`crate::local::decide::choose`]) or a picture ([`crate::images::paint`]),
//! which do.

use crate::error::CommandResult;
use crate::infer::Pool;
use crate::local::files::ModelKind;
use crate::remote::{Address, Server};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::Duration;
use tokio::sync::watch;

/// See this module's doc.
pub enum Place {
    Here,
    Worker(&'static Pool),
    Server(Arc<Server>),
}

static SERVER: RwLock<Option<Arc<Server>>> = RwLock::new(None);
static MOVED: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::channel(()).0);

/// Where the recognisers, voices, decision models and picture models run. A model
/// server comes before a household server's workers: somebody chose it.
pub fn large() -> Place {
    match server() {
        Some(server) => Place::Server(server),
        None => small(),
    }
}

/// Where the small audio parts run.
pub fn small() -> Place {
    match crate::infer::pool() {
        Some(pool) => Place::Worker(pool),
        None => Place::Here,
    }
}

/// The model server in use, when one is.
pub fn server() -> Option<Arc<Server>> {
    SERVER.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The model server in use, when it is another computer: what a model here is given
/// to hear or read then leaves this one, and whatever says it stays asks this.
pub fn elsewhere() -> Option<Arc<Server>> {
    server().filter(|server| !server.address().is_here())
}

/// The model server that `id` is on: none for one of the small audio parts,
/// wherever the rest are.
pub fn server_of(id: &str) -> Option<Arc<Server>> {
    if crate::local::files::is_small_part(id) { None } else { server() }
}

/// Run the large models on the server at `address` from now on, or here again with
/// `None`. Models in memory here are let go of: somebody who chose a server wants
/// their memory back.
pub async fn use_server(address: Option<Address>) -> CommandResult<()> {
    let server = address.map(Server::new).transpose()?;
    *SERVER.write().unwrap_or_else(|e| e.into_inner()) = server.clone();
    MOVED.send_replace(());
    let Some(server) = server else { return Ok(()) };
    // Not waited for: the settings are kept whether or not it is running now.
    tokio::spawn(async move {
        let _ = server.refresh().await;
    });
    if !let_go().await {
        tokio::spawn(async {
            for _ in 0..HELD_FOR.as_secs() / 2 {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if self::server().is_none() || let_go().await {
                    return;
                }
            }
        });
    }
    Ok(())
}

/// How long a model that is still held here is asked after. Who keeps one ready lets
/// go on being told ([`moved`]), once what it has instead is loaded; one in the middle
/// of a long recording goes when it has been idle, as any does.
const HELD_FOR: Duration = Duration::from_secs(5 * 60);

/// Whether every large model here is gone now.
async fn let_go() -> bool {
    crate::blocking(|| Ok(crate::downloads::let_go_of_large())).await.unwrap_or(true)
}

/// Where a server without a Settings page is told its model server is, and its key.
const ADDRESS: &str = "JATAYU_MODEL_SERVER";
const KEY: &str = "JATAYU_MODEL_SERVER_KEY";

/// [`use_server`] with what `JATAYU_MODEL_SERVER` says, for `jatayu serve`. The
/// address in use, or `None` when it says nothing. One that is not answering is
/// used all the same: two containers start in any order.
pub async fn use_server_from_env() -> CommandResult<Option<String>> {
    let said = |name| std::env::var(name).unwrap_or_default();
    let url = said(ADDRESS);
    if url.trim().is_empty() {
        return Ok(None);
    }
    let address = Address::new(&url, &said(KEY))?;
    let url = address.url.clone();
    use_server(Some(address)).await?;
    Ok(Some(url))
}

/// Told each time [`use_server`] has moved them: what somebody who keeps models
/// loaded lets go of the old ones on.
pub fn moved() -> watch::Receiver<()> {
    MOVED.subscribe()
}

/// Whether a model of `kind` can run at all where the large ones do: this copy was
/// built for it, or a model server is in use, which says for itself which it runs
/// ([`crate::downloads::runs`]).
pub fn can_run(kind: ModelKind) -> bool {
    server().is_some()
        || match kind {
            ModelKind::Speech | ModelKind::Voice => cfg!(feature = "speech"),
            ModelKind::Decision => cfg!(feature = "decisions"),
            ModelKind::Image => crate::capabilities::capabilities().local_models,
            // Never where the large ones are: the screen is this computer's.
            ModelKind::Screen => cfg!(feature = "reading"),
        }
}
