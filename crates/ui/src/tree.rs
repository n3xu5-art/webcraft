//! A tree view, after the WAI-ARIA Authoring Practices' "Tree View" pattern.
//!
//! It knows nothing about WebCraft: a caller gives it a flat list of [`Row`]s in display order,
//! the selected id and the set of expanded ids, and gets back what the person did as [`Event`]s.
//! It keeps no state of its own, so the caller applies the events and draws it again.
//!
//! egui has no tree widget and craft-libs has none at revision 62f7a7e, so this is built here;
//! it has no `webcraft_*` types so that it can be offered to craft-libs later (house rule 16).
//!
//! The whole tree is one focusable widget (Tab enters and leaves it); the selected row is the
//! "active descendant" and carries the focus ring. For assistive technology the widget is a
//! `Tree` and each visible row a `TreeItem` with its level, position among its siblings, and
//! whether it is expanded and selected.

use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::Hash;

use egui::accesskit::{self, NodeId, Role};
use egui::text::LayoutJob;
use egui::{Color32, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, vec2};

/// How far each level is indented, in points.
pub const INDENT: f32 = 16.0;
/// What a label too long for its row ends with.
const ELLIPSIS: char = '…';

/// One line of the tree. A row is drawn only when all of its ancestors are expanded.
#[derive(Clone, Debug, PartialEq)]
pub struct Row<K> {
    pub id: K,
    /// 0 for the top level. A row's parent is the closest row above it with a smaller depth.
    pub depth: usize,
    pub label: String,
    pub has_children: bool,
    /// A small coloured shape drawn before the label, for a row whose kind is shown as well as said (the label always says it
    /// too: a shape and a colour are never the only sign).
    pub glyph: Option<Glyph>,
}

/// The outline of a [`Glyph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphShape {
    Circle,
    Diamond,
    Square,
    Hexagon,
    Rounded,
    /// A ring round a dot.
    Double,
    Triangle,
    Pentagon,
    /// A padlock: a sealed value (WC-35d).
    Lock,
}

/// A coloured shape before a row's label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub shape: GlyphShape,
    pub colour: Color32,
}

/// Where Alt and an arrow key ask to move a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// Alt+Up.
    Up,
    /// Alt+Down.
    Down,
    /// Alt+Left.
    Out,
    /// Alt+Right.
    In,
}

/// What happened in one frame, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event<K> {
    /// Another row was chosen, by a key or a click.
    Select(K),
    Expand(K),
    Collapse(K),
    /// Enter on the selected row.
    Activate(K),
    /// Delete on the selected row.
    Delete(K),
    /// F2 on the selected row.
    Rename(K),
    /// Insert on the selected row.
    Insert(K),
    /// Alt and an arrow on the selected row.
    Shift(K, Shift),
}

/// A tree to draw. See the module documentation.
pub struct Tree<'a, K> {
    label: &'a str,
    rows: &'a [Row<K>],
    selected: Option<&'a K>,
    expanded: &'a HashSet<K>,
    reveal: bool,
    focus: bool,
    listening: bool,
}

impl<'a, K: Clone + Eq + Hash + Debug> Tree<'a, K> {
    /// `label` names the tree for assistive technology.
    pub fn new(label: &'a str, rows: &'a [Row<K>], selected: Option<&'a K>, expanded: &'a HashSet<K>) -> Self {
        Tree { label, rows, selected, expanded, reveal: false, focus: false, listening: true }
    }

    /// Scrolls the selected row into view in the enclosing scroll area.
    pub fn reveal_selected(mut self, on: bool) -> Self {
        self.reveal = on;
        self
    }

    /// Whether the tree reads keys while it has the keyboard (default). Turn it off while something
    /// else, such as a menu bar, is using the keys although egui's focus has not moved.
    pub fn listening(mut self, on: bool) -> Self {
        self.listening = on;
        self
    }

    /// Gives the tree the keyboard.
    pub fn request_focus(mut self, on: bool) -> Self {
        self.focus = on;
        self
    }

