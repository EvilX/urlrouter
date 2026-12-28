//! Finds installed browsers and starts them.

use crate::APP_ID;
use crate::config::{Config, Language};
use crate::i18n::{Msg, tr};
use gio::prelude::*;
use gio_unix::DesktopAppInfo;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Installed application; the browser id is its `.desktop` file name.
    System,
    /// Added by the user.
    Custom { command: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Browser {
    pub id: String,
    pub name: String,
    /// Icon name or file path, as `gio::Icon::for_string` reads it.
    pub icon: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandError {
    Empty,
    /// Unbalanced quotes.
    Syntax,
    /// The command would hand the link back to URL Router.
    Loop,
    /// A shell would read the link as a part of its script and run what it says.
    LinkInScript,
}

impl CommandError {
    pub fn message(self) -> Msg {
        match self {
            CommandError::Empty => Msg::CommandEmpty,
            CommandError::Syntax => Msg::CommandSyntax,
            CommandError::Loop => Msg::CommandLoop,
            CommandError::LinkInScript => Msg::CommandLinkInScript,
        }
    }
}

/// `%U` is what most `.desktop` files use, and commands get copied from there.
fn has_placeholder(arg: &str) -> bool {
    arg.contains("%u") || arg.contains("%U")
}

/// Whether the link would become a part of a script instead of an argument.
fn link_in_script(argv: &[String]) -> bool {
    // Several words in one argument are a command line for another program.
    argv.iter().any(|arg| has_placeholder(arg) && arg.contains(char::is_whitespace))
        || (0..argv.len()).any(|i| is_shell(&argv[i]) && shell_runs_link(&argv[i + 1..]))
}

fn is_shell(program: &str) -> bool {
    let name = Path::new(program).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    matches!(name, "sh" | "bash" | "dash" | "ash" | "zsh" | "ksh" | "mksh" | "fish" | "csh" | "tcsh")
}

/// Reads a shell's arguments up to its script: `-c 'script'`.
fn shell_runs_link(args: &[String]) -> bool {
    let mut inline = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg.starts_with("--command=") {
            return has_placeholder(arg);
        }
        if !arg.starts_with(['-', '+']) {
            // Without `-c` this is a script file, and the rest are its arguments.
            return inline && has_placeholder(arg);
        }
        let short = !arg.starts_with("--");
        inline |= arg == "--command" || (short && arg.contains('c'));
        if short && arg.ends_with(['o', 'O']) {
            // The name of an option, as in `-o pipefail`.
            args.next();
        }
    }
    // A link added at the end would be the script.
    inline
}

/// Splits a command into arguments, `%u` still in place.
pub fn parse_command(command: &str) -> Result<Vec<String>, CommandError> {
    let argv = shell_words::split(command).map_err(|_| CommandError::Syntax)?;
    let program = match argv.first() {
        Some(program) if !program.is_empty() && !has_placeholder(program) => program,
        _ => return Err(CommandError::Empty),
    };
    let name = Path::new(program).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let gio_open = name == "gio" && argv.get(1).is_some_and(|a| a == "open");
    if matches!(name, "urlrouter" | "xdg-open") || gio_open {
        return Err(CommandError::Loop);
    }
    if link_in_script(&argv) {
        return Err(CommandError::LinkInScript);
    }
    Ok(argv)
}

/// Puts the link in place of `%u`, or at the end when there is no `%u`.
pub fn build_argv(command: &str, url: &str) -> Result<Vec<String>, CommandError> {
    let mut argv = parse_command(command)?;
    if argv.iter().any(|a| has_placeholder(a)) {
        for arg in &mut argv {
            *arg = arg.replace("%U", "%u").replace("%u", url);
        }
    } else {
        argv.push(url.to_string());
    }
    Ok(argv)
}

/// The command without a link, to just start the browser.
fn start_argv(command: &str) -> Result<Vec<String>, CommandError> {
    let mut argv = parse_command(command)?;
    argv.retain(|arg| !has_placeholder(arg));
    Ok(argv)
}

fn own_desktop_id() -> String {
    format!("{APP_ID}.desktop")
}

/// Visible applications that open https links, by name, without URL Router.
pub fn installed() -> Vec<Browser> {
    let mut found: Vec<Browser> = gio::AppInfo::all()
        .into_iter()
        .filter(|app| app.supported_types().iter().any(|t| t == "x-scheme-handler/https"))
        .filter_map(|app| app.downcast::<DesktopAppInfo>().ok())
        .filter(|app| !app.is_nodisplay())
        .filter_map(|app| from_app(&app))
        .filter(|browser| browser.id != own_desktop_id())
        .collect();
    found.sort_by_key(|b| (b.name.to_lowercase(), b.id.clone()));
    found
}

fn from_app(app: &DesktopAppInfo) -> Option<Browser> {
    Some(Browser {
        id: app.id()?.to_string(),
        name: app.display_name().to_string(),
        icon: app.icon().and_then(|i| IconExt::to_string(&i)).map(|i| i.to_string()).unwrap_or_default(),
        kind: Kind::System,
    })
}

fn custom(config: &Config) -> impl Iterator<Item = Browser> + '_ {
    config.browsers.iter().map(|b| Browser {
        id: b.id.clone(),
        name: b.name.clone(),
        icon: b.icon.clone(),
        kind: Kind::Custom { command: b.command.clone() },
    })
}

