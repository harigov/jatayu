//! Do Not Disturb on Linux: GNOME's switch, and elsewhere what the
//! notification service says of itself, which KDE's does. See
//! [`super::desktop_quiet`].

pub(super) fn desktop_quiet() -> bool {
    use gtk::gio::prelude::SettingsExt;
    const SCHEMA: &str = "org.gnome.desktop.notifications";
    const KEY: &str = "show-banners";
    if crate::gnome::running() {
        crate::gnome::settings(SCHEMA, &[KEY]).is_some_and(|s| !s.boolean(KEY))
    } else {
        inhibited()
    }
}

/// The notification service's `Inhibited` property; a service that has none
/// answers with an error, which is not quiet. Asked through GIO, whose
/// blocking call is safe inside the async runtime where zbus's is not.
fn inhibited() -> bool {
    use gtk::gio;
    use gtk::glib::VariantTy;
    use gtk::glib::variant::ToVariant;
    const SERVICE: &str = "org.freedesktop.Notifications";

    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    let reply = bus.call_sync(
        Some(SERVICE),
        "/org/freedesktop/Notifications",
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(&(SERVICE, "Inhibited").to_variant()),
        VariantTy::new("(v)").ok(),
        gio::DBusCallFlags::NONE,
        500,
        gio::Cancellable::NONE,
    );
    reply
        .ok()
        .and_then(|reply| reply.child_value(0).as_variant())
        .and_then(|value| value.get::<bool>())
        .unwrap_or(false)
}
