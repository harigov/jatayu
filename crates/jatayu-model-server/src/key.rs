//! The one key a program sends, kept in a file only its owner can read. Outside any
//! vault, whose backups it would end up in.

use jatayu_models::error::{CommandError, CommandResult, codes};
use rand::RngCore;
use std::path::{Path, PathBuf};

fn path(dir: &Path) -> PathBuf {
    dir.join("model-server.key")
}

/// The key kept in `dir`, made if there is none yet.
pub fn kept_key(dir: &Path) -> CommandResult<String> {
    match std::fs::read_to_string(path(dir)) {
        Ok(key) if !key.trim().is_empty() => Ok(key.trim().to_string()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(CommandError::new(
            codes::IO,
            format!("Could not read the model server’s key: {e}."),
        )),
        _ => new_key(dir),
    }
}

/// A new key, kept in `dir` in place of the one before, which is then no good.
pub fn new_key(dir: &Path) -> CommandResult<String> {
    use base64::Engine;
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let key = format!("jatayu-{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes));
    std::fs::create_dir_all(dir)
        .map_err(|e| jatayu_core::Error::io(dir, e))
        .and_then(|()| {
            let tag = jatayu_core::fsutil::unique_tag();
            jatayu_core::fsutil::write_atomic_private(&path(dir), key.as_bytes(), &tag)
        })
        .map_err(|e| {
            CommandError::new(codes::IO, format!("Could not keep the model server’s key: {e}."))
        })?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_made_once_and_replaced_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("made");
        let key = kept_key(&home).unwrap();
        assert!(key.starts_with("jatayu-") && key.len() > 40, "{key}");
        assert_eq!(kept_key(&home).unwrap(), key);
        let newer = new_key(&home).unwrap();
        assert_ne!(newer, key);
        assert_eq!(kept_key(&home).unwrap(), newer);
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_can_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        kept_key(dir.path()).unwrap();
        let mode = std::fs::metadata(path(dir.path())).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
