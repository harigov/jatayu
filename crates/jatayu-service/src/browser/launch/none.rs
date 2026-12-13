//! Starting a browser where this does not yet know how. What there is to
//! find, and what to say about it, is in `launch.rs`.

use std::path::{Path, PathBuf};

use super::Launched;

/// A browser that cannot be started is not worth looking for.
pub fn installed() -> Option<PathBuf> {
    None
}

pub fn launch(_executable: &Path, _proxy: std::net::SocketAddr) -> Result<Launched, String> {
    Err("controlling a browser is not available on this platform yet".into())
}

pub fn launch_in(
    _executable: &Path,
    _proxy: std::net::SocketAddr,
    _scratch: Option<PathBuf>,
) -> Result<Launched, String> {
    Err("controlling a browser is not available on this platform yet".into())
}

pub fn supported() -> bool {
    false
}
