//! The menu behind the icon, in the form `com.canonical.dbusmenu` asks for.

use crate::browsers::Browser;
use gio::glib::Variant;
use gio::prelude::*;
use std::collections::HashMap;

pub const ROOT: i32 = 0;
pub const CONTROL_PANEL: i32 = 1;
const SEPARATOR: i32 = 2;
pub const QUIT: i32 = 3;
const FIRST_BROWSER: i32 = 10;

#[derive(Default)]
pub struct Menu {
    browsers: Vec<Browser>,
    control_panel: String,
    quit: String,
    /// Ids are never given to another browser, so a click on a menu that has
    /// just changed still starts the browser it was aimed at.
    ids: HashMap<String, i32>,
}

impl Menu {
    /// Returns whether anything changed.
    pub fn update(&mut self, browsers: Vec<Browser>, control_panel: &str, quit: &str) -> bool {
        if self.browsers == browsers && self.control_panel == control_panel && self.quit == quit {
            return false;
        }
        for browser in &browsers {
            let next = FIRST_BROWSER + self.ids.len() as i32;
            self.ids.entry(browser.id.clone()).or_insert(next);
        }
        self.browsers = browsers;
        self.control_panel = control_panel.to_string();
        self.quit = quit.to_string();
        true
    }

    pub fn browser(&self, id: i32) -> Option<&Browser> {
        self.browsers.iter().find(|b| self.ids.get(&b.id) == Some(&id))
    }

    /// Item ids from top to bottom.
    pub fn items(&self) -> Vec<i32> {
        let mut items: Vec<i32> = self.browsers.iter().map(|b| self.ids[&b.id]).collect();
        if !items.is_empty() {
            items.push(SEPARATOR);
        }
        items.push(CONTROL_PANEL);
        items.push(QUIT);
        items
    }

    pub fn properties(&self, id: i32) -> HashMap<String, Variant> {
        let mut properties = HashMap::new();
        let mut set = |name: &str, value: Variant| {
            properties.insert(name.to_string(), value);
        };
        // A single underscore would mark a keyboard shortcut.
        let label = |text: &str| text.replace('_', "__").to_variant();
        match id {
            ROOT => set("children-display", "submenu".to_variant()),
            SEPARATOR => set("type", "separator".to_variant()),
            CONTROL_PANEL => set("label", label(&self.control_panel)),
            QUIT => set("label", label(&self.quit)),
            _ => {
                if let Some(browser) = self.browser(id) {
                    set("label", label(&browser.name));
                    match icon_data(&browser.icon) {
                        Some(png) => set("icon-data", png.to_variant()),
                        None => set("icon-name", icon_name(&browser.icon).to_variant()),
                    }
                }
            }
        }
        properties
    }

    /// `(ia{sv}av)`: an item with its children.
    pub fn layout(&self, id: i32) -> Variant {
        let children: Vec<Variant> =
            if id == ROOT { self.items().into_iter().map(|item| self.layout(item)).collect() } else { Vec::new() };
        (id, self.properties(id), children).to_variant()
    }
}

/// Icon files travel as PNG data; the protocol knows no other format.
fn icon_data(icon: &str) -> Option<Vec<u8>> {
    let is_png = icon.starts_with('/') && icon.to_lowercase().ends_with(".png");
    is_png.then(|| std::fs::read(icon).ok()).flatten()
}

fn icon_name(icon: &str) -> &str {
    if icon.is_empty() || icon.starts_with('/') { "web-browser-symbolic" } else { icon }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browsers::Kind;

    fn browser(id: &str) -> Browser {
        Browser { id: id.into(), name: format!("Name_{id}"), icon: format!("icon-{id}"), kind: Kind::System }
    }

    fn menu(ids: &[&str]) -> Menu {
        let mut menu = Menu::default();
        menu.update(ids.iter().map(|id| browser(id)).collect(), "Panel", "Quit");
        menu
    }

    fn text(menu: &Menu, id: i32, key: &str) -> Option<String> {
        menu.properties(id).get(key).and_then(|v| v.get::<String>())
    }

    #[test]
    fn browsers_then_separator_then_control_panel_and_quit() {
        let menu = menu(&["a", "b"]);
        let items = menu.items();
        assert_eq!(items.len(), 5);
        // An underscore would mark a keyboard shortcut, so it is doubled.
        assert_eq!(text(&menu, items[0], "label").unwrap(), "Name__a");
        assert_eq!(text(&menu, items[0], "icon-name").unwrap(), "icon-a");
        assert_eq!(menu.browser(items[1]).unwrap().id, "b");
        assert_eq!(text(&menu, items[2], "type").unwrap(), "separator");
        assert_eq!(items[3], CONTROL_PANEL);
        assert_eq!(text(&menu, items[3], "label").unwrap(), "Panel");
        assert_eq!(items[4], QUIT);
        assert_eq!(text(&menu, items[4], "label").unwrap(), "Quit");
        assert_eq!(menu.layout(0).type_().as_str(), "(ia{sv}av)");
        assert_eq!(menu.layout(0).child_value(2).n_children(), 5);
    }

    #[test]
    fn no_browsers_means_no_separator() {
        assert_eq!(menu(&[]).items(), [CONTROL_PANEL, QUIT]);
    }

    #[test]
    fn ids_stay_with_their_browser() {
        let mut menu = menu(&["a", "b"]);
        let b = menu.items()[1];
        assert!(menu.update(vec![browser("c"), browser("b")], "Panel", "Quit"));
        assert_eq!(menu.items()[1], b);
        assert_ne!(menu.items()[0], b);
        assert!(!menu.update(vec![browser("c"), browser("b")], "Panel", "Quit"));
        assert!(menu.update(vec![browser("c"), browser("b")], "Панель", "Выход"));
    }
}
