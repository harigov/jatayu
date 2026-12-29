//! What decides who can get in and what leaves, as events: written where each
//! is decided, whether it worked or not (`note_security`).

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Activity, ActivityKind, ActivityOutcome};
use crate::id::ActivityId;

/// One of them. The words are here, so every place that raises one says it the
/// same way; what it is about (a device's name, an address) is the detail the
/// caller gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SecurityEvent {
    Unlocked,
    UnlockedByItself,
    UnlockedByDevice,
    WrongPassword,
    WrongRecoveryCode,
    PasswordChanged,
    PasswordReset,
    RecoveryCodeMade,
    RecoveryCodeRemoved,
    OpensByItselfOn,
    OpensByItselfOff,
    AutoLockChanged,
    DeviceConnected,
    DeviceRemoved,
    BrowserSignedIn,
    DeviceUnlockOn,
    DeviceUnlockOff,
    PhoneAdded,
    PhoneRemoved,
    SharingOn,
    SharingOff,
    WebAccessOn,
    WebAccessOff,
    RemoteUnlockOn,
    RemoteUnlockOff,
    ToolAccessOn,
    ToolAccessOff,
    ToolKeyMade,
    ToolMayDelete,
    MailAccessChanged,
    Exported,
    Imported,
    Restored,
    BackupChanged,
    AccountAdded,
    AccountChanged,
    AccountRemoved,
    ConnectionAdded,
    ConnectionChanged,
    ConnectionRemoved,
    AiKeyChanged,
    AiKeyRemoved,
    ActivityCleared,
    ActivityShortened,
    /// One a later version holds.
    #[serde(other)]
    Other,
}

impl SecurityEvent {
    /// What happened, as a sentence without its full stop.
    pub fn words(self) -> &'static str {
        match self {
            SecurityEvent::Unlocked => "Unlocked with the password",
            SecurityEvent::UnlockedByItself => "Opened without a password, from the key kept here",
            SecurityEvent::UnlockedByDevice => "Unlocked with the device’s own lock",
            SecurityEvent::WrongPassword => "A wrong password was tried",
            SecurityEvent::WrongRecoveryCode => "A wrong recovery code was tried",
            SecurityEvent::PasswordChanged => "Changed the password",
            SecurityEvent::PasswordReset => "Set a new password with the recovery code",
            SecurityEvent::RecoveryCodeMade => "Made a new recovery code",
            SecurityEvent::RecoveryCodeRemoved => "Removed the recovery code",
            SecurityEvent::OpensByItselfOn => "Turned on opening without a password",
            SecurityEvent::OpensByItselfOff => "Turned off opening without a password",
            SecurityEvent::AutoLockChanged => "Changed when Jatayu locks",
            SecurityEvent::DeviceConnected => "Connected a device",
            SecurityEvent::DeviceRemoved => "Removed a device",
            SecurityEvent::BrowserSignedIn => "Signed in from a browser",
            SecurityEvent::DeviceUnlockOn => "Let a device unlock with its own lock",
            SecurityEvent::DeviceUnlockOff => "Stopped a device unlocking with its own lock",
            SecurityEvent::PhoneAdded => "Added a phone or browser for notifications",
            SecurityEvent::PhoneRemoved => "Removed a phone or browser from notifications",
            SecurityEvent::SharingOn => "Turned on connecting other devices",
            SecurityEvent::SharingOff => "Turned off connecting other devices",
            SecurityEvent::WebAccessOn => "Turned on web access",
            SecurityEvent::WebAccessOff => "Turned off web access",
            SecurityEvent::RemoteUnlockOn => "Let other devices unlock Jatayu",
            SecurityEvent::RemoteUnlockOff => "Stopped other devices unlocking Jatayu",
            SecurityEvent::ToolAccessOn => "Turned on access for other AI tools",
            SecurityEvent::ToolAccessOff => "Turned off access for other AI tools",
            SecurityEvent::ToolKeyMade => "Made a key for another AI tool",
            SecurityEvent::ToolMayDelete => "Changed whether other AI tools may delete",
            SecurityEvent::MailAccessChanged => "Changed what AI may do with a mail account",
            SecurityEvent::Exported => "Exported your data",
            SecurityEvent::Imported => "Imported data",
            SecurityEvent::Restored => "Restored from a backup",
            SecurityEvent::BackupChanged => "Changed where backups go",
            SecurityEvent::AccountAdded => "Added an account",
            SecurityEvent::AccountChanged => "Changed an account",
            SecurityEvent::AccountRemoved => "Removed an account",
            SecurityEvent::ConnectionAdded => "Added a connection",
            SecurityEvent::ConnectionChanged => "Changed a connection",
            SecurityEvent::ConnectionRemoved => "Removed a connection",
            SecurityEvent::AiKeyChanged => "Changed the AI provider or its key",
            SecurityEvent::AiKeyRemoved => "Removed an AI provider’s key",
            SecurityEvent::ActivityCleared => "Cleared activity",
            SecurityEvent::ActivityShortened => "Changed how long activity is kept",
            SecurityEvent::Other => "Changed something about security",
        }
    }

    /// One that did not get in.
    pub fn is_refusal(self) -> bool {
        matches!(self, SecurityEvent::WrongPassword | SecurityEvent::WrongRecoveryCode)
    }

    /// Its row.
    pub fn row(self, device: &str, detail: &str, ok: bool, at: Timestamp) -> Activity {
        let mut row = Activity::new(ActivityKind::Security, at, self.words())
            .on_device(device)
            .with_detail(detail);
        row.weighty = true;
        row.source = "security".into();
        if self.is_refusal() || !ok {
            row.outcome = ActivityOutcome::Failed;
        }
        row
    }
}

