//! The two ways a repository sits in a folder, and telling them apart.
//!
//! A computer keeps each object at its own path, `chunks/3f/3f9a…`. A folder
//! an Android phone was handed holds no folders of its own making, so the
//! phone keeps one file for each, `chunks%2F3f%2F3f9a…`
//! ([`super::phonefolder`]). Both targets read either, so copies made on one
//! can be brought back on the other. Neither writes into the other's: half a
//! repository in each layout would be one that neither could read whole.

use super::target::TargetError;

/// The name a backup's `name` is stored under in a flat folder. `%` is
/// escaped first, so the `%` that `/` becomes is not escaped again, and the
/// result holds no `/`.
pub(super) fn flat_name(name: &str) -> String {
    name.replace('%', "%25").replace('/', "%2F")
}

/// The backup's name for a stored name, or `None` when the stored name is not
/// one [`flat_name`] would make. Read once from left to right, so `%252F`
/// comes back as `%2F` and not as `/`.
pub(super) fn plain_name(stored: &str) -> Option<String> {
    let mut out = String::with_capacity(stored.len());
    let mut rest = stored;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let escape = &rest[at..];
        if let Some(after) = escape.strip_prefix("%25") {
            out.push('%');
            rest = after;
        } else {
            rest = escape.strip_prefix("%2F")?;
            out.push('/');
        }
    }
    out.push_str(rest);
    Some(out)
}

/// Which layouts a folder holds a repository's files in: neither, for one
/// with no backups in it yet.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Holds {
    pub flat: bool,
    pub nested: bool,
}

/// Whether `stored`, a file at the top of a folder, is a chunk or a snapshot
/// kept flat.
pub(super) fn is_flat_object(stored: &str) -> bool {
    stored.starts_with("chunks%2F") || stored.starts_with("snapshots%2F")
}

/// What writing into the other layout is answered with.
pub(super) fn refused(made_by: &str) -> TargetError {
    TargetError::other(format!(
        "This folder holds backups made by {made_by}. Choose another folder."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_never_hold_a_slash() {
        for name in [
            "chunks/3f/3f9a",
            "snapshots/2026-11-14T030512Z.snapshot",
            "jatayu-backup.json",
            "100%",
            "%2F",
            "a%25/b",
            "",
        ] {
            let stored = flat_name(name);
            assert!(!stored.contains('/'), "{stored}");
            assert_eq!(plain_name(&stored).as_deref(), Some(name), "{name:?}");
        }
        assert_eq!(flat_name("chunks/ab"), "chunks%2Fab");
        assert_eq!(flat_name("%2F"), "%252F");
    }

    #[test]
    fn a_stored_name_this_encoding_would_not_make_is_skipped() {
        assert_eq!(plain_name("100%2"), None);
        assert_eq!(plain_name("chunks%20x"), None);
        assert_eq!(plain_name("plain"), Some("plain".to_string()));
    }
}
