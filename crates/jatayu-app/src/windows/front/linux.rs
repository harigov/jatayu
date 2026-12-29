//! Linux: through GTK, on its own thread.
//!
//! Tauri's `set_focus` does nothing for a window its own `show` has not reached
//! yet, so raising a hidden one would show it and leave it behind.

use gtk::prelude::{Cast, GtkWindowExt, WidgetExt};
use tauri::{AppHandle, Manager, WebviewWindow};

pub(super) fn bring(app: &AppHandle, label: &str, token: Option<String>) {
    let Some(window) = app.get_webview_window(label) else { return };
    let _ = app.run_on_main_thread(move || {
        let _ = window.unminimize();
        let _ = window.show();
        // Once what Tauri has queued is done, a window's own first hide among
        // it, which would otherwise come after it was presented and take the
        // keyboard's proof with it.
        gtk::glib::idle_add_local_once(move || present(&window, token.as_deref()));
    });
}

fn present(window: &WebviewWindow, token: Option<&str>) {
    let Ok(gtk_window) = window.gtk_window() else { return };
    // What lets a window from a program nobody is looking at take the
    // keyboard, on Wayland and X11 both.
    if let Some(token) = token {
        gtk_window.set_startup_id(token);
    }
    // One built not to take the keyboard holds to that until it is first
    // drawn, which may be now.
    gtk_window.set_accept_focus(true);
    gtk_window.deiconify();
    gtk_window.show_all();
    // X11 takes the server's own time as proof enough. See `panel::window`.
    match gtk_window.window().and_then(|w| w.downcast::<gdkx11::X11Window>().ok()) {
        Some(x11) => gtk_window.present_with_time(gdkx11::functions::x11_get_server_time(&x11)),
        None => gtk_window.present(),
    }
    // The window having the keyboard is not the page having it.
    let _ = AsRef::<tauri::Webview>::as_ref(window).set_focus();
}
