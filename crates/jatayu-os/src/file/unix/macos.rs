//! What a Mac keeps about a file and the others here do not.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The quarantine attribute, as a program that downloads writes it: flags,
/// when in hex seconds, who, and an event id left empty. Setting an attribute
/// leaves the file's modified time alone.
pub fn mark_from_internet(path: &Path) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let value = format!("0083;{now:08x};Jatayu;");
    // SAFETY: both names are NUL-terminated and outlive the call, and the
    // value is read for exactly its length.
    let set = unsafe {
        libc::setxattr(
            path.as_ptr(),
            c"com.apple.quarantine".as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    if set == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}
