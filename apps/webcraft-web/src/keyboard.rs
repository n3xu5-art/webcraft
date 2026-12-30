//! The phone's keyboard (`docs/editor.md` §13.4). It covers the lower part of the page, and neither the page nor the canvas hears of that: only
//! the browser's visual viewport does. The page here is given the part that shows, so the editor draws there, and the editor is told how high
//! the canvas is without the keyboard, so that a tablet keeps its layout.

/// What the browser shows of the page, in CSS px.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// The height of the page, which the keyboard doesn't change.
    pub page: f64,
    /// The height of the part that shows, and where it starts: the browser may move the page up to show the field.
    pub height: f64,
    pub top: f64,
    /// How far the person has zoomed the page with two fingers. The part that shows is smaller by as much.
    pub scale: f64,
}

/// The part of the page to draw in, from its top and in height; `None` when nothing covers the page.
pub fn part(view: View) -> Option<(f64, f64)> {
    let height = view.height * view.scale;
    let zoomed = view.scale > 1.01;
    // A keyboard that covers all of it is one the browser hasn't measured yet.
    (height > 1.0 && view.page - height > 1.0).then_some((if zoomed { 0.0 } else { view.top.max(0.0) }, height))
}

#[cfg(target_arch = "wasm32")]
pub use browser::Keyboard;

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::Cell;
    use std::rc::Rc;

    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;

    /// `index.html`'s box around the canvas. A page of somebody else's that runs the editor hasn't got it, and its layout is its own.
    const STAGE_ID: &str = "webcraft_stage";

    /// The height the canvas has without the keyboard, in CSS px, while something covers the page.
    #[derive(Clone, Default)]
    pub struct Keyboard(Rc<Cell<Option<f64>>>);

    impl Keyboard {
        /// Watches the part of the page that shows, for as long as the page is open.
        pub fn watch(ctx: egui::Context) -> Self {
            let keyboard = Self::default();
            let Some(window) = web_sys::window() else { return keyboard };
            let Some(shows) = window.visual_viewport() else { return keyboard };
            let kept = keyboard.clone();
            let changed = Closure::<dyn FnMut()>::new(move || {
                kept.fit();
                ctx.request_repaint();
            });
            // `scroll` is the browser moving the page up; the window's own `resize` is a phone that is turned.
            let targets: [(&web_sys::EventTarget, &str); 3] = [(&shows, "resize"), (&shows, "scroll"), (&window, "resize")];
            for (target, event) in targets {
                let _ = target.add_event_listener_with_callback(event, changed.as_ref().unchecked_ref());
            }
            changed.forget();
            keyboard.fit();
            keyboard
        }

        pub fn whole_height(&self) -> Option<f32> {
            self.0.get().map(|height| height as f32)
        }

        /// Gives the page the part that shows.
        fn fit(&self) {
            let Some(window) = web_sys::window() else { return };
            let Some(document) = window.document() else { return };
            let (Some(shows), Some(page), Some(body)) = (window.visual_viewport(), document.document_element(), document.body()) else { return };
            let Some(stage) = document.get_element_by_id(STAGE_ID).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
            let page = f64::from(page.client_height());
            let part = super::part(super::View { page, height: shows.height(), top: shows.offset_top(), scale: shows.scale() });
            let style = body.style();
            let (top, height) = match part {
                Some((top, height)) => (format!("{top}px"), format!("{height}px")),
                // Back to what the page's own style says.
                None => (String::new(), String::new()),
            };
            let _ = style.set_property("top", &top);
            let _ = style.set_property("height", &height);
            // What stands above the canvas in the page has its room with the keyboard and without.
            self.0.set(part.map(|_| page - f64::from(stage.offset_top())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{View, part};

    const PHONE: View = View { page: 667.0, height: 667.0, top: 0.0, scale: 1.0 };

    #[test]
    fn a_page_that_shows_whole_is_left_alone() {
        assert_eq!(part(PHONE), None);
        // Fractions of a pixel, and a browser whose bar has gone away.
        assert_eq!(part(View { height: 666.4, ..PHONE }), None);
        assert_eq!(part(View { height: 720.0, ..PHONE }), None);
    }

    #[test]
    fn the_keyboard_leaves_the_part_above_it() {
        assert_eq!(part(View { height: 367.0, ..PHONE }), Some((0.0, 367.0)));
        // Safari has moved the page up.
        assert_eq!(part(View { height: 367.0, top: 120.0, ..PHONE }), Some((120.0, 367.0)));
    }

    #[test]
    fn zooming_the_page_is_not_a_keyboard() {
        assert_eq!(part(View { height: 333.5, top: 90.0, scale: 2.0, ..PHONE }), None);
        assert_eq!(part(View { height: 183.5, top: 90.0, scale: 2.0, ..PHONE }), Some((0.0, 367.0)));
        assert_eq!(part(View { height: 0.0, ..PHONE }), None);
    }
}
