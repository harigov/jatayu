//! macOS: the window list and Accessibility.
//!
//! - **Windows**: `CGWindowListCopyWindowInfo` lists what is on screen front
//!   to back, as [`crate::macos`] reads it, and needs no permission for who
//!   owns a window and where it is. Titles need Screen Recording; without it
//!   they are read through Accessibility. Minimised windows, and those of a
//!   hidden application, are asked of each application through Accessibility.
//!   A window that is only on another Space is in neither, so it is not
//!   listed.
//! - **Raising**: Accessibility picks the window, and the application is then
//!   brought forward.
//! - **The field**: Accessibility's focused element, and secure event input
//!   for the passwords it keeps to itself.
//!
//! Without the Accessibility permission nothing is asked for here: the field
//! is [`Field::Unknown`], and raising brings the application forward with
//! whichever window it had in front.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
    NSWorkspace,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFGetTypeID, CFRetained, CFString, CFType, CFTypeID, CGPoint,
    CGRect, CGSize,
};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListOption, kCGNullWindowID, kCGWindowAlpha,
    kCGWindowBounds, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName,
    kCGWindowOwnerPID,
};

use super::{Field, Open, Rect, Senses, Word};
use crate::macos::{WindowInfo, identify, number, string, window_list};
use crate::{Error, Result};

/// How long one application gets to answer. A hung one would otherwise hold
/// us for the system's own default, which is seconds.
const TIMEOUT: f32 = 0.25;

/// Anything smaller than this each way is a helper or a shadow, not a window
/// somebody would go to.
const SMALLEST: f64 = 60.0;

/// A field no higher than this is one line, so its own rectangle says where
/// the cursor is closely enough.
const ONE_LINE: f64 = 60.0;

/// How far apart, in points, the window list and Accessibility may put the
/// same window.
const SLACK: f64 = 2.0;

const GONE: &str = "That window is no longer open.";

/// The Accessibility functions used here. An element and an `AXValue` are
/// CoreFoundation objects, handled as [`CFType`].
mod ax {
    use std::ffi::c_void;

    use objc2_core_foundation::CFTypeID;

    /// `AXError`.
    pub type Status = i32;
    pub const SUCCESS: Status = 0;
    /// `kAXErrorNoValue`: asked and answered, and there is nothing.
    pub const NO_VALUE: Status = -25212;
    /// `kAXErrorFailure`, also used here for an answer of the wrong kind.
    pub const FAILURE: Status = -25200;

    /// `AXValueType`.
    pub const POINT: u32 = 1;
    pub const SIZE: u32 = 2;
    pub const RECT: u32 = 3;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        pub fn AXIsProcessTrusted() -> u8;
        pub fn AXUIElementGetTypeID() -> CFTypeID;
        pub fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
        pub fn AXUIElementCreateSystemWide() -> *const c_void;
        pub fn AXUIElementCopyAttributeValue(
            element: *const c_void,
            attribute: *const c_void,
            value: *mut *const c_void,
        ) -> Status;
        pub fn AXUIElementCopyParameterizedAttributeValue(
            element: *const c_void,
            attribute: *const c_void,
            parameter: *const c_void,
            value: *mut *const c_void,
        ) -> Status;
        pub fn AXUIElementSetAttributeValue(
            element: *const c_void,
            attribute: *const c_void,
            value: *const c_void,
        ) -> Status;
        pub fn AXUIElementIsAttributeSettable(
            element: *const c_void,
            attribute: *const c_void,
            settable: *mut u8,
        ) -> Status;
        pub fn AXUIElementPerformAction(element: *const c_void, action: *const c_void) -> Status;
        pub fn AXUIElementSetMessagingTimeout(element: *const c_void, seconds: f32) -> Status;
        pub fn AXUIElementGetPid(element: *const c_void, pid: *mut i32) -> Status;
        pub fn AXValueGetTypeID() -> CFTypeID;
        pub fn AXValueGetValue(value: *const c_void, kind: u32, out: *mut c_void) -> u8;
    }

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        pub fn IsSecureEventInputEnabled() -> u8;
    }
}