/// One that happened while nothing could be sealed: which, when and on what
/// device, and nothing else. It waits in the clear beside the vault's header
/// until the next unlock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldEvent {
    /// Its row's, so that one written twice -- the program stopped between
    /// writing it and forgetting the file -- is one row.
    #[serde(default)]
    pub id: ActivityId,
    pub at: Timestamp,
    pub event: SecurityEvent,
    #[serde(default)]
    pub device: String,
    #[serde(default = "yes")]
    pub ok: bool,
    /// How many times in a row, for wrong passwords.
    #[serde(default = "one")]
    pub times: u32,
}

fn yes() -> bool {
    true
}

fn one() -> u32 {
    1
}

impl HeldEvent {
    pub fn new(event: SecurityEvent, device: &str, ok: bool, at: Timestamp) -> Self {
        Self { id: ActivityId::new(), at, event, device: device.into(), ok, times: 1 }
    }

    pub fn row(&self) -> Activity {
        let detail = match self.times {
            0 | 1 => String::new(),
            n => format!("{n} times"),
        };
        let mut row = self.event.row(&self.device, &detail, self.ok, self.at);
        row.id = self.id;
        row
    }
}

/// The most that wait. Past this the oldest wrong passwords go first, so a
/// long guess does not push out a device that was connected.
pub const MAX_HELD: usize = 64;

/// Add `event` to `held`: a wrong password within five minutes of the last one
/// on the same device is counted on it.
pub fn hold(held: &mut Vec<HeldEvent>, event: HeldEvent) {
    if event.event.is_refusal()
        && let Some(last) = held.last_mut()
        && last.event == event.event
        && last.device == event.device
        && event.at.duration_since(last.at).as_secs() < 300
    {
        last.times = last.times.saturating_add(event.times);
        return;
    }
    held.push(event);
    while held.len() > MAX_HELD {
        let drop = held.iter().position(|h| h.event.is_refusal()).unwrap_or(0);
        held.remove(drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(event: SecurityEvent, second: i64) -> HeldEvent {
        let at = Timestamp::from_second(1_798_000_000 + second).unwrap();
        HeldEvent::new(event, "hari-laptop", true, at)
    }

    #[test]
    fn guesses_in_a_row_are_one_event_that_counts_them() {
        let mut all = Vec::new();
        for s in 0..20 {
            hold(&mut all, held(SecurityEvent::WrongPassword, s));
        }
        hold(&mut all, held(SecurityEvent::WrongPassword, 2_000));
        assert_eq!(all.iter().map(|h| h.times).collect::<Vec<_>>(), [20, 1]);
        let row = all[0].row();
        assert!(row.failed());
        assert_eq!(row.detail, "20 times");
    }

    #[test]
    fn guesses_never_push_out_what_is_not_one() {
        let mut all = vec![held(SecurityEvent::DeviceConnected, 0)];
        for n in 1..200 {
            hold(&mut all, held(SecurityEvent::WrongPassword, n * 1_000));
        }
        assert_eq!(all.len(), MAX_HELD);
        assert_eq!(all[0].event, SecurityEvent::DeviceConnected);
    }
}
