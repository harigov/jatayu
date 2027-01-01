//! Windows: the window list from the window manager, and the field with the
//! keyboard from UI Automation, the system's own channel for screen readers.
//!
//! - **Windows**: `EnumWindows` gives the top-level windows in z-order, front
//!   first, which is near enough the one used last first. What the taskbar
//!   would not list is left out, and so is anything cloaked, which is how the
//!   shell hides the windows of other virtual desktops.
//! - **Names**: the program's own `FileDescription` ("Google Chrome"), since
//!   that is what people call it and `chrome.exe` is not.
//! - **Units**: physical pixels of the virtual screen. The app is per-monitor
//!   DPI aware, so these are what `SetCursorPos` (and so `enigo`) moves the
//!   pointer in, what `xcap` takes pictures in, and what UI Automation answers
//!   in.
//! - **The field**: the focused element's control type and text patterns.
//!   Chromium and Electron only build their tree once somebody asks, so the
//!   first "no field" for a process is not believed.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::mem::size_of;

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GA_ROOTOWNER, GUITHREADINFO, GW_OWNER, GWL_EXSTYLE, GetAncestor,
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, MSG, PM_NOREMOVE, PeekMessageW,
    SW_RESTORE, SetForegroundWindow, ShowWindow, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows_sys::core::BOOL;
use windows_uia::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, SAFEARRAY,
};
use windows_uia::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows_uia::Win32::System::Variant::{VT_BOOL, VariantClear};
use windows_uia::Win32::UI::Accessibility::{
    CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement,
    IUIAutomationTextPattern, IUIAutomationTextPattern2, IUIAutomationTextRange,
    IUIAutomationValuePattern, TextUnit_Character, UIA_ComboBoxControlTypeId,
    UIA_DocumentControlTypeId, UIA_E_NOTSUPPORTED, UIA_EditControlTypeId,
    UIA_IsReadOnlyAttributeId, UIA_PATTERN_ID, UIA_TextEditPatternId, UIA_TextPattern2Id,
    UIA_TextPatternId, UIA_ValuePatternId,
};
use windows_uia::core::{Interface, Result as ComResult};

use super::{Field, Open, Rect, Senses, Word};
use crate::windows::{exe_names, hosted_path, image_path, is_frame_host, window_title};
use crate::{Error, Result};

/// The desktop's own windows, and the taskbar: visible and titled, and not
/// somewhere to go.
const SHELL_CLASSES: [&str; 3] = ["Progman", "WorkerW", "Shell_TrayWnd"];

/// How long UI Automation may wait on a program that does not answer.
const TIMEOUT_MS: u32 = 500;

/// The tallest a field's rectangle can be and still stand for its cursor, in
/// pixels at 96 dpi: about one line.
const ONE_LINE: f64 = 60.0;

const GONE: &str = "That window is no longer open.";

struct Desktop {
    /// What each executable calls itself, by path. Reading it opens the file.
    names: HashMap<String, String>,
    /// The processes whose focused element has been asked for.
    asked: HashSet<u32>,
}

pub(super) fn here() -> bool {
    true
}

pub(super) fn senses(_key: Word) -> Box<dyn Senses> {
    Box::new(Desktop { names: HashMap::new(), asked: HashSet::new() })
}

impl Senses for Desktop {
    fn windows(&mut self) -> Result<Vec<Open>> {
        let handles = top_level()?;
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        // SAFETY: a window handle or null in; null out for null.
        let front_owner = unsafe { GetAncestor(front, GA_ROOTOWNER) };
        // SAFETY: no arguments.
        let own = unsafe { GetCurrentProcessId() };
        let mut open = Vec::new();
        for window in handles {
            let traits = traits_of(window);
            if !is_listed(&traits, &class_name(window)) {
                continue;
            }
            let mut pid = 0u32;
            // SAFETY: a window handle in, and a valid place to write.
            unsafe { GetWindowThreadProcessId(window, &mut pid) };
            if pid == 0 || pid == own {
                continue;
            }
            let title = window_title(window);
            let (app_id, name) = self.program(window, pid, &title);
            open.push(Open {
                id: format_id(window as usize),
                app_id,
                name,
                title,
                at: frame(window),
                front: window == front || window == front_owner,
            });
        }
        Ok(open)
    }