struct MacOs {
    /// The applications already asked to build their accessibility tree.
    asked: HashSet<i32>,
    /// The titles of the windows last listed, by id. Several windows of one
    /// application often have the same bounds, and without Screen Recording
    /// the window list has no title to tell them apart by.
    listed: HashMap<String, String>,
}

pub(super) fn here() -> bool {
    true
}

pub(super) fn senses(_key: Word) -> Box<dyn Senses> {
    Box::new(MacOs { asked: HashSet::new(), listed: HashMap::new() })
}

impl Senses for MacOs {
    fn windows(&mut self) -> Result<Vec<Open>> {
        // A pool of its own, here and below: these run on threads AppKit did
        // not make.
        let windows = autoreleasepool(|_| windows())?;
        self.listed =
            windows.iter().map(|window| (window.id.clone(), window.title.clone())).collect();
        Ok(windows)
    }

    fn raise(&mut self, id: &str) -> Result<()> {
        let listed = self.listed.get(id).map(String::as_str).unwrap_or_default();
        autoreleasepool(|_| raise(id, listed))
    }

    fn field(&mut self) -> Result<Field> {
        Ok(autoreleasepool(|_| field(&mut self.asked)))
    }
}

// ----- Accessibility -----

/// Whether this process has the Accessibility permission. Asks the person
/// nothing; the app does that where it explains why.
fn trusted() -> bool {
    // SAFETY: no arguments, and it only reads this process's own standing.
    let trusted = unsafe { ax::AXIsProcessTrusted() } != 0;
    if trusted && let Some(system) = system_wide() {
        // Set on the system-wide element it holds for every element this
        // process asks, including those handed back by others.
        // SAFETY: `system` is a live element.
        unsafe { ax::AXUIElementSetMessagingTimeout(raw(&system), TIMEOUT) };
    }
    trusted
}

fn raw(value: &CFType) -> *const c_void {
    (value as *const CFType).cast()
}

/// Takes over an object from a `Create` or `Copy` function.
///
/// # Safety
///
/// `pointer` must be null or a CoreFoundation object that the caller owns one
/// retain of.
unsafe fn owned(pointer: *const c_void) -> Option<CFRetained<CFType>> {
    let pointer = NonNull::new(pointer.cast_mut().cast::<CFType>())?;
    // SAFETY: the caller's promise above.
    Some(unsafe { CFRetained::from_raw(pointer) })
}

fn system_wide() -> Option<CFRetained<CFType>> {
    // SAFETY: a `Create` function, so the element is ours to release.
    unsafe { owned(ax::AXUIElementCreateSystemWide()) }
}

fn application(pid: i32) -> Option<CFRetained<CFType>> {
    // SAFETY: a `Create` function, so the element is ours to release. Any pid
    // is allowed; one that is gone fails when asked something.
    unsafe { owned(ax::AXUIElementCreateApplication(pid)) }
}

fn attribute(
    element: &CFType,
    name: &'static str,
) -> std::result::Result<CFRetained<CFType>, ax::Status> {
    let name = CFString::from_static_str(name);
    let mut value = std::ptr::null();
    // SAFETY: a live element and string, and a place for the answer.
    let status =
        unsafe { ax::AXUIElementCopyAttributeValue(raw(element), raw(&name), &raw mut value) };
    if status != ax::SUCCESS {
        return Err(status);
    }
    // SAFETY: a `Copy` function that succeeded hands over one retain.
    unsafe { owned(value) }.ok_or(ax::NO_VALUE)
}

fn text(element: &CFType, name: &'static str) -> Option<String> {
    attribute(element, name).ok()?.downcast::<CFString>().ok().map(|text| text.to_string())
}

fn flag(element: &CFType, name: &'static str) -> bool {
    attribute(element, name)
        .ok()
        .and_then(|value| value.downcast::<CFBoolean>().ok())
        .is_some_and(|flag| flag.as_bool())
}

