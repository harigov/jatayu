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
    let (out, err) = match journal().and_then(|err| Some((err.try_clone().ok()?, err))) {
        Some((out, err)) => (Stdio::from(out), Stdio::from(err)),
        None => (Stdio::null(), Stdio::null()),
    };
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", AFTER, "jatayu-update"])
        .arg(old.to_string())
        .args(program)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    // Out of this process's group, so that what ends one spares the other.
    jatayu_os::process::in_own_group(&mut command);
    // Nothing this app had open goes with it. An AppImage's runtime leaves
    // every process a pipe, and keeps the old file mounted -- and so on the
    // disk -- until the last of them has closed it. A kernel too old for this
    // only leaves it there until the next time the app is closed.
    jatayu_os::process::without_inherited_files(&mut command);
    command
}

/// Where this process writes what it says, when that is the system journal
/// -- as for an app the desktop started, which systemd says by naming the
/// stream in `JOURNAL_STREAM` -- for the new copy to write to as well.
/// Handed nothing, the new copy said nothing anywhere, even why it stopped
/// should it stop. Anything else this process writes to -- a terminal that
/// may be gone by then, a pipe nobody will read -- it is not handed.
fn journal() -> Option<std::fs::File> {
    use std::os::fd::AsFd;
    use std::os::unix::fs::MetadataExt;
    let named = std::env::var("JOURNAL_STREAM").ok()?;
    let err = std::fs::File::from(std::io::stderr().as_fd().try_clone_to_owned().ok()?);
    let found = err.metadata().ok()?;
    names_stream(&named, found.dev(), found.ino()).then_some(err)
}

/// Whether `named`, a `JOURNAL_STREAM` value -- `device:inode` -- names the
/// file on device `dev` at inode `ino`.
fn names_stream(named: &str, dev: u64, ino: u64) -> bool {
    named.split_once(':').is_some_and(|(d, i)| d.parse() == Ok(dev) && i.parse() == Ok(ino))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_stream_the_journal_is_named_by_is_handed_on() {
        assert!(names_stream("9:5521", 9, 5521));
        assert!(!names_stream("9:5521", 9, 5522), "another file");
        assert!(!names_stream("9:5521", 8, 5521), "another device");
        assert!(!names_stream("9", 9, 5521));
        assert!(!names_stream("", 9, 5521));
    }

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
