//! Finds installed browsers and starts them.

use crate::APP_ID;
use crate::config::Config;
use gio::prelude::*;
use gio_unix::DesktopAppInfo;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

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
}

/// Splits a command into arguments, `%u` still in place.
pub fn parse_command(command: &str) -> Result<Vec<String>, CommandError> {
    let argv = shell_words::split(command).map_err(|_| CommandError::Syntax)?;
    let program = match argv.first() {
        Some(program) if !program.is_empty() && !program.contains("%u") => program,
        _ => return Err(CommandError::Empty),
    };
    let name = Path::new(program).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let gio_open = name == "gio" && argv.get(1).is_some_and(|a| a == "open");
    if matches!(name, "urlrouter" | "xdg-open") || gio_open {
        return Err(CommandError::Loop);
    }
    Ok(argv)
}

/// Puts the link in place of `%u`, or at the end when there is no `%u`.
pub fn build_argv(command: &str, url: &str) -> Result<Vec<String>, CommandError> {
    let mut argv = parse_command(command)?;
    if argv.iter().any(|a| a.contains("%u")) {
        for arg in &mut argv {
            *arg = arg.replace("%u", url);
        }
    } else {
        argv.push(url.to_string());
    }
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

/// Installed browsers followed by the user's own.
pub fn all(config: &Config) -> Vec<Browser> {
    let mut browsers = installed();
    browsers.extend(custom(config));
    browsers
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

/// Starts the browser and returns at once; it outlives this process.
pub fn launch(browser: &Browser, url: &str) -> Result<(), String> {
    match &browser.kind {
        Kind::System => {
            let app = DesktopAppInfo::new(&browser.id).ok_or("not installed")?;
            app.launch_uris(&[url], gio::AppLaunchContext::NONE).map_err(|e| e.to_string())?;
            // A D-Bus activated browser gets its message asynchronously;
            // exiting before it is sent would lose the link.
            if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
                let _ = bus.flush_sync(gio::Cancellable::NONE);
            }
            Ok(())
        }
        Kind::Custom { command } => {
            let argv = build_argv(command, url).map_err(|e| format!("{e:?}"))?;
            Command::new(&argv[0])
                .args(&argv[1..])
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(drop)
                .map_err(|e| format!("{}: {e}", argv[0]))
        }
    }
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
}