fn settable(element: &CFType, name: &'static str) -> bool {
    let name = CFString::from_static_str(name);
    let mut settable = 0u8;
    // SAFETY: a live element and string, and a place for a `Boolean`.
    let status =
        unsafe { ax::AXUIElementIsAttributeSettable(raw(element), raw(&name), &raw mut settable) };
    status == ax::SUCCESS && settable != 0
}

/// Sets a yes or no. What cannot be set is left as it was, and what follows
/// shows whether it mattered.
fn set(element: &CFType, name: &'static str, value: bool) {
    let name = CFString::from_static_str(name);
    let value: &CFType = CFBoolean::new(value);
    // SAFETY: a live element, string and boolean.
    unsafe { ax::AXUIElementSetAttributeValue(raw(element), raw(&name), raw(value)) };
}

fn perform(element: &CFType, action: &'static str) {
    let action = CFString::from_static_str(action);
    // SAFETY: a live element and string.
    unsafe { ax::AXUIElementPerformAction(raw(element), raw(&action)) };
}

fn pid_of(element: &CFType) -> Option<i32> {
    let mut pid = 0;
    // SAFETY: a live element, and a place for a `pid_t`.
    let status = unsafe { ax::AXUIElementGetPid(raw(element), &raw mut pid) };
    (status == ax::SUCCESS && pid > 0).then_some(pid)
}

/// Reads an `AXValue` holding a `T`.
///
/// # Safety
///
/// `T` must be the C layout that `kind` names.
unsafe fn read_value<T: Default>(value: &CFType, kind: u32) -> Option<T> {
    // SAFETY: no arguments.
    if CFGetTypeID(Some(value)) != unsafe { ax::AXValueGetTypeID() } {
        return None;
    }
    let mut out = T::default();
    // SAFETY: `value` is an `AXValue`, checked above, and `out` has the layout
    // of `kind` by the caller's promise. It answers false, writing nothing,
    // when the value holds something else.
    let read = unsafe { ax::AXValueGetValue(raw(value), kind, (&raw mut out).cast()) };
    (read != 0).then_some(out)
}

/// Where an element is, by its own position and size.
fn frame(element: &CFType) -> Option<Rect> {
    let position = attribute(element, "AXPosition").ok()?;
    let size = attribute(element, "AXSize").ok()?;
    // SAFETY: `CGPoint` is what `kAXValueTypeCGPoint` names.
    let position: CGPoint = unsafe { read_value(&position, ax::POINT) }?;
    // SAFETY: `CGSize` is what `kAXValueTypeCGSize` names.
    let size: CGSize = unsafe { read_value(&size, ax::SIZE) }?;
    Some(Rect { x: position.x, y: position.y, width: size.width, height: size.height })
}

/// Where the text cursor, or the start of the selection, is drawn.
fn selection_bounds(element: &CFType, range: &CFType) -> Option<Rect> {
    let name = CFString::from_static_str("AXBoundsForRange");
    let mut value = std::ptr::null();
    // SAFETY: a live element, string and parameter, and a place for the answer.
    // The parameter is the `AXValue` of a `CFRange` the element gave us.
    let status = unsafe {
        ax::AXUIElementCopyParameterizedAttributeValue(
            raw(element),
            raw(&name),
            raw(range),
            &raw mut value,
        )
    };
    if status != ax::SUCCESS {
        return None;
    }
    // SAFETY: a `Copy` function that succeeded hands over one retain.
    let value = unsafe { owned(value) }?;
    // SAFETY: `CGRect` is what `kAXValueTypeCGRect` names.
    let rect: CGRect = unsafe { read_value(&value, ax::RECT) }?;
    Some(rectangle(rect))
}

/// A window as its application describes it.
struct AxWindow {
    element: CFRetained<CFType>,
    title: String,
    at: Rect,
    minimised: bool,
}

