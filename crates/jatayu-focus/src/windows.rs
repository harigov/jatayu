//! Windows: the foreground window's program, the last-input clock, and
//! whether the input desktop is still the person's own.
//!
//! - **Focus**: `GetForegroundWindow`, its process (`GetWindowThreadProcessId`),
//!   and that process's executable (`QueryFullProcessImageNameW` on a handle
//!   opened with `PROCESS_QUERY_LIMITED_INFORMATION`, the one right Windows
//!   grants on almost any process, elevated ones included). The executable's
//!   file name (`Code.exe`) is the app id and its stem (`Code`) the name;
//!   `GetWindowTextW` gives the title, and reads the window's caption
//!   without sending a message, so a hung program cannot hang this. A Store
//!   app's window belongs to `ApplicationFrameHost.exe`, which frames them
//!   all, so there the program is that of the window inside the frame.
//! - **Idle**: `GetLastInputInfo` against `GetTickCount`. Both are 32-bit
//!   millisecond counters that wrap every 49.7 days, so the difference is
//!   taken with wrapping arithmetic.
//! - **Locked**: `WTSQuerySessionInformationW` says whether this session is
//!   locked. When it will not say, the input desktop is looked at: while the
//!   screen is locked that is Winlogon's secure desktop, which this process
//!   may not open -- `OpenInputDesktop` failing, or a desktop not named
//!   `Default`, means locked. The Windows 10/11 lock screen (`LockApp.exe`)
//!   is drawn on the person's own desktop before the password prompt, so a
//!   foreground `LockApp.exe` counts as locked too. Only the second choice,
//!   since a permission prompt (UAC) takes the secure desktop as well.
//!
//! Every handle opened here is closed by a guard, so an early return cannot
//! leak one.

use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows_sys::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK,
    WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_READOBJECTS, GetUserObjectInformationW, HDESK, OpenInputDesktop, UOI_NAME,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId,
};
use windows_sys::core::BOOL;

use crate::{Backend, Error, Focused, Result, Watcher};

/// The lock screen's own program.
const LOCK_APP: &str = "LockApp.exe";

/// The program that draws the frame around a Store app's window.
const FRAME_HOST: &str = "ApplicationFrameHost.exe";

/// The longest path `QueryFullProcessImageNameW` can return, in UTF-16
/// units (the limit of a `UNICODE_STRING`).
const MAX_PATH_UNITS: usize = 32_768;

struct Windows;

pub(crate) fn detect() -> Box<dyn Watcher> {
    Box::new(Windows)
}

/// See [`crate::ScreenLock`].
pub(crate) struct Lock;

impl Lock {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn locked(&mut self) -> Result<bool> {
        Ok(screen_locked())
    }

    pub(crate) fn idle(&mut self) -> Result<Duration> {
        since_input()
    }
}

/// Closes a process handle when dropped.
struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `OpenProcess`, is not null, and is
        // closed exactly once, here.
        unsafe { CloseHandle(self.0) };
    }
}

/// Closes a desktop handle when dropped.
struct DesktopHandle(HDESK);

impl Drop for DesktopHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `OpenInputDesktop`, is not null, and
        // is closed exactly once, here.
        unsafe { CloseDesktop(self.0) };
    }
}

fn last_error(what: &str) -> Error {
    Error::Failed(format!("{what}: {}", std::io::Error::last_os_error()))
}

/// The foreground window, its process id and its executable's full path.
/// `None` when no window is in the foreground (the moment of a switch, the
/// secure desktop).
fn foreground() -> Result<Option<(HWND, String)>> {
    // SAFETY: no arguments; returns null when there is no foreground window.
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return Ok(None);
    }
    let mut pid = 0u32;
    // SAFETY: `window` is a window handle (a stale one makes this return 0
    // and leave `pid` alone), and `pid` is a valid place to write.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    if pid == 0 {
        return Ok(None);
    }
    let path = image_path(pid)?;
    if is_frame_host(&path)
        && let Some(hosted) = hosted_path(window, pid)
    {
        return Ok(Some((window, hosted)));
    }
    Ok(Some((window, path)))
}

pub(crate) fn is_frame_host(path: &str) -> bool {
    exe_names(path).is_some_and(|(app_id, _)| app_id.eq_ignore_ascii_case(FRAME_HOST))
}

/// What [`first_other`] looks for and what it found.
struct Hosted {
    host: u32,
    /// Zero until one is found.
    found: u32,
}

