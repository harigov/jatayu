//! Whether the screen is locked, asked of whoever on this desktop knows.
//!
//! Every desktop's locker is expected to set logind's `LockedHint`. GNOME and
//! KDE each answer for their own lock screen on the session bus as well, at a
//! name of their own ([`GNOME`], [`KDE`]). A locker that does neither
//! (`swaylock` run bare, say) cannot be seen from here.
//!
//! GNOME's answer covers more than the lock: it is also true of a screen that
//! has only gone dark. Somebody who is away from the keyboard is away either
//! way, so a [`crate::Watcher`] takes that for locked ([`away`]); a [`Lock`]
//! does not.

use std::time::Duration;

use super::{Bus, Logind, gnome};
use crate::{Error, Result};

/// A desktop's own lock screen on the session bus, asked with `GetActive`.
/// The interface is called what the service is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScreenSaver {
    pub(crate) name: &'static str,
    pub(crate) path: &'static str,
}

/// True while the Shell's lock screen is up, and while the screen is dark,
/// locked or not.
pub(crate) const GNOME: ScreenSaver =
    ScreenSaver { name: "org.gnome.ScreenSaver", path: "/org/gnome/ScreenSaver" };

/// KDE's, which answers with its lock screen's state.
pub(crate) const KDE: ScreenSaver =
    ScreenSaver { name: "org.freedesktop.ScreenSaver", path: "/ScreenSaver" };

/// How long since the last input, as KDE's screen saver answers it: in
/// milliseconds, and on X11 only (see the `kde` module).
pub(super) fn kde_idle(session: &mut Bus) -> Result<Duration> {
    let millis: u32 = session.call_for(KDE.name, KDE.path, KDE.name, "GetSessionIdleTime", &())?;
    Ok(Duration::from_millis(u64::from(millis)))
}

/// Whether `saver`, over `session`, or logind says the screen is locked, or,
/// on GNOME, gone dark. An error only when neither answers.
pub(crate) fn away(saver: ScreenSaver, session: &mut Bus, logind: &mut Logind) -> Result<bool> {
    match session.call_for::<_, bool>(saver.name, saver.path, saver.name, "GetActive", &()) {
        Ok(true) => Ok(true),
        Ok(false) => Ok(logind.locked().unwrap_or(false)),
        Err(e) => {
            tracing::debug!(error = %e, name = saver.name, "the screen saver did not answer; asking logind");
            logind.locked()
        }
    }
}

/// The desktop's own lock screen, by `XDG_CURRENT_DESKTOP`: a list
/// (`ubuntu:GNOME`), matched whatever the case. Wayland or X11 is no matter
/// here, unlike for what has focus.
fn saver(desktops: &str) -> Option<ScreenSaver> {
    desktops.split(':').find_map(|desktop| match desktop.trim().to_ascii_lowercase().as_str() {
        "gnome" => Some(GNOME),
        "kde" => Some(KDE),
        _ => None,
    })
}

/// See [`crate::ScreenLock`].
pub(crate) struct Lock {
    saver: Option<ScreenSaver>,
    session: Bus,
    logind: Logind,
}

impl Lock {
    /// Never fails and asks nothing yet: the buses are opened on first use.
    pub(crate) fn new() -> Self {
        let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Self { saver: saver(&desktops), session: Bus::session(), logind: Logind::new() }
    }

    /// logind alone where GNOME is: it sets the hint as it locks, before the
    /// lock screen has come down, and never for a screen gone dark. Its own
    /// answer is for when logind has none. KDE's own is about the lock and
    /// nothing else, so there either will do.
    pub(crate) fn locked(&mut self) -> Result<bool> {
        match self.saver {
            Some(GNOME) => {
                self.logind.locked().or_else(|_| away(GNOME, &mut self.session, &mut self.logind))
            }
            Some(saver) => away(saver, &mut self.session, &mut self.logind),
            None => self.logind.locked(),
        }
    }

    /// GNOME's and KDE's own counts; no other desktop says when asked once.
    pub(crate) fn idle(&mut self) -> Result<Duration> {
        match self.saver {
            Some(GNOME) => gnome::mutter_idle(&mut self.session),
            Some(_) => kde_idle(&mut self.session),
            None => Err(Error::Unavailable(String::from(
                "how long this computer has been idle cannot be asked on this desktop",
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnome_and_kde_are_asked_themselves_and_the_rest_through_logind() {
        assert_eq!(saver("GNOME"), Some(GNOME));
        assert_eq!(saver("ubuntu:GNOME"), Some(GNOME));
        assert_eq!(saver("KDE"), Some(KDE));
        assert_eq!(saver(" kde "), Some(KDE));
        assert_eq!(saver("sway"), None);
        assert_eq!(saver(""), None);
    }
}
