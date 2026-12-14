//! What the shell holds, and what this window is looking at.
//!
//! Almost nothing beyond the session, which is the point of the refactor that
//! moved the commands out. What is left here is the two facts that are about a
//! *window* rather than about a vault -- whether the close handshake has begun,
//! and where this session's remarks are emitted -- plus the choice between a
//! vault in this process and one on another machine.

use jatayu_service::Service;
use jatayu_service::events::EventSink;
use std::sync::Mutex;
use std::sync::{Arc, RwLock};

use crate::remote::Session;

// What only one of the shells holds, picked once. The desktop's is the
// listeners serving this vault, the close handshake, the recording, and the
// copy of a server's files; a phone's is nothing.
//
// Each shell's `Shell` is what `AppState` holds in `shell`, and supplies the
// hooks for a connection coming and going: `attach` when one is made, before
// the session changes, and `keep` with what it answered once it has, and
// `detach` when the window looks at this process again.
#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
use desktop as shell;
#[cfg(mobile)]
mod mobile;
#[cfg(mobile)]
use mobile as shell;

pub struct AppState {
    /// The service, which exists whether or not this window is using it.
    ///
    /// A remote session leaves it holding no vault. It is kept rather than
    /// replaced because it also owns the confirmations the assistant is waiting
    /// on and the record of answered requests, and because switching back to a
    /// local vault should not mean rebuilding either.
    service: Arc<Service>,
    session: RwLock<Session>,
    /// Where the service's remarks go. Kept so a remote session can re-emit the
    /// server's events through the same channel a local vault uses.
    sink: RwLock<Option<Arc<dyn EventSink>>>,
    /// A conversation being talked, for as long as it lasts. See `voice`.
    voice: Mutex<Option<crate::voice::VoiceHandle>>,
    /// Something being read aloud, for as long as it lasts. See `listen`.
    listen: Mutex<Option<crate::listen::ListenHandle>>,
    /// Someone dictating, for as long as it lasts. See `dictation`.
    dictation: Mutex<Option<crate::dictation::DictationHandle>>,
    /// What only this shell holds. See `shell`.
    shell: shell::Shell,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let service = Arc::new(Service::new());
        Self {
            session: RwLock::new(Session::Local(service.clone())),
            service,
            sink: RwLock::new(None),
            voice: Mutex::new(None),
            listen: Mutex::new(None),
            dictation: Mutex::new(None),
            shell: Default::default(),
        }
    }

    pub fn voice(&self) -> &Mutex<Option<crate::voice::VoiceHandle>> {
        &self.voice
    }

    pub fn listen(&self) -> &Mutex<Option<crate::listen::ListenHandle>> {
        &self.listen
    }

    pub fn dictation(&self) -> &Mutex<Option<crate::dictation::DictationHandle>> {
        &self.dictation
    }

    pub fn service(&self) -> Arc<Service> {
        self.service.clone()
    }

    /// Where events go. Set once, when Tauri has an app handle to emit through.
    pub fn set_sink(&self, sink: Arc<dyn EventSink>) {
        *self.sink.write().unwrap() = Some(sink.clone());
        self.service.set_events(sink);
    }

    pub fn sink(&self) -> Option<Arc<dyn EventSink>> {
        self.sink.read().unwrap().clone()
    }

    /// Run something against whichever vault this window is looking at.
    ///
    /// A closure rather than a returned guard, because a `Session` is behind a
    /// lock and a command is `async`: holding the guard across the await would
    /// make every command serialise against every other, which is the mistake
    /// this whole change set exists to undo one layer down.
    pub fn session(&self) -> SessionHandle {
        match &*self.session.read().unwrap() {
            Session::Local(service) => SessionHandle::Local(service.clone()),
            Session::Remote(remote) => SessionHandle::Remote(remote.clone()),
        }
    }

    /// Look at a vault on another machine.
    pub async fn connect(&self, remote: Arc<crate::remote::Remote>) {
        // Release the local vault first. Its write lock is this process's, and
        // a window that has gone remote has no business holding one.
        self.service.close().await;
        let attached = self.shell.attach(&remote);
        *self.session.write().unwrap() = Session::Remote(remote);
        // The old connection's, if there was one, stops with its session.
        self.shell.keep(attached);
    }

    /// Look at a vault in this process again.
    pub fn disconnect(&self) {
        *self.session.write().unwrap() = Session::Local(self.service.clone());
        self.shell.detach();
    }

    pub fn is_remote(&self) -> bool {
        matches!(&*self.session.read().unwrap(), Session::Remote(_))
    }

    /// The service in this process, when it is the one holding the vault
    /// this window looks at; `None` while the window looks at another
    /// computer. For what only makes sense about a vault in this process --
    /// the keychain, keeping local models ready -- so each such use is a
    /// decision rather than a quiet read of a closed vault.
    pub fn local_service(&self) -> Option<Arc<Service>> {
        (!self.is_remote()).then(|| self.service.clone())
    }
}

/// A session, borrowed without holding a lock across an await.
#[derive(Clone)]
pub enum SessionHandle {
    Local(Arc<Service>),
    Remote(Arc<crate::remote::Remote>),
}

impl SessionHandle {
    pub fn as_session(&self) -> Session {
        match self {
            SessionHandle::Local(service) => Session::Local(service.clone()),
            SessionHandle::Remote(remote) => Session::Remote(remote.clone()),
        }
    }
}