/// The program of the first window inside `frame` that is not the frame's own
/// (`host`). `None` when there is none, or it cannot be opened.
pub(crate) fn hosted_path(frame: HWND, host: u32) -> Option<String> {
    let mut hosted = Hosted { host, found: 0 };
    // SAFETY: `frame` is a window handle, and the callback is given back the
    // pointer passed here, to a value that outlives the call.
    unsafe {
        EnumChildWindows(frame, Some(first_other), std::ptr::from_mut(&mut hosted) as LPARAM);
    }
    if hosted.found == 0 {
        return None;
    }
    image_path(hosted.found).ok()
}

/// One child window of a frame. Answers 0 to stop looking.
unsafe extern "system" fn first_other(window: HWND, hosted: LPARAM) -> BOOL {
    // SAFETY: the pointer `hosted_path` passed, which nothing else holds while
    // the windows are gone through.
    let hosted = unsafe { &mut *(hosted as *mut Hosted) };
    let mut pid = 0u32;
    // SAFETY: a window handle in, and a valid place to write.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    if pid == 0 || pid == hosted.host {
        return 1;
    }
    hosted.found = pid;
    0
}

/// The full path of process `pid`'s executable.
pub(crate) fn image_path(pid: u32) -> Result<String> {
    // SAFETY: plain values in; a null handle out on failure.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(last_error("could not open the foreground process"));
    }
    let process = ProcessHandle(process);
    let mut buffer = vec![0u16; MAX_PATH_UNITS];
    let mut size = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
    // SAFETY: `process` is open with the right access; `buffer` holds
    // `size` UTF-16 units, and `size` is updated to the length written.
    let ok = unsafe {
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut size)
    };
    if ok == 0 {
        return Err(last_error("could not read the foreground program's path"));
    }
    let written = buffer.get(..size as usize).unwrap_or(&[]);
    Ok(String::from_utf16_lossy(written))
}

/// The window's title, or empty.
pub(crate) fn window_title(window: HWND) -> String {
    // SAFETY: a window handle in; 0 for a stale handle or no title.
    let length = unsafe { GetWindowTextLengthW(window) };
    let Ok(length) = usize::try_from(length) else {
        return String::new();
    };
    if length == 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; length + 1];
    let capacity = i32::try_from(buffer.len()).unwrap_or(i32::MAX);
    // SAFETY: `buffer` holds `capacity` UTF-16 units; the call writes at
    // most that many, the terminating NUL included, and returns how many
    // it wrote before the NUL.
    let copied = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), capacity) };
    let copied = usize::try_from(copied).unwrap_or(0);
    String::from_utf16_lossy(buffer.get(..copied).unwrap_or(&[]))
}

/// The app id and name an executable path gives: the file name and its
/// stem. `None` for a path with no file name.
pub(crate) fn exe_names(path: &str) -> Option<(String, String)> {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path).trim();
    if file.is_empty() {
        return None;
    }
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    };
    Some((file.to_owned(), stem.to_owned()))
}

/// How long since the last input.
fn since_input() -> Result<Duration> {
    let mut info = LASTINPUTINFO {
        cbSize: u32::try_from(std::mem::size_of::<LASTINPUTINFO>()).unwrap_or(0),
        dwTime: 0,
    };
    // SAFETY: `info` is a `LASTINPUTINFO` with its size filled in.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return Err(last_error("GetLastInputInfo failed"));
    }
    // SAFETY: no arguments.
    let now = unsafe { GetTickCount() };
    Ok(Duration::from_millis(u64::from(idle_millis(now, info.dwTime))))
}

/// Milliseconds since the last input, from the two 32-bit tick counts.
fn idle_millis(now: u32, last_input: u32) -> u32 {
    now.wrapping_sub(last_input)
}

/// Whether the input desktop's name is the person's own.
fn is_default_desktop(name: &str) -> bool {
    name.eq_ignore_ascii_case("Default")
}

/// The name of the desktop that receives input, or `None` when this process
/// may not even open it -- which is what the secure desktop does.
fn input_desktop_name() -> Option<String> {
    // SAFETY: plain values in; a null handle out on failure.
    let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
    if desktop.is_null() {
        return None;
    }
    let desktop = DesktopHandle(desktop);
    let mut name = [0u16; 256];
    let mut needed = 0u32;
    let bytes = u32::try_from(std::mem::size_of_val(&name)).unwrap_or(u32::MAX);
    // SAFETY: `desktop` is open; `name` is `bytes` long; `needed` is a
    // valid place to write.
    let ok = unsafe {
        GetUserObjectInformationW(desktop.0, UOI_NAME, name.as_mut_ptr().cast(), bytes, &mut needed)
    };
    if ok == 0 {
        return None;
    }
    let end = name.iter().position(|&unit| unit == 0).unwrap_or(name.len());
    Some(String::from_utf16_lossy(name.get(..end).unwrap_or(&[])))
}

