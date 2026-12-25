//! Processes on Windows.

use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, GetLastError, HANDLE_FLAG_INHERIT, STILL_ACTIVE,
    SetHandleInformation,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub fn without_console(command: &mut Command) -> &mut Command {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW)
}

pub fn in_own_group(command: &mut Command) -> &mut Command {
    command
}

pub fn end_with_parent(command: &mut Command) -> &mut Command {
    command
}

pub fn without_inherited_files(command: &mut Command) -> &mut Command {
    command
}

pub fn end_group(child: &mut Child) {
    let _ = child.kill();
}

pub fn is_running(pid: u32) -> Option<bool> {
    // SAFETY: plain system calls. The handle is this function's own and is
    // closed before it answers.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            // Somebody else's, and still there; or no such process.
            return Some(GetLastError() == ERROR_ACCESS_DENIED);
        }
        let mut code = 0;
        let asked = GetExitCodeProcess(process, &mut code) != 0;
        CloseHandle(process);
        asked.then_some(code == STILL_ACTIVE as u32)
    }
}

pub fn is_root() -> bool {
    false
}

pub fn keep_memory_private() {}

/// A handle that a program started now is given too, until this is dropped.
/// See [`inheritable`].
pub struct Inheritable<'a>(BorrowedHandle<'a>);

/// Let programs started while the answer is held have `handle`, under the
/// number it has here. *Every* program this process starts meanwhile gets it,
/// so it is held for the one start it is for, and no longer.
pub fn inheritable(handle: &impl AsHandle) -> std::io::Result<Inheritable<'_>> {
    let handle = handle.as_handle();
    mark(handle, true)?;
    Ok(Inheritable(handle))
}

impl Drop for Inheritable<'_> {
    fn drop(&mut self) {
        let _ = mark(self.0, false);
    }
}

fn mark(handle: BorrowedHandle<'_>, inherited: bool) -> std::io::Result<()> {
    let flags = if inherited { HANDLE_FLAG_INHERIT } else { 0 };
    // SAFETY: the handle is open for as long as it is borrowed.
    let marked =
        unsafe { SetHandleInformation(handle.as_raw_handle().cast(), HANDLE_FLAG_INHERIT, flags) };
    if marked == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_has_ended_is_not_running() {
        let mut child = without_console(Command::new("cmd").args(["/c", "exit"])).spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        drop(child);
        assert_eq!(is_running(pid), Some(false));
    }
}
