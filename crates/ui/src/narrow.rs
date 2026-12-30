//! The narrow layout (`docs/editor.md` §13): the window at a phone's size. One area shows at a time, the one that has the keyboard, and
//! a bar of tabs at the bottom opens the others.

use std::sync::{Arc, LazyLock};

use craft_theme::AppSizes;
use egui::{Context, Id, Rect, Ui, Vec2, style::ScrollAnimation, vec2};

use crate::tabs::tabs;
use crate::tips::Tip as _;
use crate::{App, Region, tr};

/// The smallest window that has room for the desktop layout, in points. It is also the smallest the desktop app's window goes, so
/// that layout doesn't change there.
pub(crate) const ROOM: Vec2 = vec2(720.0, 480.0);
/// The height of a control for a finger, in points.
pub(crate) const TARGET: f32 = 44.0;
/// The sizes of craft-ui's drop-downs and menus, which are its own: a control, and the rows of a list, are high enough for a finger. Only in the
/// larger of its densities, which nothing but the narrow layout uses.
pub(crate) static MENU_SIZES: LazyLock<Arc<AppSizes>> = LazyLock::new(|| Arc::new(AppSizes::parse_or_default(include_bytes!("sizes.json"))));
/// What a phone's keyboard covers is higher than this, in points. A browser's own bars are lower.
const KEYBOARD: f32 = 100.0;
/// With less than this above the keyboard, only the open area shows, in points.
const LOW: f32 = 240.0;

/// Whether a window of this size gets the narrow layout.
fn is_narrow(window: Vec2) -> bool {
    window.x < ROOM.x || window.y < ROOM.y
}

/// Whether a phone's keyboard leaves so little that the menus and the status line would take most of it.
pub(crate) fn is_low(window: Vec2) -> bool {
    window.y < LOW
}

/// Makes the controls drawn in `ui` high enough for a finger: buttons and fields, and the rows of lists and trees, whose height is their
/// text and a button's padding.
pub(crate) fn for_a_finger(ui: &mut Ui) {
    let text = ui.text_style_height(&egui::TextStyle::Body).min(ui.text_style_height(&egui::TextStyle::Button));
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = TARGET;
    spacing.button_padding = vec2(10.0, ((TARGET - text) / 2.0).ceil());
}

/// Where the field that is typed in was when a scroll area was last drawn (`keep_field_in_view`).
#[derive(Clone, Copy)]
struct Seen {
    /// The height of the part of the area that shows.
    height: f32,
    /// The field, and its caret from the field's corner.
    caret: Option<(Id, Rect)>,
}

/// Keeps the line that is typed in where the person sees it, when the room for it becomes smaller: a phone's keyboard opens over the page.
/// Called at the end of what a scroll area holds, which must not scroll with an animation then (`App::still`). Without this the field is outside the part that shows, egui tells the browser that no text
/// is typed, and the browser closes the keyboard again.
pub(crate) fn keep_field_in_view(ui: &Ui) {
    let ctx = ui.ctx();
    let key = ui.scope_id().with("webcraft-field-in-view");
    let shown = ui.clip_rect();
    let before = ctx.data(|d| d.get_temp::<Seen>(key));
    let field = ctx
        .memory(|m| m.focused())
        .filter(|_| ctx.text_edit_focused())
        .and_then(|id| ctx.read_response(id))
        .filter(|field| field.layer_id == ui.layer_id() && ui.min_rect().contains(field.rect.center()));
    let caret = field.as_ref().and_then(|field| {
        let drawn = ctx.output(|o| o.ime.as_ref().filter(|ime| ime.owner == field.id).map(|ime| ime.cursor_rect));
        // Out of view the field says nothing about its caret: it is where it was.
        drawn.map(|caret| (field.id, caret.translate(-field.rect.min.to_vec2()))).or(before.and_then(|b| b.caret).filter(|(id, _)| *id == field.id))
    });
    ctx.data_mut(|d| d.insert_temp(key, Seen { height: shown.height(), caret }));
    let smaller = before.is_some_and(|b| shown.height() < b.height - 0.5);
    if let Some(field) = field.filter(|_| smaller) {
        let line = caret.map_or(field.rect, |(_, caret)| caret.translate(field.rect.min.to_vec2())).expand2(vec2(0.0, 8.0));
        if !shown.y_range().contains(line.top()) || !shown.y_range().contains(line.bottom()) {
            ui.scroll_to_rect_animation(line, None, ScrollAnimation::none());
            // Drawn again before anything is shown, so that the browser never hears of a field that doesn't show.
            ctx.request_discard("a phone's keyboard covers the field");
        }
    }
}