/// Whether a session with these flags is locked. `None` for neither flag:
/// Windows says "unknown" with all its bits set.
fn locked_by_flags(flags: i32) -> Option<bool> {
    match flags.cast_unsigned() {
        WTS_SESSIONSTATE_LOCK => Some(true),
        WTS_SESSIONSTATE_UNLOCK => Some(false),
        _ => None,
    }
}

/// What Windows says of this process's own session, or `None` when it will
/// not say.
fn session_locked() -> Option<bool> {
    let mut info = std::ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: this server and this process's session; `info` and `bytes` are
    // valid places to write. On success `info` is memory to free, below.
    let ok = unsafe {
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut info,
            &mut bytes,
        )
    };
    if ok == 0 || info.is_null() {
        return None;
    }
    let whole = usize::try_from(bytes).is_ok_and(|b| b >= std::mem::size_of::<WTSINFOEXW>());
    let flags = whole.then(|| {
        // SAFETY: `info` points to at least one `WTSINFOEXW`, checked above,
        // copied out without assuming how it is aligned. Level 1 is the only
        // member the union has.
        unsafe {
            let info = info.cast::<WTSINFOEXW>().read_unaligned();
            (info.Level == 1).then_some(info.Data.WTSInfoExLevel1.SessionFlags)
        }
    });
    // SAFETY: the call above allocated `info`; freed once, and not read again.
    unsafe { WTSFreeMemory(info.cast()) };
    flags.flatten().and_then(locked_by_flags)
}

/// Is the screen locked? See the module docs for what is asked.
fn screen_locked() -> bool {
    if let Some(locked) = session_locked() {
        return locked;
    }
    match input_desktop_name() {
        Some(name) if is_default_desktop(&name) => {}
        _ => return true,
    }
    matches!(
        foreground(),
        Ok(Some((_, path))) if exe_names(&path).is_some_and(|(app_id, _)| app_id.eq_ignore_ascii_case(LOCK_APP))
    )
}

impl Watcher for Windows {
    fn backend(&self) -> Backend {
        Backend::Windows
    }

    fn focused(&mut self) -> Result<Option<Focused>> {
        let Some((window, path)) = foreground()? else {
            return Ok(None);
        };
        let Some((app_id, name)) = exe_names(&path) else {
            return Ok(None);
        };
        // The lock screen is not something the person is using.
        if app_id.eq_ignore_ascii_case(LOCK_APP) {
            return Ok(None);
        }
        Ok(Some(Focused { app_id, name, title: window_title(window) }))
    }

    fn idle(&mut self) -> Result<Duration> {
        since_input()
    }

    fn locked(&mut self) -> Result<bool> {
        Ok(screen_locked())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exe_file_name_is_the_app_id_and_its_stem_the_name() {
        assert_eq!(
            exe_names(r"C:\Users\a\AppData\Local\Programs\Microsoft VS Code\Code.exe"),
            Some((String::from("Code.exe"), String::from("Code")))
        );
        assert_eq!(
            exe_names(r"C:\Windows\SystemApps\Microsoft.LockApp_cw5n1h2txyewy\LockApp.exe"),
            Some((String::from("LockApp.exe"), String::from("LockApp")))
        );
        assert_eq!(exe_names("notepad"), Some((String::from("notepad"), String::from("notepad"))));
        assert_eq!(exe_names(r"C:\dir\"), None);
    }

    #[test]
    fn a_store_apps_frame_is_known_by_its_program() {
        assert!(is_frame_host(r"C:\Windows\System32\ApplicationFrameHost.exe"));
        assert!(is_frame_host("applicationframehost.EXE"));
        assert!(!is_frame_host(r"C:\Windows\explorer.exe"));
    }

    #[test]
    fn idle_time_survives_the_tick_count_wrapping() {
        assert_eq!(idle_millis(10_000, 4_000), 6_000);
        // The tick count wrapped between the last input and now.
        assert_eq!(idle_millis(1_000, u32::MAX - 999), 2_000);
        assert_eq!(idle_millis(5, 5), 0);
    }

    #[test]
    fn a_session_is_locked_only_when_windows_says_so() {
        assert_eq!(locked_by_flags(0), Some(true));
        assert_eq!(locked_by_flags(1), Some(false));
        assert_eq!(locked_by_flags(-1), None, "unknown");
    }

    #[test]
    fn only_the_default_desktop_is_unlocked() {
        assert!(is_default_desktop("Default"));
        assert!(is_default_desktop("default"));
        assert!(!is_default_desktop("Winlogon"));
        assert!(!is_default_desktop(""));
    }
}
