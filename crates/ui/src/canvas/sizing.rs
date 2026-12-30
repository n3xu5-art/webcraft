//! Size and spacing handles on the canvas (WC-23c, `docs/design.md` §16.1): a width handle on the right edge of the
//! selected element and a padding handle inside each of its edges. Dragging one, or going to it with **H** and using the
//! arrow keys, writes what the Properties form writes (`properties::size_command`), at the width being viewed, as one
//! command: one undo step. While it is dragged the page is laid out again from a copy of the site with the change, so the
//! boxes around follow; the document itself is untouched until the drag ends or Enter is pressed.
//!
//! Nothing here writes a position, an offset or a style: only the width, or one side of the padding the layout has.
//! The model has no margin, so there is no margin handle. The site's tokens are colours, so there is nothing but whole px to snap to.

use egui::accesskit::{self, Action, Role};
use egui::{Color32, CursorIcon, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};
use webcraft_edit::{Command, Document, ElementPath};
use webcraft_model::{Breakpoint, Element, Length, Mode, Tag};

use super::{Act, App, Laid, Page, accent, bounds, lay_out, scope_at, tag_chip};
use crate::layers::element_at;
use crate::narrow::TARGET;
use crate::properties::{MAX_PX, SizeChange, number_text, size_command, size_values};
use crate::tips::Tip;
use crate::tr;

/// How thick a grip is, and how far from an element a pointer still counts as over it, in points.
const GRIP: f32 = 8.0;
const REACH: f32 = 12.0;
/// A grip's length along its edge, in points: a share of the edge, at least and at most this long.
const LONGEST: f32 = 32.0;
const SHORTEST: f32 = 14.0;
/// A step of the arrow keys, and with Shift, in CSS px.
const STEP: f64 = 1.0;
const BIG_STEP: f64 = 8.0;

/// One handle: the width, or a side of the padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handle {
    Width,
    /// 0 top, 1 right, 2 bottom, 3 left (the model's order).
    Padding(usize),
}

impl Handle {
    /// The order **H** goes through them: the width, then the padding clockwise from the top.
    const ALL: [Handle; 5] = [Handle::Width, Handle::Padding(0), Handle::Padding(1), Handle::Padding(2), Handle::Padding(3)];

    /// What the handle is called to assistive technology.
    fn name(self) -> &'static str {
        match self {
            Handle::Width => tr("Width handle"),
            Handle::Padding(0) => tr("Padding top handle"),
            Handle::Padding(1) => tr("Padding right handle"),
            Handle::Padding(2) => tr("Padding bottom handle"),
            Handle::Padding(_) => tr("Padding left handle"),
        }
    }

    /// What dragging it does.
    fn tip(self) -> &'static str {
        match self {
            Handle::Width => tr("Drag to change the width of the selected part. Press H, then the arrow keys, to do it without a pointer."),
            _ => tr("Drag to change the space inside the selected part. Press H, then the arrow keys, to do it without a pointer."),
        }
    }

    /// The field it sets, as the label by the pointer says it.
    fn field(self) -> &'static str {
        match self {
            Handle::Width => tr("width"),
            Handle::Padding(0) => tr("padding-top"),
            Handle::Padding(1) => tr("padding-right"),
            Handle::Padding(2) => tr("padding-bottom"),
            Handle::Padding(_) => tr("padding-left"),
        }
    }

    /// Whether it moves sideways, and whether moving right or down makes the value larger (+1) or smaller (-1).
    fn axis(self) -> (bool, f64) {
        match self {
            Handle::Width | Handle::Padding(3) => (true, 1.0),
            Handle::Padding(1) => (true, -1.0),
            Handle::Padding(0) => (false, 1.0),
            Handle::Padding(_) => (false, -1.0),
        }
    }

    fn index(self) -> usize {
        match self {
            Handle::Width => 0,
            Handle::Padding(side) => side.saturating_add(1),
        }
    }
}

