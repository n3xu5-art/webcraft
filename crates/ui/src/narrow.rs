//! The narrow layout (`docs/editor.md` §13): the window at a phone's size. One area shows at a time, the one that has the keyboard, and
//! a bar of tabs at the bottom opens the others.

use egui::{Context, Ui, Vec2, vec2};

use crate::tabs::tabs;
use crate::{App, Region, tr};

/// The smallest window that has room for the desktop layout, in points. It is also the smallest the desktop app's window goes, so
/// that layout doesn't change there.
const ROOM: Vec2 = vec2(720.0, 480.0);
/// The height of a control for a finger, in points.
const TARGET: f32 = 44.0;

/// Whether a window of this size gets the narrow layout.
pub(crate) fn is_narrow(window: Vec2) -> bool {
    window.x < ROOM.x || window.y < ROOM.y
}

/// Makes the controls drawn in `ui` high enough for a finger: buttons and fields, and the rows of lists and trees, whose height is their
/// text and a button's padding.
fn for_a_finger(ui: &mut Ui) {
    let text = ui.text_style_height(&egui::TextStyle::Body).min(ui.text_style_height(&egui::TextStyle::Button));
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = TARGET;
    spacing.button_padding = vec2(10.0, ((TARGET - text) / 2.0).ceil());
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
    /// Chooses the layout for the window's size. A field that is being typed in is another widget in the other layout, so the old layout is
    /// drawn once more for the field to keep its text.
    pub(crate) fn choose_layout(&mut self, ui: &Ui) {
        let narrow = is_narrow(ui.max_rect().size());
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
        let (opened, keyboard) = egui::ScrollArea::horizontal().show(ui, |ui| tabs(ui, tr("Areas"), &shown, open, true, moved)).inner;
        self.on_bar = keyboard;
        if let Some(opened) = opened {
            self.focus = Some(opened.tab);
            // The area's heading takes the keyboard, as with F6, unless an arrow key is going along the tabs.
            self.pending_focus = (!opened.by_keys).then_some(opened.tab);
            ui.ctx().request_repaint();
        }
    }

    /// The one area that shows.
    pub(crate) fn narrow_area(&mut self, ui: &mut Ui) {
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
