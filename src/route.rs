//! Routing mode: opens each argument and exits, without ever starting GTK.

use crate::browsers::{self, Browser, Kind};
use crate::config::{self, Config};
use crate::i18n::{Msg, fill, tr};
use crate::{notify, router};
use gio::prelude::*;
use std::process::ExitCode;
use url::Url;

enum Target {
    /// A web link: rules apply. Keeps the text as given, unnormalized.
    Web(Url, String),
    /// Anything else, as a URI: goes to the default browser.
    Other(String),
}

impl Target {
    fn parse(arg: &str) -> Target {
        if let Some((url, text)) = web_link(arg) {
            return Target::Web(url, text);
        }
        Target::Other(gio::File::for_commandline_arg(arg).uri().to_string())
    }

    fn uri(&self) -> &str {
        match self {
            Target::Web(_, uri) | Target::Other(uri) => uri,
        }
    }
}

/// Reads a web link; `example.com/x` counts as `https://example.com/x` unless
/// a file has that name. Also returns the link's full text.
pub fn web_link(text: &str) -> Option<(Url, String)> {
    if let Some(url) = web_url(text) {
        return Some((url, text.to_string()));
    }
    if std::path::Path::new(text).exists() || !looks_like_domain(text) {
        return None;
    }
    let full = format!("https://{text}");
    web_url(&full).map(|url| (url, full))
}

fn web_url(text: &str) -> Option<Url> {
    Url::parse(text).ok().filter(|url| matches!(url.scheme(), "http" | "https"))
}

/// `example.com/x` or `example.com:8080`, but not `mailto:me@example.com`.
fn looks_like_domain(arg: &str) -> bool {
    let host = arg.split(['/', '?', '#']).next().unwrap_or_default();
    host.contains('.') && !host.starts_with(['.', '~']) && !host.contains('@')
}

pub fn run(args: &[String]) -> ExitCode {
    let (config, damage) = load();
    let text = |msg| tr(config.language, msg);

    let args: Vec<&str> = args.iter().map(|a| a.trim()).filter(|a| !a.is_empty()).collect();
    if args.contains(&"--help") {
        println!("{}", text(Msg::Usage));
        return ExitCode::SUCCESS;
    }
    if args.contains(&"--version") {
        println!("urlrouter {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    // Never pass options on: a browser would obey them.
    if let Some(option) = args.iter().find(|a| a.starts_with('-')) {
        eprintln!("{}\n{}", fill(text(Msg::UnknownOption), &[option]), text(Msg::Usage));
        return ExitCode::from(2);
    }

    if browsers::is_looping() {
        notify::send(text(Msg::LinkLoops), &args.join("\n"));
        return ExitCode::FAILURE;
    }

    let mut all_opened = true;
    for arg in args {
        all_opened &= open(&config, damage.as_deref(), &Target::parse(arg));
    }
    if all_opened { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Settings, plus a description of the damage when the file cannot be used.
fn load() -> (Config, Option<String>) {
    let path = config::default_path();
    match Config::load(&path) {
        Ok(config) => (config, None),
        Err(e) => (Config::default(), Some(format!("{}\n{e}", path.display()))),
    }
}

/// Tries the rule's browser, then the default one, then any installed one.
fn open(config: &Config, damage: Option<&str>, target: &Target) -> bool {
    let text = |msg| tr(config.language, msg);
    let mut problems: Vec<String> = Vec::new();
    if let Some(damage) = damage {
        problems.push(fill(text(Msg::ConfigDamaged), &[damage]));
    }

    let rule = match target {
        Target::Web(url, _) => router::decide(config, url).rule.map(|i| &config.rules[i]),
        Target::Other(_) => None,
    };
    let mut tried: Vec<&str> = Vec::new();
    for id in rule.map(|r| &r.browser).into_iter().chain(&config.default_browser) {
        if tried.contains(&id.as_str()) {
            continue;
        }
        let from_rule = rule.filter(|_| tried.is_empty());
        tried.push(id);
        let browser = browsers::resolve(config, id);
        let usable = browser.as_ref().filter(|_| config.is_browser_enabled(id));
        if usable.is_some_and(|b| try_launch(b, target, &mut problems, config)) {
            return true;
        }
        let name = browser.map_or(id.clone(), |b| b.name);
        problems.push(match from_rule {
            Some(rule) => fill(text(Msg::RuleBrowserUnavailable), &[&rule.name, &name]),
            None => fill(text(Msg::DefaultBrowserUnavailable), &[&name]),
        });
    }
    for browser in browsers::enabled(config).into_iter().filter(|b| b.kind == Kind::System) {
        if !tried.contains(&browser.id.as_str()) && try_launch(&browser, target, &mut problems, config) {
            return true;
        }
    }
    problems.push(target.uri().to_string());
    notify::send(text(Msg::NoBrowserFound), &problems.join("\n"));
    false
}

/// On success, reports the problems that led to this browser, if any.
fn try_launch(browser: &Browser, target: &Target, problems: &mut Vec<String>, config: &Config) -> bool {
    match browsers::launch(browser, target.uri(), config.language) {
        Ok(()) => {
            if !problems.is_empty() {
                let title = fill(tr(config.language, Msg::OpenedElsewhere), &[&browser.name]);
                notify::send(&title, &problems.join("\n"));
            }
            true
        }
        Err(e) => {
            problems.push(e);
            false
        }
    }
}