    fn raise(&mut self, id: &str) -> Result<()> {
        let window = parse_id(id).ok_or_else(|| Error::Failed(String::from(GONE)))? as HWND;
        // SAFETY: any value may be asked about; a stale one answers 0.
        if unsafe { IsWindow(window) } == 0 {
            return Err(Error::Failed(String::from(GONE)));
        }
        // SAFETY: a window handle in.
        if unsafe { IsIconic(window) } != 0 {
            // SAFETY: a window handle in, and a show command.
            unsafe { ShowWindow(window, SW_RESTORE) };
        }
        // Windows only lets the process that had the last input take the
        // foreground. Sharing the input state of the thread that has it is the
        // accepted way for an assistive tool.
        let _shared = SharedInput::with_foreground();
        // SAFETY: a window handle in; a stale one makes this fail.
        unsafe { BringWindowToTop(window) };
        // SAFETY: as above.
        unsafe { SetForegroundWindow(window) };
        Ok(())
    }

    fn field(&mut self) -> Result<Field> {
        let Some(automation) = automation() else {
            return Ok(Field::Unknown);
        };
        // SAFETY: a live interface made on this thread.
        let Ok(element) = (unsafe { automation.GetFocusedElement() }) else {
            return Ok(Field::Unknown);
        };
        // SAFETY: a live element.
        let Ok(pid) = (unsafe { element.CurrentProcessId() }) else {
            return Ok(Field::Unknown);
        };
        let first = self.asked.insert(pid.cast_unsigned());
        let answer = read_field(&element).unwrap_or(Field::Unknown);
        Ok(believed(answer, first))
    }
}

impl Desktop {
    /// The app id and name of the program whose window this is. A program that
    /// cannot be opened is still a window to go to, known by its title.
    fn program(&mut self, window: HWND, pid: u32, title: &str) -> (String, String) {
        let Ok(mut path) = image_path(pid) else {
            return (String::new(), title.to_owned());
        };
        if is_frame_host(&path) {
            match hosted_path(window, pid) {
                Some(hosted) => path = hosted,
                // A Store app with nothing inside its frame just now. The
                // frame's own name says nothing; the title usually names it.
                None => {
                    let app_id = exe_names(&path).map(|(app_id, _)| app_id).unwrap_or_default();
                    return (app_id, title.to_owned());
                }
            }
        }
        let Some((app_id, stem)) = exe_names(&path) else {
            return (String::new(), title.to_owned());
        };
        let name = self
            .names
            .entry(path)
            .or_insert_with_key(|path| description(path).unwrap_or(stem))
            .clone();
        (app_id, name)
    }
}

/// What decides whether a window is one to go to.
#[derive(Debug, Clone, Copy)]
struct Traits {
    visible: bool,
    cloaked: bool,
    titled: bool,
    ex_style: u32,
    owned: bool,
}

/// Whether the window is one somebody would go to: what the taskbar and
/// Alt+Tab list.
fn is_listed(traits: &Traits, class: &str) -> bool {
    let app = traits.ex_style & WS_EX_APPWINDOW != 0;
    let tool = traits.ex_style & WS_EX_TOOLWINDOW != 0;
    traits.visible
        && !traits.cloaked
        && traits.titled
        && (app || !tool)
        && (app || !traits.owned)
        && !SHELL_CLASSES.contains(&class)
}

fn traits_of(window: HWND) -> Traits {
    let mut cloaked = 0u32;
    // SAFETY: `cloaked` is a `DWORD`, which this attribute writes, and its size
    // is passed. On failure it stays zero.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED.cast_unsigned(),
            std::ptr::from_mut(&mut cloaked).cast(),
            u32::try_from(size_of::<u32>()).unwrap_or(0),
        )
    };
    // SAFETY: a window handle in; 0 for a stale one.
    let visible = unsafe { IsWindowVisible(window) } != 0;
    // SAFETY: as above.
    let ex_style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) }.cast_unsigned();
    // SAFETY: as above; null when there is no owner.
    let owned = !unsafe { GetWindow(window, GW_OWNER) }.is_null();
    Traits {
        visible,
        cloaked: cloaked != 0,
        titled: !window_title(window).is_empty(),
        ex_style,
        owned,
    }
}

