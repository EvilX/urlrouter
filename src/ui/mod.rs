//! The settings window.

mod browser_dialog;
mod browsers_page;
mod rule_dialog;
mod rules_page;
mod window;

use crate::{APP_ID, tray};
use crate::config::{ConfigError, Language};
use crate::i18n::{Msg, fill, tr};
use crate::state::State;
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;

pub fn run() -> ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| match app.active_window() {
        Some(window) => window.present(),
        None => window::open(app),
    });
    // The icon's menu activates this one over the bus.
    let quit = gtk::gio::SimpleAction::new("quit", None);
    quit.connect_activate({
        let app = app.downgrade();
        move |_, _| {
            tray::stop();
            if let Some(app) = app.upgrade() {
                app.quit();
            }
        }
    });
    app.add_action(&quit);
    ExitCode::from(app.run_with_args::<&str>(&[]).get())
}

/// What every part of the window shares.
#[derive(Clone)]
pub struct Ctx(Rc<Inner>);

struct Inner {
    state: RefCell<State>,
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    /// The pages on screen; replaced when the language changes.
    pages: RefCell<adw::ViewStack>,
    on_refresh: RefCell<Vec<Rc<dyn Fn()>>>,
    /// Watches for the window coming back to the front.
    activation: RefCell<Option<glib::SignalHandlerId>>,
}

impl Ctx {
    fn new(state: State, window: &adw::ApplicationWindow, toasts: &adw::ToastOverlay) -> Ctx {
        Ctx(Rc::new(Inner {
            state: RefCell::new(state),
            window: window.clone(),
            toasts: toasts.clone(),
            pages: RefCell::default(),
            on_refresh: RefCell::default(),
            activation: RefCell::default(),
        }))
    }

    pub fn window(&self) -> &adw::ApplicationWindow {
        &self.0.window
    }

    /// Reads the settings. Do not touch widgets inside: their signals may
    /// need the settings too.
    pub fn read<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        f(&self.0.state.borrow())
    }

    /// Changes the settings. On failure returns `None`, shows a toast, and
    /// puts the widgets back to what the settings really are.
    pub fn apply<T>(&self, f: impl FnOnce(&mut State) -> Result<T, ConfigError>) -> Option<T> {
        let result = f(&mut self.0.state.borrow_mut());
        let error = match result {
            Ok(value) => return Some(value),
            Err(error) => error,
        };
        let ctx = self.clone();
        // Not right now: the widget being replaced is still handling its signal.
        glib::idle_add_local_once(move || {
            if matches!(error, ConfigError::ChangedOutside) {
                window::reload(&ctx);
                ctx.toast(ctx.tr(Msg::ChangedOutside));
            } else {
                window::rebuild(&ctx);
                ctx.fail(&error.to_string());
            }
        });
        None
    }

    pub fn tr(&self, msg: Msg) -> &'static str {
        tr(self.language(), msg)
    }

    pub fn fill(&self, msg: Msg, args: &[&str]) -> String {
        fill(self.tr(msg), args)
    }

    fn language(&self) -> Language {
        self.read(|s| s.config.language)
    }

    pub fn toast(&self, text: &str) {
        self.0.toasts.add_toast(adw::Toast::builder().title(text).use_markup(false).build());
    }

    pub fn fail(&self, error: &str) {
        self.toast(&self.fill(Msg::ActionFailed, &[error]));
    }

    /// Registers a callback for `refresh` and runs it once.
    pub fn on_refresh(&self, f: impl Fn() + 'static) {
        f();
        self.0.on_refresh.borrow_mut().push(Rc::new(f));
    }

    /// Brings every page in line with the settings.
    pub fn refresh(&self) {
        let callbacks = self.0.on_refresh.borrow().clone();
        callbacks.iter().for_each(|f| f());
    }
}

/// Icon from a theme name or a file path, with a generic browser as fallback.
fn browser_image(icon: &str) -> gtk::Image {
    let usable = if icon.starts_with('/') {
        std::path::Path::new(icon).exists()
    } else {
        gdk::Display::default().is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(icon))
    };
    let image = match gtk::gio::Icon::for_string(icon) {
        Ok(icon) if usable => gtk::Image::from_gicon(&icon),
        _ => gtk::Image::from_icon_name("web-browser-symbolic"),
    };
    image.set_pixel_size(32);
    image
}

fn dim(row: &adw::ActionRow, dimmed: bool) {
    if dimmed {
        row.add_css_class("dim-label");
    } else {
        row.remove_css_class("dim-label");
    }
}

/// Lets the user drag the row at `index`, or move it with Alt+↑ and Alt+↓.
/// `move_to` gets the old and the new position, `None` being above the first.
fn make_movable(row: &adw::ActionRow, index: usize, move_to: impl Fn(usize, Option<usize>) + 'static) {
    let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
    handle.add_css_class("dim-label");
    row.add_prefix(&handle);

    let move_to = Rc::new(move_to);
    let drag = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).build();
    drag.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&(index as u32).to_value())));
    drag.connect_drag_begin(|source, _| {
        let paintable = gtk::WidgetPaintable::new(source.widget().as_ref());
        source.set_icon(Some(&paintable), 0, 0);
    });
    row.add_controller(drag);

    let drop = gtk::DropTarget::new(u32::static_type(), gdk::DragAction::MOVE);
    drop.connect_drop({
        let move_to = move_to.clone();
        move |_, value, _, _| match value.get::<u32>() {
            Ok(from) => {
                let move_to = move_to.clone();
                // The rows must outlive the drop they are taking part in.
                glib::idle_add_local_once(move || move_to(from as usize, Some(index)));
                true
            }
            Err(_) => false,
        }
    });
    row.add_controller(drop);

    let keys = gtk::ShortcutController::new();
    for (trigger, target) in [("<Alt>Up", index.checked_sub(1)), ("<Alt>Down", Some(index + 1))] {
        let move_to = move_to.clone();
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(trigger),
            Some(gtk::CallbackAction::new(move |_, _| {
                move_to(index, target);
                glib::Propagation::Stop
            })),
        ));
    }
    row.add_controller(keys);
}

/// The last row of a list, which adds to it. `adw::ButtonRow` would do, but
/// Ubuntu 24.04 does not have it.
fn add_row(title: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(title).activatable(true).build();
    row.add_prefix(&gtk::Image::from_icon_name("list-add-symbolic"));
    row
}

/// A dialog with Cancel and Save; Enter in an entry saves.
fn form_dialog(ctx: &Ctx, title: Msg, content: &impl IsA<gtk::Widget>) -> (adw::Dialog, gtk::Button) {
    let cancel = gtk::Button::with_label(ctx.tr(Msg::Cancel));
    let save = gtk::Button::builder().label(ctx.tr(Msg::Save)).css_classes(["suggested-action"]).build();
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&cancel);
    header.pack_end(&save);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(content));
    let dialog = adw::Dialog::builder()
        .title(ctx.tr(title))
        .content_width(480)
        .default_widget(&save)
        .child(&view)
        .build();
    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });
    (dialog, save)
}