/// An application's windows, front one first. None where it does not answer.
/// Those only on another Space are not told.
fn ax_windows(pid: i32) -> Vec<AxWindow> {
    let Some(list) = application(pid)
        .and_then(|app| attribute(&app, "AXWindows").ok())
        .and_then(|value| value.downcast::<CFArray>().ok())
    else {
        return Vec::new();
    };
    // SAFETY: `AXWindows` is an array of CoreFoundation objects; each is
    // checked to be an element before it is used as one.
    let list: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(list) };
    // SAFETY: no arguments.
    let element_type: CFTypeID = unsafe { ax::AXUIElementGetTypeID() };
    list.iter()
        .filter(|element| CFGetTypeID(Some(element)) == element_type)
        .map(|element| AxWindow {
            title: text(&element, "AXTitle").unwrap_or_default(),
            at: frame(&element).unwrap_or_default(),
            minimised: flag(&element, "AXMinimized"),
            element,
        })
        .collect()
}

fn seen(windows: &[AxWindow]) -> Vec<Seen<'_>> {
    windows.iter().map(|window| Seen { at: window.at, title: &window.title }).collect()
}

// ----- The window list -----

/// An ordinary window as the window list has it.
struct Listed {
    number: u32,
    pid: i32,
    owner: String,
    title: String,
    at: Rect,
}

fn rectangle(rect: CGRect) -> Rect {
    Rect { x: rect.origin.x, y: rect.origin.y, width: rect.size.width, height: rect.size.height }
}

fn listed(window: &WindowInfo) -> Option<Listed> {
    // SAFETY: CoreGraphics' constant keys, valid for the life of the process.
    let (layer, number_key, pid, owner, name, alpha, bounds) = unsafe {
        (
            kCGWindowLayer,
            kCGWindowNumber,
            kCGWindowOwnerPID,
            kCGWindowOwnerName,
            kCGWindowName,
            kCGWindowAlpha,
            kCGWindowBounds,
        )
    };
    if number(window, layer)?.as_i64()? != 0 {
        return None;
    }
    // A window nobody can see is nobody's place to go.
    if number(window, alpha).and_then(|alpha| alpha.as_f64()).is_some_and(|alpha| alpha <= 0.0) {
        return None;
    }
    let bounds = window.get(bounds)?.downcast::<CFDictionary>().ok()?;
    let mut rect = CGRect::default();
    // SAFETY: `kCGWindowBounds` is the dictionary form of a rectangle, and
    // `rect` is a place for one. It answers false for anything else.
    if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &raw mut rect) } {
        return None;
    }
    let at = rectangle(rect);
    if !big_enough(at) {
        return None;
    }
    Some(Listed {
        number: u32::try_from(number(window, number_key)?.as_i64()?).ok()?,
        pid: number(window, pid)?.as_i32()?,
        owner: string(window, owner).unwrap_or_default(),
        title: string(window, name).unwrap_or_default(),
        at,
    })
}

fn ordinary(options: CGWindowListOption, relative: u32) -> Option<Vec<Listed>> {
    let list = window_list(options, relative)?;
    Some(list.iter().filter_map(|window| listed(&window)).collect())
}

fn on_screen() -> Option<Vec<Listed>> {
    ordinary(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        kCGNullWindowID,
    )
}

fn running(pid: i32) -> Option<Retained<NSRunningApplication>> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
}

/// The app id and name, as the watcher has them.
fn called(app: Option<&NSRunningApplication>, owner: &str) -> Option<(String, String)> {
    let bundle_id = app.and_then(|app| app.bundleIdentifier()).map(|id| id.to_string());
    let localized_name = app.and_then(|app| app.localizedName()).map(|name| name.to_string());
    identify(bundle_id, localized_name, owner)
}

