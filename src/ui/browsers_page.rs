use super::{Ctx, browser_dialog, browser_image, dim, make_movable, window};
use crate::browsers::{self, Browser, Kind};
use crate::i18n::Msg;
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

/// The list on screen.
struct List {
    group: adw::PreferencesGroup,
    add: adw::ActionRow,
    rows: RefCell<Vec<adw::ActionRow>>,
    shown: RefCell<Option<Shown>>,
}

/// What the rows were built from.
#[derive(PartialEq)]
struct Shown {
    browsers: Vec<Browser>,
    default: Option<String>,
    disabled: Vec<String>,
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let group = adw::PreferencesGroup::builder()
        .title(ctx.tr(Msg::Browsers))
        .description(ctx.tr(Msg::BrowsersHint))
        .build();
    let add = super::add_row(ctx.tr(Msg::AddBrowser));
    add.connect_activated({
        let ctx = ctx.clone();
        move |_| browser_dialog::present(&ctx, None)
    });

    let list = Rc::new(List { group, add, rows: RefCell::default(), shown: RefCell::default() });
    ctx.on_refresh({
        let (ctx, list) = (ctx.clone(), list.clone());
        move || show(&ctx, &list)
    });

    let page = adw::PreferencesPage::new();
    page.add(&list.group);
    page.upcast()
}

fn show(ctx: &Ctx, list: &Rc<List>) {
    let current = ctx.read(|s| Shown {
        browsers: browsers::all(&s.config),
        default: s.config.default_browser.clone(),
        disabled: s.config.disabled_browsers.clone(),
    });
    // Leave untouched rows alone: rebuilding them drops keyboard focus.
    if list.shown.borrow().as_ref() == Some(&current) {
        return;
    }
    for row in list.rows.take() {
        list.group.remove(&row);
    }
    if list.add.parent().is_some() {
        list.group.remove(&list.add);
    }
    let mut first: Option<gtk::CheckButton> = None;
    for (index, browser) in current.browsers.iter().enumerate() {
        let (row, radio) = browser_row(ctx, list, index, browser, current.default.as_deref());
        radio.set_group(first.as_ref());
        first.get_or_insert(radio);
        list.group.add(&row);
        list.rows.borrow_mut().push(row);
    }
    list.group.add(&list.add);
    list.shown.replace(Some(current));
}

/// Returns the row and the button that makes its browser the default one.
fn browser_row(
    ctx: &Ctx,
    list: &Rc<List>,
    index: usize,
    browser: &Browser,
    default: Option<&str>,
) -> (adw::ActionRow, gtk::CheckButton) {
    let row = adw::ActionRow::builder().use_markup(false).title_lines(1).build();
    // Set last, once the row knows that this is not markup.
    row.set_title(&browser.name);
    let is_default = default == Some(browser.id.as_str());
    let is_enabled = ctx.read(|s| s.config.is_browser_enabled(&browser.id));
    let radio = gtk::CheckButton::builder()
        .active(is_default)
        .sensitive(is_enabled)
        .valign(gtk::Align::Center)
        .build();
    row.add_prefix(&browser_image(&browser.icon));
    row.add_prefix(&radio);
    row.set_activatable_widget(Some(&radio));

    let badge =
        gtk::Label::builder().label(ctx.tr(Msg::Default)).css_classes(["dim-label"]).visible(is_default).build();
    row.add_suffix(&badge);
    radio.connect_toggled({
        let (ctx, id) = (ctx.clone(), browser.id.clone());
        move |radio| {
            badge.set_visible(radio.is_active());
            let changed = ctx.read(|s| s.config.default_browser.as_ref() != Some(&id));
            if radio.is_active() && changed && ctx.apply(|s| s.set_default_browser(&id)).is_some() {
                let ctx = ctx.clone();
                // After the click: refreshing replaces this very row.
                glib::idle_add_local_once(move || ctx.refresh());
            }
        }
    });

    if let Kind::Custom { command } = &browser.kind {
        row.set_subtitle(command);
        row.set_subtitle_lines(1);
        add_buttons(ctx, &row, browser);
    }
    row.add_suffix(&switch(ctx, list, &row, &radio, browser, is_default, is_enabled));
    dim(&row, !is_enabled);

    make_movable(&row, index, {
        let (ctx, list) = (ctx.clone(), list.clone());
        move |from, to| move_browser(&ctx, &list, from, to)
    });
    (row, radio)
}

