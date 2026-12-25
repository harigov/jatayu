//! What the program hosting the service can do at all. The interfaces it
//! hands in beside this are in `jatayu_service::host`.

use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::error::{CommandError, CommandResult, codes};

/// What this host can do at all. The service refuses what it cannot with a
/// sentence that says so ([`refuse_unless`]), and the interface, which reads
/// it from the shell's `Bootstrap`, does not offer it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// Start other programs: tool servers over `stdio`, `sd-cli`, `pg_dump`,
    /// a credential helper. iOS allows none.
    pub run_programs: bool,
    /// Drive a browser of its own for the assistant (`jatayu_service::browser`).
    pub drive_browser: bool,
    /// Open a page in a browser nobody sees, to read what a site refuses a
    /// plain request (`jatayu_service::browser::reader`): the browser above on
    /// a computer, the phone's own web view on a phone. An older shell does
    /// not say, and cannot.
    #[serde(default)]
    pub read_in_browser: bool,
    /// Download and run models on this device: speech, decisions, pictures.
    pub local_models: bool,
    /// Record a meeting and write its notes.
    pub record_meetings: bool,
    /// Serve this vault to other devices: sharing, web access, MCP.
    pub serve_others: bool,
}

impl Capabilities {
    /// A computer: everything, as the desktop, the server and the command
    /// line always had.
    pub const FULL: Self = Self {
        run_programs: true,
        drive_browser: true,
        read_in_browser: true,
        local_models: true,
        record_meetings: true,
        serve_others: true,
    };

    /// A phone holding its own vault.
    pub const PHONE: Self = Self {
        run_programs: false,
        drive_browser: false,
        read_in_browser: true,
        local_models: false,
        record_meetings: false,
        serve_others: false,
    };

    /// Whether this host is a phone holding its own vault, whose own window
    /// may do what only a phone does (connect the phone's health data).
    pub fn is_phone(&self) -> bool {
        *self == Self::PHONE
    }
}

impl Default for Capabilities {
    fn default() -> Self {
        Self::FULL
    }
}

static CAPABILITIES: RwLock<Capabilities> = RwLock::new(Capabilities::FULL);

/// Say what this host can do. Called once by the host, at start, before
/// anything asks.
pub fn set_capabilities(capabilities: Capabilities) {
    *CAPABILITIES.write().unwrap_or_else(|e| e.into_inner()) = capabilities;
}

/// What this host can do.
pub fn capabilities() -> Capabilities {
    *CAPABILITIES.read().unwrap_or_else(|e| e.into_inner())
}

/// `Ok` when `can`; otherwise the one sentence every refusal of this kind
/// uses: "<what> isn't available on this device."
pub fn refuse_unless(can: bool, what: &str) -> CommandResult<()> {
    if can {
        Ok(())
    } else {
        Err(CommandError::new(
            codes::UNSUPPORTED,
            format!("{what} isn’t available on this device."),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_names_what_and_why() {
        assert!(refuse_unless(true, "Recording a meeting").is_ok());
        let no = refuse_unless(false, "Recording a meeting").unwrap_err();
        assert_eq!(no.code, codes::UNSUPPORTED);
        assert_eq!(no.message, "Recording a meeting isn’t available on this device.");
    }

    #[test]
    fn capabilities_cross_the_wire_in_camel_case() {
        let json = serde_json::to_value(Capabilities::PHONE).unwrap();
        assert_eq!(json["runPrograms"], false);
        assert_eq!(json["serveOthers"], false);
    }
}