/// A handle that is being used: by the pointer (a drag) or by the keys (**H** went to it).
pub(crate) struct Sizing {
    path: ElementPath,
    handle: Handle,
    /// The value it had, in CSS px.
    start: f64,
    /// The value wanted, before it is rounded; `None` until it changes.
    wanted: Option<f64>,
    pointer: bool,
    /// Where the pointer was pressed, for a drag.
    origin: Pos2,
    /// The drag went far enough to be one. A finger never lifts where it was put down, and round a handle it may only tap what is there.
    far: bool,
    /// The value the preview was last laid out for.
    laid_for: Option<i64>,
}

impl Sizing {
    /// Whether it changes the element yet, or a finger only rests on the handle.
    pub(super) fn edits(&self) -> bool {
        self.far
    }

    /// The whole number of px the handle now stands for.
    fn value(&self) -> f64 {
        self.wanted.map_or(self.start, f64::round).clamp(0.0, MAX_PX)
    }

    /// Whether the value is not the one it began with.
    fn changed(&self) -> bool {
        self.wanted.is_some() && self.value() != self.start
    }
}

/// The selected element and what is needed to turn a value into a command for it.
struct Target {
    path: ElementPath,
    element: Element,
    /// Smallest first.
    breakpoints: Vec<Breakpoint>,
    scope: Option<usize>,
}

impl Target {
    /// The handles the element has: the width, and the padding where the layout at this width has some.
    fn offered(&self) -> Vec<Handle> {
        let (_, padding) = size_values(&self.element, &self.breakpoints, self.scope);
        Handle::ALL.into_iter().filter(|h| matches!(h, Handle::Width) || padding.is_some()).collect()
    }

    /// The value a handle has now, in CSS px; the width of a size with no number is the width laid out.
    fn start(&self, handle: Handle, laid_width: f64) -> f64 {
        let (length, padding) = size_values(&self.element, &self.breakpoints, self.scope);
        match handle {
            Handle::Width => match length {
                Length::Px(n) | Length::Max(n) => n,
                Length::Auto | Length::Fill => laid_width.round(),
            },
            Handle::Padding(side) => padding.and_then(|p| p.get(side).copied()).unwrap_or(0.0),
        }
    }

    /// The width as the handle writes it: a fixed size stays fixed, and anything else becomes "fill up to".
    fn length(&self, value: f64) -> Length {
        match size_values(&self.element, &self.breakpoints, self.scope).0 {
            Length::Px(_) => Length::Px(value),
            Length::Max(_) | Length::Auto | Length::Fill => Length::Max(value),
        }
    }

    /// The command Properties would send for `handle` at `value`.
    fn command(&self, handle: Handle, value: f64) -> Option<Command> {
        let change = match handle {
            Handle::Width => SizeChange::Width(self.length(value)),
            Handle::Padding(side) => SizeChange::Padding(side, value),
        };
        size_command(&self.element, self.path.clone(), &self.breakpoints, self.scope, change)
    }

    /// "width: max 640 px", "padding-left: 24 px".
    fn say(&self, handle: Handle, value: f64) -> String {
        let number = number_text(value);
        let value = match (handle, self.length(value)) {
            (Handle::Width, Length::Max(_)) => format!("{} {} {}", tr("max"), number, tr("px")),
            _ => format!("{} {}", number, tr("px")),
        };
        format!("{}: {}", handle.field(), value)
    }
}

impl App {
    /// The selected element, when it has handles: a flow element that holds a layout and size, not code, not a locked part, and
    /// with nothing else going on on the page.
    fn size_target(&self) -> Option<Target> {
        if self.canvas.editing.is_some() || self.canvas.moving.is_some() || self.canvas.gesture.is_some() {
            return None;
        }
        let path = self.flow_selected()?;
        let element = element_at(&self.doc.open_page()?.body, &path)?.clone();
        if matches!(element.tag, Tag::Island { .. }) || element.role == webcraft_model::Role::Locked {
            return None;
        }
        let mut breakpoints = self.doc.site().breakpoints.clone();
        breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
        let scope = scope_at(&breakpoints, self.canvas.width);
        Some(Target { path, element, breakpoints, scope })
    }

    /// What finishing with `handle` at `value` does: the command, and what the status line says.
    fn size_act(&self, target: &Target, handle: Handle, value: f64) -> Option<Act> {
        let command = target.command(handle, value)?;
        Some(Act::Size { command: Box::new(command), said: target.say(handle, value) })
    }