fn class_name(window: HWND) -> String {
    // A class name is at most 256 characters.
    let mut buffer = [0u16; 257];
    let capacity = i32::try_from(buffer.len()).unwrap_or(0);
    // SAFETY: `buffer` holds `capacity` UTF-16 units.
    let copied = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), capacity) };
    let copied = usize::try_from(copied).unwrap_or(0);
    String::from_utf16_lossy(buffer.get(..copied).unwrap_or(&[]))
}

/// Every top-level window, front first.
fn top_level() -> Result<Vec<HWND>> {
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback is given back the pointer passed here, to a value
    // that outlives the call.
    let ok = unsafe { EnumWindows(Some(collect), std::ptr::from_mut(&mut handles) as LPARAM) };
    if ok == 0 {
        return Err(Error::Failed(format!(
            "could not list the windows: {}",
            std::io::Error::last_os_error()
        )));
    }
    Ok(handles)
}

unsafe extern "system" fn collect(window: HWND, handles: LPARAM) -> BOOL {
    // SAFETY: the pointer `top_level` passed, which nothing else holds while
    // the windows are gone through.
    let handles = unsafe { &mut *(handles as *mut Vec<HWND>) };
    handles.push(window);
    1
}

/// The window without its shadow. All zero while it is minimised, and for a
/// window that has gone.
fn frame(window: HWND) -> Rect {
    // SAFETY: a window handle in.
    if unsafe { IsIconic(window) } != 0 {
        return Rect::default();
    }
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `rect` is a `RECT`, which this attribute writes, and its size is
    // passed.
    let result = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS.cast_unsigned(),
            std::ptr::from_mut(&mut rect).cast(),
            u32::try_from(size_of::<RECT>()).unwrap_or(0),
        )
    };
    if result < 0 {
        // SAFETY: a window handle in, and a valid place to write.
        if unsafe { GetWindowRect(window, &mut rect) } == 0 {
            return Rect::default();
        }
    }
    rectangle(rect.left, rect.top, rect.right, rect.bottom)
}

fn rectangle(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect {
        x: f64::from(left),
        y: f64::from(top),
        width: f64::from(right.saturating_sub(left)),
        height: f64::from(bottom.saturating_sub(top)),
    }
}

fn format_id(window: usize) -> String {
    format!("{window:x}")
}

fn parse_id(id: &str) -> Option<usize> {
    usize::from_str_radix(id, 16).ok().filter(|&window| window != 0)
}

/// This thread's input state joined to the foreground thread's, until dropped.
struct SharedInput {
    own: u32,
    other: u32,
}

impl SharedInput {
    /// `None` when there is nothing to join, or Windows will not.
    fn with_foreground() -> Option<Self> {
        // SAFETY: a `MSG` is plain data, and all zero is a valid one.
        let mut message: MSG = unsafe { std::mem::zeroed() };
        // Only a thread with a message queue can be joined, and looking for a
        // message makes the queue.
        // SAFETY: `message` is a valid place to write; nothing is removed.
        unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        // SAFETY: a window handle or null in, which answers 0; no process id is
        // asked for.
        let other = unsafe { GetWindowThreadProcessId(front, std::ptr::null_mut()) };
        // SAFETY: no arguments.
        let own = unsafe { GetCurrentThreadId() };
        if other == 0 || other == own {
            return None;
        }
        // SAFETY: two thread ids; a thread that has ended makes this fail.
        let joined = unsafe { AttachThreadInput(own, other, 1) };
        (joined != 0).then_some(Self { own, other })
    }
}

impl Drop for SharedInput {
    fn drop(&mut self) {
        // SAFETY: the two threads joined above, parted exactly once, here.
        unsafe { AttachThreadInput(self.own, self.other, 0) };
    }
}

/// This thread's UI Automation. COM objects belong to the apartment they were
/// made in, so each thread that asks has its own, and the struct stays `Send`.
fn automation() -> Option<IUIAutomation> {
    thread_local! {
        static AUTOMATION: RefCell<Option<IUIAutomation>> = const { RefCell::new(None) };
    }
    AUTOMATION.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = new_automation();
        }
        slot.clone()
    })
}

