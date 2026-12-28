use super::{Ctx, browsers_page, rules_page};
use crate::config::{self, ConfigError, Language};
use crate::i18n::{Msg, tr};
use crate::state::State;
use crate::{APP_ID, browsers, system, tray};
use adw::prelude::*;
use gtk::{gio, glib};

pub fn open(app: &adw::Application) {
    let toasts = adw::ToastOverlay::new();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("URL Router")
        .default_width(640)
        .default_height(620)
        .width_request(360)
        .height_request(300)
        .content(&toasts)
        .build();
    load(&window, &toasts);
    window.present();
}

fn load(window: &adw::ApplicationWindow, toasts: &adw::ToastOverlay) {
    match State::open(config::default_path()) {
        Ok(state) => start(state, window, toasts),
        Err(e) => toasts.set_child(Some(&damaged(&e, window, toasts))),
    }
}

fn start(state: State, window: &adw::ApplicationWindow, toasts: &adw::ToastOverlay) {
    let ctx = Ctx::new(state, window, toasts);
    ensure_default_browser(&ctx);
    add_actions(&ctx);
    show_tray(&ctx);
    build(&ctx, "browsers");
    // The system browser may have been changed in Settings meanwhile.
    let handler = window.connect_is_active_notify({
        let ctx = ctx.clone();
        move |window| {
            if !window.is_active() {
                return;
            }
            if ctx.read(State::changed_outside) {
                reload(&ctx);
            } else {
                ctx.refresh();
            }
        }
    });
    ctx.0.activation.replace(Some(handler));
}

/// Reads the settings file again after someone else has edited it.
pub fn reload(ctx: &Ctx) {
    // An open dialog may be editing a rule that has moved or is gone.
    if let Some(dialog) = ctx.window().visible_dialog() {
        dialog.force_close();
    }
    match State::open(config::default_path()) {
        Ok(state) => {
            ctx.0.state.replace(state);
            ensure_default_browser(ctx);
            if let Some(action) = ctx.window().lookup_action("language").and_downcast::<gio::SimpleAction>() {
                action.set_state(&language_code(ctx.language()).to_variant());
            }
            show_tray(ctx);
            rebuild(ctx);
        }
        Err(e) => {
            // The damaged page starts afresh once the file is usable.
            if let Some(handler) = ctx.0.activation.take() {
                ctx.window().disconnect(handler);
            }
            ctx.0.toasts.set_child(Some(&damaged(&e, ctx.window(), &ctx.0.toasts)));
        }
    }
}

/// Brings the switches in the menu and the icon itself in line with the
/// settings. The icon goes away by itself when it is turned off.
fn show_tray(ctx: &Ctx) {
    let shown = ctx.read(|s| s.config.tray);
    if let Some(action) = ctx.window().lookup_action("show-tray").and_downcast::<gio::SimpleAction>() {
        action.set_state(&shown.to_variant());
    }
    if let Some(action) = ctx.window().lookup_action("autostart").and_downcast::<gio::SimpleAction>() {
        action.set_state(&ctx.read(|s| s.config.autostart).to_variant());
        // Only the icon starts at login.
        action.set_enabled(shown);
    }
    if shown && let Err(e) = tray::spawn() {
        ctx.fail(&e.to_string());
    }
}

/// Builds the pages again, staying on the same one.
pub fn rebuild(ctx: &Ctx) {
    let page = ctx.0.pages.borrow().visible_child_name();
    build(ctx, page.as_deref().unwrap_or("browsers"));
}

/// Picks a default browser when there is none: on first start, or after the
/// chosen one was deleted.
pub fn ensure_default_browser(ctx: &Ctx) {
    if ctx.read(|s| s.config.default_browser.is_none()) {
        let current = system::current();
        let enabled = ctx.read(|s| browsers::enabled(&s.config));
        ctx.apply(|s| s.init_default_browser(current.as_deref(), &enabled));
    }
}