/// Every browser in the user's order. Those without a place in it come last:
/// installed browsers, then the user's own.
pub fn all(config: &Config) -> Vec<Browser> {
    let mut browsers = installed();
    browsers.extend(custom(config));
    sort(&mut browsers, &config.browser_order);
    browsers
}

/// The same without the disabled ones.
pub fn enabled(config: &Config) -> Vec<Browser> {
    let mut browsers = all(config);
    browsers.retain(|b| config.is_browser_enabled(&b.id));
    browsers
}

fn sort(browsers: &mut [Browser], order: &[String]) {
    browsers.sort_by_key(|b| order.iter().position(|id| *id == b.id).unwrap_or(usize::MAX));
}

/// Looks up one browser without scanning every application.
pub fn resolve(config: &Config, id: &str) -> Option<Browser> {
    if id == own_desktop_id() {
        return None;
    }
    custom(config)
        .find(|b| b.id == id)
        .or_else(|| DesktopAppInfo::new(id).and_then(|app| from_app(&app)))
}

/// The token that lets a browser take the focus, as `(variable, value)` pairs.
/// GTK removes these variables from the environment as soon as the library is
/// loaded, so they are read from the environment the process started with.
fn focus_tokens() -> Vec<(OsString, OsString)> {
    let initial = std::fs::read("/proc/self/environ").unwrap_or_default();
    initial
        .split(|&byte| byte == 0)
        .filter_map(|entry| {
            let at = entry.iter().position(|&byte| byte == b'=')?;
            let (name, value) = (&entry[..at], &entry[at + 1..]);
            let wanted = [&b"XDG_ACTIVATION_TOKEN"[..], b"DESKTOP_STARTUP_ID"].contains(&name);
            wanted.then(|| (OsStr::from_bytes(name).to_owned(), OsStr::from_bytes(value).to_owned()))
        })
        .collect()
}

/// Counts how many times in a row a link has passed through URL Router, as
/// `<count> <time of the last pass>`.
const HOPS: &str = "URLROUTER_HOPS";
const MAX_HOPS: u32 = 3;
/// A loop comes back at once. Whatever takes longer is a new link, opened by a
/// program that has inherited the variable.
const HOP_SECONDS: u64 = 10;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn hops() -> u32 {
    let read = || {
        let value = std::env::var(HOPS).ok()?;
        let (count, last) = value.split_once(' ')?;
        let age = now().checked_sub(last.parse().ok()?)?;
        (age <= HOP_SECONDS).then(|| count.parse().ok())?
    };
    read().unwrap_or(0)
}

/// Whether browsers keep handing the link back to URL Router, say through a
/// wrapper script that calls `xdg-open`.
pub fn is_looping() -> bool {
    hops() >= MAX_HOPS
}

/// Opens the link and returns at once; the browser outlives this process.
pub fn launch(browser: &Browser, url: &str, language: Language) -> Result<(), String> {
    let mut variables = focus_tokens();
    variables.push((HOPS.into(), format!("{} {}", hops().saturating_add(1), now()).into()));
    run(browser, Some(url), &variables, language)
}

/// Starts the browser without a link.
pub fn start(browser: &Browser, language: Language) -> Result<(), String> {
    run(browser, None, &[], language)
}

