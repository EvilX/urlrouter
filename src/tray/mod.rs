//! The icon in the top bar: a StatusNotifierItem with a menu, served over
//! D-Bus without GTK. GNOME shows it through the AppIndicator extension.

mod menu;

use crate::config::{self, Config};
use crate::i18n::{Msg, fill, tr};
use crate::{APP_ID, browsers, notify};
use gio::glib::{self, Variant, variant::ObjectPath};
use gio::prelude::*;
use menu::Menu;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::rc::Rc;

const NAME: &str = "dev.urlrouter.UrlRouter.Tray";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/Menu";
const CONTROL_PATH: &str = "/dev/urlrouter/Tray";
const MENU_INTERFACE: &str = "com.canonical.dbusmenu";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

const INTERFACES: &str = r#"<node>
<interface name="org.kde.StatusNotifierItem">
  <property name="Category" type="s" access="read"/>
  <property name="Id" type="s" access="read"/>
  <property name="Title" type="s" access="read"/>
  <property name="Status" type="s" access="read"/>
  <property name="IconName" type="s" access="read"/>
  <property name="IconThemePath" type="s" access="read"/>
  <property name="ItemIsMenu" type="b" access="read"/>
  <property name="Menu" type="o" access="read"/>
</interface>
<interface name="com.canonical.dbusmenu">
  <property name="Version" type="u" access="read"/>
  <property name="TextDirection" type="s" access="read"/>
  <property name="Status" type="s" access="read"/>
  <property name="IconThemePath" type="as" access="read"/>
  <method name="GetLayout">
    <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
    <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
  </method>
  <method name="GetGroupProperties">
    <arg type="ai" direction="in"/><arg type="as" direction="in"/><arg type="a(ia{sv})" direction="out"/>
  </method>
  <method name="GetProperty">
    <arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/>
  </method>
  <method name="Event">
    <arg type="i" direction="in"/><arg type="s" direction="in"/>
    <arg type="v" direction="in"/><arg type="u" direction="in"/>
  </method>
  <method name="EventGroup">
    <arg type="a(isvu)" direction="in"/><arg type="ai" direction="out"/>
  </method>
  <method name="AboutToShow">
    <arg type="i" direction="in"/><arg type="b" direction="out"/>
  </method>
  <method name="AboutToShowGroup">
    <arg type="ai" direction="in"/><arg type="ai" direction="out"/><arg type="ai" direction="out"/>
  </method>
  <signal name="ItemsPropertiesUpdated"><arg type="a(ia{sv})"/><arg type="a(ias)"/></signal>
  <signal name="LayoutUpdated"><arg type="u"/><arg type="i"/></signal>
</interface>
<interface name="dev.urlrouter.Tray">
  <method name="Quit"/>
</interface>
</node>"#;

/// Starts the icon in its own process. A copy that is already running, or a
/// turned off icon, makes the new process leave at once.
pub fn spawn() -> std::io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("--tray");
    browsers::spawn_detached(command)
}

/// Closes the icon, if there is one, until the next start.
pub fn stop() {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
    // Fails when there is no icon, which is just as good.
    let _ = bus.call_sync(
        Some(NAME),
        CONTROL_PATH,
        "dev.urlrouter.Tray",
        "Quit",
        None,
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1000,
        gio::Cancellable::NONE,
    );
}

struct Tray {
    bus: gio::DBusConnection,
    main_loop: glib::MainLoop,
    /// Found at the start: an update replaces the file under this process.
    program: PathBuf,
    config: RefCell<Config>,
    menu: RefCell<Menu>,
    revision: RefCell<u32>,
}

/// What the desktop runs at login.
pub fn run_at_login() -> ExitCode {
    let config = Config::load(&config::default_path()).unwrap_or_default();
    if config.autostart { run() } else { ExitCode::SUCCESS }
}

pub fn run() -> ExitCode {
    let config = Config::load(&config::default_path()).unwrap_or_default();
    if !config.tray {
        return ExitCode::SUCCESS;
    }
    let (bus, program) =
        match (gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE), std::env::current_exe()) {
            (Ok(bus), Ok(program)) => (bus, program),
            (Err(e), _) => return fail(&e.to_string()),
            (_, Err(e)) => return fail(&e.to_string()),
        };
    let tray = Rc::new(Tray {
        bus: bus.clone(),
        main_loop: glib::MainLoop::new(None, false),
        program,
        config: RefCell::new(config),
        menu: RefCell::default(),
        revision: RefCell::new(1),
    });
    tray.refresh();
    if let Err(e) = tray.export() {
        return fail(&e.to_string());
    }

    // Kept alive until the loop ends.
    let _monitors = tray.watch_changes();
    match tray.claim_name() {
        Ok(true) => {}
        // Another copy is already there.
        Ok(false) => return ExitCode::SUCCESS,
        Err(e) => return fail(&e.to_string()),
    }
    let _subscription = tray.follow_top_bar();
    // The bus goes away when the user logs out.
    bus.set_exit_on_close(false);
    bus.connect_closed({
        let main_loop = tray.main_loop.clone();
        move |_, _, _| main_loop.quit()
    });
    tray.main_loop.run();
    let _ = bus.flush_sync(gio::Cancellable::NONE);
    ExitCode::SUCCESS
}

