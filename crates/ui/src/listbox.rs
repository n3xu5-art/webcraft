//! A list of one-line rows that is one focusable widget, after the WAI-ARIA Authoring Practices'
//! "Listbox" pattern. The Pages area uses it as a list box and the Problems area as a list.
//!
//! It knows nothing about WebCraft: a caller gives it the rows' texts and the active row, and gets
//! back what the person did as [`Event`]s. It keeps no state, so the caller applies the events and
//! draws it again, as with [`crate::tree`].
//!
//! The whole list is one widget (Tab enters and leaves it); the active row carries the focus ring
//! and is the "active descendant" for assistive technology, which also gets one node per row with
//! its place in the set and whether it is the active one.

use egui::accesskit::{self, NodeId, Role};
use egui::text::LayoutJob;
use egui::{Color32, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, vec2};

/// What a label too long for its row ends with.
const ELLIPSIS: char = '…';

/// Where Alt and an arrow key ask to move the active row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Up,
    Down,
}

/// What happened in one frame, in order. Indices are into the rows given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Another row became the active one, by an arrow key, Home, End or a click.
    Move(usize),
    /// Enter, or a click, on a row.
    Activate(usize),
    /// Delete on the active row.
    Delete(usize),
    /// Alt and an arrow on the active row.
    Shift(usize, Shift),
}

/// A list to draw. See the module documentation.
pub struct ListBox<'a> {
    label: &'a str,
    rows: &'a [String],
    active: Option<usize>,
    list_role: Role,
    item_role: Role,
    reveal: bool,
    focus: bool,
    listening: bool,
    alt_arrows: bool,
    click_activates: bool,
    locked: &'a [bool],
}

impl<'a> ListBox<'a> {
    /// `label` names the list for assistive technology; `active` is the row that has the ring.
    pub fn new(label: &'a str, rows: &'a [String], active: Option<usize>) -> Self {
        ListBox {
            label,
            rows,
            active,
            list_role: Role::ListBox,
            item_role: Role::ListBoxOption,
            reveal: false,
            focus: false,
            listening: true,
            alt_arrows: false,
            click_activates: true,
            locked: &[],
        }
    }

    /// Marks the rows that are `true` with a small lock before their words, for a row that is not for everyone. The caller puts the
    /// same fact in the row's words, which are its accessible name: the lock is never the only sign.
    pub fn locked(mut self, rows: &'a [bool]) -> Self {
        self.locked = rows;
        self
    }

    /// The roles of the list and of each row (a list box and its options by default).
    pub fn roles(mut self, list: Role, item: Role) -> Self {
        self.list_role = list;
        self.item_role = item;
        self
    }

    /// Scrolls the active row into view in the enclosing scroll area.
    pub fn reveal_active(mut self, on: bool) -> Self {
        self.reveal = on;
        self
    }

    /// Gives the list the keyboard.
    pub fn request_focus(mut self, on: bool) -> Self {
        self.focus = on;
        self
    }

    /// Whether the list reads keys while it has the keyboard (default). Turn it off while a menu
    /// or dialog is using the keys although egui's focus has not moved.
    pub fn listening(mut self, on: bool) -> Self {
        self.listening = on;
        self
    }

    /// Whether Alt+Up and Alt+Down ask to move the active row ([`Event::Shift`]).
    pub fn shifting(mut self, on: bool) -> Self {
        self.alt_arrows = on;
        self
    }

    /// Whether a pointer click or an assistive technology's Click also sends [`Event::Activate`] (default). Turn it off
    /// where activating asks a question: a click then only chooses the row, and Enter asks.
    pub fn click_activates(mut self, on: bool) -> Self {
        self.click_activates = on;
        self
    }