    /// Draws the visible rows and returns what the person did. Draws nothing for an empty list.
    pub fn show(self, ui: &mut Ui) -> Vec<Event<K>> {
        let visible = visible_rows(self.rows, self.expanded);
        if visible.is_empty() {
            return Vec::new();
        }
        let row_h = ui.text_style_height(&TextStyle::Body) + 2.0 * ui.spacing().button_padding.y;
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), row_h * visible.len() as f32));
        let tree_id = ui.scope_id().with("webcraft-tree");
        let response = ui.interact(rect, tree_id, Sense::click());
        if self.focus {
            response.request_focus();
        }
        let focused = response.has_focus();
        // While something else uses the keys (a menu), the keyboard is on that: the tree lets go
        // of egui's focus, so that the menu's items can take it, and takes it back afterwards.
        let held = tree_id.with("held-for-others");
        if !self.listening {
            if focused {
                ui.memory_mut(|m| m.surrender_focus(tree_id));
                ui.ctx().data_mut(|d| d.insert_temp(held, true));
            }
        } else if ui.ctx().data_mut(|d| d.remove_temp::<bool>(held)).unwrap_or(false) {
            response.request_focus();
        }
        let focused = focused && self.listening;
        if focused {
            // Arrow keys belong to the tree while it has the keyboard; Tab and Esc still leave it.
            let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..EventFilter::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(tree_id, filter));
        }

        let mut events = Vec::new();
        if focused {
            self.keys(ui, &mut events);
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.click(pos, rect, row_h, &visible, &mut events);
        }
        self.actions(ui, tree_id, &visible, &mut events);

        let selected_slot = self.selected.and_then(|id| visible.iter().position(|i| self.rows.get(*i).is_some_and(|r| r.id == *id)));
        let elided = self.paint(ui, rect, row_h, &visible, selected_slot, focused);
        self.publish(ui, tree_id, rect, row_h, &visible, selected_slot, &elided);
        if self.reveal
            && let Some(slot) = selected_slot
        {
            ui.scroll_to_rect(row_rect(rect, row_h, slot), None);
        }
        events
    }

    /// Actions from assistive technology on a row: Click selects it (a screen reader's "activate",
    /// voice control's "click …"); Expand and Collapse open and close it. They work whether or not
    /// the tree has the keyboard, as a pointer click does.
    fn actions(&self, ui: &mut Ui, tree_id: Id, visible: &[usize], events: &mut Vec<Event<K>>) {
        for row in visible.iter().filter_map(|i| self.rows.get(*i)) {
            let id = tree_id.with(&row.id);
            let asked = |action: accesskit::Action| ui.input(|i| i.has_accesskit_action_request(id, action));
            if asked(accesskit::Action::Click) && self.selected != Some(&row.id) {
                events.push(Event::Select(row.id.clone()));
            }
            if row.has_children {
                let open = self.expanded.contains(&row.id);
                if asked(accesskit::Action::Expand) && !open {
                    events.push(Event::Expand(row.id.clone()));
                }
                if asked(accesskit::Action::Collapse) && open {
                    events.push(Event::Collapse(row.id.clone()));
                }
            }
        }
    }

    /// Reads the keys the tree owns, applying each to a local copy of the state so that several
    /// presses in one frame follow one another.
    fn keys(&self, ui: &mut Ui, events: &mut Vec<Event<K>>) {
        let mut expanded = self.expanded.clone();
        let mut current: Option<usize> = self.selected.and_then(|id| self.rows.iter().position(|r| r.id == *id));
        let none = Modifiers::NONE;
        let alt = Modifiers::ALT;
        let moves = [
            (alt, Key::ArrowUp, Shift::Up),
            (alt, Key::ArrowDown, Shift::Down),
            (alt, Key::ArrowLeft, Shift::Out),
            (alt, Key::ArrowRight, Shift::In),
        ];
        let walks = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End];
        for (mods, key, shift) in moves {
            while ui.input_mut(|i| i.consume_key(mods, key)) {
                if let Some(row) = current.and_then(|c| self.rows.get(c)) {
                    events.push(Event::Shift(row.id.clone(), shift));
                }
            }
        }
        for key in walks {
            while ui.input_mut(|i| i.consume_key(none, key)) {
                let visible = visible_rows(self.rows, &expanded);
                let Some(event) = self.walk(key, current, &visible, &expanded) else { continue };
                match &event {
                    Event::Select(id) => current = self.rows.iter().position(|r| r.id == *id),
                    Event::Expand(id) => {
                        expanded.insert(id.clone());
                    }
                    Event::Collapse(id) => {
                        expanded.remove(id);
                    }
                    _ => {}
                }
                events.push(event);
            }
        }
        if ui.input_mut(|i| i.consume_key(none, Key::Enter))
            && let Some(row) = current.and_then(|c| self.rows.get(c))
        {
            events.push(Event::Activate(row.id.clone()));
        }
        if ui.input_mut(|i| i.consume_key(none, Key::Delete))
            && let Some(row) = current.and_then(|c| self.rows.get(c))
        {
            events.push(Event::Delete(row.id.clone()));
        }
        if ui.input_mut(|i| i.consume_key(none, Key::F2))
            && let Some(row) = current.and_then(|c| self.rows.get(c))
        {
            events.push(Event::Rename(row.id.clone()));
        }
        if ui.input_mut(|i| i.consume_key(none, Key::Insert))
            && let Some(row) = current.and_then(|c| self.rows.get(c))
        {
            events.push(Event::Insert(row.id.clone()));
        }
    }

    /// What one navigation key does from `current` (an index into the rows), or `None` for nothing.
    fn walk(&self, key: Key, current: Option<usize>, visible: &[usize], expanded: &HashSet<K>) -> Option<Event<K>> {
        let slot = current.and_then(|c| visible.iter().position(|i| *i == c));
        let select = |slot: usize| visible.get(slot).and_then(|i| self.rows.get(*i)).map(|r| Event::Select(r.id.clone()));
        let move_to = |target: usize| if Some(target) == slot { None } else { select(target) };
        let row = current.and_then(|c| self.rows.get(c));
        match key {
            Key::ArrowDown => match slot {
                None => select(0),
                Some(s) => move_to((s + 1).min(visible.len().saturating_sub(1))),
            },
            Key::ArrowUp => match slot {
                None => select(visible.len().saturating_sub(1)),
                Some(s) => move_to(s.saturating_sub(1)),
            },
            Key::Home => move_to(0),
            Key::End => move_to(visible.len().saturating_sub(1)),
            Key::ArrowRight => {
                let row = row?;
                if !row.has_children {
                    None
                } else if !expanded.contains(&row.id) {
                    Some(Event::Expand(row.id.clone()))
                } else {
                    move_to(slot? + 1)
                }
            }
            Key::ArrowLeft => {
                let row = row?;
                if row.has_children && expanded.contains(&row.id) {
                    Some(Event::Collapse(row.id.clone()))
                } else {
                    let parent = parent_of(self.rows, current?)?;
                    select(visible.iter().position(|i| *i == parent)?)
                }
            }
            _ => None,
        }
    }

    /// A click selects a row; a click on its triangle opens or closes it instead.
    fn click(&self, pos: Pos2, rect: Rect, row_h: f32, visible: &[usize], events: &mut Vec<Event<K>>) {
        let slot = ((pos.y - rect.top()) / row_h).floor();
        if slot < 0.0 {
            return;
        }
        let Some(row) = visible.get(slot as usize).and_then(|i| self.rows.get(*i)) else { return };
        let left = rect.left() + row.depth as f32 * INDENT;
        if row.has_children && pos.x >= left && pos.x < left + INDENT {
            events.push(if self.expanded.contains(&row.id) { Event::Collapse(row.id.clone()) } else { Event::Expand(row.id.clone()) });
        } else if self.selected != Some(&row.id) {
            events.push(Event::Select(row.id.clone()));
        }
    }

    /// Draws the rows and returns which of them (by index into the rows) had to be cut.
    fn paint(&self, ui: &Ui, rect: Rect, row_h: f32, visible: &[usize], selected_slot: Option<usize>, focused: bool) -> HashSet<usize> {
        let mut elided = HashSet::new();
        let painter = ui.painter();
        let visuals = ui.visuals();
        let font = FontId::proportional(ui.text_style_height(&TextStyle::Body));
        let clip = ui.clip_rect();
        for (slot, index) in visible.iter().enumerate() {
            let Some(row) = self.rows.get(*index) else { continue };
            let band = row_rect(rect, row_h, slot);
            if !band.intersects(clip) {
                continue;
            }
            let selected = selected_slot == Some(slot);
            let ink: Color32 = if selected {
                painter.rect_filled(band, 2.0, visuals.selection.bg_fill);
                visuals.selection.stroke.color
            } else {
                visuals.text_color()
            };
            let left = band.left() + row.depth as f32 * INDENT;
            if row.has_children {
                let centre = Pos2::new(left + INDENT / 2.0, band.center().y);
                painter.add(triangle(centre, self.expanded.contains(&row.id), ink));
            }
            let mut x = left + INDENT + 2.0;
            if let Some(glyph) = &row.glyph {
                let size = band.height() * 0.55;
                paint_glyph(painter, Pos2::new(x + size / 2.0, band.center().y), size, glyph);
                x += size + 5.0;
            }
            // A label wider than the row is cut with an ellipsis at the row's edge.
            let mut job = LayoutJob::simple(row.label.clone(), font.clone(), ink, (band.right() - x - 2.0).max(0.0));
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            job.wrap.overflow_character = Some(ELLIPSIS);
            let galley = painter.layout_job(job);
            if galley.elided {
                elided.insert(*index);
            }
            let at = Pos2::new(x, band.center().y - galley.size().y / 2.0);
            painter.galley(at, galley, ink);
        }
        if focused {
            let ring = match selected_slot {
                Some(slot) => row_rect(rect, row_h, slot),
                None => rect,
            };
            painter.rect_stroke(ring, 2.0, Stroke::new(2.0, visuals.selection.stroke.color), StrokeKind::Inside);
        }
        elided
    }

    /// The nodes for assistive technology: the tree, then one `TreeItem` per visible row, as its
    /// children.
    #[allow(clippy::too_many_arguments)]
    fn publish(&self, ui: &mut Ui, tree_id: Id, rect: Rect, row_h: f32, visible: &[usize], selected_slot: Option<usize>, elided: &HashSet<usize>) {
        let ctx = ui.ctx().clone();
        let sets = sibling_sets(self.rows);
        let row_ids: Vec<Id> = visible.iter().filter_map(|i| self.rows.get(*i)).map(|r| tree_id.with(&r.id)).collect();
        let active = selected_slot.and_then(|s| row_ids.get(s)).map(|id| NodeId(id.value()));
        let label = self.label.to_owned();
        ctx.accesskit_node_builder(tree_id, |node| {
            node.set_role(Role::Tree);
            node.set_label(label);
            if let Some(active) = active {
                node.set_active_descendant(active);
            }
        });
        // Rows hang from the tree node through a child ui with no node of its own.
        let rows = ui.new_child(UiBuilder::new().id_salt("webcraft-tree-rows").max_rect(rect).accessibility_parent(tree_id));
        for (slot, index) in visible.iter().enumerate() {
            let (Some(row), Some(id)) = (self.rows.get(*index), row_ids.get(slot)) else { continue };
            let band = row_rect(rect, row_h, slot);
            let response = rows.interact(band, *id, Sense::hover());
            if elided.contains(index) {
                response.on_hover_text(row.label.as_str());
            }
            let (position, size) = sets.get(*index).copied().unwrap_or((1, 1));
            let selected = selected_slot == Some(slot);
            let open = self.expanded.contains(&row.id);
            let text = row.label.clone();
            ctx.accesskit_node_builder(*id, |node| {
                node.set_role(Role::TreeItem);
                node.set_label(text);
                node.set_bounds(accesskit::Rect { x0: band.min.x.into(), y0: band.min.y.into(), x1: band.max.x.into(), y1: band.max.y.into() });
                node.set_level(row.depth + 1);
                node.set_selected(selected);
                node.add_action(accesskit::Action::Click);
                if row.has_children {
                    node.set_expanded(open);
                    node.add_action(if open { accesskit::Action::Collapse } else { accesskit::Action::Expand });
                }
                node.set_position_in_set(position);
                node.set_size_of_set(size);
            });
        }
    }
}

