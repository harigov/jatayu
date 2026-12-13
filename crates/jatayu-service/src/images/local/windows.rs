//! The image engine on Windows.

use std::process::Command;

pub(super) const BIN: &str = "sd-cli.exe";

/// Windows keeps its own: a process there needs `SystemRoot` and more to load
/// a DLL at all, and a server holding several people is not run on it.
pub(super) fn limit_environment(_cmd: &mut Command) {}
