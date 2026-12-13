//! Processes on Linux, macOS, iOS and Android. What only Linux's kernel has
//! (Android's is the same one, and an app there starts no process) is in
//! `linux`.

use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{end_with_parent, without_inherited_files};

#[cfg(not(target_os = "linux"))]
pub fn end_with_parent(command: &mut Command) -> &mut Command {
    command
}

#[cfg(not(target_os = "linux"))]
pub fn without_inherited_files(command: &mut Command) -> &mut Command {
    command
}

pub fn without_console(command: &mut Command) -> &mut Command {
    command
}

pub fn in_own_group(command: &mut Command) -> &mut Command {
    command.process_group(0)
}

pub fn end_group(child: &mut Child) {
    // A group is named by the id of its first process, and killed by that
    // id made negative.
    if let Ok(group) = i32::try_from(child.id()) {
        // SAFETY: a plain system call; the worst a stale id can do is fail.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    let _ = child.kill();
}

pub fn is_running(pid: u32) -> Option<bool> {
    // Zero and the negatives are groups, not processes.
    let Some(pid) = i32::try_from(pid).ok().filter(|pid| *pid > 0) else { return Some(false) };
    // SAFETY: signal 0 checks for the process without sending anything.
    let found = unsafe { libc::kill(pid, 0) } == 0;
    Some(found || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

pub fn is_root() -> bool {
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

pub fn keep_memory_private() {
    #[cfg(target_os = "linux")]
    linux::not_dumpable();
    let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: a plain system call that reads one struct.
    unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn gone(pid: u32) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if is_running(pid) == Some(false) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn a_process_that_has_gone_is_not_running() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(gone(pid));
        // No process has these: Linux's highest id is far below the first,
        // and the others are groups.
        for pid in [i32::MAX as u32 - 1, u32::MAX, 0] {
            assert_eq!(is_running(pid), Some(false), "{pid}");
        }
    }

    #[test]
    fn a_group_is_ended_with_what_it_started() {
        let dir = tempfile::tempdir().unwrap();
        let helper = dir.path().join("helper");
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 60 & echo $! > \"$0.new\"; mv \"$0.new\" \"$0\"; wait"]);
        let mut child = in_own_group(command.arg(&helper)).spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while !helper.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let helper: u32 = std::fs::read_to_string(&helper).unwrap().trim().parse().unwrap();
        assert_eq!(is_running(helper), Some(true));

        end_group(&mut child);
        child.wait().unwrap();

        assert!(gone(helper), "the helper outlived the group");
    }
}