fn run(
    browser: &Browser,
    url: Option<&str>,
    variables: &[(OsString, OsString)],
    language: Language,
) -> Result<(), String> {
    match &browser.kind {
        Kind::System => {
            let app = DesktopAppInfo::new(&browser.id).ok_or("not installed")?;
            let context = gio::AppLaunchContext::new();
            for (name, value) in variables {
                context.setenv(name, value);
            }
            app.launch_uris(url.as_slice(), Some(&context)).map_err(|e| e.to_string())?;
            // A D-Bus activated browser gets its message asynchronously;
            // exiting before it is sent would lose the link.
            if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
                let _ = bus.flush_sync(gio::Cancellable::NONE);
            }
            Ok(())
        }
        Kind::Custom { command } => {
            let argv = match url {
                Some(url) => build_argv(command, url),
                None => start_argv(command),
            }
            .map_err(|e| format!("{command}\n{}", tr(language, e.message())))?;
            let mut command = Command::new(&argv[0]);
            command.args(&argv[1..]).envs(variables.iter().cloned());
            spawn_detached(command).map_err(|e| format!("{}: {e}", argv[0]))
        }
    }
}

/// Starts a program that lives on by itself.
pub fn spawn_detached(mut command: Command) -> std::io::Result<()> {
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Collects the exit status, or a long-lived parent would keep a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CustomBrowser;

    #[test]
    fn argv_is_built_without_a_shell() {
        assert_eq!(
            build_argv("chrome --profile-directory='My Work' %u", "https://a/?x=1&y=$(id)").unwrap(),
            ["chrome", "--profile-directory=My Work", "https://a/?x=1&y=$(id)"]
        );
        assert_eq!(build_argv("firefox", "https://a/").unwrap(), ["firefox", "https://a/"]);
        assert_eq!(build_argv("app --url=%u", "https://a/").unwrap(), ["app", "--url=https://a/"]);
    }

    #[test]
    fn looping_commands_are_rejected() {
        for c in ["xdg-open %u", "/usr/bin/xdg-open", "gio open %u", "/home/me/.local/bin/urlrouter %u"] {
            assert_eq!(parse_command(c), Err(CommandError::Loop), "{c}");
        }
    }

    /// The shell would run whatever a link says, such as `$(command)`.
    #[test]
    fn link_inside_a_shell_script_is_rejected() {
        for c in [
            "sh -c 'firefox %u'",
            "/bin/bash -lc 'firefox %U'",
            "env A=1 sh -c 'firefox \"%u\"'",
            "sh -c %u",
            "bash -o pipefail -c x;%u",
            "bash -c",
            "fish --command=firefox;%u",
            "ssh host 'firefox %u'",
        ] {
            assert!(parse_command(c).is_err(), "{c}");
        }
    }

    #[test]
    fn link_passed_to_a_script_as_an_argument_is_accepted() {
        for c in ["sh -c 'firefox \"$1\"' sh %u", "bash open.sh -c %u", "sh open.sh", "chrome --app=%u -c"] {
            assert!(parse_command(c).is_ok(), "{c}");
        }
    }

    #[test]
    fn malformed_commands_are_rejected() {
        assert_eq!(parse_command(""), Err(CommandError::Empty));
        assert_eq!(parse_command("%u"), Err(CommandError::Empty));
        assert_eq!(parse_command("a 'b"), Err(CommandError::Syntax));
    }

    #[test]
    fn resolves_custom_browsers_but_never_itself() {
        let config = Config {
            browsers: vec![CustomBrowser {
                id: "custom-1".into(),
                name: "Mine".into(),
                command: "mine %u".into(),
                icon: String::new(),
            }],
            ..Config::default()
        };
        assert_eq!(resolve(&config, "custom-1").unwrap().name, "Mine");
        assert_eq!(resolve(&config, "custom-2"), None);
        assert_eq!(resolve(&config, "dev.urlrouter.UrlRouter.desktop"), None);
    }

    #[test]
    fn desktop_file_placeholder_is_understood() {
        assert_eq!(build_argv("chrome %U", "https://a/").unwrap(), ["chrome", "https://a/"]);
    }

    #[test]
    fn starting_without_a_link_drops_the_placeholder() {
        assert_eq!(start_argv("chrome --profile-directory=Work %u").unwrap(), ["chrome", "--profile-directory=Work"]);
        assert_eq!(start_argv("app --url=%U -x").unwrap(), ["app", "-x"]);
    }

    #[test]
    fn listed_browsers_come_first_and_the_rest_keep_their_order() {
        let browser = |id: &str| Browser { id: id.into(), name: id.into(), icon: String::new(), kind: Kind::System };
        let mut browsers: Vec<Browser> = ["a", "b", "c", "d"].map(browser).into();
        sort(&mut browsers, &["c".into(), "gone".into(), "a".into()]);
        assert_eq!(browsers.iter().map(|b| b.id.as_str()).collect::<String>(), "cabd");
    }
}
