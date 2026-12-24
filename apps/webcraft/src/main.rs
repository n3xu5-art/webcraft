//! The WebCraft desktop app: the editor window of `webcraft-ui` in an eframe window, with native
//! file dialogs, the remembered recent files, and the platform's own menu bar on macOS.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod agents;
mod desktop;
mod prefs;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use craft_dialogs::Dialogs;
use craft_settings::{Location, SettingsStore};
use webcraft_ui::{App, AreaSizes, Files, tr};

use crate::agents::Agents;
use crate::desktop::{Desktop, Shared};
use crate::prefs::Prefs;

/// The window: the editor, the dialogs it asks through, and the settings it keeps.
struct Editor {
    app: App,
    dialogs: Shared,
    prefs: SettingsStore<Prefs>,
    /// The area sizes as last written to the settings file.
    sizes_flushed: Option<AreaSizes>,
    /// Agents that may use the window: the control server while the person allows it.
    agents: Agents,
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

impl Editor {
    /// Remembers the person's own choice of simple mode (View, Simple mode). A handed-over site turning it on by itself is not a choice.
    fn keep_simple(&mut self) {
        if let Some(chosen) = self.app.simple_choice()
            && self.prefs.get().simple != chosen
        {
            self.prefs.update(|p| p.simple = chosen);
            if let Err(why) = self.prefs.flush() {
                eprintln!("{}: {why}", tr("WebCraft couldn't remember simple mode"));
            }
        }
    }
}

impl Editor {
    /// Remembers the language chosen in Preferences (issue #17).
    fn keep_language(&mut self) {
        if let Some(choice) = self.app.take_language_change() {
            self.prefs.update(|p| p.language = choice);
            if let Err(why) = self.prefs.flush() {
                eprintln!("{}: {why}", tr("WebCraft couldn't remember the language"));
            }
        }
    }
}

impl Editor {
    /// Remembers that the tour was offered and the step the person reached (WC-30).
    fn keep_tour(&mut self) {
        if let Some(progress) = self.app.take_tour_change() {
            self.prefs.update(|p| {
                p.tour_offered = progress.offered;
                p.tour_step = progress.step;
            });
            if let Err(why) = self.prefs.flush() {
                eprintln!("{}: {why}", tr("WebCraft couldn't remember the tour"));
            }
        }
    }
}

impl Editor {
    /// Agents, once a frame: remembers a change made in Preferences, starts or stops listening to
    /// match what the person and the launcher allow, and answers the requests that came in, on this
    /// thread, through the editor's own `App::control`.
    fn serve_agents(&mut self, ctx: &egui::Context) {
        if let Some(change) = self.app.take_agent_settings_change() {
            let asked = self.app.agents_asked();
            self.prefs.update(|p| {
                p.agents = change;
                // Only ever set, so a later change in Preferences does not ask the question again.
                if asked {
                    p.agents_asked = true;
                }
            });
            // At once, not after the debounce: `webcraft-cli mcp` reads the file before each call.
            if let Err(why) = self.prefs.flush() {
                eprintln!("{}: {why}", tr("WebCraft couldn't remember the agent settings"));
            }
        }
        if let Some(problem) = self.agents.sync(&self.prefs.get().agents) {
            self.app.set_status(&problem);
        }
        self.app.set_agents_switch(self.agents.switch_on());
        let app = &mut self.app;
        self.agents.poll(|method, params| app.control(method, params));
        self.app.set_agents_connected(self.agents.connected());
        if let Some(after) = self.agents.next_check() {
            ctx.request_repaint_after(after);
        }
    }
}

impl Editor {
    /// Remembers the sizes of the three areas when they changed. The settings file is written once
    /// the pointer is up, not on every frame of a drag.
    fn keep_sizes(&mut self, ctx: &egui::Context) {
        let sizes = self.app.area_sizes();
        if self.prefs.get().area_sizes() != sizes {
            self.prefs.update(|p| p.set_area_sizes(sizes));
        }
        if !ctx.input(|i| i.pointer.any_down()) && self.prefs.get().area_sizes() == sizes && self.sizes_flushed != Some(sizes) {
            self.sizes_flushed = Some(sizes);
            if let Err(why) = self.prefs.flush() {
                eprintln!("{}: {why}", tr("WebCraft couldn't remember the sizes of its areas"));
            }
        }
    }
}

impl eframe::App for Editor {
    /// Runs before `ui`, also while the window is hidden: an unsaved-changes question belongs
    /// here, and the platform's own quit goes last (craft-quit).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.serve_agents(ctx);
        // The runtime's close path last: the unsaved-changes question, then the platform's quit.
        self.app.logic(ctx);
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // A key equivalent the native menu caught reaches egui as the key press it stands for.
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu {
            menu.poll(ctx);
        }
        self.app.before_input(ctx, raw_input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.before_ui(ui.ctx(), frame);
        #[cfg(target_os = "macos")]
        let ctx = ui.ctx().clone();
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu {
            let gate = craft_menu::Gate::default().modal(self.app.dialog_open()).text_editing(ctx.text_edit_focused());
            menu.set_gate(gate);
            for command in menu.take_clicks(&ctx) {
                self.app.run_command(&ctx, &command);
            }
        }
        self.app.ui(ui);
        // Shows the next question, if one was asked this frame, as the window's own dialog.
        self.dialogs.borrow_mut().show_pending(Some(&*frame));
        self.keep_recent();
        self.keep_simple();
        self.keep_tour();
        self.keep_language();
        let ctx = ui.ctx().clone();
        self.keep_sizes(&ctx);
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.menu {
            let options = craft_menu::LayoutOptions::new(tr("WebCraft"));
            let app = &self.app;
            // The menu lays itself out again only when the app's state hash changed.
            let _ = menu.sync_with(&app.menu_state_hash(), || craft_menu::mac_layout(&app.menu_bar(webcraft_ui::Platform::Mac), &options));
        }
    }