    /// Whether a handle has the keyboard.
    pub(super) fn sizing_by_keys(&self) -> bool {
        self.canvas.sizing.as_ref().is_some_and(|s| !s.pointer)
    }

    /// Drops the handles in use when what they were for is gone, and lays the page out again with the value being dragged.
    pub(super) fn refresh_sizing(&mut self, ctx: &egui::Context) {
        let Some(sizing) = self.canvas.sizing.as_ref() else {
            self.canvas.size_laid = None;
            return;
        };
        let target = self.size_target().filter(|t| t.path == sizing.path && t.offered().contains(&sizing.handle));
        let Some(target) = target else {
            self.canvas.sizing = None;
            self.canvas.size_laid = None;
            return;
        };
        if !sizing.changed() {
            self.canvas.size_laid = None;
            return;
        }
        let value = sizing.value();
        let mode = self.canvas_mode();
        let key = (self.generation, self.doc.revision(), self.doc.page(), self.canvas.width as i64, mode == Mode::Dark);
        let wanted = value as i64;
        if self.canvas.size_laid.as_ref().is_some_and(|l| l.key == key) && sizing.laid_for == Some(wanted) {
            return;
        }
        let (handle, page) = (sizing.handle, self.doc.page());
        // The page as the change would leave it, made by the document's own command; a change it refuses shows nothing new.
        let shown = target.command(handle, value).and_then(|command| {
            let mut copy = Document::new(self.doc.site().clone());
            copy.set_page(page).ok()?;
            copy.apply(command).ok()?;
            Some(lay_out(ctx, copy.site(), page, self.canvas.width, mode, self.canvas.version.as_deref()))
        });
        self.canvas.size_laid = shown.map(|shown| Laid { key, shown });
        if let Some(sizing) = self.canvas.sizing.as_mut() {
            sizing.laid_for = Some(wanted);
        }
    }

    /// Escape: the value goes back to what it was.
    pub(crate) fn cancel_sizing(&mut self) -> bool {
        let was = self.canvas.sizing.take().is_some();
        if was {
            self.canvas.size_laid = None;
            self.status = tr("Size change cancelled.").to_owned();
        }
        was
    }