/// Takes the keyboard from the widget that has it. A field then keeps what was typed in it, when it is drawn next.
fn let_go(ctx: &Context) {
    ctx.memory_mut(|memory| {
        if let Some(id) = memory.focused() {
            memory.surrender_focus(id);
        }
    });
    ctx.request_repaint();
}

impl App {
    /// The size the window has when no phone's keyboard covers a part of it, in points. The web build gives the editor only the part that
    /// shows, and says this in each frame. `None` where no such keyboard can cover the window: on the desktop.
    pub fn set_whole_size(&mut self, size: Option<Vec2>) {
        self.whole_size = size;
    }

    /// Whether the window's size gets the narrow layout. A tablet keeps its layout when its keyboard opens. The whole size decides alone where
    /// it is known: when a phone turns or its keyboard closes, the canvas gets its new size a frame later than the page.
    pub(crate) fn has_a_phones_size(&self, window: Vec2) -> bool {
        is_narrow(self.whole_size.unwrap_or(window))
    }

    /// How much of the window a phone's keyboard covers, in points. A window of another width is a phone that turns.
    fn covered(&self, window: Vec2) -> f32 {
        self.whole_size.filter(|whole| (whole.x - window.x).abs() < 2.0).map_or(0.0, |whole| whole.y - window.y)
    }

    /// Looks whether a phone's keyboard is open, before the areas are drawn.
    pub(crate) fn look_for_the_keyboard(&mut self, ui: &Ui) {
        let covered = self.covered(ui.max_rect().size());
        // A page that moves with an animation would take the field out of view for some frames (`keep_field_in_view`).
        self.still = covered > 1.0;
        let was = std::mem::replace(&mut self.keyboard_open, covered > KEYBOARD);
        // The areas of the desktop layout had less room than their sizes, which come back.
        self.areas_set |= was && !self.keyboard_open;
    }

    /// Chooses the layout for the window's size. A field that is being typed in is another widget in the other layout, so the old layout is
    /// drawn once more for the field to keep its text.
    pub(crate) fn choose_layout(&mut self, ui: &Ui) {
        let narrow = self.has_a_phones_size(ui.max_rect().size());
        if narrow == self.narrow {
            return;
        }
        if !self.dialog_open() {
            if ui.ctx().text_edit_focused() {
                let_go(ui.ctx());
                return;
            }
            self.pending_focus = self.pending_focus.or(self.focus);
        }
        self.narrow = narrow;
    }

    /// The area the narrow layout shows: the one that has the keyboard or is about to get it, else the canvas.
    fn open_area(&self) -> Region {
        self.pending_focus.or(self.focus).filter(|region| self.visible(*region)).unwrap_or(Region::Canvas)
    }