fn windows() -> Result<Vec<Open>> {
    let Some(shown) = on_screen() else {
        return Err(Error::Unavailable("macOS did not say which windows are open.".into()));
    };
    let trusted = trusted();
    let own = std::process::id() as i32;
    // Each application is asked once, so a hung one costs one timeout.
    let mut asked: HashMap<i32, Vec<AxWindow>> = HashMap::new();

    // Titles the window list leaves out, paired window for window within each
    // application, both being front to back.
    let mut titles: Vec<String> = shown.iter().map(|window| window.title.clone()).collect();
    if trusted {
        let untitled: HashSet<i32> = shown
            .iter()
            .filter(|window| window.title.is_empty() && window.pid != own)
            .map(|window| window.pid)
            .collect();
        for pid in untitled {
            let theirs = asked.entry(pid).or_insert_with(|| ax_windows(pid));
            let indices: Vec<usize> =
                (0..shown.len()).filter(|&index| shown[index].pid == pid).collect();
            let wanted: Vec<Seen<'_>> = indices
                .iter()
                .map(|&index| Seen { at: shown[index].at, title: &shown[index].title })
                .collect();
            for (&index, found) in indices.iter().zip(pair(&wanted, &seen(theirs))) {
                if let Some(found) = found
                    && titles[index].is_empty()
                {
                    titles[index].clone_from(&theirs[found].title);
                }
            }
        }
    }

    let mut open = Vec::new();
    for (index, (window, title)) in shown.iter().zip(titles).enumerate() {
        // Ours counts towards which is first, and is then left out.
        if window.pid == own {
            continue;
        }
        let app = running(window.pid);
        let Some((app_id, name)) = called(app.as_deref(), &window.owner) else {
            continue;
        };
        open.push(Open {
            id: window.number.to_string(),
            app_id,
            name,
            title,
            at: window.at,
            front: index == 0 && app.is_some_and(|app| app.isActive()),
        });
    }

    if !trusted {
        return Ok(open);
    }

    // What is minimised or hidden is not on screen. The whole window list
    // still has it, and its number is the better id: it stays the same once
    // the window is back.
    let mut everything: Option<Vec<Listed>> = None;
    let mut taken: HashSet<u32> = shown.iter().map(|window| window.number).collect();
    let applications = NSWorkspace::sharedWorkspace().runningApplications();
    for index in 0..applications.count() {
        let app = applications.objectAtIndex(index);
        let pid = app.processIdentifier();
        if pid <= 0
            || pid == own
            || app.activationPolicy() != NSApplicationActivationPolicy::Regular
        {
            continue;
        }
        let hidden = app.isHidden();
        let theirs = asked.remove(&pid).unwrap_or_else(|| ax_windows(pid));
        let tucked: Vec<&AxWindow> =
            theirs.iter().filter(|window| hidden || window.minimised).collect();
        if tucked.is_empty() {
            continue;
        }
        let Some((app_id, name)) = called(Some(&app), "") else {
            continue;
        };
        let everything = everything.get_or_insert_with(|| {
            ordinary(CGWindowListOption::OptionAll, kCGNullWindowID).unwrap_or_default()
        });
        let candidates: Vec<&Listed> = everything
            .iter()
            .filter(|window| window.pid == pid && !taken.contains(&window.number))
            .collect();
        let wanted: Vec<Seen<'_>> =
            tucked.iter().map(|window| Seen { at: window.at, title: &window.title }).collect();
        let have: Vec<Seen<'_>> =
            candidates.iter().map(|window| Seen { at: window.at, title: &window.title }).collect();
        for (position, (window, found)) in tucked.iter().zip(pair(&wanted, &have)).enumerate() {
            let id = match found {
                Some(found) => {
                    taken.insert(candidates[found].number);
                    candidates[found].number.to_string()
                }
                None => {
                    let nth = tucked[..position]
                        .iter()
                        .filter(|before| before.title == window.title)
                        .count();
                    ax_id(pid, nth, &window.title)
                }
            };
            open.push(Open {
                id,
                app_id: app_id.clone(),
                name: name.clone(),
                title: window.title.clone(),
                at: Rect::default(),
                front: false,
            });
        }
    }
    Ok(open)
}

