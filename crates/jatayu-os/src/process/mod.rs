//! Processes: how a child is started and ended, whether one is still there,
//! and what this one is.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;
#[cfg(windows)]
pub use windows::{Inheritable, inheritable};

use std::process::{Child, Command};

/// Start `command` without a console window of its own. Only Windows opens
/// one, for a command-line program that an application with no console
/// starts: it flashes up over the app, and closing it ends the program.
pub fn without_console(command: &mut Command) -> &mut Command {
    platform::without_console(command)
}

/// Start `command` at the head of a process group of its own, so that it and
/// everything it starts can be ended together, with [`end_group`], and so
/// that what ends this process's group spares it.
pub fn in_own_group(command: &mut Command) -> &mut Command {
    platform::in_own_group(command)
}

/// Have `command` killed when the thread that starts it ends, however it
/// ends: for a helper that must not be left running, with what it holds in
/// memory, by an app or a server that crashed.
///
/// The *thread*, which is how Linux has it: start such a child from one that
/// lives as long as the child should, never from a pool that retires its idle
/// threads. Only Linux can be asked this; elsewhere the child runs on, and
/// has to notice for itself that nobody is at the other end of its pipe.
pub fn end_with_parent(command: &mut Command) -> &mut Command {
    platform::end_with_parent(command)
}

/// Give `command` none of the files and pipes this process has open, beyond
/// its standard three: for a process started to outlive this one. Rust opens
/// its own files so that a child does not get them; this is for those that
/// were handed to this process. Only Linux can be asked.
pub fn without_inherited_files(command: &mut Command) -> &mut Command {
    platform::without_inherited_files(command)
}

/// End `child` and everything it started, at once. `child` must have been
/// started [`in_own_group`]; where there are no groups only it is ended.
/// Reaping it is still the caller's.
pub fn end_group(child: &mut Child) {
    platform::end_group(child);
}

/// Whether a process with this id is running now -- anybody's: one that may
/// not be signalled is still there. `None` where that cannot be asked.
pub fn is_running(pid: u32) -> Option<bool> {
    platform::is_running(pid)
}

/// Whether this process is run by the system's administrator, root.
pub fn is_root() -> bool {
    platform::is_root()
}

/// Keep what is in this process's memory out of a crash: no core file is
/// written, and on Linux no other process of the same user may read it.
pub fn keep_memory_private() {
    platform::keep_memory_private();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_running() {
        assert_ne!(is_running(std::process::id()), Some(false));
    }
}