fn row_rect(rect: Rect, row_h: f32, slot: usize) -> Rect {
    let top = rect.top() + slot as f32 * row_h;
    Rect::from_min_max(Pos2::new(rect.left(), top), Pos2::new(rect.right(), top + row_h))
}

/// Draws a glyph of about `size` points across, centred on `centre`.
pub(crate) fn paint_glyph(painter: &egui::Painter, centre: Pos2, size: f32, glyph: &Glyph) {
    let r = size / 2.0;
    let colour = glyph.colour;
    let polygon = |sides: usize, turn: f32| -> Vec<Pos2> {
        (0..sides)
            .map(|i| {
                let angle = turn + std::f32::consts::TAU * i as f32 / sides as f32;
                centre + vec2(angle.cos(), angle.sin()) * r
            })
            .collect()
    };
    match glyph.shape {
        GlyphShape::Circle => {
            painter.circle_filled(centre, r, colour);
        }
        GlyphShape::Diamond => {
            painter.add(Shape::convex_polygon(polygon(4, 0.0), colour, Stroke::NONE));
        }
        GlyphShape::Square => {
            painter.rect_filled(Rect::from_center_size(centre, vec2(size * 0.9, size * 0.9)), 0.0, colour);
        }
        GlyphShape::Hexagon => {
            painter.add(Shape::convex_polygon(polygon(6, 0.0), colour, Stroke::NONE));
        }
        GlyphShape::Rounded => {
            painter.rect_filled(Rect::from_center_size(centre, vec2(size * 1.2, size * 0.8)), size * 0.3, colour);
        }
        GlyphShape::Double => {
            painter.circle_stroke(centre, r, Stroke::new(1.5, colour));
            painter.circle_filled(centre, r * 0.45, colour);
        }
        GlyphShape::Triangle => {
            painter.add(Shape::convex_polygon(polygon(3, -std::f32::consts::FRAC_PI_2), colour, Stroke::NONE));
        }
        GlyphShape::Pentagon => {
            painter.add(Shape::convex_polygon(polygon(5, -std::f32::consts::FRAC_PI_2), colour, Stroke::NONE));
        }
        GlyphShape::Lock => {
            painter.circle_stroke(centre - vec2(0.0, r * 0.3), r * 0.5, Stroke::new(1.5, colour));
            painter.rect_filled(Rect::from_center_size(centre + vec2(0.0, r * 0.3), vec2(size * 0.85, size * 0.55)), 1.0, colour);
        }
    }
}