// ----- Raising -----

fn gone() -> Error {
    Error::Failed(GONE.into())
}

/// `listed` is the title the window was last listed with, or empty.
fn raise(id: &str, listed: &str) -> Result<()> {
    let trusted = trusted();
    let (pid, app, windows, found) = match parse_id(id).ok_or_else(gone)? {
        Id::Number(wanted) => {
            let window = ordinary(CGWindowListOption::OptionIncludingWindow, wanted)
                .unwrap_or_default()
                .into_iter()
                .find(|window| window.number == wanted)
                .ok_or_else(gone)?;
            let app = running(window.pid).ok_or_else(gone)?;
            let windows = if trusted { ax_windows(window.pid) } else { Vec::new() };
            let title = if listed.is_empty() { &window.title } else { listed };
            let found = pair(&[Seen { at: window.at, title }], &seen(&windows))[0];
            (window.pid, app, windows, found)
        }
        Id::Accessibility { pid, nth, title } => {
            let app = running(pid).ok_or_else(gone)?;
            let windows = if trusted { ax_windows(pid) } else { Vec::new() };
            let hidden = app.isHidden();
            let found = windows
                .iter()
                .enumerate()
                .filter(|(_, window)| (hidden || window.minimised) && window.title == title)
                .nth(nth)
                // Already brought back since it was listed.
                .or_else(|| windows.iter().enumerate().find(|(_, window)| window.title == title))
                .map(|(index, _)| index);
            if trusted && found.is_none() {
                return Err(gone());
            }
            (pid, app, windows, found)
        }
    };

    if app.isHidden() {
        app.unhide();
    }
    if let Some(index) = found {
        let window = &windows[index];
        if window.minimised {
            set(&window.element, "AXMinimized", false);
        }
        perform(&window.element, "AXRaise");
        set(&window.element, "AXMain", true);
    }
    // Both ways of bringing it forward: macOS may turn down an activation
    // asked for by an application that is not in front, and Accessibility's is
    // not turned down. Without that permission the first is all there is.
    if trusted && let Some(element) = application(pid) {
        set(&element, "AXFrontmost", true);
    }
    // Ignored from macOS 14 on, and needed before it.
    #[allow(deprecated)]
    app.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
    Ok(())
}

// ----- The field -----

/// The application the keyboard goes to, by AppKit's account.
fn front_pid() -> Option<i32> {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
        .filter(|&pid| pid > 0)
}

fn field(asked: &mut HashSet<i32>) -> Field {
    // Somebody has asked the system to keep what is typed to themselves,
    // which is what a password field does, in a terminal too.
    // SAFETY: no arguments, and it only reads the window server's state.
    if unsafe { ax::IsSecureEventInputEnabled() } != 0 {
        return Field::Secret;
    }
    if !trusted() {
        return Field::Unknown;
    }
    let focused = system_wide()
        .ok_or(ax::FAILURE)
        .and_then(|system| attribute(&system, "AXFocusedUIElement"));
    let pid = focused.as_ref().ok().and_then(|element| pid_of(element)).or_else(front_pid);
    let Some(pid) = pid else {
        return Field::Unknown;
    };
    let app = application(pid);
    // Electron and Chromium build their tree only when asked, and what they
    // say before it is built is not to be believed.
    if asked.insert(pid) {
        if let Some(app) = &app {
            set(app, "AXManualAccessibility", true);
        }
        return Field::Unknown;
    }
    let focused = focused
        .or_else(|_| app.ok_or(ax::FAILURE).and_then(|app| attribute(&app, "AXFocusedUIElement")));
    match focused {
        Ok(element) => field_of(&element),
        Err(ax::NO_VALUE) => Field::None,
        Err(_) => Field::Unknown,
    }
}

