//! Drawing in the editor (`docs/editor.md` §8): making an element a drawing, drawing a box in it,
//! and moving and resizing boxes, by the pointer and by the keys. Everything it changes is an
//! `edit` command, so it undoes; a drag or a run of keys on one box is one undo step (one
//! `group`). Nothing here is drag-only: the Box dialog and the Properties fields do the same.
//!
//! Where a new box goes is `edit`'s `next_drawn_rect`, the rule `Add` uses; the canvas draws
//! what the preview places. This file holds the pure parts (what a drag or a key does to a
//! rectangle), the Box dialog, and turning an element into a drawing from the boxes the preview
//! gave it.

use egui::accesskit::Role;
use egui::{Context, Id, InputState, Key, Modifiers, Pos2, RichText, TextEdit};
use webcraft_edit::{Command, ElementPath, next_drawn_rect};
use webcraft_model::{Layout, MAX_DRAWN, Rect as Drawn};

use crate::App;
use crate::layers::element_at;
use crate::properties::number_text;
use crate::tips::Tip;
use crate::tr;

/// A drag shorter than this, in CSS px, is a click.
const CLICK: f64 = 8.0;
/// The size of the handle at a selected box's bottom-right corner, in points.
const HANDLE: f32 = 12.0;
/// What a box is when the Box dialog proposes one: its width and height.
const NEW_W: f64 = 160.0;
const NEW_H: f64 = 48.0;
/// The most a box may be moved or resized by one arrow key, and the step of Shift.
const STEP: f64 = 1.0;
const BIG_STEP: f64 = 10.0;

/// What a drag on the page is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    Move,
    Resize,
    Draw,
}

/// A drag that has started on the page.
#[derive(Clone, Debug)]
pub(crate) struct Gesture {
    pub(crate) tool: Tool,
    /// The box being moved or resized, or the drawing a box is drawn in.
    pub(crate) path: ElementPath,
    /// Where the pointer was pressed, in points.
    pub(crate) origin: Pos2,
    /// The box as it was when the drag began (for a move or a resize).
    pub(crate) start: Drawn,
    /// The undo group of this drag.
    pub(crate) group: u64,
    /// For a move or resize, the box's top-left corner on the screen; for a new box, the
    /// drawing's. Points.
    pub(crate) area: Pos2,
    /// The width of the drawing a box is drawn in, in CSS px.
    pub(crate) free_w: f64,
}

