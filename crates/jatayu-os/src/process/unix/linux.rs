//! What Linux's kernel can be asked about processes and no other's can.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

pub fn end_with_parent(command: &mut Command) -> &mut Command {
    let parent = std::process::id();
    // SAFETY: two system calls between fork and exec, neither of which
    // allocates or takes a lock.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong, 0, 0, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            // The parent may have gone between the fork and the call above,
            // and then nothing would ever be sent.
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        })
    }
}

pub fn without_inherited_files(command: &mut Command) -> &mut Command {
    // SAFETY: one system call between fork and exec, which allocates nothing.
    unsafe {
        command.pre_exec(|| {
            // Closed at the exec rather than now, so that `Command` can still
            // say through its own pipe that the program did not start. A
            // kernel too old for this leaves them open, which is what there
            // was before.
            libc::syscall(libc::SYS_close_range, 3, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC);
            Ok(())
        })
    }
}

/// No core file, whatever the limit says, and no `ptrace` by another process
/// of the same user.
pub fn not_dumpable() {
    // SAFETY: a plain system call with constant arguments.
    unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0 as libc::c_ulong, 0, 0, 0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_is_killed_when_the_thread_that_started_it_ends() {
        use std::os::unix::process::ExitStatusExt;
        let mut child = std::thread::spawn(|| {
            end_with_parent(Command::new("sleep").arg("60")).spawn().unwrap()
        })
        .join()
        .unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGKILL));
    }

    #[test]
    fn a_child_is_handed_none_of_the_files_this_one_was() {
        use std::os::fd::AsRawFd;
        let dir = tempfile::tempdir().unwrap();
        let seen = dir.path().join("seen");
        // As an AppImage's runtime leaves its pipe: open across an exec.
        let held = std::fs::File::create(dir.path().join("held")).unwrap();
        // SAFETY: a descriptor this test owns.
        assert_eq!(unsafe { libc::fcntl(held.as_raw_fd(), libc::F_SETFD, 0) }, 0);
        let list = |command: &mut Command| {
            let script = format!("ls -l /proc/$$/fd > '{}'", seen.display());
            assert!(command.args(["-c", &script]).spawn().unwrap().wait().unwrap().success());
            std::fs::read_to_string(&seen).unwrap()
        };
        assert!(list(&mut Command::new("/bin/sh")).contains("held"));
        assert!(!list(without_inherited_files(&mut Command::new("/bin/sh"))).contains("held"));
    }
}