fn field_of(element: &CFType) -> Field {
    // SAFETY: no arguments.
    if CFGetTypeID(Some(element)) != unsafe { ax::AXUIElementGetTypeID() } {
        return Field::Unknown;
    }
    let role = match attribute(element, "AXRole") {
        Ok(role) => match role.downcast::<CFString>() {
            Ok(role) => role.to_string(),
            Err(_) => return Field::Unknown,
        },
        Err(_) => return Field::Unknown,
    };
    let subrole = text(element, "AXSubrole").unwrap_or_default();
    let range = attribute(element, "AXSelectedTextRange").ok();
    let kind = by_role(&role, &subrole).unwrap_or_else(|| {
        by_traits(
            settable(element, "AXSelectedTextRange"),
            range.is_some(),
            text(element, "AXValue").is_some() && settable(element, "AXValue"),
        )
    });
    match kind {
        Kind::Secret => Field::Secret,
        Kind::Other => Field::None,
        Kind::Text => {
            let selection = range.as_ref().and_then(|range| selection_bounds(element, range));
            let at = frame(element).filter(|at| at.width > 0.0 && at.height > 0.0);
            Field::Text { cursor: cursor(selection, at), at }
        }
    }
}

// ----- What can be decided without asking anything -----

/// What an element is to somebody about to type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Secret,
    Other,
}

/// What the role settles by itself; `None` where the element has to be asked
/// more.
fn by_role(role: &str, subrole: &str) -> Option<Kind> {
    const SECRET: &str = "AXSecureTextField";
    if role == SECRET || subrole == SECRET {
        return Some(Kind::Secret);
    }
    match role {
        "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField" => Some(Kind::Text),
        // A page or a window with a selection in it is still nowhere to type.
        "AXWebArea" | "AXWindow" => Some(Kind::Other),
        _ => None,
    }
}

/// For a role that says nothing: whether it behaves as a field does.
fn by_traits(selection_settable: bool, has_selection: bool, value_settable_text: bool) -> Kind {
    if selection_settable || (value_settable_text && has_selection) {
        Kind::Text
    } else {
        Kind::Other
    }
}

/// The cursor if the application says where it is, else the field itself when
/// that is one line high. A cursor has no width, but always a height.
fn cursor(selection: Option<Rect>, field: Option<Rect>) -> Option<Rect> {
    selection
        .filter(|at| at.height > 0.0)
        .or_else(|| field.filter(|at| at.height > 0.0 && at.height <= ONE_LINE))
}

fn big_enough(at: Rect) -> bool {
    at.width >= SMALLEST && at.height >= SMALLEST
}

/// What two accounts of a window can be matched on.
#[derive(Debug, Clone, Copy)]
struct Seen<'a> {
    at: Rect,
    title: &'a str,
}

fn same_place(a: Rect, b: Rect) -> bool {
    big_enough(a)
        && (a.x - b.x).abs() <= SLACK
        && (a.y - b.y).abs() <= SLACK
        && (a.width - b.width).abs() <= SLACK
        && (a.height - b.height).abs() <= SLACK
}

/// For each of `wanted`, which of `have` is the same window, each taken at
/// most once: by place and title, then by place, then by title. Where those
/// leave a choice, the order of the two lists decides.
fn pair(wanted: &[Seen<'_>], have: &[Seen<'_>]) -> Vec<Option<usize>> {
    let titled = |a: &Seen<'_>, b: &Seen<'_>| !a.title.is_empty() && a.title == b.title;
    let mut found = vec![None; wanted.len()];
    let mut used = vec![false; have.len()];
    for pass in 0..3 {
        for (index, one) in wanted.iter().enumerate() {
            if found[index].is_some() {
                continue;
            }
            let next = have.iter().enumerate().position(|(other, two)| {
                !used[other]
                    && match pass {
                        0 => same_place(one.at, two.at) && titled(one, two),
                        1 => same_place(one.at, two.at),
                        _ => titled(one, two),
                    }
            });
            if let Some(other) = next {
                found[index] = Some(other);
                used[other] = true;
            }
        }
    }
    found
}