    /// The keys, while the keyboard is on the page: **H** (Shift+H) goes to the next (previous) handle, the arrows change the
    /// value of the one it is on (Shift: 8 px), Enter keeps the change.
    pub(super) fn size_keys(&mut self, ui: &Ui, page: &Page, acts: &mut Vec<Act>) {
        let Some(target) = self.size_target() else { return };
        let Some(item) = page.items.iter().find(|i| i.placed.path == target.path) else { return };
        let offered = target.offered();
        let laid = item.placed.w;
        let back = ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::H));
        let forward = !back && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::H));
        if back || forward {
            let now = self.canvas.sizing.take().filter(|s| !s.pointer && s.path == target.path);
            let at = now.as_ref().and_then(|s| offered.iter().position(|h| *h == s.handle));
            let next = match (at, forward) {
                (None, true) => offered.first().copied(),
                (None, false) => offered.last().copied(),
                (Some(i), true) => offered.get(i + 1).copied(),
                (Some(i), false) => i.checked_sub(1).and_then(|i| offered.get(i)).copied(),
            };
            self.canvas.size_laid = None;
            let announce = match next {
                Some(handle) => {
                    let start = target.start(handle, laid);
                    self.canvas.sizing = Some(Sizing {
                        path: target.path.clone(),
                        handle,
                        start,
                        wanted: None,
                        pointer: false,
                        origin: Pos2::ZERO,
                        far: true,
                        laid_for: None,
                    });
                    format!(
                        "{} {}. {}",
                        handle.name(),
                        target.say(handle, start),
                        tr("The arrow keys change it, with Shift by 8. Enter keeps it, Escape cancels, H goes on.")
                    )
                }
                None => tr("Size handles off.").to_owned(),
            };
            // What was changed on the handle left is kept, and said before where the keyboard is now.
            match now.as_ref().filter(|s| s.changed()).and_then(|done| self.size_act(&target, done.handle, done.value())) {
                Some(Act::Size { command, said }) => acts.push(Act::Size { command, said: format!("{said}. {announce}") }),
                Some(other) => acts.push(other),
                None => self.status = announce,
            }
            return;
        }
        let Some(sizing) = self.canvas.sizing.as_mut().filter(|s| !s.pointer) else { return };
        let (sideways, sign) = sizing.handle.axis();
        let (more, less) = if sideways { (Key::ArrowRight, Key::ArrowLeft) } else { (Key::ArrowDown, Key::ArrowUp) };
        let mut value = sizing.wanted.unwrap_or(sizing.start);
        let mut moved = false;
        for (step, modifiers) in [(BIG_STEP, Modifiers::SHIFT), (STEP, Modifiers::NONE)] {
            for (key, direction) in [(more, 1.0), (less, -1.0)] {
                while ui.input_mut(|i| i.consume_key(modifiers, key)) {
                    value = (value.round() + step * direction * sign).clamp(0.0, MAX_PX);
                    moved = true;
                }
            }
        }
        if moved {
            sizing.wanted = Some(value);
            let (handle, value) = (sizing.handle, sizing.value());
            self.status = target.say(handle, value);
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            let Some(done) = self.canvas.sizing.take() else { return };
            self.canvas.size_laid = None;
            if done.changed() {
                acts.extend(self.size_act(&target, done.handle, done.value()));
            } else {
                self.status = tr("Nothing changed.").to_owned();
            }
        }
    }

    /// Draws the handles of the selected element over the page and takes the pointer on them. `page` may be the page laid out
    /// with a change being made, which is where the handles are drawn.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn size_handles(&mut self, ui: &mut Ui, page: &Page, page_rect: Rect, scale: f32, busy: bool, focused: bool, acts: &mut Vec<Act>) {
        let target = if busy { None } else { self.size_target() };
        let Some(target) = target else {
            self.canvas.sizing = None;
            return;
        };
        let Some(item) = page.items.iter().find(|i| i.placed.path == target.path) else { return };
        let at = |x: f64, y: f64| page_rect.min + vec2(x as f32 * scale, y as f32 * scale);
        let p = &item.placed;
        let rect = Rect::from_min_max(at(p.x, p.y), at(p.x + p.w, p.y + p.h));
        if !rect.is_positive() {
            return;
        }
        if self.sizing_by_keys() && !focused {
            // The keyboard went elsewhere: the change that was not kept goes.
            self.canvas.sizing = None;
        }
        let (_, padding) = size_values(&target.element, &target.breakpoints, target.scope);
        let band = padding.map(|pad| pad.map(|n| n as f32 * scale));
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let near = pointer.is_some_and(|pos| rect.expand(REACH).contains(pos)) && ui.rect_contains_pointer(page_rect);
        let using = self.canvas.sizing.as_ref().map(|s| s.handle);
        let accent = accent(ui);
        let painter = ui.painter_at(page_rect);
        if (near || using.is_some())
            && let Some([top, right, bottom, left]) = band
        {
            let tint = accent.gamma_multiply(0.18);
            let (w, h) = (rect.width(), rect.height());
            for part in [
                Rect::from_min_size(rect.min, vec2(w, top.min(h))),
                Rect::from_min_max(Pos2::new(rect.min.x, (rect.max.y - bottom).max(rect.min.y)), rect.max),
                Rect::from_min_size(rect.min, vec2(left.min(w), h)),
                Rect::from_min_max(Pos2::new((rect.max.x - right).max(rect.min.x), rect.min.y), rect.max),
            ] {
                painter.rect_filled(part, 0.0, tint);
            }
        }
        let id_base = ui.scope_id().with("webcraft-size-handle");
        // A finger doesn't hover, so the handles show for it at once, where they leave room for the element between them.
        let finger = super::by_finger(ui);
        let roomy = finger && rect.width() >= 3.0 * TARGET && rect.height() >= 3.0 * TARGET;
        let shown = |handle: Handle, using: bool| handle == Handle::Width || near || using || roomy;
        let grips: Vec<(Handle, Rect)> = target
            .offered()
            .into_iter()
            .filter(|handle| shown(*handle, using.is_some()))
            .map(|handle| (handle, grip_rect(handle, rect, band, page_rect)))
            .collect();
        let mut label: Option<(Pos2, String)> = None;
        for &(handle, grip) in &grips {
            let value_now = match self.canvas.sizing.as_ref() {
                Some(s) if s.handle == handle => s.value(),
                _ => target.start(handle, p.w),
            };
            let id = id_base.with(handle.index());
            let response = ui.interact(if finger { touch_area(handle, &grips, rect) } else { grip }, id, Sense::drag());
            ui.ctx().accesskit_node_builder(id, |node| {
                node.set_role(Role::Slider);
                node.set_label(handle.name());
                node.set_numeric_value(value_now);
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(MAX_PX);
                node.set_numeric_value_step(STEP);
                node.set_numeric_value_jump(BIG_STEP);
                node.add_action(Action::Increment);
                node.add_action(Action::Decrement);
                node.add_action(Action::SetValue);
                node.set_bounds(bounds(grip));
            });
            response.clone().tip(handle.tip());
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(if handle.axis().0 { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
            }
            if response.drag_started() && self.canvas.sizing.is_none() && self.canvas.pinch.is_none() {
                self.canvas.sizing = Some(Sizing {
                    path: target.path.clone(),
                    handle,
                    start: target.start(handle, p.w),
                    wanted: None,
                    pointer: true,
                    origin: ui.input(|i| i.pointer.press_origin()).unwrap_or(grip.center()),
                    far: false,
                    laid_for: None,
                });
            }
            if response.dragged()
                && let Some(sizing) = self.canvas.sizing.as_mut().filter(|s| s.pointer && s.handle == handle)
            {
                let (sideways, sign) = handle.axis();
                // From where it was pressed, so that the value is where the pointer is whatever the frames in between did.
                if let Some(now) = pointer {
                    let by = now - sizing.origin;
                    // The frame of the press may come before egui knows that it is a finger's.
                    if !sizing.far && by.length() > if finger { TAP } else { 0.0 } {
                        sizing.far = true;
                        self.status =
                            tr("Dragging a size handle. Let go to keep it, Escape cancels. Without a pointer: H on the page, then the arrow keys.")
                                .to_owned();
                    }
                    let moved = f64::from(if sideways { by.x } else { by.y }) / f64::from(scale.max(0.01));
                    sizing.wanted = sizing.far.then_some((sizing.start + moved * sign).clamp(0.0, MAX_PX));
                }
            }
            if response.drag_stopped()
                && self.canvas.sizing.as_ref().is_some_and(|s| s.pointer && s.handle == handle)
                && let Some(done) = self.canvas.sizing.take()
            {
                self.canvas.size_laid = None;
                if !done.far && finger {
                    // A tap: on what is under the handle, as beside it.
                    let under = page
                        .items
                        .iter()
                        .rev()
                        .map(|i| &i.placed)
                        .find(|p| Rect::from_min_max(at(p.x, p.y), at(p.x + p.w, p.y + p.h)).contains(done.origin));
                    let under = under.map(|p| p.path.clone());
                    let twice = ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
                    self.status = String::new();
                    acts.push(match under {
                        Some(path) if twice && self.editable_text(&path) => Act::Edit(path),
                        under => Act::Select(under),
                    });
                } else if done.changed() {
                    acts.extend(self.size_act(&target, handle, done.value()));
                } else {
                    self.status = tr("Nothing changed.").to_owned();
                }
            }
            // Assistive technology: a step, or the value it names, is one command.
            let more = ui.input(|i| i.num_accesskit_action_requests(id, Action::Increment));
            let less = ui.input(|i| i.num_accesskit_action_requests(id, Action::Decrement));
            let named = ui.input(|i| {
                i.accesskit_action_requests(id, Action::SetValue)
                    .filter_map(|request| match request.data {
                        Some(accesskit::ActionData::NumericValue(value)) => Some(value),
                        _ => None,
                    })
                    .last()
            });
            let by_at = named.filter(|v| v.is_finite()).unwrap_or(value_now + STEP * (more as f64 - less as f64));
            let by_at = by_at.round().clamp(0.0, MAX_PX);
            if by_at != value_now.round() && self.canvas.sizing.is_none() {
                acts.extend(self.size_act(&target, handle, by_at));
            }

            let active = self.canvas.sizing.as_ref().is_some_and(|s| s.handle == handle);
            painter.rect_filled(grip, 2.0, accent);
            painter.rect_stroke(grip, 2.0, Stroke::new(if active { 2.0 } else { 1.0 }, Color32::WHITE), StrokeKind::Inside);
            if active {
                painter.rect_stroke(grip.expand(2.0), 3.0, Stroke::new(2.0, accent), StrokeKind::Outside);
                let said = target.say(handle, value_now);
                let by_pointer = self.canvas.sizing.as_ref().is_some_and(|s| s.pointer);
                let at = pointer.filter(|_| by_pointer).map_or(grip.right_bottom() + vec2(6.0, 6.0), |pos| pos + vec2(12.0, 12.0));
                label = Some((at, said));
            }
        }
        if let Some((at, text)) = label {
            tag_chip(ui, ui.painter(), at, &text, accent);
        }
    }
}

