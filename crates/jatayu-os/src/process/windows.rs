//! Processes on Windows.

use std::os::windows::process::CommandExt;
use std::process::{Child, Command};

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

pub fn is_running(_pid: u32) -> Option<bool> {
    None
}

pub fn is_root() -> bool {
    false
}

pub fn keep_memory_private() {}
