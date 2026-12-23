//! What the desktop shell holds beyond the session: the close handshake, the
//! listeners serving this vault, a recording, the one open device list, and
//! the copy of a server's files.

use jatayu_server::Registry;
use jatayu_service::error::{CommandError, CommandResult};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::AppState;
use crate::audio::floor::Floor;
use crate::mcp::Mcp;
use crate::remote::{Remote, Session};
use crate::sharing::Sharing;

/// What [`AppState`] holds for the desktop alone.
#[derive(Default)]
pub(super) struct Shell {
    /// Set once the interface has been told to save and close, so the second
    /// `CloseRequested` -- the one we ask for ourselves -- is let through.
    closing: AtomicBool,
    /// Set by an explicit Quit, so the close it asks for is not turned into a
    /// hide, which is what closing the window does. See [`AppState::quit`].
    quitting: AtomicBool,
    /// Serving this window's vault to other machines, when that is on.
    sharing: Arc<Sharing>,
    /// Serving this vault's tools to an MCP client, when that is on.
    mcp: Arc<Mcp>,
    /// Web access -- the interface in a browser on the tailnet. A third
    /// switch beside sharing and MCP, composed into the fan-out the same way.
    web: Arc<crate::web::WebAccess>,
    /// A meeting being recorded, or being started, for the life of the
    /// capture. See `capture/handle.rs`'s `CaptureSlot` and `meeting.rs`'s
    /// `begin_headless`, which reserves this with `CaptureSlot::Starting`
    /// before it is ever `Some(CaptureSlot::Recording(_))` -- `meeting_start`
    /// refuses a second recording while this is `Some` at all, whichever
    /// variant.
    capture: Mutex<Option<crate::capture::CaptureSlot>>,
    /// The one open handle onto `devices.json`, for the life of this
    /// process.
    ///
    /// `None` until first asked for, then kept. `sharing` and `mcp` are two
    /// independent switches over the *same* device list -- a paired phone
    /// and an issued MCP token are rows in one file -- and
    /// [`jatayu_server::Registry`]'s own doc explains why that file must
    /// never be behind two open `Registry`s in one process: each keeps the
    /// whole list in memory and writes all of it back on every change, so a
    /// write through one copy is invisible to, and gets overwritten by, the
    /// other. `registry()` below is the one place this process opens that
    /// file; `Sharing` and `Mcp` themselves hold no path to it at all, only
    /// whatever `Arc` a caller hands them.
    registry: Mutex<Option<Arc<Registry>>>,
    /// The copy of the connected server's files kept on this computer, while
    /// this window looks at a vault on another one. See `mirror`: off until the
    /// person turns it on, and never present for a vault in this process.
    mirror: Mutex<Option<Arc<crate::mirror::Mirror>>>,
}

/// A mirror of the server's files, made when a connection is, and not yet
/// adopted by the session that goes with it.
pub(super) struct Attached(Arc<crate::mirror::Mirror>);

impl Shell {
    /// Start the mirror for a connection just made. See `mirror`.
    pub(super) fn attach(&self, remote: &Arc<Remote>) -> Attached {
        Attached(Arc::new(crate::mirror::attach(remote.clone())))
    }

    /// Keep `attached` as the mirror of the connection the window is on, and
    /// stop the old connection's.
    pub(super) fn keep(&self, attached: Attached) {
        if let Some(old) = self.mirror.lock().unwrap().replace(attached.0) {
            old.stop();
        }
    }

    /// No mirror without a connection: its task ends with the session.
    pub(super) fn detach(&self) {
        if let Some(old) = self.mirror.lock().unwrap().take() {
            old.stop();
        }
    }
}

