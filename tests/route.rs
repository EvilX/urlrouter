//! Runs the built program against fake browsers in a private XDG environment.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tempfile::TempDir;

struct Sandbox {
    dir: TempDir,
}

impl Sandbox {
    fn new(browsers: &[&str], config: &str) -> Sandbox {
        let sandbox = Sandbox { dir: tempfile::tempdir().unwrap() };
        let apps = sandbox.path("data/applications");
        fs::create_dir_all(&apps).unwrap();
        fs::create_dir_all(sandbox.path("config/urlrouter")).unwrap();
        let fake = sandbox.fake();
        fs::write(&fake, format!("#!/bin/sh\necho \"$@\" >> '{}'\nenv > \"$0.env\"\n", sandbox.path("log").display())).unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        for name in browsers {
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec={} {name} %u\nMimeType=x-scheme-handler/http;x-scheme-handler/https;\n",
                fake.display()
            );
            fs::write(apps.join(format!("{name}.desktop")), entry).unwrap();
        }
        let config = config.replace("FAKE", fake.to_str().unwrap());
        fs::write(sandbox.config(), config).unwrap();
        sandbox
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn fake(&self) -> PathBuf {
        self.path("fake.sh")
    }

    fn config(&self) -> PathBuf {
        self.path("config/urlrouter/config.toml")
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_urlrouter"));
        command
            .args(args)
            .current_dir(self.dir.path())
            .env("HOME", self.dir.path())
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_DATA_DIRS", self.path("none"))
            .env("XDG_CONFIG_DIRS", self.path("none"))
            .env("XDG_ACTIVATION_TOKEN", "test-token")
            .env("DESKTOP_STARTUP_ID", "test-id")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env_remove("URLROUTER_HOPS");
        command
    }