impl Gesture {
    /// The box the drag makes with the pointer at `now`, whole pixels, always one `rect_ok` accepts.
    pub(crate) fn rect_at(&self, now: Pos2, scale: f32) -> Drawn {
        let scale = f64::from(scale.max(0.01));
        let dx = f64::from(now.x - self.origin.x) / scale;
        let dy = f64::from(now.y - self.origin.y) / scale;
        match self.tool {
            Tool::Move => fit(Drawn { x: (self.start.x + dx).round(), y: (self.start.y + dy).round(), ..self.start.clone() }),
            Tool::Resize => fit(Drawn { w: (self.start.w + dx).round(), h: (self.start.h + dy).round(), ..self.start.clone() }),
            Tool::Draw => {
                // From where it was pressed, inside the drawing: sideways it stops at the drawing's
                // edges, downwards the drawing grows to hold it.
                let ox = f64::from(self.origin.x - self.area.x) / scale;
                let oy = f64::from(self.origin.y - self.area.y) / scale;
                let across = |v: f64| v.clamp(0.0, self.free_w.max(0.0)).round();
                let down = |v: f64| v.max(0.0).round();
                let (x0, x1) = (across(ox.min(ox + dx)), across(ox.max(ox + dx)));
                let (y0, y1) = (down(oy.min(oy + dy)), down(oy.max(oy + dy)));
                fit(Drawn { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
            }
        }
    }

    /// Whether the pointer at `now` is too near where it was pressed for this to be a drag.
    pub(crate) fn is_click(&self, now: Pos2, scale: f32) -> bool {
        let scale = f64::from(scale.max(0.01));
        let (dx, dy) = (f64::from(now.x - self.origin.x) / scale, f64::from(now.y - self.origin.y) / scale);
        dx.abs().max(dy.abs()) < CLICK
    }
}

/// `rect` with every part inside what the model allows: a size of at least 1 px.
fn fit(rect: Drawn) -> Drawn {
    let near = |v: f64| if v.is_finite() { v.clamp(-MAX_DRAWN, MAX_DRAWN) } else { 0.0 };
    let size = |v: f64| if v.is_finite() { v.clamp(1.0, MAX_DRAWN) } else { 1.0 };
    Drawn { x: near(rect.x), y: near(rect.y), w: size(rect.w), h: size(rect.h) }
}

/// The run of arrow keys that is changing one box: the next key joins its undo group while the
/// document is as that run left it.
#[derive(Clone, Debug)]
pub(crate) struct KeyRun {
    pub(crate) generation: u64,
    pub(crate) path: ElementPath,
    pub(crate) group: u64,
    pub(crate) revision: u64,
}

/// The square on a box's bottom-right corner that resizes it, on the screen.
pub(crate) fn handle_rect(rect: egui::Rect) -> egui::Rect {
    let side = HANDLE.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    egui::Rect::from_min_max(rect.max - egui::vec2(side, side), rect.max)
}

/// What the arrow keys this frame make of `rect`: arrows move it 1 px, with Shift 10 px; with Alt
/// they resize it (right and down grow, left and up shrink). `None` when no key was pressed or
/// nothing changed.
pub(crate) fn keys(input: &mut InputState, rect: &Drawn) -> Option<Drawn> {
    const ARROWS: [(Key, f64, f64); 4] =
        [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)];
    let kinds = [
        (Modifiers::ALT | Modifiers::SHIFT, true, BIG_STEP),
        (Modifiers::ALT, true, STEP),
        (Modifiers::SHIFT, false, BIG_STEP),
        (Modifiers::NONE, false, STEP),
    ];
    let mut next = rect.clone();
    for (modifiers, resize, step) in kinds {
        for (key, dx, dy) in ARROWS {
            while input.consume_key(modifiers, key) {
                next = if resize {
                    Drawn { w: next.w + dx * step, h: next.h + dy * step, ..next }
                } else {
                    Drawn { x: next.x + dx * step, y: next.y + dy * step, ..next }
                };
                next = fit(next);
            }
        }
    }
    (next != *rect).then_some(next)
}

/// Whole pixels, or hundredths of one, written without trailing zeros.
fn px(v: f64) -> String {
    number_text((v * 100.0).round() / 100.0)
}

/// `16, 90, 200 × 48 px`: where a box is and how big.
pub(crate) fn rect_text(rect: &Drawn) -> String {
    format!("{}, {}, {} {} {} {}", px(rect.x), px(rect.y), px(rect.w), tr("×"), px(rect.h), tr("px"))
}

/// The field of the Box dialog a refusal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoxField {
    X,
    Y,
    Width,
    Height,
}

/// The Box dialog: X, Y, Width and Height of a new box in a drawing.
pub(crate) struct BoxDialog {
    drawing: ElementPath,
    x: String,
    y: String,
    w: String,
    h: String,
    /// The X field has not had the keyboard yet.
    fresh: bool,
    error: Option<(BoxField, String)>,
}

impl App {
    /// The drawing the selection is, or is in: the `Free` element that is selected, or the parent
    /// of the selected box.
    pub(crate) fn drawing_of(&self) -> Option<ElementPath> {
        let path = self.doc.selection()?;
        let page = self.doc.open_page()?;
        if element_at(&page.body, path)?.layout == Layout::Free {
            return Some(path.clone());
        }
        let (_, parent) = path.split_last()?;
        (!parent.is_empty() && element_at(&page.body, parent)?.layout == Layout::Free).then(|| parent.to_vec())
    }

