//! Desktop notifications, sent without GTK.

use crate::APP_ID;
use gio::glib::{Variant, VariantTy};
use gio::prelude::*;
use std::collections::HashMap;

/// Shows a notification and repeats it on stderr, where it is seen even
/// without a notification service.
pub fn send(title: &str, body: &str) {
    eprintln!("{title}\n{body}");
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    // The body is markup; links are full of ampersands.
    let body = gio::glib::markup_escape_text(body);
    let hints = HashMap::from([("desktop-entry", APP_ID.to_variant())]);
    let args: Variant =
        ("URL Router", 0u32, APP_ID, title, body.as_str(), Vec::<String>::new(), hints, -1i32).to_variant();
    let _ = bus.call_sync(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "Notify",
        Some(&args),
        VariantTy::new("(u)").ok(),
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    );
}
