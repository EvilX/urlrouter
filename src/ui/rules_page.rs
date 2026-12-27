use super::{Ctx, browser_image, rule_dialog};
use crate::browsers::{self, Browser};
use crate::config::Rule;
use crate::i18n::Msg;
use crate::pattern::{Pattern, PatternError};
use crate::{route, router};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::rc::Rc;

/// All patterns on one line, for the list of rules.
pub fn preview(patterns: &[String]) -> String {
    patterns.join(", ")
}

/// Mistakes with their line numbers, counted from zero.
pub fn check_patterns(text: &str) -> Vec<(usize, PatternError)> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .filter_map(|(number, line)| Some((number, Pattern::parse(line).err()?)))
        .collect()
}

/// The list on screen.
struct List {
    group: adw::PreferencesGroup,
    empty: adw::ActionRow,
    add: adw::ButtonRow,
    rows: RefCell<Vec<adw::ActionRow>>,
    shown: RefCell<Option<(Vec<Rule>, Vec<Browser>)>>,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let list = Rc::new(List {
        group: adw::PreferencesGroup::builder()
            .title(ctx.tr(Msg::Rules))
            .description(ctx.tr(Msg::RulesHint))
            .build(),
        empty: adw::ActionRow::builder().title(ctx.tr(Msg::NoRules)).build(),
        add: adw::ButtonRow::builder()
            .title(ctx.tr(Msg::AddRule))
            .start_icon_name("list-add-symbolic")
            .build(),
        rows: RefCell::default(),
        shown: RefCell::default(),
    });
    list.empty.add_css_class("dim-label");
    list.group.add(&list.empty);
    list.group.add(&list.add);
    list.add.connect_activated({
        let ctx = ctx.clone();
        move |_| rule_dialog::present(&ctx, None)
    });
    ctx.on_refresh({
        let (ctx, list) = (ctx.clone(), list.clone());
        move || show(&ctx, &list)
    });

    let page = adw::PreferencesPage::new();
    page.add(&list.group);
    page.add(&link_tester(ctx));
    page.upcast()
}

fn show(ctx: &Ctx, list: &Rc<List>) {
    let current = ctx.read(|s| (s.config.rules.clone(), browsers::all(&s.config)));
    // Leave untouched rows alone: rebuilding them drops keyboard focus.
    if list.shown.borrow().as_ref() == Some(&current) {
        return;
    }
    for row in list.rows.take() {
        list.group.remove(&row);
    }
    list.group.remove(&list.add);
    let (rules, browsers) = &current;
    list.empty.set_visible(rules.is_empty());
    for (index, rule) in rules.iter().enumerate() {
        let row = rule_row(ctx, list, index, rule, browsers.iter().find(|b| b.id == rule.browser));
        list.group.add(&row);
        list.rows.borrow_mut().push(row);
    }
    list.group.add(&list.add);
    list.shown.replace(Some(current));
}

fn rule_row(ctx: &Ctx, list: &Rc<List>, index: usize, rule: &Rule, browser: Option<&Browser>) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title_lines(1)
        .subtitle_lines(1)
        .activatable(true)
        .build();
    // Set last, once the row knows that these are not markup.
    row.set_title(&rule.name);
    row.set_subtitle(&preview(&rule.patterns));
    row.connect_activated({
        let ctx = ctx.clone();
        move |_| rule_dialog::present(&ctx, Some(index))
    });

    let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
    handle.add_css_class("dim-label");
    row.add_prefix(&handle);

    let icon = match browser {
        Some(browser) => {
            let icon = browser_image(&browser.icon);
            icon.set_tooltip_text(Some(&browser.name));
            icon
        }
        None => gtk::Image::builder()
            .icon_name("dialog-warning-symbolic")
            .pixel_size(24)
            .css_classes(["warning"])
            .tooltip_text(ctx.tr(Msg::BrowserNotFound))
            .build(),
    };
    row.add_suffix(&icon);

    let enabled = gtk::CheckButton::builder()
        .active(rule.enabled)
        .valign(gtk::Align::Center)
        .tooltip_text(ctx.tr(Msg::Enabled))
        .build();
    row.add_suffix(&enabled);
    dim(&row, !rule.enabled);
    enabled.connect_toggled({
        let (ctx, row, list) = (ctx.clone(), row.downgrade(), list.clone());
        move |button| {
            let enabled = button.is_active();
            let stored = ctx.read(|s| s.config.rules[index].enabled);
            if stored == enabled {
                return;
            }
            if ctx.apply(|s| s.set_rule_enabled(index, enabled)).is_none() {
                button.set_active(stored);
                return;
            }
            if let Some(row) = row.upgrade() {
                dim(&row, !enabled);
            }
            // This row is already right; only the other parts need updating.
            if let Some((rules, _)) = list.shown.borrow_mut().as_mut() {
                rules[index].enabled = enabled;
            }
            ctx.refresh();
        }
    });

    make_movable(ctx, list, &row, index);
    row
}