/// Builds everything below the window; also used to switch the language.
fn build(ctx: &Ctx, page: &str) {
    ctx.0.on_refresh.borrow_mut().clear();

    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(
        &browsers_page::build(ctx),
        Some("browsers"),
        ctx.tr(Msg::Browsers),
        "web-browser-symbolic",
    );
    stack.add_titled_with_icon(
        &rules_page::build(ctx),
        Some("rules"),
        ctx.tr(Msg::Rules),
        "view-list-symbolic",
    );
    stack.set_visible_child_name(page);
    ctx.0.pages.replace(stack.clone());

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(
        &adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build(),
    ));
    header.pack_end(
        &gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .menu_model(&menu(ctx))
            .primary(true)
            .tooltip_text(ctx.tr(Msg::MainMenu))
            .build(),
    );

    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.add_top_bar(&system_browser_banner(ctx));
    view.set_content(Some(&stack));
    ctx.0.toasts.set_child(Some(&view));
}

fn add_actions(ctx: &Ctx) {
    let language = gio::SimpleAction::new_stateful(
        "language",
        Some(glib::VariantTy::STRING),
        &language_code(ctx.language()).to_variant(),
    );
    language.connect_activate({
        let ctx = ctx.clone();
        move |action, value| {
            let Some(code) = value.and_then(|v| v.str()) else { return };
            let language = if code == "ru" { Language::Ru } else { Language::En };
            if language == ctx.language() || ctx.apply(|s| s.set_language(language)).is_none() {
                return;
            }
            action.set_state(&code.to_variant());
            let ctx = ctx.clone();
            // Not right now: the menu being replaced is still handling the click.
            glib::idle_add_local_once(move || rebuild(&ctx));
        }
    });
    ctx.window().add_action(&language);

    let show = gio::SimpleAction::new_stateful("show-tray", None, &true.to_variant());
    show.connect_activate({
        let ctx = ctx.clone();
        move |_, _| {
            let shown = !ctx.read(|s| s.config.tray);
            if ctx.apply(|s| s.set_tray(shown)).is_some() {
                show_tray(&ctx);
            }
        }
    });
    ctx.window().add_action(&show);

    let autostart = gio::SimpleAction::new_stateful("autostart", None, &true.to_variant());
    autostart.connect_activate({
        let ctx = ctx.clone();
        move |action, _| {
            let enabled = !ctx.read(|s| s.config.autostart);
            if ctx.apply(|s| s.set_autostart(enabled)).is_some() {
                action.set_state(&enabled.to_variant());
            }
        }
    });
    ctx.window().add_action(&autostart);

    let restore = gio::SimpleAction::new("restore-system-browser", None);
    restore.connect_activate({
        let ctx = ctx.clone();
        move |_, _| {
            let Some(id) = ctx.read(|s| s.config.previous_system_browser.clone()) else { return };
            match system::set_default(&id) {
                Ok(()) => {
                    let name = ctx.read(|s| browsers::resolve(&s.config, &id)).map_or(id, |b| b.name);
                    ctx.toast(&ctx.fill(Msg::SystemBrowserRestored, &[&name]));
                }
                Err(e) => ctx.fail(&e),
            }
            ctx.refresh();
        }
    });
    ctx.window().add_action(&restore);

    let about = gio::SimpleAction::new("about", None);
    about.connect_activate({
        let ctx = ctx.clone();
        move |_, _| {
            adw::AboutDialog::builder()
                .application_name("URL Router")
                .application_icon(APP_ID)
                .version(env!("CARGO_PKG_VERSION"))
                .developer_name("© 2026 Leonid Nasedkin")
                .copyright("© 2026 Leonid Nasedkin")
                .comments(ctx.tr(Msg::AboutText))
                .website("https://github.com/EvilX/urlrouter")
                .build()
                .present(Some(ctx.window()));
        }
    });
    ctx.window().add_action(&about);
}

fn language_code(language: Language) -> &'static str {
    match language {
        Language::En => "en",
        Language::Ru => "ru",
    }
}

fn menu(ctx: &Ctx) -> gio::Menu {
    let languages = gio::Menu::new();
    languages.append(Some("English"), Some("win.language::en"));
    languages.append(Some("Русский"), Some("win.language::ru"));
    let menu = gio::Menu::new();
    menu.append_section(Some(ctx.tr(Msg::LanguageMenu)), &languages);
    let rest = gio::Menu::new();
    rest.append(Some(ctx.tr(tray::switch_label(&tray::current_desktop()))), Some("win.show-tray"));
    rest.append(Some(ctx.tr(Msg::StartAtLogin)), Some("win.autostart"));
    rest.append(Some(ctx.tr(Msg::RestoreSystemBrowser)), Some("win.restore-system-browser"));
    rest.append(Some(ctx.tr(Msg::About)), Some("win.about"));
    rest.append(Some(ctx.tr(Msg::Quit)), Some("app.quit"));
    menu.append_section(None, &rest);
    menu
}

