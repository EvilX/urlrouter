//! Desktop notifications, sent without GTK.

use crate::APP_ID;
use gio::glib::{Variant, VariantTy};
use gio::prelude::*;
use std::collections::HashMap;

/// Arguments of `org.freedesktop.Notifications.Notify`.
fn arguments(title: &str, body: &str) -> Variant {
    // The body is markup; links are full of ampersands.
    let body = gio::glib::markup_escape_text(body);
    // No `desktop-entry`: GNOME would drop the notification when we exit.
    let hints: HashMap<String, Variant> = HashMap::new();
    ("URL Router", 0u32, APP_ID, title, body.as_str(), Vec::<String>::new(), hints, -1i32).to_variant()
}

/// Shows a notification and repeats it on stderr, where it is seen even
/// without a notification service.
pub fn send(title: &str, body: &str) {
    eprintln!("{title}\n{body}");
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let _ = bus.call_sync(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "Notify",
        Some(&arguments(title, body)),
        VariantTy::new("(u)").ok(),
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GNOME Shell ties a notification with this hint to the application and
    /// removes it as soon as the sender exits, which the router does at once.
    #[test]
    fn notification_is_not_tied_to_this_process() {
        let hints = arguments("t", "b").child_value(6);
        assert!(hints.type_().as_str() == "a{sv}");
        assert!(gio::glib::VariantDict::new(Some(&hints)).lookup_value("desktop-entry", None).is_none());
    }

    #[test]
    fn body_is_escaped_markup() {
        assert_eq!(arguments("t", "https://a/?x=1&y=2").child_value(4).str(), Some("https://a/?x=1&amp;y=2"));
    }
}
