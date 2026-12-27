//! Windows keeps a full name in two places: the directory, for a work or
//! school account, and the account database of this computer for one of its
//! own.

use windows_sys::Win32::NetworkManagement::NetManagement::{
    NetApiBufferFree, NetUserGetInfo, USER_INFO_10,
};
use windows_sys::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows_sys::Win32::System::WindowsProgramming::GetUserNameW;

use super::clean;

/// Room for a name: more than any account or display name may hold.
const UNITS: u32 = 1024;

pub fn full_name() -> Option<String> {
    let login = login()?;
    let login_name = String::from_utf16_lossy(&login);
    let full = display_name().or_else(|| local_full_name(&login))?;
    clean::name(&clean::forename_first(&full), &login_name)
}

/// The account's login, without the NUL that ends it.
fn login() -> Option<Vec<u16>> {
    let mut buffer = vec![0u16; UNITS as usize];
    let mut length = UNITS;
    // SAFETY: `buffer` holds `length` units, and `length` is updated to what
    // was written, the NUL included.
    if unsafe { GetUserNameW(buffer.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    buffer.truncate((length as usize).saturating_sub(1));
    Some(buffer)
}

/// The name a directory shows for the person. Fails for an account only this
/// computer knows.
fn display_name() -> Option<String> {
    let mut buffer = vec![0u16; UNITS as usize];
    let mut length = UNITS;
    // SAFETY: `buffer` holds `length` units, and `length` is updated to what
    // was written, without the NUL.
    if !unsafe { GetUserNameExW(NameDisplay, buffer.as_mut_ptr(), &mut length) } {
        return None;
    }
    let name = String::from_utf16_lossy(buffer.get(..length as usize)?);
    (!name.trim().is_empty()).then_some(name)
}

/// The full name this computer has for its own account `login`.
fn local_full_name(login: &[u16]) -> Option<String> {
    let login: Vec<u16> = login.iter().copied().chain([0]).collect();
    let mut record: *mut u8 = std::ptr::null_mut();
    // SAFETY: a null server is this computer, `login` ends in NUL, and on
    // success `record` is memory to free, below.
    let status = unsafe { NetUserGetInfo(std::ptr::null(), login.as_ptr(), 10, &mut record) };
    if status != 0 || record.is_null() {
        return None;
    }
    // SAFETY: level 10 answers with one `USER_INFO_10`, whose strings are null
    // or end in NUL and live until the record is freed, after they are copied.
    let name = unsafe {
        let full = (*record.cast::<USER_INFO_10>()).usri10_full_name;
        let name = (!full.is_null()).then(|| {
            let length = (0..).take_while(|&i| *full.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(full, length))
        });
        NetApiBufferFree(record.cast());
        name
    };
    name.filter(|name| !name.trim().is_empty())
}
