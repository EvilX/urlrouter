use super::{Ctx, browser_dialog, browser_image, window};
use crate::browsers::{self, Browser, Kind};
use crate::i18n::Msg;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let group = adw::PreferencesGroup::builder()
        .title(ctx.tr(Msg::Browsers))
        .description(ctx.tr(Msg::BrowsersHint))
        .build();
    let add = adw::ButtonRow::builder()
        .title(ctx.tr(Msg::AddBrowser))
        .start_icon_name("list-add-symbolic")
        .build();
    add.connect_activated({
        let ctx = ctx.clone();
        move |_| browser_dialog::present(&ctx, None)
    });

    let rows: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::default();
    let shown = RefCell::new(None);
    ctx.on_refresh({
        let (ctx, group, add) = (ctx.clone(), group.clone(), add.clone());
        move || {
            let current = ctx.read(|s| (browsers::all(&s.config), s.config.default_browser.clone()));
            // Leave untouched rows alone: rebuilding them drops keyboard focus.
            if shown.borrow().as_ref() == Some(&current) {
                return;
            }
            for row in rows.take() {
                group.remove(&row);
            }
            if add.parent().is_some() {
                group.remove(&add);
            }
            rows.replace(add_rows(&ctx, &group, &current.0, current.1.as_deref()));
            group.add(&add);
            shown.replace(Some(current));
        }
    });

    let page = adw::PreferencesPage::new();
    page.add(&group);
    page.upcast()
}

fn add_rows(
    ctx: &Ctx,
    group: &adw::PreferencesGroup,
    browsers: &[Browser],
    default: Option<&str>,
) -> Vec<adw::ActionRow> {
    let mut first: Option<gtk::CheckButton> = None;
    let mut rows = Vec::new();
    for browser in browsers {
        let row = adw::ActionRow::builder().use_markup(false).title_lines(1).build();
        // Set last, once the row knows that this is not markup.
        row.set_title(&browser.name);
        let is_default = default == Some(browser.id.as_str());
        let radio = gtk::CheckButton::builder().active(is_default).valign(gtk::Align::Center).build();
        radio.set_group(first.as_ref());
        first.get_or_insert_with(|| radio.clone());
        row.add_prefix(&browser_image(&browser.icon));
        row.add_prefix(&radio);
        row.set_activatable_widget(Some(&radio));

        let badge = gtk::Label::builder()
            .label(ctx.tr(Msg::Default))
            .css_classes(["dim-label"])
            .visible(is_default)
            .build();
        row.add_suffix(&badge);
        radio.connect_toggled({
            let (ctx, id) = (ctx.clone(), browser.id.clone());
            move |radio| {
                badge.set_visible(radio.is_active());
                let changed = ctx.read(|s| s.config.default_browser.as_ref() != Some(&id));
                if radio.is_active() && changed && ctx.apply(|s| s.set_default_browser(&id)).is_some() {
                    let ctx = ctx.clone();
                    // After the click: refreshing replaces this very row.
                    gtk::glib::idle_add_local_once(move || ctx.refresh());
                }
            }
        });

        if let Kind::Custom { command } = &browser.kind {
            row.set_subtitle(command);
            row.set_subtitle_lines(1);
            add_buttons(ctx, &row, browser);
        }
        group.add(&row);
        rows.push(row);
    }
    rows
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