/// How far a finger goes, in points, before it drags a handle and doesn't tap: egui's own distance for a click.
const TAP: f32 = 6.0;

/// Where a finger takes `handle`: [`TARGET`] in each direction round its grip, less what is nearer to the grip of another handle.
fn touch_area(handle: Handle, grips: &[(Handle, Rect)], element: Rect) -> Rect {
    let Some((_, grip)) = grips.iter().find(|(h, _)| *h == handle) else { return Rect::NOTHING };
    let around = |grip: &Rect| Rect::from_center_size(grip.center(), grip.size().max(egui::Vec2::splat(TARGET)));
    let mut area = around(grip);
    if handle == Handle::Width {
        area.min.x = area.min.x.max(grip.center().x - super::inside(element.width()));
    }
    for (_, other) in grips.iter().filter(|(h, _)| *h != handle) {
        if !around(other).intersects(around(grip)) {
            continue;
        }
        // Half of the way to the other, in the direction in which they are farther from each other.
        let (here, there) = (grip.center(), other.center());
        let middle = here + (there - here) / 2.0;
        if (there.x - here.x).abs() >= (there.y - here.y).abs() {
            if there.x > here.x { area.max.x = area.max.x.min(middle.x) } else { area.min.x = area.min.x.max(middle.x) }
        } else if there.y > here.y {
            area.max.y = area.max.y.min(middle.y);
        } else {
            area.min.y = area.min.y.max(middle.y);
        }
    }
    area
}

