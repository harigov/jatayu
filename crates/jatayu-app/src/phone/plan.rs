//! Pure decisions for the phone's background and scheduling paths. Kept
//! outside the mobile-only modules so Linux tests compile and check them.

use jatayu_service::error::codes;

/// Which path a background pass takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PassPath {
    /// The app is already looking at a remote vault: use its client.
    RemoteSession,
    /// A vault this phone keeps itself: run a service pass.
    Local,
    /// iOS, no local vault, no live session: resume the saved pairing
    /// headlessly for this pass only.
    Headless,
    /// Nothing to do (or not safe/possible to do).
    Skip,
}

/// Decide a background pass's path. Order matters: a live remote session
/// wins; a local vault comes next; a headless remote resume is iOS-only and
/// needs protected data, something to send, and no deliberate disconnect.
pub(crate) fn pass_path(
    has_remote_session: bool,
    has_local_vault: bool,
    is_ios: bool,
    protected_data: bool,
    disconnected: bool,
    sends: bool,
) -> PassPath {
    if has_remote_session {
        return if sends { PassPath::RemoteSession } else { PassPath::Skip };
    }
    if has_local_vault {
        return PassPath::Local;
    }
    if !is_ios || !protected_data || disconnected || !sends {
        return PassPath::Skip;
    }
    PassPath::Headless
}

/// What `reschedule` decides the native side should be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WakeChoice {
    pub at: Option<i64>,
    pub overnight: bool,
    pub cancel: bool,
}

/// The wake wanted is the earlier of the local vault's next wake and one hour
/// from now when the phone has something of its own to send: Health, a
/// calendar or the contacts. Wakes for that alone never ask for the overnight
/// processing task (it needs power, so the phone is locked and none of them can
/// be read). With nothing wanted, cancel.
pub(crate) fn reschedule(
    local_active: bool,
    local_at: Option<i64>,
    sends: bool,
    now_secs: i64,
) -> WakeChoice {
    let send_at = sends.then_some(now_secs.saturating_add(3600));
    match (local_active.then_some(local_at), send_at) {
        (Some(local_at), Some(send_at)) => {
            let at = local_at.map(|local| local.min(send_at));
            WakeChoice { at, overnight: true, cancel: false }
        }
        (Some(local_at), None) => WakeChoice { at: local_at, overnight: true, cancel: false },
        (None, Some(at)) => WakeChoice { at: Some(at), overnight: false, cancel: false },
        (None, None) => WakeChoice { at: None, overnight: false, cancel: true },
    }
}

/// Whether reaching the vault, with no session, means resuming the pairing
/// with `server` (`PhoneConfig::server`, `here…` for a vault of this phone's
/// own). A vault this phone is using comes first: what was last synced may
/// still name the computer it has just left.
pub(crate) fn resumes(has_local_vault: bool, server: &str) -> bool {
    !has_local_vault && !server.is_empty() && !server.starts_with("here")
}

/// Whether a connection being made should send the device key and clear a
/// deliberate Disconnect: always on a desktop; on a phone only in front.
pub(crate) fn attach_unlocks(mobile: bool, foreground: bool) -> bool {
    !mobile || foreground
}

/// Errors that a background pass should not write on the settings page:
/// a locked vault or phone, or a keychain that cannot be read while locked.
pub(crate) fn quiet_error(code: &str) -> bool {
    matches!(code, codes::LOCKED | "no_keychain")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_prefers_a_live_remote_then_a_local_vault_then_a_headless_ios_resume() {
        assert_eq!(pass_path(true, false, true, true, false, true), PassPath::RemoteSession);
        assert_eq!(pass_path(true, false, true, true, false, false), PassPath::Skip);
        assert_eq!(pass_path(false, true, false, false, false, false), PassPath::Local);
        assert_eq!(pass_path(false, true, true, true, true, true), PassPath::Local);
        assert_eq!(pass_path(false, false, true, true, false, true), PassPath::Headless);
        assert_eq!(pass_path(false, false, false, true, false, true), PassPath::Skip, "Android");
        assert_eq!(
            pass_path(false, false, true, false, false, true),
            PassPath::Skip,
            "protected data unavailable"
        );
        assert_eq!(
            pass_path(false, false, true, true, true, true),
            PassPath::Skip,
            "disconnected on purpose"
        );
        assert_eq!(
            pass_path(false, false, true, true, false, false),
            PassPath::Skip,
            "nothing sent"
        );
    }

    #[test]
    fn sending_wakes_hourly_without_overnight_and_local_wakes_win_if_earlier() {
        let now = 1_000_000;
        assert_eq!(
            reschedule(false, None, true, now),
            WakeChoice { at: Some(now + 3600), overnight: false, cancel: false }
        );
        assert_eq!(
            reschedule(false, None, false, now),
            WakeChoice { at: None, overnight: false, cancel: true }
        );
        let local_at = Some(now + 600);
        assert_eq!(
            reschedule(true, local_at, true, now),
            WakeChoice { at: local_at, overnight: true, cancel: false }
        );
        assert_eq!(
            reschedule(true, Some(now + 7200), true, now),
            WakeChoice { at: Some(now + 3600), overnight: true, cancel: false }
        );
        assert_eq!(
            reschedule(true, None, false, now),
            WakeChoice { at: None, overnight: true, cancel: false }
        );
    }

    #[test]
    fn a_vault_of_this_phones_own_is_reached_before_an_old_pairing() {
        assert!(resumes(false, "computer"));
        assert!(!resumes(true, "computer"), "just left, and not yet synced since");
        assert!(!resumes(false, "here:vault"));
        assert!(!resumes(false, ""), "never synced");
    }

    #[test]
    fn only_a_foreground_phone_attach_sends_the_device_key() {
        assert!(attach_unlocks(false, false), "a desktop is always at the person's desk");
        assert!(attach_unlocks(true, true));
        assert!(!attach_unlocks(true, false));
    }

    #[test]
    fn locked_and_keychain_errors_are_quiet_and_protocol_errors_are_not() {
        assert!(quiet_error(codes::LOCKED));
        assert!(quiet_error("no_keychain"));
        assert!(!quiet_error("protocol"));
        assert!(!quiet_error(codes::NETWORK));
    }
}
