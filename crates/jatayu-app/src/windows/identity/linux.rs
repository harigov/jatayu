//! Linux: a window's app id under Wayland, its class under X11.
//!
//! GTK 3 gives every window the program's name. Under Wayland another can be
//! said only once the window is mapped, and is forgotten when it is hidden, so
//! it is said at every map. X11 keeps what it is told, and wants it before the
//! first.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CString, c_char};

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::{Cast, ObjectExt, WidgetExt, WidgetExtManual};
use tauri::WebviewWindow;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, PropMode};
use x11rb::wrapper::ConnectionExt;

#[link(name = "gdk-3")]
unsafe extern "C" {
    fn gdk_wayland_window_set_application_id(
        window: *mut gtk::gdk::ffi::GdkWindow,
        application_id: *const c_char,
    ) -> gtk::glib::ffi::gboolean;
}

pub(super) const TOLD: bool = true;

/// The program's own name, should GLib not say one.
const PROGRAM: &str = "jatayu-app";

/// What a window that was given an id is listened to with.
struct Given {
    window: gtk::glib::WeakRef<gtk::ApplicationWindow>,
    mapped: gtk::glib::SignalHandlerId,
}

thread_local! {
    /// By label. GTK's thread's alone.
    static GIVEN: RefCell<HashMap<String, Given>> = RefCell::default();
}

pub(super) fn give(window: &WebviewWindow, id: &str) {
    let (shown, id) = (window.clone(), id.to_string());
    let _ = window.run_on_main_thread(move || {
        let Ok(gtk_window) = shown.gtk_window() else { return };
        forget(shown.label());
        let each = id.clone();
        let mapped = gtk_window.connect_map_event(move |window, _| {
            name(window, &each);
            gtk::glib::Propagation::Proceed
        });
        // An X11 window exists once realized, which mapping it would do too
        // late.
        gtk_window.realize();
        name(&gtk_window, &id);
        GIVEN.with_borrow_mut(|given| {
            given
                .insert(shown.label().to_string(), Given { window: gtk_window.downgrade(), mapped })
        });
    });
}

pub(super) fn take(window: &WebviewWindow) {
    let shown = window.clone();
    let _ = window.run_on_main_thread(move || {
        if !forget(shown.label()) {
            return;
        }
        if let Ok(gtk_window) = shown.gtk_window() {
            name(&gtk_window, &program());
        }
    });
}

pub(super) fn process() {}

/// Stop listening to the window labelled `label`; whether it was listened to.
fn forget(label: &str) -> bool {
    let Some(given) = GIVEN.with_borrow_mut(|given| given.remove(label)) else { return false };
    if let Some(window) = given.window.upgrade() {
        window.disconnect(given.mapped);
    }
    true
}

fn program() -> String {
    gtk::glib::prgname().map_or_else(|| PROGRAM.to_string(), |name| name.to_string())
}

/// Tell the desktop `window` is `id`'s. Before a window is mapped Wayland
/// ignores it, which the map does again.
fn name(window: &gtk::ApplicationWindow, id: &str) {
    let Some(surface) = window.window() else { return };
    if let Some(x11) = surface.downcast_ref::<gdkx11::X11Window>() {
        // So that the X server has the window before another connection
        // speaks of it.
        surface.display().sync();
        if let Err(e) = class(x11.xid() as u32, id) {
            tracing::warn!(error = %e, "a window’s class could not be set");
        }
    } else if surface.type_().name() == "GdkWaylandWindow" {
        let Ok(id) = CString::new(id) else { return };
        // SAFETY: a live GdkWindow of the Wayland kind, as just checked, on
        // GTK's thread, and a string that outlives the call.
        unsafe {
            gdk_wayland_window_set_application_id(surface.to_glib_none().0, id.as_ptr());
        }
    }
}

/// WM_CLASS: the instance and the class, each ended by a nought.
fn class(window: u32, id: &str) -> Result<(), Box<dyn std::error::Error>> {
    // The program's own goes back as GDK had it: the class capitalised.
    let class = if id == program() { capitalised(id) } else { id.to_string() };
    let value = format!("{id}\0{class}\0");
    let (connection, _) = x11rb::connect(None)?;
    connection
        .change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            value.as_bytes(),
        )?
        .check()?;
    connection.flush()?;
    Ok(())
}

fn capitalised(name: &str) -> String {
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}
