//! One test only: it sets XDG variables, which GLib reads once per process.

use std::fs;
use urlrouter::system;

#[test]
fn sets_and_reads_the_system_browser() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("data/applications");
    fs::create_dir_all(&apps).unwrap();
    for id in ["a", "dev.urlrouter.UrlRouter"] {
        fs::write(
            apps.join(format!("{id}.desktop")),
            "[Desktop Entry]\nType=Application\nName=X\nExec=/bin/true %u\nMimeType=x-scheme-handler/http;x-scheme-handler/https;\n",
        )
        .unwrap();
    }
    // SAFETY: the only test in this process, and no other thread reads the environment yet.
    unsafe {
        std::env::set_var("HOME", dir.path());
        std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", dir.path().join("data"));
        std::env::set_var("XDG_DATA_DIRS", dir.path().join("none"));
        std::env::set_var("XDG_CONFIG_DIRS", dir.path().join("none"));
    }

    system::set_default("a.desktop").unwrap();
    assert_eq!(system::current().as_deref(), Some("a.desktop"));
    assert!(!system::is_default());

    system::set_default("dev.urlrouter.UrlRouter.desktop").unwrap();
    assert!(system::is_default());

    assert!(system::set_default("missing.desktop").is_err());
}