impl AppState {
    /// Everything that can have the microphone or the speakers here.
    pub(crate) fn floor(&self) -> Floor<'_> {
        Floor {
            capture: Some(self.capture()),
            voice: Some(self.voice()),
            dictation: Some(self.dictation()),
            listen: Some(self.listen()),
        }
    }

    /// The active (or starting) recording's slot -- what `meeting.rs`'s
    /// commands take a handle out of (`meeting_stop`) or check the presence
    /// of (`begin_headless`'s "already running" reservation, `meeting_status`).
    pub fn capture(&self) -> &Mutex<Option<crate::capture::CaptureSlot>> {
        &self.shell.capture
    }

    pub fn sharing(&self) -> Arc<Sharing> {
        self.shell.sharing.clone()
    }

    pub fn web(&self) -> Arc<crate::web::WebAccess> {
        self.shell.web.clone()
    }

    pub fn mcp(&self) -> Arc<Mcp> {
        self.shell.mcp.clone()
    }

    /// The shared device registry, opened the first time anything asks and
    /// reused after that.
    ///
    /// See this struct's own doc on `registry` for why there must be only
    /// one. Every caller in this crate that needs to read or write
    /// `devices.json` -- starting sharing, starting MCP, revoking a device,
    /// drawing either settings pane -- goes through here rather than
    /// opening the file itself.
    pub fn registry(&self) -> CommandResult<Arc<Registry>> {
        let mut slot = self.shell.registry.lock().unwrap();
        if let Some(registry) = slot.as_ref() {
            return Ok(registry.clone());
        }
        let dir = jatayu_vault::config_dir();
        jatayu_core::fsutil::create_private_dir(&dir)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", dir.display())))?;
        let registry = Arc::new(Registry::open(dir.join(jatayu_server::DEVICES_FILE))?);
        *slot = Some(registry.clone());
        Ok(registry)
    }

    /// Is there work here that does not need a window?
    ///
    /// A routine the assistant is expected to run on a schedule, a vault being
    /// served to another machine, or a vault being served to an MCP client:
    /// all three would stop dead if the process went, and none of them is
    /// something a person closing a window is asking to stop.
    ///
    /// Closing the window hides it whenever the tray is up, since Quit is
    /// there. This is what still hides it with only the hotkey to come back
    /// by -- see the close handler in `desktop.rs`: with work like this to do, a
    /// process with no Quit to hand is better than one that stops serving.
    pub fn stays_resident(&self) -> bool {
        if self.shell.sharing.is_running()
            || self.shell.mcp.is_running()
            || self.shell.web.is_running()
        {
            return true;
        }
        let Some(vault) = self.service.get() else { return false };
        if !vault.is_unlocked() || !vault.supports_routines() {
            return false;
        }
        vault.routines().is_ok_and(|rs| rs.iter().any(|r| r.enabled))
    }

    /// Point the service's events at the window, and at sharing and MCP,
    /// whichever of them happen to be on right now.
    ///
    /// The one place this is decided. Before this existed, every call site
    /// that started or stopped either listener had to ask the *other* one
    /// for its current sink and fold the two together itself -- seven
    /// places in `serving.rs` doing the same three lines -- and forgetting
    /// the other listener's sink at any one of them silently dropped its
    /// stream rather than failing loudly: a phone that stopped hearing
    /// about writes, or an MCP client that stopped hearing that the vault
    /// had unlocked, with nothing in a log to say why. Now `Sharing` and
    /// `Mcp` only start and stop their own listener, and every caller in
    /// `serving.rs` that does either calls this afterwards and nothing
    /// else touches `service.set_events`.
    ///
    /// A no-op before the window has a sink to give -- the earliest moment
    /// in startup, before `set_sink` runs -- since composing around nothing
    /// would silently throw away whatever sharing or MCP had to say.
    pub fn recompose_events(&self) {
        let Some(window) = self.sink() else { return };
        let mut other = Vec::new();
        other.extend(self.shell.sharing.sink());
        other.extend(self.shell.mcp.sink());
        other.extend(self.shell.web.sink());
        self.service.set_events(crate::fanout::compose(window, other));
    }

    /// The mirror of the server this window is on, when it is on one. See
    /// `mirror`.
    pub fn mirror(&self) -> Option<Arc<crate::mirror::Mirror>> {
        self.shell.mirror.lock().unwrap().clone()
    }

    /// Whether the vault this window is looking at is unlocked, wherever it
    /// is: the vault in this process, or the one on the other computer as its
    /// event stream last said (unknown counts as locked).
    ///
    /// What every "is it open?" gate in the shell asks -- the tray, the badge,
    /// the wake word, the talk key -- rather than [`AppState::service`], which
    /// while this window looks at another computer holds no vault at all.
    pub fn is_unlocked(&self) -> bool {
        match &*self.session.read().unwrap() {
            Session::Local(service) => service.get().is_some_and(|vault| vault.is_unlocked()),
            Session::Remote(remote) => remote.unlocked(),
        }
    }

    /// Claim the right to run the save-before-close handshake.
    ///
    /// True the first time and false afterwards, so the close that follows a
    /// completed flush is not intercepted a second time and turned into a
    /// window that will not shut.
    pub fn begin_closing(&self) -> bool {
        !self.shell.closing.swap(true, Ordering::SeqCst)
    }

    /// Mark the close about to be asked for as a quit, not a hide.
    ///
    /// The tray's Quit closes the window the same way its close button does,
    /// so that quitting saves and locks through the one handshake -- and so,
    /// without this, Quit was answered by hiding a window that was usually
    /// hidden already, and nothing happened at all.
    /// Never cleared: once asked, the process goes, if only by the close
    /// handler's own fallback.
    pub fn quit(&self) {
        self.shell.quitting.store(true, Ordering::SeqCst);
    }

    pub fn is_quitting(&self) -> bool {
        self.shell.quitting.load(Ordering::SeqCst)
    }

    /// Whether the app is on its way out: told to quit, or its main window is
    /// closing rather than hiding.
    pub fn is_going(&self) -> bool {
        self.is_quitting() || self.shell.closing.load(Ordering::SeqCst)
    }
}