    /// Draws the rows and returns what the person did. Draws nothing for an empty list.
    pub fn show(self, ui: &mut Ui) -> Vec<Event> {
        if self.rows.is_empty() {
            return Vec::new();
        }
        let row_h = ui.text_style_height(&TextStyle::Body) + 2.0 * ui.spacing().button_padding.y;
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), row_h * self.rows.len() as f32));
        let list_id = ui.scope_id().with("webcraft-listbox");
        let response = ui.interact(rect, list_id, Sense::click());
        if self.focus {
            response.request_focus();
        }
        // While a menu or dialog uses the keys, the keyboard is on that: the list lets go of
        // egui's focus so that the menu's items can take it, and takes it back afterwards.
        let held = list_id.with("held-for-others");
        let mut focused = response.has_focus();
        if !self.listening {
            if focused {
                ui.memory_mut(|m| m.surrender_focus(list_id));
                ui.ctx().data_mut(|d| d.insert_temp(held, true));
            }
        } else if ui.ctx().data_mut(|d| d.remove_temp::<bool>(held)).unwrap_or(false) {
            response.request_focus();
        }
        focused = focused && self.listening;
        if focused {
            // Arrow keys belong to the list while it has the keyboard; Tab and Esc still leave it.
            let filter = EventFilter { vertical_arrows: true, ..EventFilter::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(list_id, filter));
        }

        let mut events = Vec::new();
        if focused {
            self.keys(ui, &mut events);
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let slot = ((pos.y - rect.top()) / row_h).floor();
            if slot >= 0.0 && (slot as usize) < self.rows.len() {
                events.push(Event::Move(slot as usize));
                if self.click_activates {
                    events.push(Event::Activate(slot as usize));
                }
                // A click leaves the keyboard on the list, so the next key goes to the row just chosen.
                response.request_focus();
            }
        }
        self.actions(ui, list_id, &mut events);

        let elided = self.paint(ui, rect, row_h, focused);
        self.publish(ui, list_id, rect, row_h, &elided);
        if self.reveal
            && let Some(active) = self.active
            && self.is_new(ui, list_id, active)
        {
            ui.scroll_to_rect(row_rect(rect, row_h, active), None);
        }
        events
    }

    /// Whether the active row is another one than when the list was last drawn, or has another place to show in. Only then does it come into view: a
    /// finger or a wheel may leave it.
    fn is_new(&self, ui: &Ui, list_id: Id, active: usize) -> bool {
        let (key, pass) = (list_id.with("revealed"), ui.ctx().cumulative_pass_nr());
        let now = (active, self.rows.len(), ui.clip_rect().height().round() as i32);
        let (before, since, last) = ui.ctx().data(|d| d.get_temp(key)).unwrap_or((now, pass, 0));
        // A list that opens has its size after two passes.
        let since = if before != now || last + 2 < pass { pass } else { since };
        ui.ctx().data_mut(|d| d.insert_temp(key, (now, since, pass)));
        pass - since <= 2
    }

    /// Actions from assistive technology on a row: Click makes it the active one and activates it.
    fn actions(&self, ui: &Ui, list_id: Id, events: &mut Vec<Event>) {
        for index in 0..self.rows.len() {
            let id = list_id.with(index);
            if ui.input(|i| i.has_accesskit_action_request(id, accesskit::Action::Click)) {
                events.push(Event::Move(index));
                if self.click_activates {
                    events.push(Event::Activate(index));
                }
                ui.memory_mut(|m| m.request_focus(list_id));
            }
        }
    }

    /// Reads the keys the list owns. Several presses in one frame follow one another.
    fn keys(&self, ui: &mut Ui, events: &mut Vec<Event>) {
        let last = self.rows.len().saturating_sub(1);
        let mut current = self.active;
        if self.alt_arrows {
            for (key, shift) in [(Key::ArrowUp, Shift::Up), (Key::ArrowDown, Shift::Down)] {
                while ui.input_mut(|i| i.consume_key(Modifiers::ALT, key)) {
                    if let Some(at) = current {
                        events.push(Event::Shift(at, shift));
                    }
                }
            }
        }
        for key in [Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End] {
            while ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                let target = match (key, current) {
                    (Key::ArrowDown, Some(at)) => (at + 1).min(last),
                    (Key::ArrowDown, None) | (Key::Home, _) => 0,
                    (Key::ArrowUp, Some(at)) => at.saturating_sub(1),
                    (Key::ArrowUp, None) | (Key::End, _) => last,
                    _ => continue,
                };
                if Some(target) != current {
                    current = Some(target);
                    events.push(Event::Move(target));
                }
            }
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
            && let Some(at) = current
        {
            events.push(Event::Activate(at));
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
            && let Some(at) = current
        {
            events.push(Event::Delete(at));
        }
    }

    /// Draws the rows and returns which of them had to be cut.
    fn paint(&self, ui: &Ui, rect: Rect, row_h: f32, focused: bool) -> Vec<usize> {
        let mut elided = Vec::new();
        let painter = ui.painter();
        let visuals = ui.visuals();
        let font = FontId::proportional(ui.text_style_height(&TextStyle::Body));
        let clip = ui.clip_rect();
        // The rows of a phone are high enough for two lines, and the window is not wide.
        let lines = if row_h >= 2.0 * font.size + 6.0 { 2 } else { 1 };
        for (index, text) in self.rows.iter().enumerate() {
            let band = row_rect(rect, row_h, index);
            if !band.intersects(clip) {
                continue;
            }
            let active = self.active == Some(index);
            let ink: Color32 = if active {
                painter.rect_filled(band, 2.0, visuals.selection.bg_fill);
                visuals.selection.stroke.color
            } else {
                visuals.text_color()
            };
            let mut x = band.left() + ui.spacing().button_padding.x;
            if self.locked.get(index).copied().unwrap_or(false) {
                let size = font.size;
                paint_lock(painter, Pos2::new(x + size / 2.0, band.center().y), size, ink);
                x += size + 4.0;
            }
            let mut job = LayoutJob::simple(text.clone(), font.clone(), ink, (band.right() - x - 2.0).max(0.0));
            job.wrap.max_rows = lines;
            job.wrap.break_anywhere = lines == 1;
            job.wrap.overflow_character = Some(ELLIPSIS);
            let galley = painter.layout_job(job);
            if galley.elided {
                elided.push(index);
            }
            painter.galley(Pos2::new(x, band.center().y - galley.size().y / 2.0), galley, ink);
        }
        if focused {
            let ring = match self.active {
                Some(active) => row_rect(rect, row_h, active),
                None => rect,
            };
            painter.rect_stroke(ring, 2.0, Stroke::new(2.0, visuals.selection.stroke.color), StrokeKind::Inside);
        }
        elided
    }

    /// The nodes for assistive technology: the list, then one item per row as its children.
    fn publish(&self, ui: &mut Ui, list_id: Id, rect: Rect, row_h: f32, elided: &[usize]) {
        let ctx = ui.ctx().clone();
        let active = self.active.map(|a| NodeId(list_id.with(a).value()));
        let label = self.label.to_owned();
        let role = self.list_role;
        ctx.accesskit_node_builder(list_id, |node| {
            node.set_role(role);
            node.set_label(label);
            if let Some(active) = active {
                node.set_active_descendant(active);
            }
        });
        // Rows hang from the list node through a child ui with no node of its own.
        let rows = ui.new_child(UiBuilder::new().id_salt("webcraft-listbox-rows").max_rect(rect).accessibility_parent(list_id));
        for (index, text) in self.rows.iter().enumerate() {
            let id = list_id.with(index);
            let band = row_rect(rect, row_h, index);
            let response = rows.interact(band, id, Sense::hover());
            if elided.contains(&index) {
                response.on_hover_text(text.as_str());
            }
            let selected = self.active == Some(index);
            let (text, item_role, size) = (text.clone(), self.item_role, self.rows.len());
            ctx.accesskit_node_builder(id, |node| {
                node.set_role(item_role);
                node.set_label(text);
                node.set_bounds(accesskit::Rect { x0: band.min.x.into(), y0: band.min.y.into(), x1: band.max.x.into(), y1: band.max.y.into() });
                node.set_selected(selected);
                node.add_action(accesskit::Action::Click);
                node.set_position_in_set(index + 1);
                node.set_size_of_set(size);
            });
        }
    }
}

