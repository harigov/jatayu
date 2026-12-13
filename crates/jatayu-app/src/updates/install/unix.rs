//! What Linux and macOS do alike: start the new copy once the old one has
//! closed.

use std::ffi::OsStr;
use std::process::{Command, Stdio};

use super::Finish;

/// Waits for the process `$1` to go, for twenty seconds at most, then becomes
/// the rest of its arguments. Starting the new copy while the old one is
/// still closing would have it turned away as a second launch, or find the
/// vault still locked by the first.
const AFTER: &str = "pid=$1; shift; n=0; \
     while kill -0 \"$pid\" 2>/dev/null && [ $n -lt 100 ]; do sleep 0.2; n=$((n+1)); done; \
     exec \"$@\"";

/// The command that runs `finish` once this process has gone.
pub(super) fn after_this_exits(finish: &Finish) -> Command {
    let mut program: Vec<&OsStr> = vec![finish.program.as_os_str()];
    program.extend(finish.arguments.iter().map(|a| a.as_os_str()));
    after_exit(std::process::id(), &program)
}

pub(super) fn after_exit(old: u32, program: &[&OsStr]) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", AFTER, "jatayu-update"])
        .arg(old.to_string())
        .args(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Out of this process's group, so that what ends one spares the other.
    jatayu_os::process::in_own_group(&mut command);
    // Nothing this app had open goes with it. An AppImage's runtime leaves
    // every process a pipe, and keeps the old file mounted -- and so on the
    // disk -- until the last of them has closed it. A kernel too old for this
    // only leaves it there until the next time the app is closed.
    jatayu_os::process::without_inherited_files(&mut command);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_copy_waits_for_the_old_one_to_close() {
        let dir = tempfile::tempdir().unwrap();
        let done = dir.path().join("done");
        // This process does not end, so what is waited for is another.
        let mut old = Command::new("sleep").arg("0.7").spawn().unwrap();
        let mut new = Command::new("/bin/sh")
            .args(["-c", AFTER, "jatayu-update", &old.id().to_string(), "touch"])
            .arg(&done)
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert!(!done.exists(), "it did not wait");
        old.wait().unwrap();
        assert!(new.wait().unwrap().success());
        assert!(done.exists());
    }
}
