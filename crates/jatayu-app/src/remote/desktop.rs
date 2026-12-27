//! What a desktop does with a connection that a phone does not: lend the
//! computer its desk, administer its server, hold the owner's voice for the
//! microphone filter, and move files between the two computers.

use jatayu_core::files::{FileEntry, FileOrigin};
use jatayu_core::id::FileId;
use jatayu_server::client::{AdminClient, RemoteClient};
use jatayu_service::error::{CommandError, CommandResult};
use jatayu_service::{Ctx, Notification};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::{Remote, Session};

/// Where a file being added should go, as the interface asked. All of it
/// optional: the service has a folder and a sealing rule for every origin, and
/// these only say otherwise.
#[derive(Debug, Clone, Default)]
pub struct Placement {
    /// Relative to the files folder; `None` is the top.
    pub dir: Option<String>,
    pub origin: Option<FileOrigin>,
    pub encrypted: Option<bool>,
}

/// The administrator's client for this connection's server, built from the
/// token this device holds the first time it is asked for and dropped with
/// the connection (or when the token is forgotten). The token itself stays
/// in the keychain; the page never has it. See [`Remote::admin`].
#[derive(Default)]
pub(super) struct Held {
    admin: std::sync::Mutex<Option<Arc<AdminClient>>>,
}

impl Held {
    /// The connection is over, and its administrator's client with it.
    pub(super) fn ended(&mut self) {
        if let Ok(admin) = self.admin.get_mut() {
            *admin = None;
        }
    }
}

/// This desktop's desk, panel, typist and presence, lent to the computer
/// holding the vault until `stop` turns true, with the session.
pub(super) fn lend_desk(
    app: &tauri::AppHandle,
    client: &Arc<RemoteClient>,
    stop: tokio::sync::watch::Receiver<bool>,
) {
    let offer = desk_offer(app, client.connection().id.clone());
    let client = client.clone();
    // In the runtime, because starting the link spawns on it.
    tauri::async_runtime::spawn(async move {
        // Detached: the link ends when `stop` turns true, with the session.
        drop(client.start_desk_link(offer, stop));
    });
}

/// A file changed by anybody but the mirror asks it for a pass.
pub(super) fn on_change(me: &str, change: &jatayu_service::events::Change) {
    crate::mirror::on_change(me, change);
}

/// Whether a notice from the other computer is for the person at this one. That
/// a new version is out for *that* computer is said on it, and on their phone:
/// here it would be read as about this app, which looks for its own.
pub(super) fn wants(notification: &Notification) -> bool {
    notification.key.as_deref() != Some(crate::updates::NOTICE_KEY)
}

/// A mirror waiting on the lock can go now.
pub(super) fn on_unlocked(me: &str) {
    crate::mirror::on_unlocked(me);
}

/// What the person chose about a copy of this connection's files is about
/// the connection; the files themselves are theirs and stay.
pub(crate) fn forget_connection(id: &str) {
    crate::mirror::settings::forget(id);
}

/// This desktop's desk, panel, typist and presence, as lent to the computer
/// holding the vault.
///
/// The typist is a getter because it is the talk key's session's, which comes
/// and goes -- and is only ever offered to a conversation the talk key or the
/// wake word began (`crate::talk::current_typist` answers `None` otherwise).
///
/// Whether the other computer may use this one is read from the row of the
/// connection `id` each time it matters (`crate::remotes::lends_desk`).
fn desk_offer(app: &tauri::AppHandle, id: String) -> jatayu_server::client::DeskOffer {
    use jatayu_service::agent::Typist;
    let for_typist = app.clone();
    let typist: Arc<dyn Fn() -> Option<Arc<dyn Typist>> + Send + Sync> =
        Arc::new(move || crate::talk::current_typist(&for_typist));
    jatayu_server::client::DeskOffer {
        desk: Arc::new(crate::desk::AppDesk::lent(app.clone())),
        asker: Some(Arc::new(crate::askcard::PanelAsker::new(app.clone()))),
        typist: Some(typist),
        presence: Some(Arc::new(crate::presence::DeskPresence::new(app))),
        lent: Arc::new(move || crate::remotes::lends_desk(&id)),
    }
}

