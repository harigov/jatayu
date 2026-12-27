//! Windows says with `GlobalMemoryStatusEx`.

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

pub fn total_memory() -> Option<u64> {
    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(std::mem::size_of::<MEMORYSTATUSEX>()).ok()?,
        ..Default::default()
    };
    // SAFETY: the struct says its own size, as the call requires.
    let read = unsafe { GlobalMemoryStatusEx(&mut status) } != 0;
    (read && status.ullTotalPhys > 0).then_some(status.ullTotalPhys)
}
