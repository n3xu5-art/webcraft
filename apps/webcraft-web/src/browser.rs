//! What the page does for the editor, in the browser: the host bridge when a host page runs the editor, otherwise the
//! file picker and downloads. All Rust through `web-sys`; no JavaScript is written here.

use std::rc::Rc;

use craft_web_host::web::Host;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

use crate::files::{Shared, Surface, max_site_bytes};

pub struct Browser {
    /// The host page's bridge; `None` when nobody hosts the editor.
    pub host: Option<Rc<Host>>,
    pub state: Shared,
    pub ctx: egui::Context,
}

impl Surface for Browser {
    fn hosted(&self) -> bool {
        self.host.is_some()
    }

    fn deliver(&self, name: &str, bytes: &[u8], id: &str, save_as: bool) -> Result<(), String> {
        match &self.host {
            Some(host) => host.post_save(name, bytes, Some(id), save_as),
            None => download(name, bytes),
        }
    }

    fn pick(&self) {
        if let Err(why) = pick(self.state.clone(), self.ctx.clone()) {
            self.state.borrow_mut().pick_cancelled(Some(why));
        }
    }

    fn note(&self, message: &str) {
        web_sys::console::warn_1(&message.into());
    }
}

fn text(e: wasm_bindgen::JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

/// Gives the browser the bytes as a file to keep: a link to a Blob, clicked.
fn download(name: &str, bytes: &[u8]) -> Result<(), String> {
    let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/json");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(text)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(text)?;
    let link = document.create_element("a").map_err(text)?.dyn_into::<web_sys::HtmlAnchorElement>().map_err(|_| "no link".to_owned())?;
    link.set_href(&url);
    link.set_download(name);
    link.click();
    web_sys::Url::revoke_object_url(&url).map_err(text)
}

/// Asks the browser's file picker for one `.webcraft` file. What comes of it goes into `state` and wakes the window.
fn pick(state: Shared, ctx: egui::Context) -> Result<(), String> {
    let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let input = document.create_element("input").map_err(text)?.dyn_into::<web_sys::HtmlInputElement>().map_err(|_| "no input".to_owned())?;
    input.set_type("file");
    input.set_accept(".webcraft,application/json");
    let chosen = input.clone();
    let (done_state, done_ctx) = (state.clone(), ctx.clone());
    let on_change = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        let Some(file) = chosen.files().and_then(|files| files.get(0)) else {
            done_state.borrow_mut().pick_cancelled(None);
            return;
        };
        let (state, ctx) = (done_state.clone(), done_ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let name = craft_web_host::file_name(Some(&file.name()), "site.webcraft");
            if file.size() > max_site_bytes() as f64 {
                state.borrow_mut().pick_cancelled(Some("the file is too big to be a site".to_owned()));
            } else {
                match JsFuture::from(file.array_buffer()).await {
                    Ok(buffer) => state.borrow_mut().picked(&name, js_sys::Uint8Array::new(&buffer).to_vec()),
                    Err(e) => state.borrow_mut().pick_cancelled(Some(text(e))),
                }
            }
            ctx.request_repaint();
        });
    });
    input.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref()).map_err(text)?;
    on_change.forget();
    // Closing the picker without a file: browsers that say so send `cancel`.
    let on_cancel = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        state.borrow_mut().pick_cancelled(None);
        ctx.request_repaint();
    });
    input.add_event_listener_with_callback("cancel", on_cancel.as_ref().unchecked_ref()).map_err(text)?;
    on_cancel.forget();
    input.click();
    Ok(())
}
