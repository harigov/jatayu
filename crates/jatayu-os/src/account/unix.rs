//! Linux and macOS both keep the full name in the account's `passwd` entry,
//! which is read through the C library so that accounts kept elsewhere (a
//! directory server, macOS's own records) answer too.

use std::ffi::CStr;

use super::clean;

/// The largest buffer an entry is given before it is left unread.
const MOST: usize = 1 << 20;

pub fn full_name() -> Option<String> {
    let mut buffer: Vec<libc::c_char> = vec![0; 1024];
    loop {
        let mut record = std::mem::MaybeUninit::<libc::passwd>::uninit();
        let mut found: *mut libc::passwd = std::ptr::null_mut();
        // SAFETY: every pointer is to memory this function owns, and the
        // length given is the buffer's own.
        let status = unsafe {
            libc::getpwuid_r(
                libc::getuid(),
                record.as_mut_ptr(),
                buffer.as_mut_ptr(),
                buffer.len(),
                &mut found,
            )
        };
        if status == libc::ERANGE && buffer.len() < MOST {
            buffer.resize(buffer.len() * 2, 0);
            continue;
        }
        if status != 0 || found.is_null() {
            return None;
        }
        // SAFETY: a zero status with an entry found means it was filled in.
        let record = unsafe { record.assume_init() };
        // SAFETY: the entry's strings point into `buffer`, which outlives
        // both, and each is null or ends in NUL.
        let (gecos, login) = unsafe { (text(record.pw_gecos)?, text(record.pw_name)?) };
        return clean::name(gecos, login);
    }
}

/// The string at `at`, when there is one and it is UTF-8.
///
/// # Safety
///
/// `at` is null or points to a NUL-terminated string that lives as long as
/// the answer is used.
unsafe fn text<'a>(at: *const libc::c_char) -> Option<&'a str> {
    if at.is_null() {
        return None;
    }
    // SAFETY: not null, and the caller vouches for the rest.
    unsafe { CStr::from_ptr(at) }.to_str().ok()
}
