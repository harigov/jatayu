//! The one error type this crate returns, and the [`Result`] alias over it.
//!
//! Flat rather than nested per domain, and deliberately: a caller almost never
//! wants to know *which* layer failed, it wants to know whether to ask for a
//! password, show a conflict, or say something went wrong. The variants are
//! therefore named after what the reader must do about them -- [`Error::Locked`],
//! [`Error::Conflict`], [`Error::BadPassword`] -- rather than after where they
//! were raised.

use std::path::PathBuf;

/// Every fallible operation in the Jatayu core returns this error.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Jatayu is locked. Unlock it and try again.")]
    Locked,

    #[error("That password didn’t work.")]
    BadPassword,

    #[error("There’s already a vault at {0}.")]
    AlreadyInitialised(PathBuf),

    #[error("There’s no vault at {0}.")]
    NoVault(PathBuf),

    #[error(
        "{}",
        if *found < *supported {
            "This vault is from before Jatayu 1.0 and can’t be opened."
        } else {
            "A newer Jatayu made this vault. Update Jatayu to open it."
        }
    )]
    UnsupportedVaultVersion { found: u32, supported: u32 },

    #[error("This Jatayu can’t open a vault kept in {0:?}. Update Jatayu.")]
    UnknownBackend(String),

    #[error("This Jatayu can’t read how this vault is encrypted ({0}). Update Jatayu.")]
    UnknownCipher(String),

    #[error("That {} is no longer here. It may have been deleted.", plain(.kind))]
    NotFound { kind: &'static str, id: String },

    #[error("Couldn’t read this. It’s damaged, or the key is wrong. Try restoring a backup.")]
    Decrypt,

    #[error("This vault can’t do that: {0}.")]
    Unsupported(&'static str),

    #[error("{holder} has your vault open, so you can’t save here. Close it and try again.")]
    VaultInUse { holder: String },

    #[error("This {} changed somewhere else. Open it again.", plain(.kind))]
    Conflict { kind: &'static str },

    #[error("{0}")]
    Invalid(String),

    /// A caller has enqueued too many mail ops this turn, or this minute --
    /// see `jatayu_service::Service::check_mail_rate_limit`, the one
    /// place this is ever constructed. Its own variant rather than another
    /// [`Error::Invalid`], so the distinct code survives the trip from a
    /// `jatayu_assistant::tools::ToolContext::mail_rate_limit` hook, through
    /// `jatayu_assistant::tools::dispatch`, to the command layer that turns
    /// this into `codes::RATE_LIMITED` rather than `codes::INVALID` --
    /// which matters to a model reading the refusal exactly as much as a
    /// person does: "slow down" and "that was wrong" are different things
    /// to do next.
    #[error("Too many mail actions. {0}")]
    RateLimited(String),

    /// A person's share of the server's models is used up for the month.
    /// Built only by the shared door on a multi-user server
    /// ([`crate::usage::QuotaReached`]); the text already carries the
    /// `quota_reached:` mark and a plain sentence, so it is shown as it is.
    #[error("{0}")]
    QuotaReached(String),

    #[error("Couldn’t read or write {path}. {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error(transparent)]
    RawIo(#[from] std::io::Error),

    #[error("Couldn’t read some of your data. {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Couldn’t read or write your vault. {0}")]
    Backend(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// What a [`Error::NotFound`] or [`Error::Conflict`] kind is called on screen.
fn plain(kind: &str) -> &str {
    match kind {
        "blob" | "body" | "pack" => "file",
        "queue entry" => "item",
        "standing request" => "request",
        "memory topic" => "memory",
        other => other,
    }
}

impl Error {
    /// Attach a path to an [`std::io::Error`] for a much friendlier message.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io { path: path.into(), source }
    }

    pub fn not_found(kind: &'static str, id: impl std::fmt::Display) -> Self {
        Error::NotFound { kind, id: id.to_string() }
    }

    pub fn backend<E>(e: E) -> Self
    where
        E: std::error::Error + Send + Sync + 'static,
    {
        Error::Backend(Box::new(e))
    }

    /// Stable machine-readable code, surfaced to the UI so it can react to
    /// e.g. `locked` without string-matching human prose.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Locked => "locked",
            Error::BadPassword => "bad_password",
            Error::AlreadyInitialised(_) => "already_initialised",
            Error::NoVault(_) => "no_vault",
            Error::UnsupportedVaultVersion { .. } => "unsupported_version",
            Error::UnknownBackend(_) => "unknown_backend",
            Error::UnknownCipher(_) => "unknown_cipher",
            Error::NotFound { .. } => "not_found",
            Error::Decrypt => "decrypt_failed",
            Error::Unsupported(_) => "unsupported",
            Error::VaultInUse { .. } => "vault_in_use",
            Error::Conflict { .. } => "conflict",
            Error::Invalid(_) => "invalid",
            // Matches `jatayu_service::error::codes::RATE_LIMITED`
            // exactly -- see `Error::RateLimited`'s own doc for why that
            // has to be true.
            Error::RateLimited(_) => "rate_limited",
            Error::QuotaReached(_) => "quota_reached",
            Error::Io { .. } | Error::RawIo(_) => "io",
            Error::Serde(_) => "serde",
            Error::Backend(_) => "backend",
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
