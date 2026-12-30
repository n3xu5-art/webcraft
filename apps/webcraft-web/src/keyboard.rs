//! The phone's keyboard (`docs/editor.md` §13.4). It covers the lower part of the page, and neither the page nor the canvas hears of that: only
//! the browser's visual viewport does. The page here is given the part that shows, so the editor draws there, and the editor is told how large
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

/// Whether so much of the page is covered that what stands above the canvas goes out of the way, in CSS px. A browser's own bars cover less.
pub fn is_a_keyboard(page: f64, height: f64) -> bool {
    page - height > 100.0
}

#[cfg(target_arch = "wasm32")]
pub use browser::Keyboard;

#[cfg(target_arch = "wasm32")]
mod browser {
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Element, HtmlElement};

    /// `index.html`'s box around the canvas, and the note above it. A page of somebody else's that runs the editor hasn't got the box, and its
    /// layout is its own.
    const STAGE_ID: &str = "webcraft_stage";
    const NOTICE_ID: &str = "webcraft_notice";
    /// The class of the page while a keyboard is open. The note then stands above the page, out of view, with the height it has.
    const COVERED: &str = "webcraft_covered";

    /// The page, when it is `index.html`.
    struct Page {
        root: Element,
        body: HtmlElement,
        notice: Option<HtmlElement>,
    }

    fn page() -> Option<Page> {
        let document = web_sys::window()?.document()?;
        document.get_element_by_id(STAGE_ID)?;
        let notice = document.get_element_by_id(NOTICE_ID).and_then(|e| e.dyn_into::<HtmlElement>().ok());
        Some(Page { root: document.document_element()?, body: document.body()?, notice })
    }

    pub struct Keyboard;

    impl Keyboard {
        /// Watches the part of the page that shows, for as long as the page is open.
        pub fn watch(ctx: egui::Context) -> Self {
            let Some(window) = web_sys::window() else { return Self };
            let Some(shows) = window.visual_viewport() else { return Self };
            let changed = Closure::<dyn FnMut()>::new(move || {
                fit();
                ctx.request_repaint();
            });
            // `scroll` is the browser moving the page up; the window's own `resize` is a phone that is turned.
            let targets: [(&web_sys::EventTarget, &str); 3] = [(&shows, "resize"), (&shows, "scroll"), (&window, "resize")];
            for (target, event) in targets {
                let _ = target.add_event_listener_with_callback(event, changed.as_ref().unchecked_ref());
            }
            changed.forget();
            fit();
            Self
        }

        /// The size the canvas has when no keyboard is open, in CSS px. Asked in each frame and never kept: the canvas gets a new size a frame
        /// after the page has it, and the editor chooses its layout by this one.
        pub fn whole_size(&self) -> Option<egui::Vec2> {
            let page = page()?;
            let note = page.notice.map_or(0, |notice| notice.offset_height());
            Some(egui::vec2(page.root.client_width() as f32, (page.root.client_height() - note) as f32))
        }
    }

    /// Gives the page the part that shows.
    fn fit() {
        let Some(page) = page() else { return };
        let Some(shows) = web_sys::window().and_then(|w| w.visual_viewport()) else { return };
        let whole = f64::from(page.root.client_height());
        let part = super::part(super::View { page: whole, height: shows.height(), top: shows.offset_top(), scale: shows.scale() });
        let (top, height) = match part {
            Some((top, height)) => (format!("{top}px"), format!("{height}px")),
            // Back to what the page's own style says.
            None => (String::new(), String::new()),
        };
        let style = page.body.style();
        let _ = style.set_property("top", &top);
        let _ = style.set_property("height", &height);
        let keyboard = part.is_some_and(|(_, height)| super::is_a_keyboard(whole, height));
        let _ = page.body.class_list().toggle_with_force(COVERED, keyboard);
    }
}

#[cfg(test)]
mod tests {
    use super::{View, is_a_keyboard, part};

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
        assert!(is_a_keyboard(667.0, 367.0) && !is_a_keyboard(667.0, 600.0));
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