/// A filled disclosure triangle: pointing right when closed, down when open.
fn triangle(centre: Pos2, open: bool, colour: Color32) -> Shape {
    let r = 4.5;
    let points = if open {
        vec![centre + vec2(-r, -r / 2.0), centre + vec2(r, -r / 2.0), centre + vec2(0.0, r * 0.75)]
    } else {
        vec![centre + vec2(-r / 2.0, -r), centre + vec2(-r / 2.0, r), centre + vec2(r * 0.75, 0.0)]
    };
    Shape::convex_polygon(points, colour, Stroke::NONE)
}

/// The index of the row's parent: the closest row above it with a smaller depth.
fn parent_of<K>(rows: &[Row<K>], index: usize) -> Option<usize> {
    let depth = rows.get(index)?.depth;
    (0..index).rev().find(|i| rows.get(*i).is_some_and(|r| r.depth < depth))
}

/// The indices of the rows to draw: those whose ancestors are all expanded.
fn visible_rows<K: Eq + Hash>(rows: &[Row<K>], expanded: &HashSet<K>) -> Vec<usize> {
    let mut out = Vec::with_capacity(rows.len());
    // The depth of the closed row whose descendants are being skipped.
    let mut hidden_below: Option<usize> = None;
    for (index, row) in rows.iter().enumerate() {
        if let Some(depth) = hidden_below {
            if row.depth > depth {
                continue;
            }
            hidden_below = None;
        }
        out.push(index);
        if row.has_children && !expanded.contains(&row.id) {
            hidden_below = Some(row.depth);
        }
    }
    out
}