    /// Whether the selected element is itself a drawing.
    pub(crate) fn free_selected(&self) -> bool {
        let page = self.doc.open_page();
        let element = self.doc.selection().zip(page).and_then(|(path, page)| element_at(&page.body, path));
        element.is_some_and(|el| el.layout == Layout::Free)
    }

    /// The selected element and its rectangle, when it is a box in a drawing.
    pub(crate) fn selected_drawn(&self) -> Option<(ElementPath, Drawn)> {
        let path = self.doc.selection()?;
        let rect = element_at(&self.doc.open_page()?.body, path)?.drawn.clone()?;
        Some((path.clone(), rect))
    }

    /// The undo group for the next key on the box at `path`: the run's, while the run goes on.
    pub(crate) fn key_group(&mut self, path: &ElementPath) -> u64 {
        match &self.canvas.run {
            Some(run) if run.generation == self.generation && run.path == *path && run.revision == self.doc.revision() => run.group,
            _ => {
                self.props.new_group();
                self.props.group
            }
        }
    }

    /// Moves or resizes a box, and says where it is now.
    pub(crate) fn move_box(&mut self, path: ElementPath, rect: Drawn, group: u64, keyed: bool) {
        let name = self.doc.open_page().and_then(|page| element_at(&page.body, &path)).map(|el| el.name.clone()).unwrap_or_default();
        let name = if name.trim().is_empty() { tr("Box").to_owned() } else { name };
        match self.apply(Command::SetDrawn { path: path.clone(), rect: rect.clone(), group: Some(group) }) {
            Ok(()) => {
                if keyed {
                    self.canvas.run = Some(KeyRun { generation: self.generation, path, group, revision: self.doc.revision() });
                }
                self.status = format!("{name}: {}", rect_text(&rect));
            }
            Err(why) => self.status = format!("{} {why}", tr("Couldn't move the box:")),
        }
    }

    /// Turns the element at `path` into a drawing: each child keeps the box the preview gave it,
    /// measured from the element's top-left corner (a drawing has no padding, so that is its
    /// content box), so the page looks the same and the boxes can be rearranged from there.
    pub(crate) fn make_drawing(&mut self, ctx: &Context, path: &ElementPath) {
        let Some(boxes) = self.placed_boxes(ctx) else {
            self.status = tr("Couldn't make a drawing: the page can't be shown.").to_owned();
            return;
        };
        let Some(count) = self.doc.open_page().and_then(|page| element_at(&page.body, path)).map(|el| el.children.len()) else { return };
        let find = |at: &[usize]| boxes.iter().find(|b| b.path == at);
        let Some(parent) = find(path) else { return };
        let mut rects = Vec::with_capacity(count);
        for index in 0..count {
            let mut child = path.clone();
            child.push(index);
            let Some(b) = find(&child) else {
                self.status = tr("Couldn't make a drawing: a box has no place on the page.").to_owned();
                return;
            };
            // A box with no size (an empty element) is drawn 1 px, as a drawing allows no less.
            let round = |v: f64| (v * 100.0).round() / 100.0;
            rects.push(Drawn { x: round(b.x - parent.x), y: round(b.y - parent.y), w: round(b.w).max(1.0), h: round(b.h).max(1.0) });
        }
        match self.apply(Command::Unlayout { path: path.clone(), rects }) {
            Ok(()) => self.status = tr("Made a drawing. Its boxes stay where they are.").to_owned(),
            Err(why) => self.status = format!("{} {why}", tr("Couldn't make a drawing:")),
        }
    }

    /// Insert → Box…: asks for the place and size of a new box in the drawing.
    pub(crate) fn open_box_dialog(&mut self) {
        let Some(drawing) = self.drawing_of() else {
            self.status = tr("Select a drawing, or a box in one, to draw a box in.").to_owned();
            return;
        };
        let children = self.doc.open_page().and_then(|page| element_at(&page.body, &drawing)).map(|el| el.children.as_slice()).unwrap_or_default();
        let r = next_drawn_rect(children, NEW_W, NEW_H);
        self.box_dialog = Some(BoxDialog { drawing, x: px(r.x), y: px(r.y), w: px(r.w), h: px(r.h), fresh: true, error: None });
    }

