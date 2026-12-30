//! The browser shell: the eframe web runner around `webcraft_ui::App`, and the host bridge's messages.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use craft_web_host::web::{FileData, Host, Message};
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;
use webcraft_ui::{App, Prefs};

use crate::browser::Browser;
use crate::files::{Shared, WebFiles, max_site_bytes};
use crate::keyboard::Keyboard;
use crate::leaving::Typing;
use crate::prefs::{Blocked, Local, Storage, WebStore};
use crate::touches::Touches;

const CANVAS_ID: &str = "webcraft_canvas";
const LOADING_ID: &str = "webcraft_loading";
/// The note above the editor, and its button.
pub const NOTICE_ID: &str = "webcraft_notice";
const NOTICE_CLOSE_ID: &str = "webcraft_notice_close";
/// The app's id in the host messages (`webcraft:ready`).
const APP: &str = "webcraft";

/// Seconds since 1970 from the browser's clock, for the age of a rating.
fn now_seconds() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

pub fn start() {
    webcraft_ui::set_clock(now_seconds);
    wasm_bindgen_futures::spawn_local(async {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            web_sys::console::error_1(&"WebCraft: no document".into());
            return;
        };
        let Some(canvas) = document.get_element_by_id(CANVAS_ID).and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else {
            web_sys::console::error_1(&format!("WebCraft: missing <canvas id=\"{CANVAS_ID}\">").into());
            return;
        };
        let host = Host::connect(APP, &canvas).map(Rc::new);
        let mut options = eframe::WebOptions::default();
        // The adapter's own limits, as the other Craft web builds ask for them.
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
            let default_descriptor = std::sync::Arc::clone(&setup.device_descriptor);
            setup.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut descriptor = default_descriptor(adapter);
                descriptor.required_limits = descriptor.required_limits.or_worse_values_from(&adapter.limits());
                descriptor
            });
        }
        // `?webgl` forces the WebGL2 backend (a driver that misbehaves, a headless browser).
        let query = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
        if query.split(['?', '&']).any(|part| part == "webgl")
            && let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut options.wgpu_options.wgpu_setup
        {
            create.instance_descriptor.backends = eframe::wgpu::Backends::GL;
        }
        let shell_host = host.clone();
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                options,
                Box::new(move |cc| {
                    // The Craft runtime the editor hosts: shortcuts, menus and focus.
                    App::install(&cc.egui_ctx, App::window_spec())?;
                    let state = Shared::default();
                    let surface = Rc::new(Browser { host: shell_host.clone(), state: state.clone(), ctx: cc.egui_ctx.clone() });
                    let mut app = App::new(Box::new(WebFiles::new(state.clone(), surface)));
                    // What the person kept from earlier visits: the area sizes and simple mode. Recent files are left out:
                    // a browser can't reopen a file by its name, so the menu would list entries that can't be opened.
                    let prefs: WebStore<Prefs, Box<dyn Storage>> = WebStore::open(match Local::new() {
                        Some(local) => Box::new(local),
                        None => Box::new(Blocked),
                    });
                    webcraft_model::limits::install(prefs.get().limits.clone());
                    app.set_area_sizes(prefs.get().area_sizes());
                    app.set_simple_mode(prefs.get().simple);
                    // "auto" is the browser's language.
                    app.set_language(&prefs.get().language);
                    // The first-run agents question is desktop only (WC-21). This build has no control server, so it never asks.
                    if let Some(host) = &shell_host {
                        listen(host, state.clone(), cc.egui_ctx.clone());
                        // The editor is listening: the host may send a site now. It reads bytes, not a `File`.
                        let _ = host.post_ready(env!("CARGO_PKG_VERSION"), false);
                    }
                    let keyboard = Keyboard::watch(cc.egui_ctx.clone());
                    let unsaved = Rc::new(Cell::new(false));
                    // A page that hosts the editor asks for itself (`webcraft:dirty`).
                    if shell_host.is_none() {
                        ask_before_leaving(unsaved.clone());
                    }
                    Ok(Box::new(Shell {
                        app,
                        state,
                        host: shell_host,
                        prefs,
                        keyboard,
                        touches: Touches::default(),
                        unsaved,
                        typing: Typing::default(),
                    }))
                }),
            )
            .await;
        if let (Err(e), Some(host)) = (&result, &host) {
            let _ = host.post_failed(&format!("{e:?}"), None);
        }
        if result.is_ok() {
            let_the_notice_close(&document);
        }
        if let Some(el) = document.get_element_by_id(LOADING_ID) {
            match result {
                Ok(()) => el.remove(),
                Err(e) => el.set_text_content(Some(&format!("WebCraft failed to start: {e:?}. A browser with WebGPU or WebGL2 is required."))),
            }
        }
    });
}

