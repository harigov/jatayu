//! The Dock icon's menu: every app, each opening in a window of its own.
//!
//! macOS asks the application's delegate for it (`applicationDockMenu:`).
//! The delegate is tao's and Tauri has no way to say what the menu holds, so
//! the method is added to its class as the app runs.

use std::ffi::{CStr, CString};
use std::sync::OnceLock;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Imp, NSObject, Sel};
use objc2::{AnyThread, class, define_class, msg_send, sel};
use tauri::AppHandle;

use crate::windows::{self, APPS, Open};

/// `- (NSMenu *)applicationDockMenu:(NSApplication *)sender`.
type DockMenu = extern "C-unwind" fn(*const AnyObject, Sel, *const AnyObject) -> *mut AnyObject;

/// What [`DockMenu`] is to the runtime: an object, from an object, a selector
/// and an object.
const DOCK_MENU_TYPES: &CStr = c"@@:@";

/// For the two methods below, which AppKit calls with nothing of ours.
static APP: OnceLock<AppHandle> = OnceLock::new();

/// The address of the [`DockTarget`], which is never released: a menu item
/// does not keep its target alive.
static TARGET: OnceLock<usize> = OnceLock::new();

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "JatayuDockTarget"]
    struct DockTarget;

    impl DockTarget {
        #[unsafe(method(openApp:))]
        fn open_app(&self, item: &AnyObject) {
            // SAFETY: the sender of a menu item's action is the NSMenuItem,
            // whose `tag` is an NSInteger.
            let tag: isize = unsafe { msg_send![item, tag] };
            open(tag);
        }
    }
);

/// Open the window of the app at `tag` in [`APPS`].
fn open(tag: isize) {
    let Some(&(section, _)) = usize::try_from(tag).ok().and_then(|at| APPS.get(at)) else {
        return;
    };
    let Some(app) = APP.get().cloned() else { return };
    tauri::async_runtime::spawn(async move {
        let how = Open { focus: true, token: None };
        if let Err(e) = windows::open(&app, section, how).await {
            tracing::warn!(error = ?e, section, "an app could not be opened from the Dock");
        }
    });
}

/// Add the menu to the Dock icon. On the main thread, once the application has
/// finished launching and so has its delegate.
pub(super) fn install(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    // SAFETY: on the main thread, as AppKit wants. `sharedApplication` answers
    // the one NSApplication, and `delegate` an object or nil, which the
    // application goes on holding.
    let delegate: *const AnyObject = unsafe {
        let application: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        msg_send![&*application, delegate]
    };
    // SAFETY: the delegate just answered, alive as long as the application.
    let Some(delegate) = (unsafe { delegate.as_ref() }) else {
        tracing::warn!("there is no application delegate to give the Dock menu to");
        return;
    };
    let class: &AnyClass = delegate.class();
    // Whoever answers it already has a menu of their own to show.
    if class.responds_to(sel!(applicationDockMenu:)) {
        return;
    }
    let target: Retained<DockTarget> = {
        let new = DockTarget::alloc().set_ivars(());
        // SAFETY: NSObject's `init`, on an object just allocated.
        unsafe { msg_send![super(new), init] }
    };
    let _ = TARGET.set(Retained::into_raw(target) as usize);
    // SAFETY: the class is registered and lives as long as the process. The
    // function takes what the runtime passes a method of one object argument
    // (the receiver, the selector, the argument) and answers an object, which
    // is what the types say; an `Imp` is only ever called by those types.
    let added = unsafe {
        objc2::ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            sel!(applicationDockMenu:),
            std::mem::transmute::<DockMenu, Imp>(dock_menu),
            DOCK_MENU_TYPES.as_ptr(),
        )
    };
    if !added.as_bool() {
        tracing::warn!("the Dock menu could not be added");
    }
}

/// The delegate's `applicationDockMenu:`, asked each time the menu is opened,
/// on the main thread.
extern "C-unwind" fn dock_menu(_: *const AnyObject, _: Sel, _: *const AnyObject) -> *mut AnyObject {
    let Some(&target) = TARGET.get() else { return std::ptr::null_mut() };
    let target = target as *const AnyObject;
    // SAFETY: `+new` on NSMenu answers a menu.
    let menu: Retained<AnyObject> = unsafe { msg_send![class!(NSMenu), new] };
    let no_key = string("");
    for (at, &(section, name)) in APPS.iter().enumerate() {
        // Home is Jatayu, which the icon itself opens.
        if section == "overview" {
            continue;
        }
        let title = string(name);
        // SAFETY: the designated initialiser of NSMenuItem, given two
        // NSStrings and a selector.
        let item: Retained<AnyObject> = unsafe {
            let new: Allocated<AnyObject> = msg_send![class!(NSMenuItem), alloc];
            msg_send![
                new,
                initWithTitle: &*title,
                action: sel!(openApp:),
                keyEquivalent: &*no_key
            ]
        };
        // SAFETY: `setTag:` takes an NSInteger; `setTarget:` an object, which
        // it does not retain and which is never released; `addItem:` an item
        // that is in no other menu.
        unsafe {
            let _: () = msg_send![&*item, setTag: at as isize];
            let _: () = msg_send![&*item, setTarget: target];
            let _: () = msg_send![&*menu, addItem: &*item];
        }
    }
    // The caller does not own what this method answers.
    Retained::autorelease_return(menu)
}

/// `text` as an NSString.
fn string(text: &str) -> Retained<AnyObject> {
    let text = CString::new(text).unwrap_or_default();
    // SAFETY: a NUL-terminated UTF-8 string, which is copied before this
    // returns.
    unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
}