/// Shown while links still go elsewhere.
fn system_browser_banner(ctx: &Ctx) -> adw::Banner {
    let banner = adw::Banner::new(ctx.tr(Msg::NotSystemBrowser));
    banner.set_button_label(Some(ctx.tr(Msg::SetAsSystemBrowser)));
    banner.connect_button_clicked({
        let ctx = ctx.clone();
        move |_| {
            if let Some(id) = system::current()
                && ctx.apply(|s| s.remember_system_browser(&id)).is_none()
            {
                return;
            }
            if let Err(e) = system::set_default(&format!("{APP_ID}.desktop")) {
                ctx.fail(&e);
            }
            ctx.refresh();
        }
    });
    ctx.on_refresh({
        let (ctx, banner) = (ctx.clone(), banner.clone());
        move || {
            let is_default = system::is_default();
            banner.set_revealed(!is_default);
            let can_restore = is_default && ctx.read(|s| s.config.previous_system_browser.is_some());
            if let Some(action) =
                ctx.window().lookup_action("restore-system-browser").and_downcast::<gio::SimpleAction>()
            {
                action.set_enabled(can_restore);
            }
        }
    });
    banner
}

/// Replaces the pages while the settings file cannot be read. The language
/// is in that file too, so this page speaks the default one.
fn damaged(error: &ConfigError, window: &adw::ApplicationWindow, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let text = |msg| tr(Language::default(), msg);
    let path = config::default_path();

    let open_file = gtk::Button::builder().label(text(Msg::OpenFile)).css_classes(["pill"]).build();
    open_file.connect_clicked({
        let (path, window, toasts) = (path.clone(), window.clone(), toasts.clone());
        move |_| {
            let toasts = toasts.clone();
            gtk::FileLauncher::new(Some(&gio::File::for_path(&path))).launch(
                Some(&window),
                gio::Cancellable::NONE,
                move |result| {
                    if let Err(e) = result {
                        toasts.add_toast(adw::Toast::new(&glib::markup_escape_text(&e.to_string())));
                    }
                },
            );
        }
    });
    let start_over =
        gtk::Button::builder().label(text(Msg::StartOver)).css_classes(["pill", "destructive-action"]).build();
    start_over.connect_clicked({
        let (path, window, toasts) = (path.clone(), window.clone(), toasts.clone());
        move |_| match State::reset_broken(&path) {
            Ok(state) => start(state, &window, &toasts),
            Err(e) => toasts.add_toast(adw::Toast::new(&glib::markup_escape_text(&e.to_string()))),
        }
    });

    let buttons = gtk::Box::builder().spacing(12).halign(gtk::Align::Center).build();
    buttons.append(&open_file);
    buttons.append(&start_over);
    let details = gtk::Label::builder()
        .label(format!("{}\n\n{error}", path.display()))
        .css_classes(["monospace"])
        .selectable(true)
        .wrap(true)
        .build();
    let hint = gtk::Label::builder().label(text(Msg::StartOverHint)).wrap(true).build();
    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(24).build();
    body.append(&details);
    body.append(&buttons);
    body.append(&hint);
    let page = adw::StatusPage::builder()
        .icon_name("dialog-warning-symbolic")
        .title(text(Msg::DamagedTitle))
        .child(&body)
        .build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    // Otherwise the details get focus and show up selected.
    view.connect_map(move |_| {
        open_file.grab_focus();
    });

    // Pick up a repair made in a text editor as soon as the window is back.
    window.connect_is_active_notify({
        let (view, toasts) = (view.downgrade(), toasts.clone());
        move |window| {
            let on_screen = view.upgrade().is_some_and(|v| toasts.child().is_some_and(|c| c == v));
            if window.is_active()
                && on_screen
                && let Ok(state) = State::open(config::default_path())
            {
                start(state, window, &toasts);
            }
        }
    });
    view.upcast()
}