impl Remote {
    /// The administrator's client for this connection's server, from the token
    /// this device holds for it.
    ///
    /// Built once and kept; the token is read from the keychain off the async
    /// runtime, because that is a blocking call and on Linux a D-Bus round trip.
    /// A device with no token answers `unauthorized`, which the Server page reads
    /// as "paste one".
    pub async fn admin(&self) -> CommandResult<Arc<AdminClient>> {
        if let Some(client) = self.shell.admin.lock().unwrap().clone() {
            return Ok(client);
        }
        let connection = self.client.connection().clone();
        let token =
            jatayu_service::blocking(move || Ok(crate::remotes::admin_token(&connection))).await?;
        let Some(token) = token else {
            return Err(CommandError::new(
                "unauthorized",
                "this device holds no administrator’s token for this server",
            ));
        };
        let client = Arc::new(self.client.admin(token));
        *self.shell.admin.lock().unwrap() = Some(client.clone());
        Ok(client)
    }

    /// Keep `client`, which has just been shown to work, as this connection's
    /// administrator's client.
    pub fn set_admin(&self, client: Arc<AdminClient>) {
        *self.shell.admin.lock().unwrap() = Some(client);
    }

    /// Drop the administrator's client: its token was forgotten.
    pub fn clear_admin(&self) {
        *self.shell.admin.lock().unwrap() = None;
    }
}

impl Session {
    /// The owner's recorded voice, wherever the vault is, for this computer's
    /// microphone filter. Biometric: asked of the owner's own vault only.
    pub async fn owner_voice(
        &self,
    ) -> CommandResult<Option<jatayu_service::speech::owner::OwnerVoice>> {
        match self {
            Session::Local(service) => service.owner_voice().await,
            Session::Remote(remote) => {
                let value =
                    remote.client.call(&Ctx::local(), "owner_voice", serde_json::json!({})).await?;
                serde_json::from_value(value).map_err(|e| {
                    CommandError::new("internal", format!("the owner’s voice didn’t read: {e}"))
                })
            }
        }
    }

    /// Add files from this computer, wherever the vault is. In this process the
    /// service copies them from where they are, as it always did; on another
    /// computer each is read here and uploaded, resuming after a dropped
    /// connection. Either way one entry per path, in order.
    pub async fn import_paths(
        &self,
        ctx: Ctx,
        paths: &[PathBuf],
        placement: &Placement,
    ) -> CommandResult<Vec<FileEntry>> {
        crate::files::import_paths_via(self, ctx, paths, placement).await
    }

    /// Save a copy of file `id` in `dest_dir`, wherever the vault is, under
    /// its own name or a free one beside it (never over anything), and answer
    /// where it went. `name_hint` is what the caller knows it is called;
    /// empty to have it looked up.
    pub async fn download_file(
        &self,
        ctx: Ctx,
        id: FileId,
        dest_dir: &Path,
        name_hint: &str,
    ) -> CommandResult<PathBuf> {
        crate::files::download_file(self, &ctx, id, dest_dir, name_hint).await
    }

    /// A path on this computer for file `id` to be opened from: the vault's
    /// own copy in this process; for another computer's, a download into a
    /// private cache folder that is emptied when the vault locks, the
    /// connection ends, the app quits, and an hour after it was made.
    pub async fn open_copy(&self, ctx: Ctx, id: FileId) -> CommandResult<PathBuf> {
        crate::files::open_copy(self, &ctx, id).await
    }
}

/// Run a command from code that is not `async` -- a menu rebuild, a recount on
/// a blocking thread -- and wait for it, at most `wait`; `None` for a failure
/// or a vault that did not answer in time.
///
/// On a thread of its own, so it is never the async runtime blocking on
/// itself, which is what calling `block_on` from one of its workers is. The
/// tray and the badge ask this way: they are drawn by threads that cannot
/// `await`, and what they ask is the same wherever the vault is.
pub(crate) fn call_blocking(
    session: Session,
    name: &'static str,
    args: serde_json::Value,
    wait: Duration,
) -> Option<serde_json::Value> {
    std::thread::scope(|scope| {
        scope
            .spawn(move || {
                tauri::async_runtime::block_on(async move {
                    tokio::time::timeout(wait, session.call(Ctx::local(), name, args))
                        .await
                        .ok()
                        .and_then(Result::ok)
                })
            })
            .join()
            .ok()
            .flatten()
    })
}