    fn on_exit(&mut self) {
        self.agents.shutdown();
        if let Err(why) = self.prefs.flush() {
            eprintln!("{}: {why}", tr("WebCraft couldn't remember the recent files"));
        }
    }
}

/// What the command line asked for: `webcraft [file] [--select path] [--width px]`.
#[derive(Default)]
struct Args {
    open: Option<PathBuf>,
    select: Option<String>,
    width: Option<String>,
}

impl Args {
    /// The first argument that isn't an option is the file to open. `--select <path>` (or
    /// `--select=<path>`) names an element to select once it is open, as child indices joined by
    /// `/`: `1/0` is the first child of the second top-level element. `--width <px>` (or
    /// `--width=<px>`) starts the canvas at that page width.
    fn parse(args: impl IntoIterator<Item = std::ffi::OsString>) -> Args {
        let mut parsed = Args::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let text = arg.to_string_lossy().into_owned();
            if text == "--select" {
                parsed.select = args.next().map(|path| path.to_string_lossy().into_owned());
            } else if let Some(path) = text.strip_prefix("--select=") {
                parsed.select = Some(path.to_owned());
            } else if text == "--width" {
                parsed.width = args.next().map(|width| width.to_string_lossy().into_owned());
            } else if let Some(width) = text.strip_prefix("--width=") {
                parsed.width = Some(width.to_owned());
            } else if parsed.open.is_none() {
                parsed.open = Some(PathBuf::from(arg));
            }
        }
        parsed
    }
}

/// The editor as it starts: the recent files, and the site in `open` (the first command-line
/// argument) if there is one, with the canvas at `width` and the element at `select` selected. A
/// file that can't be read leaves a new site, a path that selects nothing leaves nothing selected
/// and a width that isn't 240 to 2560 is ignored, each with the reason in the status line.
fn start(files: Box<dyn Files>, prefs: &Prefs, open: Option<&Path>, width: Option<&str>, select: Option<&str>) -> App {
    let mut app = App::new(files);
    app.set_recent(prefs.recent.clone());
    app.set_area_sizes(prefs.area_sizes());
    app.set_simple_mode(prefs.simple);
    app.set_language(&prefs.language);
    app.set_agent_settings(prefs.agents.clone());
    // No saved answer yet: ask. The web build never calls this (it has no agents).
    app.consider_agents_question(prefs.agents_asked);
    // The offer comes after that question is answered. The web build never calls this, so it makes no offer.
    app.consider_tour(webcraft_ui::TourProgress { offered: prefs.tour_offered, step: prefs.tour_step });
    if let Some(path) = open {
        app.open_file(path);
    }
    if let Some(width) = width {
        app.set_canvas_width(width);
    }
    if let Some(path) = select {
        app.select_path(path);
    }
    app
}

