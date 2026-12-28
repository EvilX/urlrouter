//! Runs `urlrouter --tray` on a private bus, with this test as the top bar.

use gio::glib::{self, Variant};
use gio::prelude::*;
use std::cell::RefCell;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

const NAME: &str = "dev.urlrouter.UrlRouter.Tray";
const WATCHER: &str = r#"<node><interface name="org.kde.StatusNotifierWatcher">
  <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
</interface></node>"#;

/// What GTK applications offer on the bus.
const ACTIONS: &str = r#"<node><interface name="org.gtk.Actions">
  <method name="Activate">
    <arg type="s" direction="in"/><arg type="av" direction="in"/><arg type="a{sv}" direction="in"/>
  </method>
</interface></node>"#;

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        while glib::MainContext::default().iteration(false) {}
        if let Some(value) = ready() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn icon_menu_works_and_follows_the_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    fs::create_dir_all(path("data/applications")).unwrap();
    fs::create_dir_all(path("config/urlrouter")).unwrap();
    let fake = path("fake.sh");
    fs::write(&fake, format!("#!/bin/sh\necho \"[$*]\" >> '{}'\n", path("log").display())).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        path("data/applications/a.desktop"),
        format!(
            "[Desktop Entry]\nType=Application\nName=Alpha\nExec={} alpha %u\nMimeType=x-scheme-handler/https;\n",
            fake.display()
        ),
    )
    .unwrap();
    let settings = path("config/urlrouter/config.toml");
    let own = format!("[[browser]]\nid='custom-1'\nname='Mine'\ncommand='{} mine %u'\n", fake.display());
    fs::write(&settings, &own).unwrap();

    let mut daemon = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address"])
        // Nothing this bus starts may reach the real session.
        .env("XDG_RUNTIME_DIR", dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim();
    let daemon = Kill(daemon);
    let bus = gio::DBusConnection::for_address_sync(
        address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        gio::Cancellable::NONE,
    )
    .unwrap();
    bus.set_exit_on_close(false);

    let registered: Rc<RefCell<Vec<String>>> = Rc::default();
    let node = gio::DBusNodeInfo::for_xml(WATCHER).unwrap();
    bus.register_object("/StatusNotifierWatcher", &node.lookup_interface("org.kde.StatusNotifierWatcher").unwrap())
        .method_call({
            let registered = registered.clone();
            move |_, _, _, _, _, args, invocation| {
                registered.borrow_mut().push(args.child_value(0).get().unwrap());
                invocation.return_value(None);
            }
        })
        .build()
        .unwrap();

    let start_with = |option: &str| {
        Command::new(env!("CARGO_BIN_EXE_urlrouter"))
            .arg(option)
            .env("HOME", dir.path())
            .env("XDG_CONFIG_HOME", path("config"))
            .env("XDG_DATA_HOME", path("data"))
            .env("XDG_DATA_DIRS", path("none"))
            .env("XDG_CONFIG_DIRS", path("none"))
            .env("DBUS_SESSION_BUS_ADDRESS", address)
            .env("GIO_USE_VFS", "local")
            .env("XDG_CURRENT_DESKTOP", "KDE")
            .spawn()
            .unwrap()
    };
    let start = || start_with("--tray");
    let mut tray = Kill(start());
    // The top bar may come later than the icon.
    std::thread::sleep(Duration::from_millis(300));
    assert!(registered.borrow().is_empty());
    let owner = gio::bus_own_name_on_connection(
        &bus,
        "org.kde.StatusNotifierWatcher",
        gio::BusNameOwnerFlags::NONE,
        |_, _| (),
        |_, _| (),
    );
    wait_for("registration", || (!registered.borrow().is_empty()).then_some(()));
    assert_eq!(*registered.borrow(), [NAME]);

    let call = |object: &str, interface: &str, method: &str, args: Variant| {
        bus.call_sync(
            Some(NAME),
            object,
            interface,
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            3000,
            gio::Cancellable::NONE,
        )
    };
    let property = |name: &str| {
        let args = ("org.kde.StatusNotifierItem", name).to_variant();
        let value = call("/StatusNotifierItem", "org.freedesktop.DBus.Properties", "Get", args).unwrap();
        value.child_value(0).as_variant().unwrap()
    };
    assert_eq!(property("IconName").str(), Some("dev.urlrouter.UrlRouter"));
    // Installed from a package, the icon is where the top bar looks anyway;
    // naming another folder would hide it.
    assert_eq!(property("IconThemePath").str(), Some(""));
    let menu_path = property("Menu").str().unwrap().to_string();

    let items = || -> Vec<(i32, String)> {
        let args = (0i32, -1i32, Vec::<String>::new()).to_variant();
        let reply = call(&menu_path, "com.canonical.dbusmenu", "GetLayout", args).unwrap();
        let children = reply.child_value(1).child_value(2);
        children
            .iter()
            .map(|child| {
                let child = child.as_variant().unwrap();
                let label = glib::VariantDict::new(Some(&child.child_value(1))).lookup::<String>("label");
                (child.child_value(0).get().unwrap(), label.unwrap().unwrap_or_default())
            })
            .collect()
    };
    let labels = || items().into_iter().map(|(_, label)| label).collect::<Vec<_>>();
    assert_eq!(labels(), ["Alpha", "Mine", "", "Control Panel", "Quit"]);

    // A click only starts the browser: no link, no change to the settings.
    for (id, _) in items().into_iter().take(2) {
        let args = (id, "clicked", 0i32.to_variant(), 0u32).to_variant();
        call(&menu_path, "com.canonical.dbusmenu", "Event", args).unwrap();
    }
    let log = wait_for("both browsers", || {
        let text = fs::read_to_string(path("log")).unwrap_or_default();
        (text.lines().count() == 2).then_some(text)
    });
    assert!(log.contains("[alpha]") && log.contains("[mine]"), "{log}");
    assert_eq!(fs::read_to_string(&settings).unwrap(), own);

    // A second copy leaves at once.
    assert!(start().wait().unwrap().success());

    // The menu keeps the user's order and leaves out disabled browsers.
    fs::write(&settings, format!("browser_order = ['custom-1', 'a.desktop']\n{own}")).unwrap();
    wait_for("new order", || (labels() == ["Mine", "Alpha", "", "Control Panel", "Quit"]).then_some(()));
    fs::write(&settings, format!("disabled_browsers = ['a.desktop']\n{own}")).unwrap();
    wait_for("disabled browser", || (labels() == ["Mine", "", "Control Panel", "Quit"]).then_some(()));

    // Settings changes show up; a damaged file keeps the last good menu.
    fs::write(&settings, "language = 'ru'").unwrap();
    wait_for("translation", || (labels() == ["Alpha", "", "Панель управления", "Выход"]).then_some(()));
    fs::write(&settings, "rule = [").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(labels(), ["Alpha", "", "Панель управления", "Выход"]);

    // The top bar restarts, for example after the screen was locked.
    gio::bus_unown_name(owner);
    while glib::MainContext::default().iteration(false) {}
    let owner = gio::bus_own_name_on_connection(
        &bus,
        "org.kde.StatusNotifierWatcher",
        gio::BusNameOwnerFlags::NONE,
        |_, _| (),
        |_, _| (),
    );
    wait_for("second registration", || (registered.borrow().len() == 2).then_some(()));

    // Turning the icon off ends the process.
    fs::write(&settings, "tray = false").unwrap();
    let status = wait_for("exit", || tray.0.try_wait().unwrap());
    assert!(status.success());
    assert!(start().wait().unwrap().success());

    // Without autostart nothing starts at login; the settings window still can.
    fs::write(&settings, "autostart = false").unwrap();
    assert!(wait_for("no start at login", || Kill(start_with("--autostart")).0.wait().ok()).success());
    let mut tray = Kill(start());
    wait_for("start by hand", || {
        let args = ().to_variant();
        call("/dev/urlrouter/Tray", "dev.urlrouter.Tray", "Quit", args).ok()
    });
    assert!(wait_for("exit after Quit", || tray.0.try_wait().unwrap()).success());

    // At login the icon starts by default. The installer stops it over the bus.
    fs::write(&settings, "").unwrap();
    let mut tray = Kill(start_with("--autostart"));
    wait_for("Quit", || {
        let args = ().to_variant();
        call("/dev/urlrouter/Tray", "dev.urlrouter.Tray", "Quit", args).ok()
    });
    assert!(wait_for("exit after Quit", || tray.0.try_wait().unwrap()).success());

    // Quit in the menu closes the settings window as well.
    let activated: Rc<RefCell<Vec<String>>> = Rc::default();
    let node = gio::DBusNodeInfo::for_xml(ACTIONS).unwrap();
    bus.register_object("/dev/urlrouter/UrlRouter", &node.lookup_interface("org.gtk.Actions").unwrap())
        .method_call({
            let activated = activated.clone();
            move |_, _, _, _, _, args, invocation| {
                activated.borrow_mut().push(args.child_value(0).get().unwrap());
                invocation.return_value(None);
            }
        })
        .build()
        .unwrap();
    let window = gio::bus_own_name_on_connection(
        &bus,
        "dev.urlrouter.UrlRouter",
        gio::BusNameOwnerFlags::NONE,
        |_, _| (),
        |_, _| (),
    );
    let mut tray = Kill(start());
    wait_for("Quit in the menu", || {
        let args = (0i32, -1i32, Vec::<String>::new()).to_variant();
        call(&menu_path, "com.canonical.dbusmenu", "GetLayout", args).ok()
    });
    let (quit, _) = items().into_iter().find(|(_, label)| label == "Quit").unwrap();
    let args = (quit, "clicked", 0i32.to_variant(), 0u32).to_variant();
    call(&menu_path, "com.canonical.dbusmenu", "Event", args).unwrap();
    assert!(wait_for("exit from the menu", || tray.0.try_wait().unwrap()).success());
    wait_for("window told to quit", || (*activated.borrow() == ["quit"]).then_some(()));
    // The icon comes back at the next login.
    assert_eq!(fs::read_to_string(&settings).unwrap(), "");
    gio::bus_unown_name(window);

    // Logging out ends the bus first; the icon must not crash on that.
    let mut tray = Kill(start());
    wait_for("start", || {
        let args = (0i32, -1i32, Vec::<String>::new()).to_variant();
        call(&menu_path, "com.canonical.dbusmenu", "GetLayout", args).ok()
    });
    gio::bus_unown_name(owner);
    drop(daemon);
    let status = wait_for("exit with the bus", || tray.0.try_wait().unwrap());
    assert!(status.success(), "{status}");
}