/// For each row, its 1-based place among its siblings and how many siblings there are.
fn sibling_sets<K>(rows: &[Row<K>]) -> Vec<(usize, usize)> {
    let parents: Vec<Option<usize>> = (0..rows.len()).map(|i| parent_of(rows, i)).collect();
    let mut counts: std::collections::HashMap<Option<usize>, usize> = std::collections::HashMap::new();
    let mut places = Vec::with_capacity(rows.len());
    for parent in &parents {
        let count = counts.entry(*parent).or_insert(0);
        *count += 1;
        places.push(*count);
    }
    parents.iter().zip(places).map(|(parent, place)| (place, counts.get(parent).copied().unwrap_or(1))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u32, depth: usize, has_children: bool) -> Row<u32> {
        Row { id, depth, label: id.to_string(), has_children, glyph: None }
    }

    #[test]
    fn closed_rows_hide_their_descendants() {
        let rows = [row(0, 0, true), row(1, 1, true), row(2, 2, false), row(3, 1, false), row(4, 0, false)];
        let open: HashSet<u32> = [0, 1].into();
        assert_eq!(visible_rows(&rows, &open), [0, 1, 2, 3, 4]);
        let some: HashSet<u32> = [0].into();
        assert_eq!(visible_rows(&rows, &some), [0, 1, 3, 4]);
        assert_eq!(visible_rows(&rows, &HashSet::new()), [0, 4]);
    }

    #[test]
    fn siblings_are_counted_per_parent() {
        let rows = [row(0, 0, true), row(1, 1, false), row(2, 1, false), row(3, 0, false)];
        assert_eq!(sibling_sets(&rows), [(1, 2), (1, 2), (2, 2), (2, 2)]);
    }
}