fn new_automation() -> Option<IUIAutomation> {
    // SAFETY: no reserved pointer. A thread that already chose the other kind
    // of apartment answers `RPC_E_CHANGED_MODE` and can still use COM, and any
    // other failure shows when the object is made.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: a class id of an in-process server; no outer object.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }
            // SAFETY: as above.
            .or_else(|_| unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) })
            .ok()?;
    if let Ok(timed) = automation.cast::<IUIAutomation2>() {
        // SAFETY: a live interface; a number of milliseconds.
        let _ = unsafe { timed.SetConnectionTimeout(TIMEOUT_MS) };
        // SAFETY: as above.
        let _ = unsafe { timed.SetTransactionTimeout(TIMEOUT_MS) };
    }
    Some(automation)
}

/// An answer UI Automation may give for "the element does not have that":
/// `Ok(None)`. Any other failure is kept, so that a program too slow to answer
/// reads as "can't tell" and never as "no field".
fn optional<T>(result: ComResult<T>) -> ComResult<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        // A null pointer with success comes out as an error with a success code.
        Err(error)
            if error.code().is_ok() || error.code().0.cast_unsigned() == UIA_E_NOTSUPPORTED =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn pattern<T: Interface>(
    element: &IUIAutomationElement,
    id: UIA_PATTERN_ID,
) -> ComResult<Option<T>> {
    // SAFETY: a live element; the interface asked for is `T`'s own.
    optional(unsafe { element.GetCurrentPatternAs::<T>(id) })
}

