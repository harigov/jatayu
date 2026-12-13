//! Workers need Unix sockets; there is none here.

use std::process::ExitCode;

pub fn main() -> ExitCode {
    eprintln!("local engines in a process of their own are not supported on this platform");
    ExitCode::FAILURE
}