fn fail(error: &str) -> ExitCode {
    eprintln!("{error}");
    ExitCode::FAILURE
}

impl Tray {
    /// Returns `false` when another process has the name.
    // Not `bus_own_name`: gio 0.22 aborts in it when the bus closes.
    fn claim_name(&self) -> Result<bool, glib::Error> {
        const DO_NOT_QUEUE: u32 = 4;
        const PRIMARY_OWNER: u32 = 1;
        let reply = self.bus.call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(NAME, DO_NOT_QUEUE).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            -1,
            gio::Cancellable::NONE,
        )?;
        Ok(reply.get::<(u32,)>() == Some((PRIMARY_OWNER,)))
    }

    /// Registers now and whenever the top bar's side comes back: it goes away
    /// while the screen is locked.
    fn follow_top_bar(self: &Rc<Self>) -> gio::SignalSubscription {
        let tray = self.clone();
        let subscription = self.bus.subscribe_to_signal(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            Some(WATCHER),
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let owner = signal.parameters.get::<(String, String, String)>().map(|(_, _, new)| new);
                if owner.is_some_and(|new| !new.is_empty()) {
                    tray.register_with_top_bar();
                }
            },
        );
        self.register_with_top_bar();
        subscription
    }

    /// Fails quietly when there is no top bar yet: it announces itself later.
    fn register_with_top_bar(&self) {
        self.bus.call(
            Some(WATCHER),
            "/StatusNotifierWatcher",
            WATCHER,
            "RegisterStatusNotifierItem",
            Some(&(NAME,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            -1,
            gio::Cancellable::NONE,
            |_| (),
        );
    }

    fn watch_changes(self: &Rc<Self>) -> (Option<gio::FileMonitor>, gio::AppInfoMonitor) {
        let path = config::default_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = gio::File::for_path(path.canonicalize().unwrap_or(path));
        let settings = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE).ok();
        if let Some(settings) = &settings {
            let tray = self.clone();
            settings.connect_changed(move |_, _, _, _| {
                tray.refresh();
            });
        }
        let apps = gio::AppInfoMonitor::get();
        let tray = self.clone();
        apps.connect_changed(move |_| {
            tray.refresh();
        });
        (settings, apps)
    }

    /// Rereads the settings and tells the top bar when the menu changed.
    fn refresh(&self) -> bool {
        // A damaged file keeps the last good settings.
        if let Ok(config) = Config::load(&config::default_path()) {
            self.config.replace(config);
        }
        let config = self.config.borrow();
        if !config.tray {
            self.main_loop.quit();
        }
        let text = |msg| tr(config.language, msg);
        let changed =
            self.menu.borrow_mut().update(browsers::enabled(&config), text(Msg::ControlPanel), text(Msg::Quit));
        if changed {
            let revision = self.revision.borrow().wrapping_add(1);
            self.revision.replace(revision);
            let args = (revision, menu::ROOT).to_variant();
            let _ = self.bus.emit_signal(None, MENU_PATH, MENU_INTERFACE, "LayoutUpdated", Some(&args));
        }
        changed
    }

    fn export(self: &Rc<Self>) -> Result<(), glib::Error> {
        let node = gio::DBusNodeInfo::for_xml(INTERFACES)?;
        let interface = |name| node.lookup_interface(name).expect("declared in INTERFACES");
        self.bus
            .register_object(ITEM_PATH, &interface("org.kde.StatusNotifierItem"))
            .property(|_, _, _, _, name| item_property(name))
            .build()?;
        let tray = self.clone();
        self.bus
            .register_object(MENU_PATH, &interface(MENU_INTERFACE))
            .property(|_, _, _, _, name| match name {
                "Version" => 3u32.to_variant(),
                "TextDirection" => "ltr".to_variant(),
                "Status" => "normal".to_variant(),
                _ => Vec::<String>::new().to_variant(),
            })
            .method_call(move |_, _, _, _, method, args, invocation| {
                match tray.menu_call(method, &args) {
                    Some(reply) => invocation.return_value(reply.as_ref()),
                    None => invocation
                        .return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Invalid arguments"),
                }
            })
            .build()?;
        let main_loop = self.main_loop.clone();
        self.bus
            .register_object(CONTROL_PATH, &interface("dev.urlrouter.Tray"))
            .method_call(move |_, _, _, _, _, _, invocation| {
                invocation.return_value(None);
                main_loop.quit();
            })
            .build()?;
        Ok(())
    }

    /// `None` for wrong arguments, `Some(None)` for a call without a reply value.
    fn menu_call(&self, method: &str, args: &Variant) -> Option<Option<Variant>> {
        let reply = match method {
            "GetLayout" => {
                let (id, _, _) = args.get::<(i32, i32, Vec<String>)>()?;
                Variant::tuple_from_iter([
                    self.revision.borrow().to_variant(),
                    self.menu.borrow().layout(id),
                ])
            }
            "GetGroupProperties" => {
                let (ids, _) = args.get::<(Vec<i32>, Vec<String>)>()?;
                let menu = self.menu.borrow();
                let ids = if ids.is_empty() { menu.items() } else { ids };
                let all: Vec<_> = ids.into_iter().map(|id| (id, menu.properties(id))).collect();
                (all,).to_variant()
            }
            "GetProperty" => {
                let (id, name) = args.get::<(i32, String)>()?;
                (self.menu.borrow().properties(id).remove(&name)?,).to_variant()
            }
            "Event" => {
                let (id, event, _, _) = args.get::<(i32, String, Variant, u32)>()?;
                self.event(id, &event);
                return Some(None);
            }
            "EventGroup" => {
                let (events,) = args.get::<(Vec<(i32, String, Variant, u32)>,)>()?;
                for (id, event, _, _) in events {
                    self.event(id, &event);
                }
                (Vec::<i32>::new(),).to_variant()
            }
            "AboutToShow" => (self.refresh(),).to_variant(),
            "AboutToShowGroup" => {
                let updated = if self.refresh() { vec![menu::ROOT] } else { Vec::new() };
                (updated, Vec::<i32>::new()).to_variant()
            }
            _ => return None,
        };
        Some(Some(reply))
    }

    /// Closes the settings window too, if it is open. The settings stay as they
    /// are, so the icon comes back at the next login.
    fn quit_with_window(&self) {
        self.bus.call(
            Some(APP_ID),
            &format!("/{}", APP_ID.replace('.', "/")),
            "org.gtk.Actions",
            "Activate",
            Some(&("quit", Vec::<Variant>::new(), HashMap::<String, Variant>::new()).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            -1,
            gio::Cancellable::NONE,
            |_| (),
        );
        self.main_loop.quit();
    }

    fn event(&self, id: i32, event: &str) {
        if event != "clicked" {
            return;
        }
        if id == menu::QUIT {
            self.quit_with_window();
            return;
        }
        let browser = self.menu.borrow().browser(id).cloned();
        let (name, result) = if let Some(browser) = browser {
            let language = self.config.borrow().language;
            let result = browsers::start(&browser, language);
            (browser.name, result)
        } else if id == menu::CONTROL_PANEL {
            let result = browsers::spawn_detached(Command::new(&self.program));
            ("URL Router".to_string(), result.map_err(|e| e.to_string()))
        } else {
            return;
        };
        if let Err(e) = result {
            notify::send(&fill(tr(self.config.borrow().language, Msg::DidNotStart), &[&name]), &e);
        }
    }
}

fn item_property(name: &str) -> Variant {
    match name {
        "Category" => "ApplicationStatus".to_variant(),
        "Id" => "urlrouter".to_variant(),
        "Title" => "URL Router".to_variant(),
        "Status" => "Active".to_variant(),
        "IconName" => icon_name(&current_desktop()).to_variant(),
        "IconThemePath" => icon_theme_path(&current_desktop()).to_variant(),
        "ItemIsMenu" => true.to_variant(),
        _ => ObjectPath::try_from(MENU_PATH.to_string()).expect("a valid path").to_variant(),
    }
}

/// GNOME paints a symbolic icon to suit the top bar. Other desktops may leave it
/// dark on a dark panel, so they get the colored one.
fn icon_name(desktop: &str) -> String {
    if is_gnome(desktop) { format!("{APP_ID}-symbolic") } else { APP_ID.to_string() }
}

/// What the settings call the place where the icon appears.
pub fn switch_label(desktop: &str) -> Msg {
    if is_gnome(desktop) { Msg::ShowInTopBar } else { Msg::ShowInTray }
}

/// Reads `XDG_CURRENT_DESKTOP`, a list such as `ubuntu:GNOME`.
fn is_gnome(desktop: &str) -> bool {
    desktop.split(':').any(|name| name.eq_ignore_ascii_case("GNOME"))
}

pub fn current_desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
}