fn main() -> eframe::Result {
    // `webcraft site.webcraft` opens that file; `--select 1/0` selects an element in it;
    // `--width 375` starts the canvas at that width.
    // `webcraft --version` says which build this is, without opening a window: the release packaging runs it as its smoke test.
    if matches!(std::env::args_os().nth(1).as_deref().and_then(|a| a.to_str()), Some("--version" | "-V")) {
        println!("webcraft {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let Args { open, select, width } = Args::parse(std::env::args_os().skip(1));
    let (prefs, _report) = SettingsStore::<Prefs>::open(Location::Auto);
    // The person's limits against hostile files and hosts (`[limits]`, design §38), kept from here on.
    webcraft_model::limits::install(prefs.get().limits.clone());

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(tr("WebCraft"))
        // The desktop finds the window's icon by the name of its launcher, which in a Flatpak is the Flatpak's id.
        .with_app_id(std::env::var("FLATPAK_ID").unwrap_or_else(|_| "webcraft".to_owned()))
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([720.0, 480.0]);
    // WebCraft has no title bar of its own yet, so the system frame stays on every desktop, even where one asks the
    // app to draw it (GNOME).
    viewport = viewport.with_decorations(true);
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, ..Default::default() };

    eframe::run_native(
        "WebCraft",
        options,
        Box::new(|cc| {
            // The Craft runtime the window hosts: shortcuts, menus, focus and the close path.
            App::install(&cc.egui_ctx, App::window_spec())?;
            // A dialog that answers from another thread wakes the window.
            let ctx = cc.egui_ctx.clone();
            let wake = cc.egui_ctx.clone();
            let agents = Agents::start(prefs.dir().map(Path::to_owned), move || wake.request_repaint());
            let dialogs: Shared = Rc::new(RefCell::new(Dialogs::new(craft_dialogs::Wake::new(move || ctx.request_repaint()))));
            #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
            let mut app = start(Box::new(Desktop::new(dialogs.clone())), prefs.get(), open.as_deref(), width.as_deref(), select.as_deref());

            // macOS: the platform's menu bar, installed once from this closure so that winit's
            // default one doesn't stay up. If the system refuses, the in-window bar stays.
            #[cfg(target_os = "macos")]
            let menu = {
                let layout = craft_menu::mac_layout(&app.menu_bar(webcraft_ui::Platform::Mac), &craft_menu::LayoutOptions::new(tr("WebCraft")));
                let menu = craft_menu::mac::install(&cc.egui_ctx, &layout.bar);
                app.use_native_menu(menu.is_some());
                menu
            };

            let sizes_flushed = Some(prefs.get().area_sizes());
            Ok(Box::new(Editor {
                app,
                dialogs,
                prefs,
                sizes_flushed,
                agents,
                #[cfg(target_os = "macos")]
                menu,
            }))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_dialogs::Dialogs;

    /// A folder under `target/`, which git ignores, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        dir
    }

    fn desktop() -> Box<dyn Files> {
        Box::new(Desktop::new(Rc::new(RefCell::new(Dialogs::new(craft_dialogs::Wake::none())))))
    }

    #[test]
    fn a_path_given_at_start_up_is_opened_and_a_missing_one_leaves_a_new_site() {
        let path = scratch("start").join("kept.webcraft");
        let mut site = webcraft_ui::blank_site();
        site.name = "Kept".into();
        let text = webcraft_edit::Document::new(site).to_json().unwrap();
        assert!(desktop().write(&path, &text).is_ok());

        let app = start(desktop(), &Prefs::default(), Some(&path), None, None);
        assert_eq!(app.document().site().name, "Kept");
        assert_eq!(app.path(), Some(path.as_path()));
        assert!(!app.is_edited());
        assert!(app.status().starts_with("Opened"), "{}", app.status());

        let missing = path.with_file_name("nothing.webcraft");
        let app = start(desktop(), &Prefs::default(), Some(&missing), None, None);
        assert_eq!(app.document().site().name, "Untitled", "a new site");
        assert_eq!(app.path(), None);
        assert!(app.status().starts_with("Couldn't open") && app.status().contains("nothing.webcraft"), "{}", app.status());

        let app = start(desktop(), &Prefs::default(), None, None, None);
        assert_eq!(app.status(), "Ready.");
        assert!(app.dialog_open(), "a first run asks whether an agent may connect");
        assert!(!app.agents_asked());
    }

    #[test]
    fn a_saved_answer_about_agents_is_not_asked_again() {
        let saved = Prefs { agents_asked: true, ..Prefs::default() };
        let app = start(desktop(), &saved, None, None, None);
        assert!(!app.dialog_open(), "the answer is remembered");
        assert!(app.agents_asked());
    }

    #[test]
    fn select_picks_an_element_at_start_up_and_a_bad_path_says_why() {
        use webcraft_edit::{Command, Document};
        use webcraft_model::{Element, Tag};

        let mut doc = Document::new(webcraft_ui::blank_site());
        let add = |doc: &mut Document, parent: Vec<usize>, index: usize, tag: Tag| {
            assert!(doc.apply(Command::Add { parent, index, element: Element::new(tag, "") }).is_ok());
        };
        // The blank site's own main moves to index 1; a page has one main.
        add(&mut doc, vec![], 0, Tag::Header);
        add(&mut doc, vec![1], 0, Tag::Heading(1));
        let path = scratch("select").join("two.webcraft");
        assert!(desktop().write(&path, &doc.to_json().unwrap()).is_ok());

        let app = start(desktop(), &Prefs::default(), Some(&path), None, Some("1/0"));
        assert_eq!(app.document().selection(), Some(&vec![1, 0]));
        assert!(app.status().starts_with("Selected"), "{}", app.status());
        let app = start(desktop(), &Prefs::default(), Some(&path), None, Some("0"));
        assert_eq!(app.document().selection(), Some(&vec![0]));

        for (bad, why) in [
            ("1/5", "there is no element"),
            ("7", "there is no element"),
            ("one", "numbers joined by /"),
            ("", "numbers joined by /"),
            ("1//0", "numbers joined by /"),
        ] {
            let app = start(desktop(), &Prefs::default(), Some(&path), None, Some(bad));
            assert_eq!(app.document().selection(), None, "{bad:?} selects nothing");
            assert!(app.status().starts_with("Couldn't select") && app.status().contains(why), "{bad:?}: {}", app.status());
        }
    }

    #[test]
    fn width_sets_the_canvas_and_a_bad_one_is_ignored_with_the_reason() {
        let app = start(desktop(), &Prefs::default(), None, Some("375"), None);
        assert_eq!(app.status(), "Ready.", "a good width says nothing");
        for bad in ["100", "3000", "wide", ""] {
            let app = start(desktop(), &Prefs::default(), None, Some(bad), None);
            assert!(app.status().starts_with("Couldn't use the width") && app.status().contains("240 to 2560"), "{bad:?}: {}", app.status());
        }
    }

    #[test]
    fn the_command_line_is_a_file_and_an_optional_select() {
        let parse = |args: &[&str]| Args::parse(args.iter().map(std::ffi::OsString::from));
        let args = parse(&["site.webcraft", "--select", "1/0"]);
        assert_eq!((args.open.as_deref(), args.select.as_deref()), (Some(Path::new("site.webcraft")), Some("1/0")));
        let args = parse(&["--select=2", "site.webcraft"]);
        assert_eq!((args.open.as_deref(), args.select.as_deref()), (Some(Path::new("site.webcraft")), Some("2")));
        let args = parse(&["--width", "375", "site.webcraft"]);
        assert_eq!((args.open.as_deref(), args.width.as_deref()), (Some(Path::new("site.webcraft")), Some("375")));
        let args = parse(&["--width=800"]);
        assert_eq!(args.width.as_deref(), Some("800"));
        let args = parse(&[]);
        assert!(args.open.is_none() && args.select.is_none() && args.width.is_none());
        let args = parse(&["--select"]);
        assert!(args.open.is_none() && args.select.is_none(), "a --select with no path asks for nothing");
    }
}
