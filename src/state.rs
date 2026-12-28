//! Settings operations behind the UI. Each change is saved at once; if saving
//! fails, the settings in memory return to what the file still holds.

use crate::APP_ID;
use crate::browsers::Browser;
use crate::config::{Config, ConfigError, CustomBrowser, Language, Rule};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, ConfigError>;

#[derive(Debug)]
pub struct State {
    pub config: Config,
    path: PathBuf,
    /// The file as last read or written here; `None` when there was none.
    seen: Option<Vec<u8>>,
}

fn contents(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl State {
    pub fn open(path: PathBuf) -> Result<State> {
        let seen = contents(&path)?;
        Ok(State { config: Config::load(&path)?, path, seen })
    }

    /// Starts over with default settings, keeping a copy of the damaged file.
    pub fn reset_broken(path: &Path) -> Result<State> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut copy = path.as_os_str().to_owned();
        copy.push(format!(".bak-{stamp}"));
        std::fs::copy(path, copy)?;
        Config::default().save(path)?;
        State::open(path.to_path_buf())
    }

    /// Whether the file differs from what these settings were read from.
    pub fn changed_outside(&self) -> bool {
        contents(&self.path).is_ok_and(|now| now != self.seen)
    }

    fn change<T>(&mut self, edit: impl FnOnce(&mut Config) -> T) -> Result<T> {
        if contents(&self.path)? != self.seen {
            return Err(ConfigError::ChangedOutside);
        }
        let before = self.config.clone();
        let result = edit(&mut self.config);
        if let Err(e) = self.config.save(&self.path) {
            self.config = before;
            return Err(e);
        }
        self.seen = contents(&self.path)?;
        Ok(result)
    }

    /// Picks a default browser on first start; later calls change nothing.
    pub fn init_default_browser(&mut self, current: Option<&str>, browsers: &[Browser]) -> Result<()> {
        if self.config.default_browser.is_some() {
            return Ok(());
        }
        let chosen = browsers.iter().find(|b| Some(b.id.as_str()) == current).or(browsers.first());
        match chosen {
            Some(browser) => self.set_default_browser(&browser.id),
            None => Ok(()),
        }
    }

    pub fn set_default_browser(&mut self, id: &str) -> Result<()> {
        self.change(|c| c.default_browser = Some(id.to_string()))
    }

    /// Remembers which browser to give the system back later.
    pub fn remember_system_browser(&mut self, id: &str) -> Result<()> {
        if id == format!("{APP_ID}.desktop") {
            return Ok(());
        }
        self.change(|c| c.previous_system_browser = Some(id.to_string()))
    }

    pub fn set_language(&mut self, language: Language) -> Result<()> {
        self.change(|c| c.language = language)
    }

    pub fn set_tray(&mut self, shown: bool) -> Result<()> {
        self.change(|c| c.tray = shown)
    }

    pub fn set_autostart(&mut self, enabled: bool) -> Result<()> {
        self.change(|c| c.autostart = enabled)
    }

    /// The default browser cannot be disabled: links need somewhere to go.
    pub fn set_browser_enabled(&mut self, id: &str, enabled: bool) -> Result<()> {
        self.change(|c| {
            let is_default = c.default_browser.as_deref() == Some(id);
            c.disabled_browsers.retain(|d| d != id);
            if !enabled && !is_default {
                c.disabled_browsers.push(id.to_string());
            }
        })
    }

    /// `shown` is the list on screen; `to` is the position the browser ends up
    /// at. Browsers that are not installed right now keep their place.
    pub fn move_browser(&mut self, shown: &[String], from: usize, to: usize) -> Result<()> {
        self.change(|c| {
            let (moved, target) = (&shown[from], &shown[to]);
            let order = &mut c.browser_order;
            for id in shown {
                if !order.contains(id) {
                    order.push(id.clone());
                }
            }
            order.retain(|id| id != moved);
            let at = order.iter().position(|id| id == target).unwrap_or(order.len());
            order.insert(if from < to { at + 1 } else { at }, moved.clone());
        })
    }

    /// Adds a browser, or updates the one with the given id. Returns its id.
    pub fn save_browser(&mut self, id: Option<&str>, name: &str, command: &str, icon: &str) -> Result<String> {
        let id = id.map_or_else(|| self.new_browser_id(), String::from);
        let browser = CustomBrowser {
            id: id.clone(),
            name: name.to_string(),
            command: command.to_string(),
            icon: icon.to_string(),
        };
        self.change(|c| match c.browsers.iter_mut().find(|b| b.id == id) {
            Some(existing) => *existing = browser,
            None => c.browsers.push(browser),
        })?;
        Ok(id)
    }

    /// Skips ids that rules still mention: a new browser must not inherit the
    /// rules of a deleted one.
    fn new_browser_id(&self) -> String {
        let c = &self.config;
        let used = c.browsers.iter().map(|b| &b.id).chain(c.rules.iter().map(|r| &r.browser)).chain(&c.default_browser);
        let last = used.filter_map(|id| id.strip_prefix("custom-")?.parse::<u32>().ok()).max();
        format!("custom-{}", last.unwrap_or(0).saturating_add(1))
    }

    /// Rules that use the browser keep pointing at it.
    pub fn delete_browser(&mut self, id: &str) -> Result<()> {
        self.change(|c| {
            c.browsers.retain(|b| b.id != id);
            c.browser_order.retain(|o| o != id);
            c.disabled_browsers.retain(|d| d != id);
            c.default_browser.take_if(|d| d == id);
        })
    }

    pub fn rules_using(&self, id: &str) -> usize {
        self.config.rules.iter().filter(|r| r.browser == id).count()
    }

    /// Replaces the rule at `index`, or appends a new one.
    pub fn save_rule(&mut self, index: Option<usize>, rule: Rule) -> Result<()> {
        self.change(|c| match index {
            Some(index) => c.rules[index] = rule,
            None => c.rules.push(rule),
        })
    }

    pub fn delete_rule(&mut self, index: usize) -> Result<()> {
        self.change(|c| drop(c.rules.remove(index)))
    }

    /// `to` is the position the rule ends up at.
    pub fn move_rule(&mut self, from: usize, to: usize) -> Result<()> {
        self.change(|c| {
            let rule = c.rules.remove(from);
            c.rules.insert(to, rule);
        })
    }

    pub fn set_rule_enabled(&mut self, index: usize, enabled: bool) -> Result<()> {
        self.change(|c| c.rules[index].enabled = enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browsers::Kind;
    use std::fs;
    use tempfile::TempDir;

    fn rule(name: &str, browser: &str) -> Rule {
        Rule { name: name.into(), enabled: true, patterns: vec!["a.com".into()], browser: browser.into() }
    }

    fn state(rules: &[&str]) -> (TempDir, State) {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path().join("config.toml")).unwrap();
        for name in rules {
            state.save_rule(None, rule(name, "x")).unwrap();
        }
        (dir, state)
    }

    fn names(config: &Config) -> String {
        config.rules.iter().map(|r| r.name.as_str()).collect()
    }

    fn system(id: &str) -> Browser {
        Browser { id: id.into(), name: id.into(), icon: String::new(), kind: Kind::System }
    }

    #[test]
    fn move_rule_puts_it_at_the_final_position() {
        let (dir, mut s) = state(&["a", "b", "c"]);
        s.move_rule(0, 2).unwrap();
        assert_eq!(names(&s.config), "bca");
        s.move_rule(2, 0).unwrap();
        assert_eq!(names(&s.config), "abc");
        s.move_rule(2, 0).unwrap();
        assert_eq!(names(&s.config), "cab");
        assert_eq!(names(&Config::load(&dir.path().join("config.toml")).unwrap()), "cab");
    }

    #[test]
    fn rules_are_edited_disabled_and_deleted() {
        let (dir, mut s) = state(&["a", "b"]);
        s.save_rule(Some(0), rule("z", "x")).unwrap();
        s.set_rule_enabled(0, false).unwrap();
        s.delete_rule(1).unwrap();
        let saved = Config::load(&dir.path().join("config.toml")).unwrap();
        assert_eq!(names(&saved), "z");
        assert!(!saved.rules[0].enabled);
    }

    #[test]
    fn new_browser_id_is_never_reused() {
        let (_dir, mut s) = state(&[]);
        let first = s.save_browser(None, "One", "one", "").unwrap();
        assert_eq!(first, "custom-1");
        s.save_rule(None, rule("a", &first)).unwrap();
        s.delete_browser(&first).unwrap();
        assert_eq!(s.save_browser(None, "Two", "two", "").unwrap(), "custom-2");
    }

    #[test]
    fn existing_browser_is_updated_in_place() {
        let (_dir, mut s) = state(&[]);
        let id = s.save_browser(None, "One", "one", "").unwrap();
        assert_eq!(s.save_browser(Some(&id), "Uno", "uno %u", "icon").unwrap(), id);
        assert_eq!(
            s.config.browsers,
            [CustomBrowser { id, name: "Uno".into(), command: "uno %u".into(), icon: "icon".into() }]
        );
    }

    #[test]
    fn deleting_default_browser_clears_default_and_keeps_rules() {
        let (_dir, mut s) = state(&[]);
        let id = s.save_browser(None, "One", "one", "").unwrap();
        s.save_rule(None, rule("a", &id)).unwrap();
        s.set_default_browser(&id).unwrap();
        assert_eq!(s.rules_using(&id), 1);
        s.delete_browser(&id).unwrap();
        assert_eq!(s.config.default_browser, None);
        assert_eq!(s.config.rules[0].browser, id);
    }

    #[test]
    fn initial_default_prefers_the_system_browser() {
        let installed = [system("a"), system("b")];
        let (_dir, mut s) = state(&[]);
        s.init_default_browser(Some("b"), &installed).unwrap();
        assert_eq!(s.config.default_browser.as_deref(), Some("b"));
        s.init_default_browser(Some("a"), &installed).unwrap();
        assert_eq!(s.config.default_browser.as_deref(), Some("b"));

        let (_dir, mut s) = state(&[]);
        s.init_default_browser(Some("hidden"), &installed).unwrap();
        assert_eq!(s.config.default_browser.as_deref(), Some("a"));
    }

    #[test]
    fn own_id_is_not_remembered_as_the_previous_browser() {
        let (_dir, mut s) = state(&[]);
        s.remember_system_browser("firefox.desktop").unwrap();
        s.remember_system_browser("dev.urlrouter.UrlRouter.desktop").unwrap();
        assert_eq!(s.config.previous_system_browser.as_deref(), Some("firefox.desktop"));
    }

    #[test]
    fn failed_save_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path().join("sub/config.toml")).unwrap();
        fs::write(dir.path().join("sub"), "a file where the folder should be").unwrap();
        assert!(s.set_language(Language::Ru).is_err());
        assert_eq!(s.config, Config::default());
    }

    #[test]
    fn reset_broken_keeps_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "rule = [").unwrap();
        assert!(State::open(path.clone()).is_err());
        assert_eq!(State::reset_broken(&path).unwrap().config, Config::default());
        assert_eq!(Config::load(&path).unwrap(), Config::default());
        let copy = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap())
            .find(|e| e.file_name().to_string_lossy().starts_with("config.toml.bak-"))
            .unwrap();
        assert_eq!(fs::read_to_string(copy.path()).unwrap(), "rule = [");
    }

    #[test]
    fn outside_edit_is_never_overwritten() {
        let (dir, mut s) = state(&["a"]);
        let path = dir.path().join("config.toml");
        for outside in ["language = 'ru'", "rule = ["] {
            fs::write(&path, outside).unwrap();
            assert!(s.changed_outside());
            assert!(matches!(s.set_rule_enabled(0, false), Err(ConfigError::ChangedOutside)));
            assert_eq!(fs::read_to_string(&path).unwrap(), outside);
            assert!(s.config.rules[0].enabled);
        }
    }

    #[test]
    fn own_changes_are_not_outside_edits() {
        let (_dir, mut s) = state(&["a"]);
        assert!(!s.changed_outside());
        s.set_rule_enabled(0, false).unwrap();
        assert!(!s.changed_outside());
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn move_browser_puts_it_at_the_final_position() {
        let (dir, mut s) = state(&[]);
        s.move_browser(&ids(&["a", "b", "c"]), 0, 2).unwrap();
        assert_eq!(s.config.browser_order, ["b", "c", "a"]);
        s.move_browser(&ids(&["b", "c", "a"]), 2, 1).unwrap();
        assert_eq!(s.config.browser_order, ["b", "a", "c"]);
        assert_eq!(Config::load(&dir.path().join("config.toml")).unwrap().browser_order, ["b", "a", "c"]);
    }

    #[test]
    fn moving_keeps_the_place_of_a_browser_that_is_gone_for_now() {
        let (_dir, mut s) = state(&[]);
        s.config.browser_order = ids(&["a", "gone", "b"]);
        s.move_browser(&ids(&["a", "b", "new"]), 2, 1).unwrap();
        assert_eq!(s.config.browser_order, ["a", "gone", "new", "b"]);
    }

    #[test]
    fn browser_is_disabled_and_enabled_again() {
        let (_dir, mut s) = state(&[]);
        s.set_browser_enabled("a", false).unwrap();
        s.set_browser_enabled("a", false).unwrap();
        assert_eq!(s.config.disabled_browsers, ["a"]);
        assert!(!s.config.is_browser_enabled("a"));
        s.set_browser_enabled("a", true).unwrap();
        assert!(s.config.is_browser_enabled("a"));
    }

    #[test]
    fn default_browser_stays_enabled() {
        let (_dir, mut s) = state(&[]);
        s.set_default_browser("a").unwrap();
        s.set_browser_enabled("a", false).unwrap();
        assert!(s.config.is_browser_enabled("a"));
    }

    #[test]
    fn deleted_browser_leaves_nothing_to_a_new_one() {
        let (_dir, mut s) = state(&[]);
        let id = s.save_browser(None, "One", "one", "").unwrap();
        s.move_browser(&ids(&["a", &id]), 1, 0).unwrap();
        s.set_browser_enabled(&id, false).unwrap();
        s.delete_browser(&id).unwrap();
        assert_eq!(s.config.browser_order, ["a"]);
        assert!(s.config.is_browser_enabled(&id));
    }
}