/// A closed padlock about `size` points tall, centred on `at`: a body, and a shackle above it. Drawn with strokes of `ink` so it
/// follows the theme's contrast, and meant to stand beside words.
fn paint_lock(painter: &egui::Painter, at: Pos2, size: f32, ink: Color32) {
    let stroke = Stroke::new((size / 9.0).max(1.0), ink);
    let body = Rect::from_center_size(Pos2::new(at.x, at.y + size * 0.16), vec2(size * 0.7, size * 0.5));
    painter.rect_filled(body, 1.0, ink);
    let (left, right, top) = (at.x - size * 0.22, at.x + size * 0.22, at.y - size * 0.34);
    let shackle = vec![
        Pos2::new(left, body.top()),
        Pos2::new(left, top + size * 0.14),
        Pos2::new(at.x - size * 0.12, top),
        Pos2::new(at.x + size * 0.12, top),
        Pos2::new(right, top + size * 0.14),
        Pos2::new(right, body.top()),
    ];
    painter.add(egui::Shape::line(shackle, stroke));
}

fn row_rect(rect: Rect, row_h: f32, index: usize) -> Rect {
    let top = rect.top() + index as f32 * row_h;
    Rect::from_min_max(Pos2::new(rect.left(), top), Pos2::new(rect.right(), top + row_h))
}