    /// The Box dialog, while it is open: X, Y, Width and Height, Add and Cancel. A refusal shows
    /// under its field. Esc or Cancel closes it and gives the keyboard back to the layer tree.
    pub(crate) fn box_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.box_dialog.take() else { return };
        let (mut add, mut cancel) = (false, false);
        egui::Modal::new(Id::unique("webcraft-box-dialog")).show(ctx, |ui| {
            let name = tr("Draw a box");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                cancel = true;
            }
            ui.heading(name);
            ui.add_space(4.0);
            let fresh = std::mem::take(&mut dialog.fresh);
            let fields = [
                (BoxField::X, tr("X"), &mut dialog.x),
                (BoxField::Y, tr("Y"), &mut dialog.y),
                (BoxField::Width, tr("Width"), &mut dialog.w),
                (BoxField::Height, tr("Height"), &mut dialog.h),
            ];
            for (field, label, text) in fields {
                let named = ui.label(label);
                let response = ui
                    .add(TextEdit::singleline(text).desired_width(120.0))
                    .labelled_by(named.id)
                    .tip(tr("A number, in pixels, for the box's place or size in the drawing."));
                if fresh && field == BoxField::X {
                    response.request_focus();
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    add = true;
                }
                if let Some((at, why)) = &dialog.error
                    && *at == field
                {
                    ui.label(RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Add box")).tip(tr("Adds the box to the drawing.")).clicked() {
                    add = true;
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    cancel = true;
                }
            });
        });
        if cancel {
            self.layers.focus = true;
            self.status = tr("Cancelled.").to_owned();
        } else if add && self.add_box(&mut dialog) {
            self.layers.focus = true;
        } else {
            self.box_dialog = Some(dialog);
        }
    }

    /// Draws the box the dialog describes. Returns whether it was drawn; a refusal is left in the
    /// dialog, under the field it is about, and in the status line.
    fn add_box(&mut self, dialog: &mut BoxDialog) -> bool {
        let sources = [
            (BoxField::X, dialog.x.clone()),
            (BoxField::Y, dialog.y.clone()),
            (BoxField::Width, dialog.w.clone()),
            (BoxField::Height, dialog.h.clone()),
        ];
        let mut values = [0.0; 4];
        for (slot, (field, text)) in values.iter_mut().zip(sources) {
            match text.trim().parse::<f64>() {
                Ok(v) if v.is_finite() && v.abs() <= MAX_DRAWN => *slot = v,
                Ok(v) if v.is_finite() => return self.box_refused(dialog, field, tr("That number is too large.")),
                _ => return self.box_refused(dialog, field, tr("A number of pixels, like 16.")),
            }
        }
        let [x, y, w, h] = values;
        if w <= 0.0 {
            return self.box_refused(dialog, BoxField::Width, tr("The width must be more than 0."));
        }
        if h <= 0.0 {
            return self.box_refused(dialog, BoxField::Height, tr("The height must be more than 0."));
        }
        match self.apply(Command::Draw { parent: dialog.drawing.clone(), rect: Drawn { x, y, w, h } }) {
            Ok(()) => {
                self.status = tr("Drew a box.").to_owned();
                true
            }
            Err(why) => {
                self.status = format!("{} {why}", tr("Couldn't draw the box:"));
                dialog.error = Some((BoxField::X, why.to_string()));
                false
            }
        }
    }

    fn box_refused(&mut self, dialog: &mut BoxDialog, field: BoxField, why: &'static str) -> bool {
        self.status = format!("{} {why}", tr("Couldn't draw the box:"));
        dialog.error = Some((field, why.to_owned()));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Drawn {
        Drawn { x, y, w, h }
    }

    fn drag(tool: Tool, start: Drawn) -> Gesture {
        Gesture { tool, path: vec![0], origin: Pos2::new(100.0, 100.0), start, group: 1, area: Pos2::new(50.0, 50.0), free_w: 300.0 }
    }

    #[test]
    fn a_move_follows_the_pointer_in_css_pixels_and_rounds() {
        let g = drag(Tool::Move, rect(10.0, 20.0, 40.0, 30.0));
        assert_eq!(g.rect_at(Pos2::new(110.0, 95.0), 1.0), rect(20.0, 15.0, 40.0, 30.0));
        assert_eq!(g.rect_at(Pos2::new(110.0, 95.0), 0.5), rect(30.0, 10.0, 40.0, 30.0), "at half scale a point is two pixels");
        assert_eq!(g.rect_at(Pos2::new(110.4, 100.0), 1.0).x, 20.0);
    }

    #[test]
    fn a_resize_never_goes_below_one_pixel() {
        let g = drag(Tool::Resize, rect(10.0, 20.0, 40.0, 30.0));
        assert_eq!(g.rect_at(Pos2::new(130.0, 110.0), 1.0), rect(10.0, 20.0, 70.0, 40.0));
        assert_eq!(g.rect_at(Pos2::new(0.0, 0.0), 1.0), rect(10.0, 20.0, 1.0, 1.0));
    }

    #[test]
    fn a_new_box_is_measured_from_the_drawing_and_stops_at_its_sides() {
        let g = drag(Tool::Draw, rect(0.0, 0.0, 0.0, 0.0));
        // Pressed at 50, 50 in the drawing; dragged 40 right and 30 down.
        assert_eq!(g.rect_at(Pos2::new(140.0, 130.0), 1.0), rect(50.0, 50.0, 40.0, 30.0));
        // Dragged up and left, the corners swap.
        assert_eq!(g.rect_at(Pos2::new(70.0, 80.0), 1.0), rect(20.0, 30.0, 30.0, 20.0));
        // Dragged past the right edge (300 wide), it stops there; above the top, at 0.
        assert_eq!(g.rect_at(Pos2::new(900.0, 0.0), 1.0), rect(50.0, 0.0, 250.0, 50.0));
    }

    #[test]
    fn under_eight_pixels_is_a_click() {
        let g = drag(Tool::Draw, rect(0.0, 0.0, 0.0, 0.0));
        assert!(g.is_click(Pos2::new(107.0, 100.0), 1.0));
        assert!(!g.is_click(Pos2::new(108.0, 100.0), 1.0));
        assert!(!g.is_click(Pos2::new(107.0, 100.0), 0.5), "14 px at half scale");
    }

    #[test]
    fn nothing_a_gesture_makes_breaks_the_model_rule() {
        let g = drag(Tool::Move, rect(0.0, 0.0, 10.0, 10.0));
        for x in [f32::MAX, f32::MIN, f32::NAN] {
            let r = g.rect_at(Pos2::new(x, 100.0), 1.0);
            assert!(webcraft_model::rect_ok(&r), "{r:?}");
        }
    }

    #[test]
    fn the_handle_is_the_bottom_right_square_and_never_larger_than_the_box() {
        let big = egui::Rect::from_min_size(Pos2::new(0.0, 0.0), egui::vec2(100.0, 50.0));
        assert_eq!(handle_rect(big), egui::Rect::from_min_max(Pos2::new(88.0, 38.0), Pos2::new(100.0, 50.0)));
        let small = egui::Rect::from_min_size(Pos2::new(0.0, 0.0), egui::vec2(10.0, 4.0));
        assert_eq!(handle_rect(small).size(), egui::vec2(2.0, 2.0));
    }

    #[test]
    fn a_rectangle_reads_as_x_y_and_size() {
        assert_eq!(rect_text(&rect(16.0, 90.0, 200.0, 48.0)), "16, 90, 200 × 48 px");
        assert_eq!(rect_text(&rect(0.5, 1.256, 3.0, 4.0)), "0.5, 1.26, 3 × 4 px");
    }
}