/// What was read of the focused element.
#[derive(Debug, Clone, Copy, Default)]
struct Element {
    kind: Kind,
    focused: bool,
    /// It has a `TextPattern` or `TextPattern2`.
    text: bool,
    /// It has a `ValuePattern`.
    value: bool,
    /// It has a `TextEditPattern`.
    edit: bool,
    /// Its text cursor is in use.
    caret: bool,
    /// What it says of itself, when it says.
    read_only: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Kind {
    Edit,
    Document,
    ComboBox,
    #[default]
    Other,
}

/// Whether the element takes typing.
fn takes_text(element: &Element) -> bool {
    // A web page with nothing focused in it is a read-only document.
    if element.read_only == Some(true) {
        return false;
    }
    let field = element.kind != Kind::Other && element.focused && (element.text || element.value);
    field || element.edit || element.caret
}

/// The answer to give, knowing whether the process was asked before. Chromium
/// and Electron build their tree only once asked, so a first "none" may be
/// because there was nothing to read yet.
fn believed(answer: Field, first: bool) -> Field {
    if first && answer == Field::None { Field::Unknown } else { answer }
}

fn read_field(element: &IUIAutomationElement) -> ComResult<Field> {
    // SAFETY: a live element.
    if unsafe { element.CurrentIsPassword() }?.as_bool() {
        return Ok(Field::Secret);
    }
    // SAFETY: as above.
    let control = unsafe { element.CurrentControlType() }?;
    let kind = if control == UIA_EditControlTypeId {
        Kind::Edit
    } else if control == UIA_DocumentControlTypeId {
        Kind::Document
    } else if control == UIA_ComboBoxControlTypeId {
        Kind::ComboBox
    } else {
        Kind::Other
    };
    // SAFETY: as above.
    let focused = unsafe { element.CurrentHasKeyboardFocus() }?.as_bool();
    let text: Option<IUIAutomationTextPattern> = pattern(element, UIA_TextPatternId)?;
    let text2: Option<IUIAutomationTextPattern2> = pattern(element, UIA_TextPattern2Id)?;
    let value: Option<IUIAutomationValuePattern> = pattern(element, UIA_ValuePatternId)?;
    // SAFETY: a live element.
    let edit = optional(unsafe { element.GetCurrentPattern(UIA_TextEditPatternId) })?.is_some();

    let mut caret = None;
    let mut active = false;
    if let Some(text2) = &text2 {
        let mut is_active = windows_uia::core::BOOL::default();
        // SAFETY: a live pattern, and a valid place to write.
        caret = optional(unsafe { text2.GetCaretRange(&mut is_active) })?;
        active = caret.is_some() && is_active.as_bool();
    }

    let read_only = match (&value, &text) {
        // SAFETY: a live pattern.
        (Some(value), _) => Some(unsafe { value.CurrentIsReadOnly() }?.as_bool()),
        (None, Some(text)) => text_read_only(text),
        (None, None) => None,
    };

    let found = Element {
        kind,
        focused,
        text: text.is_some() || text2.is_some(),
        value: value.is_some(),
        edit,
        caret: active,
        read_only,
    };
    if !takes_text(&found) {
        return Ok(Field::None);
    }
    let at = bounds(element);
    let cursor = caret
        .as_ref()
        .and_then(range_rect)
        .or_else(system_caret)
        .or_else(|| at.filter(|at| is_one_line(*at, front_dpi())));
    Ok(Field::Text { cursor, at })
}

/// Whether the whole text says it is read only; `None` when it does not say,
/// or says so of some of it only.
fn text_read_only(text: &IUIAutomationTextPattern) -> Option<bool> {
    // SAFETY: a live pattern.
    let range = unsafe { text.DocumentRange() }.ok()?;
    // SAFETY: a live range; the attribute is a boolean one.
    let mut value = unsafe { range.GetAttributeValue(UIA_IsReadOnlyAttributeId) }.ok()?;
    // SAFETY: a `VARIANT` the call filled in: its type is read first, and the
    // boolean only when that is the type.
    let read_only = unsafe {
        (value.Anonymous.Anonymous.vt == VT_BOOL)
            .then(|| value.Anonymous.Anonymous.Anonymous.boolVal.0 != 0)
    };
    // SAFETY: the same `VARIANT`, cleared once; a mixed answer holds an object.
    let _ = unsafe { VariantClear(&mut value) };
    read_only
}

/// Frees a `SAFEARRAY` when dropped.
struct Array(*mut SAFEARRAY);

impl Drop for Array {
    fn drop(&mut self) {
        // SAFETY: the array was handed to this process to free, is not null,
        // and is destroyed exactly once, here.
        let _ = unsafe { SafeArrayDestroy(self.0) };
    }
}

/// The first of the rectangles a text range covers.
fn first_rectangle(range: &IUIAutomationTextRange) -> Option<Rect> {
    // SAFETY: a live range.
    let array = unsafe { range.GetBoundingRectangles() }.ok()?;
    if array.is_null() {
        return None;
    }
    let array = Array(array);
    // SAFETY: a live array of one dimension.
    let low = unsafe { SafeArrayGetLBound(array.0, 1) }.ok()?;
    // SAFETY: as above.
    let high = unsafe { SafeArrayGetUBound(array.0, 1) }.ok()?;
    // Four numbers a rectangle: left, top, width, height.
    if high.saturating_sub(low) < 3 {
        return None;
    }
    let mut data = std::ptr::null_mut();
    // SAFETY: a live array, and a valid place to write; unlocked below.
    unsafe { SafeArrayAccessData(array.0, &mut data) }.ok()?;
    // SAFETY: the array is of doubles, as `GetBoundingRectangles` documents, and
    // holds at least four, checked above. Copied out while it is locked.
    let numbers = (!data.is_null()).then(|| unsafe { data.cast::<[f64; 4]>().read_unaligned() });
    // SAFETY: locked by the call above; `data` is not read again.
    let _ = unsafe { SafeArrayUnaccessData(array.0) };
    numbers.map(|[x, y, width, height]| Rect { x, y, width, height })
}

/// Where a caret's range is. An empty range may cover no rectangle, and then
/// the character beside it does.
fn range_rect(range: &IUIAutomationTextRange) -> Option<Rect> {
    first_rectangle(range).or_else(|| {
        // SAFETY: a live range.
        let wider = unsafe { range.Clone() }.ok()?;
        // SAFETY: a live range of our own to change.
        unsafe { wider.ExpandToEnclosingUnit(TextUnit_Character) }.ok()?;
        first_rectangle(&wider)
    })
}

/// The caret Windows itself draws, for programs that use it.
fn system_caret() -> Option<Rect> {
    let mut info = GUITHREADINFO {
        cbSize: u32::try_from(size_of::<GUITHREADINFO>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: thread 0 means the foreground one; `info` has its size filled in.
    if unsafe { GetGUIThreadInfo(0, &mut info) } == 0 || info.hwndCaret.is_null() {
        return None;
    }
    let caret = info.rcCaret;
    if caret.right <= caret.left && caret.bottom <= caret.top {
        return None;
    }
    let mut top_left = POINT { x: caret.left, y: caret.top };
    let mut bottom_right = POINT { x: caret.right, y: caret.bottom };
    // SAFETY: a window handle in, and a valid point to change.
    if unsafe { ClientToScreen(info.hwndCaret, &mut top_left) } == 0 {
        return None;
    }
    // SAFETY: as above.
    if unsafe { ClientToScreen(info.hwndCaret, &mut bottom_right) } == 0 {
        return None;
    }
    Some(rectangle(top_left.x, top_left.y, bottom_right.x, bottom_right.y))
}

/// The element's own rectangle. Nothing drawn answers an empty one.
fn bounds(element: &IUIAutomationElement) -> Option<Rect> {
    // SAFETY: a live element.
    let rect = unsafe { element.CurrentBoundingRectangle() }.ok()?;
    let rect = rectangle(rect.left, rect.top, rect.right, rect.bottom);
    (rect.width > 0.0 && rect.height > 0.0).then_some(rect)
}

/// How dense the front window's screen is; 0 where that is not known.
fn front_dpi() -> u32 {
    // SAFETY: no arguments.
    let front = unsafe { GetForegroundWindow() };
    // SAFETY: a window handle or null in, which answers 0.
    unsafe { GetDpiForWindow(front) }
}

fn is_one_line(rect: Rect, dpi: u32) -> bool {
    let scale = if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 };
    rect.width > 0.0 && rect.height > 0.0 && rect.height <= ONE_LINE * scale
}

/// The sub-blocks to look for a program's description in: the languages the
/// version resource lists (pairs of 16-bit language and code page), and then
/// US English, which some programs have without listing it.
fn description_blocks(translations: &[u8]) -> Vec<String> {
    let listed = translations.chunks_exact(4).filter_map(|pair| match *pair {
        [a, b, c, d] => Some((u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))),
        _ => None,
    });
    listed
        .chain([(0x0409, 0x04b0), (0x0409, 0x04e4)])
        .map(|(language, page)| {
            format!("\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription")
        })
        .collect()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The value at `path` in a version resource, and its length as Windows counts
/// it: bytes for binary values, characters for text.
fn query(block: &[u32], path: &str) -> Option<(*const u8, usize)> {
    let path = wide(path);
    let mut value = std::ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: `block` was filled by `GetFileVersionInfoW`; `path` ends in NUL;
    // the other two are valid places to write.
    let ok =
        unsafe { VerQueryValueW(block.as_ptr().cast(), path.as_ptr(), &mut value, &mut length) };
    if ok == 0 || value.is_null() || length == 0 {
        return None;
    }
    Some((value.cast_const().cast(), usize::try_from(length).ok()?))
}

/// What the executable at `path` calls itself.
fn description(path: &str) -> Option<String> {
    let path = wide(path);
    let mut unused = 0u32;
    // SAFETY: `path` ends in NUL; `unused` is a valid place to write.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), &mut unused) };
    if size == 0 {
        return None;
    }
    // Of `u32`s, for the alignment the resource's structures need.
    let mut block = vec![0u32; usize::try_from(size).ok()?.div_ceil(4)];
    // SAFETY: `block` holds at least `size` bytes.
    let ok = unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, block.as_mut_ptr().cast()) };
    if ok == 0 {
        return None;
    }
    let translations = match query(&block, "\\VarFileInfo\\Translation") {
        // SAFETY: a binary value of `length` bytes inside `block`, which
        // outlives the slice.
        Some((value, length)) => unsafe { std::slice::from_raw_parts(value, length) },
        None => &[],
    };
    description_blocks(translations).iter().find_map(|sub_block| {
        let (value, length) = query(&block, sub_block)?;
        // SAFETY: a text value of `length` UTF-16 units inside `block`, aligned
        // as the resource format aligns its values.
        let units = unsafe { std::slice::from_raw_parts(value.cast::<u16>(), length) };
        text_of(units)
    })
}

