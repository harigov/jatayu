//! A value under the person's `Run` key. Task Manager's "Startup apps" turns
//! one off without removing it, by writing beside it under `StartupApproved`.

use std::io;
use std::path::PathBuf;
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};

use super::{LoginItem, text};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub(super) fn enabled(item: &LoginItem) -> bool {
    // An odd first byte is Task Manager's "Disabled".
    let turned_off = read(APPROVED, item.name, RRF_RT_REG_BINARY)
        .is_some_and(|data| data.first().is_some_and(|b| b & 1 == 1));
    read(RUN, item.name, RRF_RT_REG_SZ).is_some() && !turned_off
}

pub(super) fn set(item: &LoginItem, on: bool) -> io::Result<()> {
    if !on {
        return delete(RUN, item.name);
    }
    let line = wide(&text::command_line(item));
    let (key, name) = (wide(RUN), wide(item.name));
    // SAFETY: every string ends in a NUL and outlives the call, and the size
    // is that of `line` in bytes.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            line.as_ptr().cast(),
            (line.len() * 2) as u32,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    delete(APPROVED, item.name)
}

pub(super) fn recorded_program(item: &LoginItem) -> Option<PathBuf> {
    let data = read(RUN, item.name, RRF_RT_REG_SZ)?;
    let units: Vec<u16> = data
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|&unit| unit != 0)
        .collect();
    text::command_program(&String::from_utf16_lossy(&units)).map(PathBuf::from)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The bytes of a value of the kind `flags` allows, or `None`.
fn read(key: &str, name: &str, flags: u32) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut size = 0u32;
    // SAFETY: with no buffer the call only writes the size needed.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` holds `size` bytes, which the call is told.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    data.truncate(size as usize);
    (status == ERROR_SUCCESS).then_some(data)
}

/// Remove a value; one that is not there is already removed.
fn delete(key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: both strings end in a NUL and outlive the call.
    let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        other => Err(io::Error::from_raw_os_error(other as i32)),
    }
}