/// The check mark that turns the browser on and off.
fn switch(
    ctx: &Ctx,
    list: &Rc<List>,
    row: &adw::ActionRow,
    radio: &gtk::CheckButton,
    browser: &Browser,
    is_default: bool,
    is_enabled: bool,
) -> gtk::CheckButton {
    // Only a file edited by hand has a disabled default; that can be undone.
    let locked = is_default && is_enabled;
    let switch = gtk::CheckButton::builder()
        .active(is_enabled)
        .sensitive(!locked)
        .valign(gtk::Align::Center)
        .tooltip_text(ctx.tr(if locked { Msg::DefaultStaysEnabled } else { Msg::Enabled }))
        .build();
    switch.connect_toggled({
        let (ctx, id) = (ctx.clone(), browser.id.clone());
        let (list, row, radio) = (list.clone(), row.downgrade(), radio.downgrade());
        move |switch| {
            let enabled = switch.is_active();
            if ctx.apply(|s| s.set_browser_enabled(&id, enabled)).is_none() {
                return;
            }
            if let (Some(row), Some(radio)) = (row.upgrade(), radio.upgrade()) {
                dim(&row, !enabled);
                radio.set_sensitive(enabled);
            }
            // This row is already right; only the other parts need updating.
            if let Some(shown) = list.shown.borrow_mut().as_mut() {
                shown.disabled = ctx.read(|s| s.config.disabled_browsers.clone());
            }
            let ctx = ctx.clone();
            // After the click: a new default browser replaces this very row.
            glib::idle_add_local_once(move || {
                window::ensure_default_browser(&ctx);
                ctx.refresh();
            });
        }
    });
    switch
}

/// Moves a browser and keeps the focus on it. Ignores moves past either end.
fn move_browser(ctx: &Ctx, list: &Rc<List>, from: usize, to: Option<usize>) {
    let ids: Vec<String> =
        list.shown.borrow().iter().flat_map(|s| &s.browsers).map(|b| b.id.clone()).collect();
    let Some(to) = to.filter(|&to| to < ids.len() && from < ids.len() && to != from) else { return };
    if ctx.apply(|s| s.move_browser(&ids, from, to)).is_some() {
        ctx.refresh();
        let row = list.rows.borrow().get(to).cloned();
        if let Some(row) = row {
            row.grab_focus();
        }
    }
}

fn add_buttons(ctx: &Ctx, row: &adw::ActionRow, browser: &Browser) {
    let button = |icon: &str, msg| {
        let button = gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(ctx.tr(msg))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        row.add_suffix(&button);
        button
    };
    button("document-edit-symbolic", Msg::Edit).connect_clicked({
        let (ctx, browser) = (ctx.clone(), browser.clone());
        move |_| browser_dialog::present(&ctx, Some(&browser))
    });
    button("user-trash-symbolic", Msg::Delete).connect_clicked({
        let (ctx, browser) = (ctx.clone(), browser.clone());
        move |_| confirm_delete(&ctx, &browser)
    });
}

/// Asks first when rules depend on the browser.
fn confirm_delete(ctx: &Ctx, browser: &Browser) {
    let used = ctx.read(|s| s.rules_using(&browser.id));
    if used == 0 {
        return delete(ctx, &browser.id);
    }
    let dialog = adw::AlertDialog::new(
        Some(&ctx.fill(Msg::DeleteBrowserTitle, &[&browser.name])),
        Some(&ctx.fill(Msg::DeleteBrowserBody, &[&used.to_string()])),
    );
    dialog.add_responses(&[("cancel", ctx.tr(Msg::Cancel)), ("delete", ctx.tr(Msg::Delete))]);
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    dialog.connect_response(Some("delete"), {
        let (ctx, id) = (ctx.clone(), browser.id.clone());
        move |_, _| delete(&ctx, &id)
    });
    dialog.present(Some(ctx.window()));
}

fn delete(ctx: &Ctx, id: &str) {
    ctx.apply(|s| s.delete_browser(id));
    window::ensure_default_browser(ctx);
    ctx.refresh();
}
