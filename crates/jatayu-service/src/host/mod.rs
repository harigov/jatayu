//! What the program hosting this service provides.
//!
//! The service runs in four hosts: the desktop app, the phone app, the
//! server (`jatayu serve`, the Docker image) and the command line. Most of
//! what differs between operating systems is a module per system, picked once
//! ("Platforms: the convention" in `docs/plans/architecture-review.md`). What
//! differs between *hosts* -- the Linux desktop and the Linux server are one
//! system and still differ -- is an interface the host hands in once, at
//! start, and these are they:
//!
//! - [`pages`]: drawing an HTML page as a picture and printing one as a PDF.
//!   Headless Chrome on a computer, the phone's own web view on a phone.
//! - [`folders`]: a folder the person picked through the system, as a backup
//!   destination. Android's document tree.
//! - [`Capabilities`]: what this host can do at all.
//!
//! Each is process-wide, like [`crate::infer::enable_parse`], because each is
//! a fact about the program rather than about a vault. Each has a default,
//! which is what the desktop, the server and the command line always did, so
//! only the phone shell sets anything. See `docs/plans/phone-own-vault.md`.

pub mod folders;
pub mod pages;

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
    /// Drive a browser of its own for the assistant (`crate::browser`).
    pub drive_browser: bool,
    /// Download and run models on this device: speech, decisions, pictures.
    pub local_models: bool,
    /// Record a meeting and write its notes.
    pub record_meetings: bool,
    /// Serve this vault to other devices: sharing, web access, MCP.
    pub serve_others: bool,
    /// Run the assistant as a bot on the person's Matrix server.
    pub chat_bot: bool,
}

impl Capabilities {
    /// A computer: everything, as the desktop, the server and the command
    /// line always had.
    pub const FULL: Self = Self {
        run_programs: true,
        drive_browser: true,
        local_models: true,
        record_meetings: true,
        serve_others: true,
        chat_bot: true,
    };

    /// A phone holding its own vault.
    pub const PHONE: Self = Self {
        run_programs: false,
        drive_browser: false,
        local_models: false,
        record_meetings: false,
        serve_others: false,
        chat_bot: false,
    };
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
            format!("{what} isn't available on this device."),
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
        assert_eq!(no.message, "Recording a meeting isn't available on this device.");
    }

    #[test]
    fn capabilities_cross_the_wire_in_camel_case() {
        let json = serde_json::to_value(Capabilities::PHONE).unwrap();
        assert_eq!(json["runPrograms"], false);
        assert_eq!(json["chatBot"], false);
    }
}
