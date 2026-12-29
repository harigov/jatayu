//! Windows: the window's `System.AppUserModel.ID`, which gives it a taskbar
//! button of its own, and the app's picture on it.
//!
//! The button is put together with the Start menu shortcut of the same id
//! (`appicons`); the window's own two icons are what its title bar and Alt+Tab
//! draw. Microsoft asks for the property to be cleared before the window goes,
//! so a window that was given one is listened to for that: every way of closing
//! it ends there.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tauri::WebviewWindow;
use windows_shell::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_shell::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows_shell::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PVCHF_DEFAULT, PropVariantChangeType,
};
use windows_shell::Win32::System::Variant::VT_LPWSTR;
use windows_shell::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_shell::Win32::UI::Shell::PropertiesSystem::{
    IPropertyStore, SHGetPropertyStoreForWindow,
};
use windows_shell::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetCurrentProcessExplicitAppUserModelID,
    SetWindowSubclass,
};
use windows_shell::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_LOADFROMFILE, LoadImageW, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW, WM_DESTROY, WM_SETICON,
};
use windows_shell::core::HSTRING;

pub(super) const TOLD: bool = true;

/// Which of a window's subclasses is ours.
const SUBCLASS: usize = 1;

/// One of a window's two icons, changed.
struct Worn {
    /// `ICON_BIG` or `ICON_SMALL`.
    kind: u32,
    /// The handle it had, which may be none.
    before: isize,
    /// Ours, to be destroyed once the window has let go of it.
    ours: HICON,
}

thread_local! {
    /// The windows given an id, by handle. The main thread's alone.
    static GIVEN: RefCell<HashMap<isize, Vec<Worn>>> = RefCell::default();
}

pub(super) fn give(window: &WebviewWindow, id: &str) {
    let (shown, id) = (window.clone(), id.to_string());
    let _ = window.run_on_main_thread(move || {
        let Ok(hwnd) = shown.hwnd() else { return };
        undo(hwnd);
        if let Err(e) = set_id(hwnd, Some(&id)) {
            tracing::warn!(error = %e, "a window could not be told apart on the taskbar");
            return;
        }
        // SAFETY: a live window of this thread's, and a procedure that lives
        // as long as the program.
        if !unsafe { SetWindowSubclass(hwnd, Some(going), SUBCLASS, 0) }.as_bool() {
            tracing::warn!("a window’s closing could not be listened for");
        }
        let worn = picture(&id).map_or_else(Vec::new, |file| wear(hwnd, &file));
        GIVEN.with_borrow_mut(|given| given.insert(hwnd.0 as isize, worn));
    });
}

pub(super) fn take(window: &WebviewWindow) {
    let shown = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(hwnd) = shown.hwnd() {
            undo(hwnd);
        }
    });
}

/// The id the installers put on Jatayu's own Start menu shortcut, which is the
/// bundle identifier and the one toasts go under, so that the main window and
/// a pinned Jatayu are one button.
pub(super) fn process() {
    let id = HSTRING::from(own_id());
    // SAFETY: the string outlives the call.
    if let Err(e) = unsafe { SetCurrentProcessExplicitAppUserModelID(&id) } {
        tracing::warn!(error = %e, "the taskbar was not told who this is");
    }
}

fn own_id() -> &'static str {
    super::PREFIX.trim_end_matches('.')
}

/// Where `appicons` keeps the picture of the app called `id`, as
/// `jatayu_os::appicon` writes it.
fn picture(id: &str) -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join(own_id()).join("app-icons").join(format!("{id}.ico")))
}

/// Say whose the window `hwnd` is, or with `None` no longer say.
fn set_id(hwnd: HWND, id: Option<&str>) -> windows_shell::core::Result<()> {
    // Empty, which is what clears a property.
    let mut value = PROPVARIANT::default();
    // SAFETY: COM is set up on the main thread, which the webview needs, and
    // `hwnd` is a live window of it.
    unsafe {
        if let Some(id) = id {
            // The shell wants a wide string, not the `BSTR` a `PROPVARIANT` is
            // made from here.
            PropVariantChangeType(&mut value, &PROPVARIANT::from(id), PVCHF_DEFAULT, VT_LPWSTR)?;
        }
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd)?;
        store.SetValue(&PKEY_AppUserModel_ID, &value)?;
        store.Commit()
    }
}

/// Put the pictures in `file` on the window, each at the size this window's
/// screen draws it. One that cannot be read leaves Jatayu's.
fn wear(hwnd: HWND, file: &Path) -> Vec<Worn> {
    // SAFETY: a live window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    [(ICON_BIG, SM_CXICON, SM_CYICON), (ICON_SMALL, SM_CXSMICON, SM_CYSMICON)]
        .into_iter()
        .filter_map(|(kind, width, height)| {
            // SAFETY: asks about the screen only.
            let (width, height) = unsafe {
                (GetSystemMetricsForDpi(width, dpi), GetSystemMetricsForDpi(height, dpi))
            };
            match load(file, width, height) {
                Ok(ours) => {
                    Some(Worn { kind, before: set_icon(hwnd, kind, ours.0 as isize), ours })
                }
                Err(e) => {
                    tracing::warn!(error = %e, "an app’s picture could not be read");
                    None
                }
            }
        })
        .collect()
}

/// The picture in the ICO `file` nearest to `width` by `height`.
fn load(file: &Path, width: i32, height: i32) -> windows_shell::core::Result<HICON> {
    let file = HSTRING::from(file);
    // SAFETY: the string outlives the call. Loaded unshared, so it is ours to
    // destroy.
    let loaded = unsafe { LoadImageW(None, &file, IMAGE_ICON, width, height, LR_LOADFROMFILE) }?;
    Ok(HICON(loaded.0))
}

/// Set one of the window's icons, and give back the one it had.
fn set_icon(hwnd: HWND, kind: u32, icon: isize) -> isize {
    // SAFETY: a live window of this thread's; the message carries no pointers.
    unsafe { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon))) }.0
}

/// Put a window that was given an id back as it was.
fn undo(hwnd: HWND) {
    // The borrow ends here: what follows sends the window messages.
    let Some(worn) = GIVEN.with_borrow_mut(|given| given.remove(&(hwnd.0 as isize))) else {
        return;
    };
    if let Err(e) = set_id(hwnd, None) {
        tracing::warn!(error = %e, "a window’s place on the taskbar could not be cleared");
    }
    for icon in worn {
        set_icon(hwnd, icon.kind, icon.before);
        // SAFETY: loaded by `load`, and the window has just let go of it.
        let _ = unsafe { DestroyIcon(icon.ours) };
    }
    // SAFETY: the pair `give` added; removing it from within it is allowed.
    let _ = unsafe { RemoveWindowSubclass(hwnd, Some(going), SUBCLASS) };
}

/// A given window's messages: all that matters is that it is going.
unsafe extern "system" fn going(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_DESTROY {
        undo(hwnd);
    }
    // SAFETY: what Windows passed in, passed on.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_process_goes_by_the_bundle_identifier() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], own_id());
    }

    #[test]
    fn an_apps_picture_can_be_read_at_a_taskbar_size() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons/apps/todo.ico");
        let icon = load(&file, 32, 32).unwrap();
        // SAFETY: just loaded, and on no window.
        unsafe { DestroyIcon(icon) }.unwrap();
    }
}