    /// The bar of tabs, one for each area the View menu shows.
    pub(crate) fn area_bar(&mut self, ui: &mut Ui) {
        for_a_finger(ui);
        let open = self.open_area();
        let shown: Vec<_> =
            Region::ALL.into_iter().filter(|r| self.visible(*r)).map(|r| (r, r.name(), tr("Shows this area in the whole window."))).collect();
        // The open tab scrolls into view when another opens, and when the phone is turned.
        let at = (open, ui.available_width() as i32);
        let moved = self.bar_at.replace(at) != Some(at);
        let bar = |ui: &mut Ui| egui::ScrollArea::horizontal().show(ui, |ui| tabs(ui, tr("Areas"), &shown, open, true, moved)).inner;
        let (opened, keyboard) = if self.has_a_low_size(ui) {
            // The tabs come first for the Tab key, and take the width that the two buttons leave.
            let row = |ui: &mut Ui| {
                let width = ui.available_width() - self.steps_width - ui.spacing().item_spacing.x;
                let tabs = ui.allocate_ui(vec2(width.max(TARGET), TARGET), bar).inner;
                self.steps(ui);
                tabs
            };
            ui.horizontal(row).inner
        } else {
            bar(ui)
        };
        self.on_bar = keyboard;
        if let Some(opened) = opened {
            self.focus = Some(opened.tab);
            // The area's heading takes the keyboard, as with F6, unless an arrow key is going along the tabs.
            self.pending_focus = (!opened.by_keys).then_some(opened.tab);
            ui.ctx().request_repaint();
        }
    }

    /// Undo and Redo, at the end of a row: the menu that has them is two taps away.
    fn steps(&mut self, ui: &mut Ui) {
        ui.add_space((ui.available_width() - self.steps_width).max(0.0));
        let width = ui.horizontal(|ui| {
            if ui.add_enabled(self.doc.can_undo(), egui::Button::new(tr("Undo"))).tip(tr("Takes back the last change.")).clicked() {
                self.step_back = Some(true);
            }
            if ui.add_enabled(self.doc.can_redo(), egui::Button::new(tr("Redo"))).tip(tr("Does again what Undo took back.")).clicked() {
                self.step_back = Some(false);
            }
        });
        let width = width.response.rect.width();
        if (width - self.steps_width).abs() > 0.5 {
            self.steps_width = width;
            ui.ctx().request_discard("Undo and Redo have another width");
            ui.ctx().request_repaint();
        }
    }

    /// The heading of an area, with Undo and Redo beside it. On a phone on its side they are in the bar of areas, which has the width, because
    /// the page needs the height.
    pub(crate) fn narrow_heading(&mut self, ui: &mut Ui, heading: egui::Label) -> egui::Response {
        if self.has_a_low_size(ui) {
            return ui.add(heading);
        }
        ui.horizontal(|ui| {
            let heading = ui.add(heading);
            self.steps(ui);
            heading
        })
        .inner
    }

    /// Whether the window is lower than the desktop layout's, without a phone's keyboard.
    fn has_a_low_size(&self, ui: &Ui) -> bool {
        self.whole_size.unwrap_or(ui.ctx().content_rect().size()).y < ROOM.y
    }

    /// The one area that shows.
    pub(crate) fn narrow_area(&mut self, ui: &mut Ui) {
        // A frame after the press: a field that was typed in has put its text in the site, and that is what Undo takes back.
        match self.step_back.take() {
            Some(true) => self.undo(),
            Some(false) => self.redo(),
            None => {}
        }
        let mut open = self.open_area();
        self.focus = Some(open);
        // A dialog that closes gives the keyboard to the layers or the pages. When that area doesn't show, the one that does takes it.
        let layers = open != Region::Layers && std::mem::take(&mut self.layers.focus);
        let pages = open != Region::Pages && std::mem::take(&mut self.page_state.focus);
        if layers || pages {
            self.pending_focus = Some(open);
        }
        // The area that was open draws once more without the keyboard, so that a field in it, or the text open on the canvas, keeps what was typed.
        if let Some(before) = self.drawn.replace(open).filter(|before| *before != open && self.visible(*before)) {
            if !self.on_bar {
                let_go(ui.ctx());
            }
            ui.ctx().request_repaint();
            open = before;
        }
        self.rects = [egui::Rect::NOTHING; 10];
        if self.tour.active {
            egui::Panel::top("webcraft-tour-above").show(ui, |ui| {
                for_a_finger(ui);
                self.tour_panel(ui);
            });
        }
        // Each area has ids of its own, or one would open where another was scrolled to.
        ui.push_id(open.index(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                for_a_finger(ui);
                self.region(ui, open);
            });
        });
    }
}
