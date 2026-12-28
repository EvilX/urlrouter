use super::{Ctx, rules_page};
use crate::browsers;
use crate::config::Rule;
use crate::i18n::Msg;
use crate::pattern::PatternError;
use adw::prelude::*;
use std::rc::Rc;

/// Adds a rule, or edits the one at `index`.
pub fn present(ctx: &Ctx, index: Option<usize>) {
    let rule = index.map(|i| ctx.read(|s| s.config.rules[i].clone()));

    let name = adw::EntryRow::builder().title(ctx.tr(Msg::Name)).activates_default(true).build();
    let patterns = gtk::TextView::builder()
        .monospace(true)
        .accepts_tab(false)
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(12)
        .right_margin(12)
        .build();
    patterns.update_property(&[gtk::accessible::Property::Label(ctx.tr(Msg::Patterns))]);
    if let Some(rule) = &rule {
        name.set_text(&rule.name);
        patterns.buffer().set_text(&rule.patterns.join("\n"));
    }

    // A new rule, or one whose browser is gone, starts with nothing chosen.
    // A disabled browser is offered only to the rule that already uses it.
    let mut browsers = ctx.read(|s| browsers::all(&s.config));
    let enabled = |id: &str| ctx.read(|s| s.config.is_browser_enabled(id));
    browsers.retain(|b| enabled(&b.id) || rule.as_ref().is_some_and(|r| r.browser == b.id));
    let chosen = rule.as_ref().and_then(|r| browsers.iter().position(|b| b.id == r.browser));
    let mut ids: Vec<Option<String>> = browsers.iter().map(|b| Some(b.id.clone())).collect();
    let mut names: Vec<&str> = browsers.iter().map(|b| b.name.as_str()).collect();
    if chosen.is_none() {
        ids.insert(0, None);
        names.insert(0, ctx.tr(Msg::ChooseBrowser));
    }
    let browser = adw::ComboRow::builder()
        .title(ctx.tr(Msg::Browser))
        .model(&gtk::StringList::new(&names))
        .selected(chosen.unwrap_or(0) as u32)
        .build();
    if rule.is_some() && chosen.is_none() {
        browser.set_subtitle(ctx.tr(Msg::BrowserNotFound));
    } else if rule.as_ref().is_some_and(|r| !enabled(&r.browser)) {
        browser.set_subtitle(ctx.tr(Msg::BrowserDisabled));
    }
    // The remark is about the browser the rule came with.
    let initial = browser.selected();
    let remark = browser.subtitle().unwrap_or_default();
    browser.connect_selected_notify(move |row| {
        row.set_subtitle(if row.selected() == initial { &remark } else { "" });
    });

    let error = gtk::Label::builder().css_classes(["error"]).wrap(true).xalign(0.0).visible(false).build();
    let hint = gtk::Label::builder()
        .label(ctx.tr(Msg::PatternsHint))
        .css_classes(["dim-label", "caption"])
        .wrap(true)
        .xalign(0.0)
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .child(&patterns)
        .min_content_height(120)
        .css_classes(["card"])
        .overflow(gtk::Overflow::Hidden)
        .build();
    let box_ = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    box_.append(&scroller);
    box_.append(&error);
    box_.append(&hint);

    let main = adw::PreferencesGroup::new();
    main.add(&name);
    main.add(&browser);
    let matching = adw::PreferencesGroup::builder().title(ctx.tr(Msg::Patterns)).build();
    matching.add(&box_);
    let page = adw::PreferencesPage::new();
    page.add(&main);
    page.add(&matching);

    let title = if rule.is_some() { Msg::EditRule } else { Msg::AddRule };
    let (dialog, save) = super::form_dialog(ctx, title, &page);

    if let Some(index) = index {
        let delete = gtk::Button::with_label(ctx.tr(Msg::DeleteRule));
        delete.add_css_class("destructive-action");
        delete.connect_clicked({
            let (ctx, dialog) = (ctx.clone(), dialog.clone());
            move |_| {
                if ctx.apply(|s| s.delete_rule(index)).is_some() {
                    dialog.close();
                    ctx.refresh();
                }
            }
        });
        let group = adw::PreferencesGroup::new();
        group.add(&delete);
        page.add(&group);
    }

    let wrong = patterns.buffer().create_tag(None, &[("underline", &gtk::pango::Underline::Error)]);
    let ids = Rc::new(ids);
    let validate = Rc::new({
        let (ctx, name, buffer) = (ctx.clone(), name.clone(), patterns.buffer());
        let (browser, ids, save) = (browser.clone(), ids.clone(), save.clone());
        move || {
            let text = text_of(&buffer);
            let mistakes = rules_page::check_patterns(&text);
            if let Some(tag) = &wrong {
                buffer.remove_tag(tag, &buffer.start_iter(), &buffer.end_iter());
                for (line, _) in &mistakes {
                    if let Some(start) = buffer.iter_at_line(*line as i32) {
                        let mut end = start;
                        end.forward_to_line_end();
                        buffer.apply_tag(tag, &start, &end);
                    }
                }
            }
            error.set_visible(!mistakes.is_empty());
            if let Some((line, mistake)) = mistakes.first() {
                let msg = match mistake {
                    PatternError::BadRegex(_) => Msg::PatternBadRegex,
                    PatternError::Empty | PatternError::BadHost => Msg::PatternBadAddress,
                };
                error.set_label(&ctx.fill(msg, &[&(line + 1).to_string()]));
            }
            let complete = !name.text().trim().is_empty()
                && !text.trim().is_empty()
                && ids.get(browser.selected() as usize).is_some_and(|id| id.is_some());
            save.set_sensitive(complete && mistakes.is_empty());
        }
    });
    validate();
    name.connect_changed({
        let validate = validate.clone();
        move |_| validate()
    });
    patterns.buffer().connect_changed({
        let validate = validate.clone();
        move |_| validate()
    });
    browser.connect_selected_notify(move |_| validate());

    save.connect_clicked({
        let (ctx, dialog, name, buffer) = (ctx.clone(), dialog.clone(), name.clone(), patterns.buffer());
        move |_| {
            let Some(Some(id)) = ids.get(browser.selected() as usize) else { return };
            let rule = Rule {
                name: name.text().trim().to_string(),
                enabled: rule.as_ref().is_none_or(|r| r.enabled),
                patterns: text_of(&buffer)
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(String::from)
                    .collect(),
                browser: id.clone(),
            };
            if ctx.apply(|s| s.save_rule(index, rule)).is_some() {
                dialog.close();
                ctx.refresh();
            }
        }
    });
    dialog.present(Some(ctx.window()));
    name.grab_focus();
}

fn text_of(buffer: &gtk::TextBuffer) -> String {
    buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string()
}