/// A window's id: the window list's number, or, for one it does not know, the
/// application, the title, and which of that title it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Id<'a> {
    Number(u32),
    Accessibility { pid: i32, nth: usize, title: &'a str },
}

fn ax_id(pid: i32, nth: usize, title: &str) -> String {
    format!("ax:{pid}:{nth}:{title}")
}

fn parse_id(id: &str) -> Option<Id<'_>> {
    let Some(rest) = id.strip_prefix("ax:") else {
        return id.parse().ok().map(Id::Number);
    };
    // The title is last, since it may hold colons of its own.
    let mut parts = rest.splitn(3, ':');
    Some(Id::Accessibility {
        pid: parts.next()?.parse().ok()?,
        nth: parts.next()?.parse().ok()?,
        title: parts.next()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, height: f64) -> Rect {
        Rect { x, y: 0.0, width: 800.0, height }
    }

    fn one(x: f64, title: &str) -> Seen<'_> {
        Seen { at: at(x, 600.0), title }
    }

    #[test]
    fn a_role_settles_what_it_can() {
        assert_eq!(by_role("AXTextField", "AXSecureTextField"), Some(Kind::Secret));
        assert_eq!(by_role("AXSecureTextField", ""), Some(Kind::Secret));
        assert_eq!(by_role("AXTextField", "AXSearchField"), Some(Kind::Text));
        assert_eq!(by_role("AXTextArea", ""), Some(Kind::Text));
        assert_eq!(by_role("AXWebArea", ""), Some(Kind::Other));
        assert_eq!(by_role("AXGroup", ""), None);
    }

    #[test]
    fn another_element_is_a_field_when_it_behaves_as_one() {
        assert_eq!(by_traits(true, false, false), Kind::Text);
        assert_eq!(by_traits(false, true, true), Kind::Text);
        assert_eq!(by_traits(false, false, true), Kind::Other);
        assert_eq!(by_traits(false, true, false), Kind::Other);
    }

    #[test]
    fn the_cursor_is_preferred_and_a_tall_field_does_not_stand_for_it() {
        let line = at(1.0, 20.0);
        assert_eq!(cursor(Some(at(2.0, 16.0)), Some(line)), Some(at(2.0, 16.0)));
        assert_eq!(cursor(Some(Rect::default()), Some(line)), Some(line));
        assert_eq!(cursor(None, Some(at(1.0, 400.0))), None);
    }

    #[test]
    fn windows_are_matched_by_place_and_then_title() {
        let have = [one(0.0, "Notes"), one(0.0, "Inbox"), one(900.0, "Draft")];
        assert_eq!(pair(&[one(1.0, "Inbox")], &have), [Some(1)]);
        assert_eq!(pair(&[one(900.0, "")], &have), [Some(2)]);
        assert_eq!(pair(&[one(5000.0, "Draft")], &have), [Some(2)]);
        assert_eq!(pair(&[one(5000.0, "")], &have), [None]);
    }

    #[test]
    fn alike_windows_are_taken_in_order_and_once() {
        let have = [one(0.0, "a"), one(0.0, "b")];
        assert_eq!(pair(&[one(0.0, ""), one(0.0, "")], &have), [Some(0), Some(1)]);
        // An exact match is not given away to one that has no title.
        assert_eq!(pair(&[one(0.0, ""), one(0.0, "a")], &have), [Some(1), Some(0)]);
    }

    #[test]
    fn ids_are_read_back() {
        assert_eq!(parse_id("412"), Some(Id::Number(412)));
        assert_eq!(
            parse_id(&ax_id(7, 1, "a: b")),
            Some(Id::Accessibility { pid: 7, nth: 1, title: "a: b" })
        );
        assert_eq!(parse_id("ax:7"), None);
        assert_eq!(parse_id("window"), None);
    }

    #[test]
    fn helpers_and_shadows_are_too_small() {
        assert!(big_enough(at(0.0, 60.0)));
        assert!(!big_enough(at(0.0, 30.0)));
    }
}