fn dim(row: &adw::ActionRow, dimmed: bool) {
    if dimmed {
        row.add_css_class("dim-label");
    } else {
        row.remove_css_class("dim-label");
    }
}

fn make_movable(ctx: &Ctx, list: &Rc<List>, row: &adw::ActionRow, index: usize) {
    let drag = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).build();
    drag.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&(index as u32).to_value())));
    drag.connect_drag_begin(|source, _| {
        let paintable = gtk::WidgetPaintable::new(source.widget().as_ref());
        source.set_icon(Some(&paintable), 0, 0);
    });
    row.add_controller(drag);

    let drop = gtk::DropTarget::new(u32::static_type(), gdk::DragAction::MOVE);
    drop.connect_drop({
        let (ctx, list) = (ctx.clone(), list.clone());
        move |_, value, _, _| match value.get::<u32>() {
            Ok(from) => {
                let (ctx, list) = (ctx.clone(), list.clone());
                // The rows must outlive the drop they are taking part in.
                glib::idle_add_local_once(move || move_rule(&ctx, &list, from as usize, Some(index)));
                true
            }
            Err(_) => false,
        }
    });
    row.add_controller(drop);

    let keys = gtk::ShortcutController::new();
    for (trigger, target) in [("<Alt>Up", index.checked_sub(1)), ("<Alt>Down", Some(index + 1))] {
        let (ctx, list) = (ctx.clone(), list.clone());
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(trigger),
            Some(gtk::CallbackAction::new(move |_, _| {
                move_rule(&ctx, &list, index, target);
                glib::Propagation::Stop
            })),
        ));
    }
    row.add_controller(keys);
}

/// Moves a rule and keeps the focus on it. Ignores moves past either end.
fn move_rule(ctx: &Ctx, list: &Rc<List>, from: usize, to: Option<usize>) {
    let count = ctx.read(|s| s.config.rules.len());
    let Some(to) = to.filter(|&to| to < count && from < count && to != from) else { return };
    if ctx.apply(|s| s.move_rule(from, to)).is_some() {
        ctx.refresh();
        let row = list.rows.borrow().get(to).cloned();
        if let Some(row) = row {
            row.grab_focus();
        }
    }
}

/// Shows what would happen to a link, without opening it.
fn link_tester(ctx: &Ctx) -> adw::PreferencesGroup {
    let entry = adw::EntryRow::builder()
        .title(ctx.tr(Msg::TestLink))
        .input_purpose(gtk::InputPurpose::Url)
        .build();
    let result = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .margin_top(12)
        .visible(false)
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&entry);
    group.add(&result);

    let update = Rc::new({
        let (ctx, entry) = (ctx.clone(), entry.clone());
        move || {
            let text = entry.text();
            let text = text.trim();
            result.set_visible(!text.is_empty());
            result.set_label(&verdict(&ctx, text));
        }
    });
    entry.connect_changed({
        let update = update.clone();
        move |_| update()
    });
    ctx.on_refresh(move || update());
    group
}

fn verdict(ctx: &Ctx, text: &str) -> String {
    let Some((url, _)) = route::web_link(text) else {
        return ctx.tr(Msg::TestInvalid).to_string();
    };
    let (rule, browser) = ctx.read(|s| {
        let decision = router::decide(&s.config, &url);
        let rule = decision.rule.map(|i| s.config.rules[i].name.clone());
        let browser = decision.browser.and_then(|id| browsers::resolve(&s.config, &id));
        (rule, browser)
    });
    let browser = browser.map_or(ctx.tr(Msg::BrowserNotFound).to_string(), |b| b.name);
    match rule {
        Some(rule) => ctx.fill(Msg::TestMatched, &[&rule, &browser]),
        None => ctx.fill(Msg::TestDefault, &[&browser]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_joins_patterns() {
        assert_eq!(preview(&["a.com".into(), "b.com".into()]), "a.com, b.com");
    }

    #[test]
    fn check_reports_line_numbers_and_skips_blank_lines() {
        let errors = check_patterns("a.com\n\nre:(");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].0, 2);
        assert!(matches!(errors[0].1, PatternError::BadRegex(_)));
        assert_eq!(check_patterns("a.com\n  \n"), []);
    }
}