/// Shows the button that closes the note above the editor, which takes a part of a phone's window. It closes for this visit: the next one
/// has the note again, because the next person may use a screen reader.
fn let_the_notice_close(document: &web_sys::Document) {
    let element = |id: &str| document.get_element_by_id(id).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
    let (Some(notice), Some(button)) = (element(NOTICE_ID), element(NOTICE_CLOSE_ID)) else { return };
    button.set_hidden(false);
    let canvas = element(CANVAS_ID);
    let close = Closure::<dyn FnMut()>::new(move || {
        notice.set_hidden(true);
        // The keyboard was on the button, which is gone.
        if let Some(canvas) = &canvas {
            let _ = canvas.focus();
        }
    });
    let _ = button.add_event_listener_with_callback("click", close.as_ref().unchecked_ref());
    close.forget();
}

/// Has the browser ask before the page goes away with changes that aren't saved. A phone may not ask, so the note above the editor says to save.
fn ask_before_leaving(unsaved: Rc<Cell<bool>>) {
    let Some(window) = web_sys::window() else { return };
    let ask = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if unsaved.get() {
            event.prevent_default();
        }
    });
    let _ = window.add_event_listener_with_callback("beforeunload", ask.as_ref().unchecked_ref());
    ask.forget();
}

/// Hears the host: a site to open, and the confirmation of a save. A host's file is untrusted: an oversized one is
/// refused by its own length, before it is copied.
fn listen(host: &Rc<Host>, state: Shared, ctx: egui::Context) {
    let reply = host.clone();
    host.listen(move |message| {
        match message {
            Message::Open { name, data } => match data {
                // A page that sent no usable name still opens the site, under the name a new site file has.
                FileData::Bytes(array) if f64::from(array.length()) <= max_site_bytes() as f64 => {
                    state.borrow_mut().host_open(name.as_deref().unwrap_or("site.webcraft"), array.to_vec())
                }
                FileData::Bytes(_) => {
                    let _ = reply.post_failed("the file is too big to be a site", None);
                }
                FileData::Blob(_) => {
                    let _ = reply.post_failed("WebCraft takes the site's bytes, not a File", None);
                }
            },
            Message::Saved { id } => state.borrow_mut().saved(&id),
            _ => {}
        }
        ctx.request_repaint();
    });
}

struct Shell {
    app: App,
    state: Shared,
    host: Option<Rc<Host>>,
    prefs: WebStore<Prefs, Box<dyn Storage>>,
    keyboard: Keyboard,
    touches: Touches,
    /// For the browser's question before the page goes away.
    unsaved: Rc<Cell<bool>>,
    typing: Typing,
}

impl Shell {
    /// Remembers the sizes of the areas and the person's own choice of simple mode (a handed-over site turning it on is not
    /// a choice), and saves once the changes have settled.
    fn keep_prefs(&mut self, ctx: &egui::Context) {
        let now = js_sys::Date::now();
        let sizes = self.app.area_sizes();
        let chosen = self.app.simple_choice();
        let language = self.app.take_language_change();
        self.prefs.update(now, |p| {
            if let Some(language) = language {
                p.language = language;
            }
            if p.area_sizes() != sizes {
                p.set_area_sizes(sizes);
            }
            if let Some(chosen) = chosen {
                p.simple = chosen;
            }
        });
        if let Some(wait) = self.prefs.tick(now) {
            ctx.request_repaint_after(std::time::Duration::from_millis(wait.max(1.0) as u64));
        }
    }
}

impl<T: Storage + ?Sized> Storage for Box<T> {
    fn get(&self, key: &str) -> Result<Option<String>, ()> {
        (**self).get(key)
    }
    fn set(&self, key: &str, text: &str) -> Result<(), ()> {
        (**self).set(key, text)
    }
}

impl eframe::App for Shell {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.touches.one_pointer(&mut raw_input.events);
        self.app.before_input(ctx, raw_input);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.before_ui(ui.ctx(), frame);
        // The host's site opens as File, Open would (nothing is asked: the host decided).
        let open = self.state.borrow_mut().take_open();
        if let Some(name) = open {
            self.app.open_file(Path::new(&name));
        }
        self.app.set_whole_size(self.keyboard.whole_size().map(|size| size / ui.ctx().zoom_factor()));
        self.app.ui(ui);
        let ctx = ui.ctx().clone();
        // Gap 5: a frame that handled typing is followed by one more, so the result shows without waiting for another event.
        if ui.input(|i| crate::repaint::typed(&i.events)) {
            ctx.request_repaint();
        }
        self.keep_prefs(&ctx);
        // The host hears of unsaved changes until it has stored the last save (`saved`); the crate sends a state only
        // when it changed.
        let field = ctx.memory(|m| m.focused()).filter(|_| ctx.text_edit_focused());
        let typing = ui.input(|i| self.typing.look(field, &i.events));
        self.unsaved.set(self.app.is_edited() || typing);
        if let Some(host) = &self.host {
            host.post_dirty(self.app.is_edited() || self.state.borrow().awaiting_host());
        }
    }
}
