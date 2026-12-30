//! Zoom on the canvas (WC-18b4, `docs/editor.md` §13.3): two fingers, or Zoom in, Zoom out and Fit in the toolbar. It is how the page is seen and not
//! what it is: it is not in the file, and the width of the page, with the breakpoint an edit goes to, stays as it was.

use egui::{Pos2, Rect, Ui, Vec2, style::ScrollAnimation, vec2};

use super::{App, HANDLE};
use crate::tips::Tip;
use crate::tr;

/// The smallest and the largest scale, where the page that fits isn't smaller.
const LEAST: f32 = 0.25;
const MOST: f32 = 4.0;
/// The scales the buttons go through.
const STEPS: [f32; 11] = [0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];
/// How near the edge of the canvas a finger that moves something scrolls the page, in points, and by how much at the edge, in points a second.
const EDGE: f32 = 48.0;
const SPEED: f32 = 600.0;

/// Where the page was when it was last drawn.
#[derive(Clone, Copy)]
pub(super) struct View {
    /// The part of the window that shows the page.
    pub(super) shown: Rect,
    /// The page on the screen, and the corner of what scrolls, which has the ruler above the page.
    pub(super) page: Rect,
    pub(super) corner: Pos2,
    pub(super) scale: f32,
}

impl View {
    /// The point of the page, in CSS px, that is at `pos` on the screen.
    fn point_at(&self, pos: Pos2) -> Vec2 {
        (pos - self.page.min) / self.scale.max(0.01)
    }

    /// How far to scroll so that `point` of the page is at `pos` when the page is drawn at `scale`.
    fn offset_for(&self, scale: f32, point: Vec2, pos: Pos2) -> Vec2 {
        // The ruler above the page has no scale.
        let page_at = self.page.min - self.corner;
        let all = page_at + self.page.size() * scale / self.scale.max(0.01) + vec2(HANDLE, 0.0);
        let most = (all - self.shown.size()).max(Vec2::ZERO);
        (page_at + point * scale - (pos - self.shown.min)).clamp(Vec2::ZERO, most)
    }
}

/// Two fingers that are, or just were, on the page.
#[derive(Clone, Copy)]
pub(super) struct Pinch {
    /// How many fingers there are: 0 when all but one have lifted.
    fingers: usize,
    /// The point of the page that is between them, in CSS px.
    point: Vec2,
}

impl App {
    /// The scale the page is drawn at: the person's, or the one at which it fits.
    pub(super) fn scale(&self, ui: &Ui, room: f32) -> f32 {
        self.canvas.zoom.unwrap_or_else(|| self.fit(ui, room))
    }

    /// Two fingers on the page: apart and together they zoom it, and side by side they move it. What is between them stays between them.
    pub(super) fn zoom_by_fingers(&mut self, ui: &Ui, fit: f32, busy: bool) {
        if ui.input(|i| i.pointer.any_pressed()) {
            self.canvas.pinch = None;
        }
        let Some(view) = self.canvas.view else { return };
        let Some(touch) = ui.input(|i| i.multi_touch()) else {
            if let Some(pinch) = &mut self.canvas.pinch {
                pinch.fingers = 0;
            }
            return;
        };
        // A finger that edits something goes on with it, whatever a second one does.
        let edits = self.canvas.moving.is_some() || self.canvas.gesture.is_some() || self.canvas.sizing.is_some() || self.canvas.drag.is_some();
        if busy || edits || !(self.canvas.pinch.is_some() || view.shown.contains(touch.center_pos)) {
            return;
        }
        // The first finger may have begun to scroll the page.
        ui.ctx().stop_dragging();
        let point = match self.canvas.pinch {
            Some(pinch) if pinch.fingers == touch.num_touches => pinch.point,
            _ => view.point_at(touch.center_pos - touch.translation_delta),
        };
        self.canvas.pinch = Some(Pinch { fingers: touch.num_touches, point });
        let scale = (view.scale * touch.zoom_delta).clamp(LEAST.min(fit), MOST);
        if scale != view.scale || touch.translation_delta != Vec2::ZERO {
            self.canvas.zoom = Some(scale);
        }
        self.canvas.scroll_to = Some(view.offset_for(scale, point, touch.center_pos));
    }

    /// Goes to `scale` (`None`: as large as fits), with the middle of what shows in its place.
    fn zoom_to(&mut self, ui: &Ui, scale: Option<f32>, fit: f32) {
        if let Some(view) = self.canvas.view {
            let middle = view.shown.center();
            self.canvas.scroll_to = Some(view.offset_for(scale.unwrap_or(fit), view.point_at(middle), middle));
        }
        self.canvas.zoom = scale;
        self.status = format!("{} {} {}", tr("The page is shown at"), (scale.unwrap_or(fit) * 100.0).round(), tr("%"));
        ui.ctx().request_repaint();
    }

    /// Zoom out, Zoom in and Fit: what two fingers do, for a person who can't. Always in the narrow layout; in the desktop's only while the page is
    /// zoomed, to go back.
    pub(super) fn zoom_buttons(&mut self, ui: &mut Ui, fit: f32) {
        if !self.narrow && self.canvas.zoom.is_none() {
            return;
        }
        let now = self.canvas.zoom.unwrap_or(fit);
        let smaller = STEPS.into_iter().rev().find(|step| *step < now * 0.99);
        let larger = STEPS.into_iter().find(|step| *step > now * 1.01);
        if ui
            .add_enabled(smaller.is_some(), egui::Button::new(tr("Zoom out")))
            .tip(tr("Shows the page smaller. The page itself does not change."))
            .clicked()
        {
            self.zoom_to(ui, smaller, fit);
        }
        if ui
            .add_enabled(larger.is_some(), egui::Button::new(tr("Zoom in")))
            .tip(tr("Shows the page larger. The page itself does not change."))
            .clicked()
        {
            self.zoom_to(ui, larger, fit);
        }
        let zoomed = self.canvas.zoom.is_some();
        if ui.add_enabled(zoomed, egui::Button::new(tr("Fit"))).tip(tr("Shows the page as wide as the canvas has room for.")).clicked() {
            self.zoom_to(ui, None, fit);
        }
    }

    /// Scrolls the page while a finger holds what it moves near the edge of the canvas: it has no wheel, and no second finger for it.
    pub(super) fn scroll_at_the_edge(&self, ui: &Ui) {
        if !self.canvas.finger || (self.canvas.moving.is_none() && self.canvas.gesture.is_none()) {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else { return };
        let shown = ui.clip_rect();
        // From 0 at `EDGE` from the edge to 1 at the edge and beyond it.
        let near = |to_edge: f32| ((EDGE - to_edge) / EDGE).clamp(0.0, 1.0);
        let by = vec2(near(pos.x - shown.left()) - near(shown.right() - pos.x), near(pos.y - shown.top()) - near(shown.bottom() - pos.y));
        if by != Vec2::ZERO {
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            ui.scroll_with_delta_animation(by * SPEED * dt, ScrollAnimation::none());
            ui.ctx().request_repaint();
        }
    }
}
