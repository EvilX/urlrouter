use super::Ctx;
use crate::browsers::{self, Browser, CommandError, Kind};
use crate::i18n::Msg;
use adw::prelude::*;
use gtk::gio;
use std::rc::Rc;

/// Adds a browser, or edits the given one.
pub fn present(ctx: &Ctx, browser: Option<&Browser>) {
    let name = adw::EntryRow::builder().title(ctx.tr(Msg::Name)).activates_default(true).build();
    let command = adw::EntryRow::builder().title(ctx.tr(Msg::Command)).activates_default(true).build();
    let icon = adw::EntryRow::builder().title(ctx.tr(Msg::IconField)).activates_default(true).build();
    if let Some(browser) = browser {
        name.set_text(&browser.name);
        icon.set_text(&browser.icon);
        if let Kind::Custom { command: text } = &browser.kind {
            command.set_text(text);
        }
    }
    icon.add_suffix(&file_button(ctx, &icon));

    let error = gtk::Label::builder().css_classes(["error"]).wrap(true).xalign(0.0).visible(false).build();
    let fields = adw::PreferencesGroup::builder().description(ctx.tr(Msg::CommandHint)).build();
    fields.add(&name);
    fields.add(&command);
    fields.add(&icon);
    let errors = adw::PreferencesGroup::new();
    errors.add(&error);
    let page = adw::PreferencesPage::new();
    page.add(&fields);
    page.add(&errors);

    let title = if browser.is_some() { Msg::EditBrowser } else { Msg::AddBrowser };
    let (dialog, save) = super::form_dialog(ctx, title, &page);

    let validate = Rc::new({
        let (ctx, name, command, save) = (ctx.clone(), name.clone(), command.clone(), save.clone());
        move || {
            let text = command.text();
            let problem = browsers::parse_command(&text).err();
            // An untouched field is not a mistake yet.
            let shown = problem.filter(|_| !text.is_empty());
            error.set_visible(shown.is_some());
            if let Some(problem) = shown {
                error.set_label(ctx.tr(match problem {
                    CommandError::Empty => Msg::CommandEmpty,
                    CommandError::Syntax => Msg::CommandSyntax,
                    CommandError::Loop => Msg::CommandLoop,
                }));
                command.add_css_class("error");
            } else {
                command.remove_css_class("error");
            }
            save.set_sensitive(problem.is_none() && !name.text().trim().is_empty());
        }
    });
    validate();
    for row in [&name, &command] {
        let validate = validate.clone();
        row.connect_changed(move |_| validate());
    }

    save.connect_clicked({
        let (ctx, dialog, name) = (ctx.clone(), dialog.clone(), name.clone());
        let id = browser.map(|b| b.id.clone());
        move |_| {
            let (name, command, icon) = (name.text(), command.text(), icon.text());
            let saved =
                ctx.apply(|s| s.save_browser(id.as_deref(), name.trim(), command.trim(), icon.trim()));
            if saved.is_some() {
                dialog.close();
                super::window::ensure_default_browser(&ctx);
                ctx.refresh();
            }
        }
    });
    dialog.present(Some(ctx.window()));
    name.grab_focus();
}

fn file_button(ctx: &Ctx, icon: &adw::EntryRow) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("document-open-symbolic")
        .tooltip_text(ctx.tr(Msg::ChooseFile))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    button.connect_clicked({
        let (ctx, icon) = (ctx.clone(), icon.clone());
        move |_| {
            let filter = gtk::FileFilter::new();
            filter.add_mime_type("image/*");
            let icon = icon.clone();
            gtk::FileDialog::builder().default_filter(&filter).build().open(
                Some(ctx.window()),
                gio::Cancellable::NONE,
                move |file| {
                    if let Some(path) = file.ok().and_then(|f| f.path()) {
                        icon.set_text(&path.to_string_lossy());
                    }
                },
            );
        }
    });
    button
}
