//! The settings file: `$XDG_CONFIG_HOME/urlrouter/config.toml`.

use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Ru,
}

/// A browser the user added by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomBrowser {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(rename = "match")]
    pub patterns: Vec<String>,
    /// Browser id: a `.desktop` file name or a custom browser's id.
    pub browser: String,
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// Ignoring an unknown key, say a misspelled `[[rules]]`, would erase it on save.
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub language: Language,
    /// Whether to show the icon in the top bar.
    pub tray: bool,
    /// Whether the icon starts at login.
    pub autostart: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_browser: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_system_browser: Option<String>,
    /// Ids in the order the user chose; browsers not listed come after them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub browser_order: Vec<String>,
    /// Ids of browsers that are hidden from the menu and get no links.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub disabled_browsers: Vec<String>,
    #[serde(rename = "browser", skip_serializing_if = "Vec::is_empty")]
    pub browsers: Vec<CustomBrowser>,
    #[serde(rename = "rule", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            language: Language::default(),
            tray: true,
            autostart: true,
            default_browser: None,
            previous_system_browser: None,
            browser_order: Vec::new(),
            disabled_browsers: Vec::new(),
            browsers: Vec::new(),
            rules: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Parse(String),
    /// Someone else has edited the file since it was read.
    ChangedOutside,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Io(e) => e.fmt(f),
            ConfigError::Parse(e) => e.fmt(f),
            ConfigError::ChangedOutside => f.write_str("the settings file was changed elsewhere"),
        }
    }
}

impl From<std::io::Error> for ConfigError {
    fn from(e: std::io::Error) -> Self {
        ConfigError::Io(e)
    }
}

pub fn default_path() -> PathBuf {
    gio::glib::user_config_dir().join("urlrouter").join("config.toml")
}

impl Config {
    pub fn is_browser_enabled(&self, id: &str) -> bool {
        !self.disabled_browsers.iter().any(|d| d == id)
    }

    /// A missing file means default settings.
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) if e.kind() == ErrorKind::InvalidData => {
                return Err(ConfigError::Parse(e.to_string()));
            }
            Err(e) => return Err(e.into()),
        };
        toml::from_str(&text).map_err(|e| ConfigError::Parse(e.to_string()))
    }

    /// Replaces the file atomically; a symlinked file keeps its link.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let text = toml::to_string_pretty(self).map_err(|e| ConfigError::Parse(e.to_string()))?;
        let target = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let dir = target.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(&target).map_err(|e| e.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const EXAMPLE: &str = r#"
language = "ru"
default_browser = "org.mozilla.firefox.desktop"
previous_system_browser = "org.mozilla.firefox.desktop"
browser_order = ["custom-chrome-work", "org.mozilla.firefox.desktop"]
disabled_browsers = ["com.microsoft.Edge.desktop"]

[[browser]]
id = "custom-chrome-work"
name = "Chrome – Work"
command = "google-chrome-stable --profile-directory=Work %u"
icon = "google-chrome"

[[rule]]
name = "Work"
enabled = false
match = ["*.company.com", "teams.microsoft.com"]
browser = "com.microsoft.Edge.desktop"
"#;

    fn example() -> Config {
        Config {
            language: Language::Ru,
            tray: true,
            autostart: true,
            default_browser: Some("org.mozilla.firefox.desktop".into()),
            previous_system_browser: Some("org.mozilla.firefox.desktop".into()),
            browser_order: vec!["custom-chrome-work".into(), "org.mozilla.firefox.desktop".into()],
            disabled_browsers: vec!["com.microsoft.Edge.desktop".into()],
            browsers: vec![CustomBrowser {
                id: "custom-chrome-work".into(),
                name: "Chrome – Work".into(),
                command: "google-chrome-stable --profile-directory=Work %u".into(),
                icon: "google-chrome".into(),
            }],
            rules: vec![Rule {
                name: "Work".into(),
                enabled: false,
                patterns: vec!["*.company.com".into(), "teams.microsoft.com".into()],
                browser: "com.microsoft.Edge.desktop".into(),
            }],
        }
    }

    fn load_text(text: &str) -> Result<Config, ConfigError> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, text).unwrap();
        Config::load(&path)
    }

    #[test]
    fn loads_spec_example() {
        assert_eq!(load_text(EXAMPLE).unwrap(), example());
    }

    #[test]
    fn missing_file_is_default() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::load(&dir.path().join("none.toml")).unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(config.language, Language::En);
    }

    #[test]
    fn broken_file_is_parse_error() {
        assert!(matches!(load_text("rule = ["), Err(ConfigError::Parse(_))));
    }

    #[test]
    fn enabled_defaults_to_true() {
        let config = load_text("[[rule]]\nname='a'\nmatch=['a.com']\nbrowser='b'").unwrap();
        assert!(config.rules[0].enabled);
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/dir/config.toml");
        example().save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), example());
    }

    #[test]
    fn save_keeps_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("dotfiles.toml");
        let link = dir.path().join("config.toml");
        fs::write(&target, "").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        example().save(&link).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(Config::load(&target).unwrap(), example());
    }

    #[test]
    fn unknown_keys_are_errors_not_lost_rules() {
        for text in [
            "[[rules]]\nname='a'\nmatch=['a.com']\nbrowser='b'",
            "[[rule]]\nname='a'\nmatch=['a.com']\nbrowser='b'\nenable=false",
            "[[browser]]\nid='a'\nname='a'\ncommand='b'\nicn='c'",
        ] {
            assert!(matches!(load_text(text), Err(ConfigError::Parse(_))), "{text}");
        }
    }

    #[test]
    fn tray_icon_is_on_unless_turned_off() {
        assert!(Config::default().tray);
        assert!(load_text("").unwrap().tray);
        assert!(!load_text("tray = false").unwrap().tray);
    }

    #[test]
    fn starts_at_login_unless_turned_off() {
        assert!(Config::default().autostart);
        assert!(load_text("").unwrap().autostart);
        assert!(!load_text("autostart = false").unwrap().autostart);
    }
}
