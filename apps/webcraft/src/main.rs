//! The WebCraft desktop app: the editor window of `webcraft-ui` in an eframe window, with native
//! file dialogs, the remembered recent files, and the platform's own menu bar on macOS.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;
mod prefs;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use craft_dialogs::Dialogs;
use craft_settings::{Location, SettingsStore};
use webcraft_ui::{App, tr};

use crate::desktop::{Desktop, Shared};
use crate::prefs::Prefs;

/// The window: the editor, the dialogs it asks through, and the settings it keeps.
struct Editor {
    app: App,
    dialogs: Shared,
    prefs: SettingsStore<Prefs>,
    /// The macOS menu bar, once installed.
    #[cfg(target_os = "macos")]
    menu: Option<craft_menu::NativeMenu>,
}

impl Editor {
    /// Remembers the recent files when they changed.
    fn keep_recent(&mut self) {
        if self.prefs.get().recent != self.app.recent() {
            let recent = self.app.recent().to_vec();
            self.prefs.update(|p| p.recent = recent);
            if let Err(why) = self.prefs.flush() {
                eprintln!("{}: {why}", tr("WebCraft couldn't remember the recent files"));
            }
        }
    }
}

impl eframe::App for Editor {
    /// Runs before `ui`, also while the window is hidden: an unsaved-changes question belongs
    /// here, and the platform's own quit goes last (craft-quit).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.close_requested(ctx);
        craft_quit::on_close_request(ctx);
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, _raw_input: &mut egui::RawInput) {
        // A key equivalent the native menu caught reaches egui as the key press it stands for.
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu {
            menu.raw_input(_raw_input);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        let ctx = ui.ctx().clone();
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu {
            let gate = craft_menu::Gate { modal: self.app.dialog_open(), recording_shortcut: false, text_editing: ctx.text_edit_focused() };
            menu.set_gate(gate);
            for command in menu.take_clicks(&ctx) {
                self.app.run_command(&ctx, &command);
            }
        }
        self.app.ui(ui);
        // Shows the next question, if one was asked this frame, as the window's own dialog.
        self.dialogs.borrow_mut().show_pending(Some(&*frame));
        self.keep_recent();
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu {
            let options = craft_menu::LayoutOptions::new(tr("WebCraft"));
            let app = &self.app;
            // The menu lays itself out again only when the app's state hash changed.
            let _ = menu.sync_with(app.menu_state_hash(), || craft_menu::mac_layout(&app.menu_bar(webcraft_ui::Platform::Mac), &options));
        }
    }

    fn on_exit(&mut self) {
        if let Err(why) = self.prefs.flush() {
            eprintln!("{}: {why}", tr("WebCraft couldn't remember the recent files"));
        }
    }
}

fn main() -> eframe::Result {
    let (prefs, _report) = SettingsStore::<Prefs>::open(Location::Auto);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(tr("WebCraft"))
        .with_app_id("webcraft")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([720.0, 480.0]);
    // Who draws the window frame is decided once, by the shared crate. WebCraft has no title bar
    // of its own yet, so where a desktop asks the app to draw one (GNOME) the system frame stays.
    viewport = match craft_window::Choice::probe(craft_window::Prefix::new("WEBCRAFT")).into_frame() {
        frame @ craft_window::Frame::Desktop => craft_window::decorate(viewport, &frame),
        craft_window::Frame::App(_) => viewport.with_decorations(true),
    };
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, ..Default::default() };

    eframe::run_native(
        "WebCraft",
        options,
        Box::new(|cc| {
            // A dialog that answers from another thread wakes the window.
            let ctx = cc.egui_ctx.clone();
            let dialogs: Shared = Rc::new(RefCell::new(Dialogs::new(Arc::new(move || ctx.request_repaint()))));
            let mut app = App::new(Box::new(Desktop::new(dialogs.clone())));
            app.set_recent(prefs.get().recent.clone());

            // macOS: the platform's menu bar, installed once from this closure so that winit's
            // default one doesn't stay up. If the system refuses, the in-window bar stays.
            #[cfg(target_os = "macos")]
            let menu = {
                let layout = craft_menu::mac_layout(&app.menu_bar(webcraft_ui::Platform::Mac), &craft_menu::LayoutOptions::new(tr("WebCraft")));
                let menu = craft_menu::mac::install(&cc.egui_ctx, &layout.bar);
                app.use_native_menu(menu.is_some());
                menu
            };

            Ok(Box::new(Editor {
                app,
                dialogs,
                prefs,
                #[cfg(target_os = "macos")]
                menu,
            }))
        }),
    )
}