/// The desktop may not know the icons of the user's own folder yet, so that
/// folder is named, but only when `install.sh` has put the icon there.
fn icon_theme_path(desktop: &str) -> String {
    let icons = glib::user_data_dir().join("icons");
    let folder = if is_gnome(desktop) { "symbolic" } else { "scalable" };
    let icon = icons.join("hicolor").join(folder).join("apps").join(format!("{}.svg", icon_name(desktop)));
    if icon.exists() { icons.to_string_lossy().into_owned() } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_gnome_gets_the_symbolic_icon_and_the_top_bar_label() {
        let symbolic = "dev.urlrouter.UrlRouter-symbolic";
        let colored = "dev.urlrouter.UrlRouter";
        for desktop in ["GNOME", "ubuntu:GNOME", "GNOME-Classic:GNOME"] {
            assert_eq!(icon_name(desktop), symbolic, "{desktop}");
            assert_eq!(switch_label(desktop), Msg::ShowInTopBar, "{desktop}");
        }
        for desktop in ["KDE", "XFCE", "LXQt", "X-Cinnamon", "sway", ""] {
            assert_eq!(icon_name(desktop), colored, "{desktop}");
            assert_eq!(switch_label(desktop), Msg::ShowInTray, "{desktop}");
        }
    }
}