/// Where a handle's grip is on the screen: the width's straddles the right edge; a padding's has its inner side on the padding
/// line, in the band, so that it covers no content. Kept inside the page.
fn grip_rect(handle: Handle, rect: Rect, band: Option<[f32; 4]>, page: Rect) -> Rect {
    let [top, right, bottom, left] = band.unwrap_or([0.0; 4]);
    let along = |edge: f32| (edge * 0.4).clamp(SHORTEST, LONGEST);
    let tall = along(rect.height());
    let wide = along(rect.width());
    let grip = match handle {
        Handle::Width => Rect::from_center_size(Pos2::new(rect.right(), rect.center().y), vec2(GRIP, tall)),
        Handle::Padding(0) => Rect::from_min_size(Pos2::new(rect.center().x - wide / 2.0, rect.top() + top - GRIP), vec2(wide, GRIP)),
        Handle::Padding(2) => Rect::from_min_size(Pos2::new(rect.center().x - wide / 2.0, rect.bottom() - bottom), vec2(wide, GRIP)),
        Handle::Padding(1) => Rect::from_min_size(Pos2::new(rect.right() - right, rect.top() + rect.height() * 0.3 - tall / 2.0), vec2(GRIP, tall)),
        Handle::Padding(_) => {
            Rect::from_min_size(Pos2::new(rect.left() + left - GRIP, rect.top() + rect.height() * 0.3 - tall / 2.0), vec2(GRIP, tall))
        }
    };
    // Inside the page, whatever the element's edge is.
    let shift_x = (page.left() - grip.left()).max(0.0) - (grip.right() - page.right()).max(0.0);
    let shift_y = (page.top() - grip.top()).max(0.0) - (grip.bottom() - page.bottom()).max(0.0);
    grip.translate(vec2(shift_x, shift_y))
}