/// The text up to its NUL, trimmed; `None` when there is nothing.
fn text_of(units: &[u16]) -> Option<String> {
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(units.get(..end).unwrap_or(&[]));
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDINARY: Traits =
        Traits { visible: true, cloaked: false, titled: true, ex_style: 0, owned: false };

    #[test]
    fn only_what_the_taskbar_would_list_is_a_window_to_go_to() {
        assert!(is_listed(&ORDINARY, "Chrome_WidgetWin_1"));
        assert!(!is_listed(&Traits { visible: false, ..ORDINARY }, "x"));
        assert!(!is_listed(&Traits { cloaked: true, ..ORDINARY }, "x"));
        assert!(!is_listed(&Traits { titled: false, ..ORDINARY }, "x"));
        assert!(!is_listed(&Traits { owned: true, ..ORDINARY }, "x"));
        assert!(!is_listed(&Traits { ex_style: WS_EX_TOOLWINDOW, ..ORDINARY }, "x"));
        let app = Traits { ex_style: WS_EX_TOOLWINDOW | WS_EX_APPWINDOW, owned: true, ..ORDINARY };
        assert!(is_listed(&app, "x"));
        for class in SHELL_CLASSES {
            assert!(!is_listed(&ORDINARY, class));
        }
    }

    #[test]
    fn an_id_is_the_window_handle_in_hex() {
        assert_eq!(parse_id(&format_id(0x000A_04F2)), Some(0x000A_04F2));
        assert_eq!(parse_id("0"), None);
        assert_eq!(parse_id(""), None);
        assert_eq!(parse_id("window"), None);
    }

    #[test]
    fn a_focused_edit_takes_text_unless_it_is_read_only() {
        let edit = Element { kind: Kind::Edit, focused: true, value: true, ..Element::default() };
        assert!(takes_text(&edit));
        assert!(!takes_text(&Element { read_only: Some(true), ..edit }));
        assert!(!takes_text(&Element { focused: false, ..edit }));
        let page = Element {
            kind: Kind::Document,
            focused: true,
            text: true,
            read_only: Some(true),
            ..Element::default()
        };
        assert!(!takes_text(&page));
    }

    #[test]
    fn anything_else_takes_text_only_with_an_editor_or_a_caret() {
        let other = Element { focused: true, text: true, value: true, ..Element::default() };
        assert!(!takes_text(&other));
        assert!(takes_text(&Element { caret: true, ..other }));
        assert!(takes_text(&Element { edit: true, ..other }));
    }

    #[test]
    fn a_first_no_field_is_not_believed() {
        assert_eq!(believed(Field::None, true), Field::Unknown);
        assert_eq!(believed(Field::None, false), Field::None);
        assert_eq!(believed(Field::Secret, true), Field::Secret);
    }

    #[test]
    fn a_tall_rectangle_is_not_a_cursor() {
        let line = Rect { x: 0.0, y: 0.0, width: 200.0, height: 90.0 };
        assert!(!is_one_line(line, 96));
        assert!(is_one_line(line, 144));
        assert!(!is_one_line(Rect::default(), 96));
    }

    #[test]
    fn the_listed_languages_are_looked_in_before_english() {
        let blocks = description_blocks(&[0x07, 0x04, 0xb0, 0x04]);
        assert_eq!(
            blocks.first().map(String::as_str),
            Some(r"\StringFileInfo\040704b0\FileDescription")
        );
        assert_eq!(blocks.len(), 3);
        assert_eq!(description_blocks(&[1, 2]).len(), 2);
    }

    #[test]
    fn a_description_ends_at_its_nul_and_may_be_nothing() {
        assert_eq!(text_of(&wide("Google Chrome ")), Some(String::from("Google Chrome")));
        assert_eq!(text_of(&wide("  ")), None);
        assert_eq!(text_of(&[]), None);
    }
}