    /// Browsers start asynchronously, so wait for the expected number of launches.
    fn log(&self, lines: usize) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let text = fs::read_to_string(self.path("log")).unwrap_or_default();
            if text.lines().count() >= lines || Instant::now() > deadline {
                let mut found: Vec<String> = text.lines().map(String::from).collect();
                found.sort();
                return found;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const RULES: &str = r#"
default_browser = "a.desktop"

[[browser]]
id = "custom-1"
name = "Mine"
command = "FAKE custom --flag %u"

[[rule]]
name = "Work"
match = ["*.work.com"]
browser = "b.desktop"

[[rule]]
name = "Own"
match = ["own.com"]
browser = "custom-1"

[[rule]]
name = "Gone"
match = ["gone.com"]
browser = "removed.desktop"
"#;

#[test]
fn matching_rule_opens_its_browser() {
    let s = Sandbox::new(&["a", "b"], RULES);
    let out = s.run(&["https://x.work.com/p?a=1&b=2"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(s.log(1), ["b https://x.work.com/p?a=1&b=2"]);
    assert_eq!(stderr(&out), "");
}

#[test]
fn no_match_opens_default() {
    let s = Sandbox::new(&["a", "b"], RULES);
    s.run(&["https://other.com/"]);
    assert_eq!(s.log(1), ["a https://other.com/"]);
}

#[test]
fn custom_browser_gets_url() {
    let s = Sandbox::new(&["a", "b"], RULES);
    s.run(&["https://own.com/"]);
    assert_eq!(s.log(1), ["custom --flag https://own.com/"]);
}

#[test]
fn two_urls_are_routed_separately() {
    let s = Sandbox::new(&["a", "b"], RULES);
    s.run(&["https://other.com/", "https://work.com/"]);
    assert_eq!(s.log(2), ["a https://other.com/", "b https://work.com/"]);
}

#[test]
fn missing_rule_browser_falls_back_to_default() {
    let s = Sandbox::new(&["a", "b"], RULES);
    let out = s.run(&["https://gone.com/"]);
    assert!(out.status.success());
    assert_eq!(s.log(1), ["a https://gone.com/"]);
    assert!(stderr(&out).contains("removed.desktop"), "{}", stderr(&out));
    assert!(stderr(&out).contains("Gone"), "{}", stderr(&out));
}

#[test]
fn broken_config_opens_first_installed() {
    let s = Sandbox::new(&["b", "a"], "rule = [");
    let out = s.run(&["https://x.com/"]);
    assert!(out.status.success());
    assert_eq!(s.log(1), ["a https://x.com/"]);
    assert!(stderr(&out).contains("config.toml"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(s.config()).unwrap(), "rule = [");
}

#[test]
fn unset_default_uses_first_installed_silently() {
    let s = Sandbox::new(&["b", "a"], "");
    let out = s.run(&["https://x.com/"]);
    assert_eq!(s.log(1), ["a https://x.com/"]);
    assert_eq!(stderr(&out), "");
}

#[test]
fn no_browsers_reports_url() {
    let s = Sandbox::new(&[], "");
    let out = s.run(&["https://lost.com/page"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("https://lost.com/page"));
}

#[test]
fn messages_follow_the_chosen_language() {
    let s = Sandbox::new(&[], "language = 'ru'");
    let out = s.run(&["https://lost.com/"]);
    assert!(stderr(&out).contains("Браузер не найден"), "{}", stderr(&out));
}

#[test]
fn option_like_argument_is_rejected() {
    let s = Sandbox::new(&["a"], RULES);
    let out = s.run(&["--incognito", "https://x.com/"]);
    assert_eq!(out.status.code(), Some(2));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!s.path("log").exists());
}

#[test]
fn bare_domain_is_https() {
    let s = Sandbox::new(&["a", "b"], RULES);
    s.run(&["work.com/x", "work.com:8080/y"]);
    assert_eq!(s.log(2), ["b https://work.com/x", "b https://work.com:8080/y"]);
}

/// GLib hands local files to applications as plain paths.
#[test]
fn local_file_goes_to_default() {
    let s = Sandbox::new(&["a", "b"], RULES);
    fs::write(s.path("page.html"), "").unwrap();
    s.run(&["page.html"]);
    let expected = format!("a {}", s.path("page.html").display());
    assert_eq!(s.log(1), [expected]);
}

#[test]
fn mail_address_is_not_a_web_link() {
    let s = Sandbox::new(&["a", "b"], RULES);
    s.run(&["mailto:me@work.com"]);
    assert_eq!(s.log(1), ["a mailto:me@work.com"]);
}

#[test]
fn version_is_printed() {
    let out = Sandbox::new(&[], "").run(&["--version"]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("urlrouter {}\n", env!("CARGO_PKG_VERSION")));
}

/// Without the token the desktop does not let the browser take the focus.
#[test]
fn focus_token_reaches_the_browser() {
    for link in ["https://other.com/", "https://own.com/"] {
        let s = Sandbox::new(&["a", "b"], RULES);
        s.run(&[link]);
        s.log(1);
        std::thread::sleep(Duration::from_millis(100));
        let env = fs::read_to_string(s.path("fake.sh.env")).unwrap();
        assert!(env.contains("XDG_ACTIVATION_TOKEN=test-token"), "{link}");
        assert!(env.contains("DESKTOP_STARTUP_ID=test-id"), "{link}");
    }
}

#[test]
fn link_never_reaches_a_shell() {
    let s = Sandbox::new(&["a"], &RULES.replace("FAKE custom --flag %u", "sh -c 'FAKE custom %u'"));
    let link = "https://own.com/$(touch${IFS}PWNED)";
    let out = s.run(&[link]);
    assert_eq!(s.log(1), [format!("a {link}")]);
    assert!(!s.path("PWNED").exists());
    assert!(stderr(&out).contains("sh -c"), "{}", stderr(&out));
}

/// A wrapper script hides the way back to URL Router from the settings window.
#[test]
fn link_that_keeps_coming_back_is_stopped() {
    let s = Sandbox::new(&[], "default_browser = 'custom-1'\n[[browser]]\nid = 'custom-1'\nname = 'Loop'\ncommand = 'FAKE'");
    // Gives up by itself after 10 rounds, in case the router does not.
    let script = format!(
        "#!/bin/sh\necho hop >> '{log}'\n[ $(wc -l < '{log}') -ge 10 ] && exit\n'{router}' \"$1\" 2> '{errors}' || echo stopped >> '{log}'\n",
        log = s.path("log").display(),
        router = env!("CARGO_BIN_EXE_urlrouter"),
        errors = s.path("errors").display(),
    );
    fs::write(s.fake(), script).unwrap();
    s.run(&["https://x.com/"]);
    assert_eq!(s.log(4), ["hop", "hop", "hop", "stopped"]);
    assert!(fs::read_to_string(s.path("errors")).unwrap().contains("https://x.com/"));
}

/// Programs started by a browser inherit its environment for days.
#[test]
fn old_hops_do_not_stop_a_link() {
    let s = Sandbox::new(&["a"], RULES);
    let hour_ago = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() - 3600;
    s.command(&["https://x.com/"]).env("URLROUTER_HOPS", format!("9 {hour_ago}")).output().unwrap();
    assert_eq!(s.log(1), ["a https://x.com/"]);
}

#[test]
fn rules_of_a_disabled_browser_are_skipped() {
    let config = RULES.replacen('\n', "\ndisabled_browsers = ['b.desktop']\n", 1)
        + "\n[[rule]]\nname = 'Next'\nmatch = ['x.work.com']\nbrowser = 'custom-1'\n";
    let s = Sandbox::new(&["a", "b"], &config);
    let out = s.run(&["https://x.work.com/", "https://work.com/"]);
    assert_eq!(s.log(2), ["a https://work.com/", "custom --flag https://x.work.com/"]);
    assert_eq!(stderr(&out), "");
}

#[test]
fn disabled_browser_is_never_a_fallback() {
    let s = Sandbox::new(&["a", "b", "c"], "disabled_browsers = ['a.desktop']\nbrowser_order = ['c.desktop']");
    s.run(&["https://other.com/"]);
    assert_eq!(s.log(1), ["c https://other.com/"]);

    let s = Sandbox::new(&["a"], "default_browser = 'a.desktop'\ndisabled_browsers = ['a.desktop']");
    assert!(!s.run(&["https://other.com/"]).status.success());
    assert!(!s.path("log").exists());
}
