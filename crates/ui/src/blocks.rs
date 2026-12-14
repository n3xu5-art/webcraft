//! The block view (WC-13d1a, `docs/design.md` §19.2 and §19.4): the flow picked in the Backend list, drawn top to bottom as a
//! Scratch-like stack and worked entirely by keyboard. It sits in the middle column of the Backend area, beside the list and
//! the inspector.
//!
//! The view is one focusable widget, as [`crate::tree`] is: Tab enters and leaves it, and the block or slot that has the
//! keyboard is its "active descendant". Up and Down move through the stack and into and out of a C-block's branches, Right
//! goes into a block's slots and Left comes back, Enter on a block picks it (for the list and the inspector), and Enter on a
//! slot lists what fits there. Insert (or `/`) places a block after the one that has the keyboard, Delete lifts it. Every
//! change is a backend command (`InsertNode`, `LiftNode`, `WireInput`), so each is one undo step and each refusal is a
//! sentence in the status line, which is a live region.
//!
//! The pointer can also drag a block to another place (WC-13d1b): while it drags, a line shows where the block would land, a
//! place that would be refused shows no line and the status line says why, Escape cancels, and the drop is one `MoveNode`, so
//! one undo step. Nothing here is drag-only: Delete and Insert do the same by keyboard.
//!
//! Which nodes the view shows: the ones a walk from the flow's start reaches, in run order, with an `If`'s `then` and `else`
//! and a `ForEach`'s `each` inside their block and a `ForEach`'s `done` going on below it. The nodes nothing goes to come
//! after a rule, "Not run", one block each: their own slots can be filled, and they can be lifted, but nothing is inserted
//! after one (its exits are not drawn).

use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use egui::accesskit::{self, NodeId, Role};
use egui::{Color32, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, vec2};
use webcraft_edit::{After, Command, Document};
use webcraft_model::{Flow, Node, NodeKind, Port, Site};

use crate::App;
use crate::backend_area::{Pick, node_glyph, port_word, run_order};
use crate::flow_edit::{Asker, Fill, describe, hat_text, wire_sources};
use crate::tr;
use crate::tree::{Glyph, paint_glyph};

/// How far each level of C-block is indented, in points.
const INDENT: f32 = 16.0;

/// A place the keyboard can be in the view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stop {
    /// The trigger hat. Insert here makes a new first block.
    Hat,
    /// A block, by node id.
    Block(String),
    /// A slot of a block: the node and the input.
    Slot(String, String),
    /// The line that heads one of a C-block's branches: the node and the exit. Insert here makes the branch's first block.
    Branch(String, Port),
}

impl Hash for Stop {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Stop::Hat => 0u8.hash(state),
            Stop::Block(n) => (1u8, n).hash(state),
            Stop::Slot(n, i) => (2u8, n, i).hash(state),
            Stop::Branch(n, p) => (3u8, n, p.word()).hash(state),
        }
    }
}

impl Stop {
    /// The node this place belongs to, if it is one.
    fn node(&self) -> Option<&str> {
        match self {
            Stop::Hat => None,
            Stop::Block(n) | Stop::Slot(n, _) | Stop::Branch(n, _) => Some(n),
        }
    }
}

/// What the block view remembers. It goes when another document opens (it lives in the Backend area's state).
#[derive(Default)]
pub(crate) struct BlocksState {
    /// Where the keyboard is in the view.
    cursor: Option<Stop>,
    /// The list's pick the cursor last followed, so a pick made from the view doesn't move the cursor.
    followed: Option<Pick>,
    /// Give the view the keyboard this frame.
    focus: bool,
    /// Scroll the cursor into view this frame.
    reveal: bool,
    /// The block the pointer is dragging, while it does.
    drag: Option<Drag>,
}

/// A block being dragged.
struct Drag {
    node: String,
    /// The place under the pointer last frame, and what a drop there would do: the place to put it after, or why not.
    over: Option<(Stop, Result<Option<After>, String>)>,
}

impl BlocksState {
    /// Puts the cursor on `stop` and scrolls to it.
    pub(crate) fn go_to(&mut self, stop: Stop) {
        self.cursor = Some(stop);
        self.reveal = true;
    }

    /// Gives the view the keyboard this frame.
    pub(crate) fn give_focus(&mut self) {
        self.focus = true;
    }
}

// -------------------------------------------------------------------------------------------
// What is drawn

enum What {
    Hat(String),
    Block { glyph: Glyph, summary: String },
    Slot { input: String, fill: Fill },
    Branch { port: Port, empty: bool },
    Rule(String),
    Text(String),
}

/// One row of the view, top to bottom.
struct Line {
    stop: Option<Stop>,
    depth: usize,
    /// The line whose accessibility node holds this one: a slot's block, a branch's C-block.
    parent: Option<usize>,
    what: What,
    /// The name for assistive technology: what it is and what it reads.
    name: String,
}

struct Builder<'a> {
    site: &'a Site,
    flow: &'a Flow,
    dark: bool,
    lines: Vec<Line>,
    seen: HashSet<String>,
}

impl<'a> Builder<'a> {
    fn push(&mut self, line: Line) -> usize {
        self.lines.push(line);
        self.lines.len() - 1
    }

    /// A block and its slots. Returns the block's line.
    fn block(&mut self, node: &Node, depth: usize) -> usize {
        let described = describe(self.site, self.flow, node, self.dark);
        let block = self.push(Line {
            stop: Some(Stop::Block(node.id.clone())),
            depth,
            parent: None,
            what: What::Block { glyph: node_glyph(&node.kind, self.dark), summary: described.summary },
            name: described.name,
        });
        for slot in described.slots {
            self.push(Line {
                stop: Some(Stop::Slot(node.id.clone(), slot.input.clone())),
                depth,
                parent: Some(block),
                what: What::Slot { input: slot.input, fill: slot.fill },
                name: slot.name,
            });
        }
        block
    }

    /// The blocks that run from `at`, each going on to its `next` (a `ForEach` to its `done`), with a C-block's branches inside.
    fn chain(&mut self, mut at: Option<&'a str>, depth: usize) {
        let flow = self.flow;
        while let Some(id) = at {
            if !self.seen.insert(id.to_owned()) {
                break;
            }
            let Some(node) = flow.node(id) else { break };
            let block = self.block(node, depth);
            at = match &node.kind {
                NodeKind::If { .. } => {
                    self.branch(node, Port::Then, depth, block);
                    self.branch(node, Port::Else, depth, block);
                    None
                }
                NodeKind::ForEach => {
                    self.branch(node, Port::Each, depth, block);
                    node.next.get(&Port::Done).map(String::as_str)
                }
                _ => node.next.get(&Port::Next).map(String::as_str),
            };
        }
    }

    fn branch(&mut self, node: &'a Node, port: Port, depth: usize, block: usize) {
        let target = node.next.get(&port).map(String::as_str).filter(|id| self.flow.node(id).is_some());
        let empty = target.is_none();
        let mut name = format!("{} {} {}", port_word(port), tr("of"), node.id);
        if empty {
            name = format!("{}, {}", name, tr("empty"));
        }
        self.push(Line {
            stop: Some(Stop::Branch(node.id.clone(), port)),
            depth: depth + 1,
            parent: Some(block),
            what: What::Branch { port, empty },
            name,
        });
        self.chain(target, depth + 1);
    }
}

/// The view of a flow, top to bottom.
fn build(site: &Site, flow: &Flow, dark: bool) -> Vec<Line> {
    let mut b = Builder { site, flow, dark, lines: Vec::new(), seen: HashSet::new() };
    let hat = hat_text(flow);
    b.push(Line { stop: Some(Stop::Hat), depth: 0, parent: None, what: What::Hat(hat.clone()), name: hat });
    if flow.start.is_none() {
        let text = tr("Nothing runs yet. Insert adds the first block.").to_owned();
        b.push(Line { stop: None, depth: 0, parent: None, what: What::Text(text.clone()), name: text });
    }
    b.chain(flow.start.as_deref(), 0);
    let (_, rest) = run_order(flow);
    let rest: Vec<&Node> = rest.into_iter().filter(|n| !b.seen.contains(&n.id)).collect();
    if !rest.is_empty() {
        let text = tr("Not run").to_owned();
        b.push(Line { stop: None, depth: 0, parent: None, what: What::Rule(text.clone()), name: text });
        for node in rest {
            b.block(node, 0);
        }
    }
    b.lines
}

// -------------------------------------------------------------------------------------------
// Moving

/// Where the arrow keys take the cursor, or why they don't.
fn step(lines: &[Line], at: &Stop, key: Key) -> Result<Stop, String> {
    let slots_of =
        |node: &str| -> Vec<&Stop> { lines.iter().filter_map(|l| l.stop.as_ref()).filter(|s| matches!(s, Stop::Slot(n, _) if n == node)).collect() };
    let places: Vec<&Stop> = lines.iter().filter_map(|l| l.stop.as_ref()).filter(|s| !matches!(s, Stop::Slot(..))).collect();
    // Inside a block's slots, Up and Down stay among them.
    let ring: Vec<&Stop> = match at {
        Stop::Slot(node, _) => slots_of(node),
        _ => places,
    };
    let here = ring.iter().position(|s| *s == at);
    let pick = |index: Option<usize>| index.and_then(|i| ring.get(i)).map(|s| (*s).clone()).ok_or_else(String::new);
    match key {
        Key::ArrowDown => pick(here.map(|i| (i + 1).min(ring.len().saturating_sub(1)))),
        Key::ArrowUp => pick(here.map(|i| i.saturating_sub(1))),
        Key::Home => pick(Some(0)),
        Key::End => pick(ring.len().checked_sub(1)),
        Key::ArrowRight => match at {
            Stop::Block(node) => slots_of(node).first().map(|s| (*s).clone()).ok_or_else(|| tr("This block has no slots.").to_owned()),
            _ => Err(String::new()),
        },
        Key::ArrowLeft => match at {
            Stop::Slot(node, _) => Ok(Stop::Block(node.clone())),
            _ => Err(String::new()),
        },
        _ => Err(String::new()),
    }
}

/// What a frame's keys and clicks asked for.
enum Act {
    Go(Stop),
    Pick(Stop),
    Wire(String, String),
    Place(Stop),
    /// Lift this node, and put the cursor on this stop afterwards.
    Lift(String, Stop),
    /// Move this node to this place (a drop).
    Move(String, Option<After>),
    Say(String),
}

/// The keys the view owns while it has the keyboard.
fn keys(ui: &mut Ui, lines: &[Line], at: &Stop) -> Vec<Act> {
    let mut acts = Vec::new();
    let mut at = at.clone();
    for key in [Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End, Key::ArrowLeft, Key::ArrowRight] {
        while ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
            match step(lines, &at, key) {
                Ok(to) => {
                    if to != at {
                        at = to.clone();
                        acts.push(Act::Go(to));
                    }
                }
                Err(why) if !why.is_empty() => acts.push(Act::Say(why)),
                Err(_) => {}
            }
        }
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        acts.push(match &at {
            Stop::Slot(node, input) => Act::Wire(node.clone(), input.clone()),
            other => Act::Pick(other.clone()),
        });
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Insert) || i.consume_key(Modifiers::NONE, Key::Slash)) {
        acts.push(Act::Place(at.clone()));
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
        acts.push(match &at {
            Stop::Block(node) => {
                // After a lift the cursor goes to the place above, or the hat.
                let places: Vec<&Stop> = lines.iter().filter_map(|l| l.stop.as_ref()).filter(|s| !matches!(s, Stop::Slot(..))).collect();
                let here = places.iter().position(|s| **s == at).unwrap_or(0);
                let above = here.checked_sub(1).and_then(|i| places.get(i)).map_or(Stop::Hat, |s| (*s).clone());
                Act::Lift(node.clone(), above)
            }
            Stop::Hat => Act::Say(tr("The hat stays: it is the flow's trigger. Change it in the inspector.").to_owned()),
            Stop::Slot(..) => Act::Say(tr("Delete lifts a block. Enter on a slot lists what fits there, with Clear.").to_owned()),
            Stop::Branch(..) => Act::Say(tr("Delete lifts a block. Move to the block you want to lift.").to_owned()),
        });
    }
    acts
}

// -------------------------------------------------------------------------------------------
// Dragging

/// Where a block dropped on `stop` goes: after the hat (the start), at a branch's top, or after a block (its slots count as
/// the block, and a `ForEach` goes on at its `done`).
fn place_after(flow: &Flow, stop: &Stop) -> Option<After> {
    match stop {
        Stop::Hat => None,
        Stop::Branch(node, port) => Some(After { node: node.clone(), port: *port }),
        Stop::Block(node) | Stop::Slot(node, _) => {
            let port = match flow.node(node).map(|n| &n.kind) {
                Some(NodeKind::ForEach) => Port::Done,
                _ => Port::Next,
            };
            Some(After { node: node.clone(), port })
        }
    }
}

/// The line under which the drop line for `stop` is drawn: the hat, a branch's head, or a block's last line (its slots, and for
/// a `ForEach` its `each` branch, since what follows it shows below that).
fn drop_line(lines: &[Line], stop: &Stop) -> Option<(usize, usize)> {
    let anchor = match stop {
        Stop::Slot(node, _) => Stop::Block(node.clone()),
        other => other.clone(),
    };
    let at = lines.iter().position(|l| l.stop.as_ref() == Some(&anchor))?;
    let depth = lines.get(at)?.depth;
    if !matches!(anchor, Stop::Block(_)) {
        let indent = if matches!(anchor, Stop::Branch(..)) { depth } else { 0 };
        return Some((at, indent));
    }
    let mut last = at;
    for (i, line) in lines.iter().enumerate().skip(at + 1) {
        if line.parent == Some(at) || line.depth > depth {
            last = i;
        } else {
            break;
        }
    }
    Some((last, depth))
}

/// Whether a drop of `node` on `stop` would leave it where it is: no line, and nothing said.
fn where_it_is(flow: &Flow, node: &str, stop: &Stop) -> bool {
    if stop.node() == Some(node) {
        return true;
    }
    match place_after(flow, stop) {
        None => flow.start.as_deref() == Some(node),
        Some(After { node: from, port }) => flow.node(&from).and_then(|n| n.next.get(&port)).map(String::as_str) == Some(node),
    }
}

/// What a drop of `node` on `stop` would do, tried on a copy of the site: the place, or the sentence that refuses it.
fn try_drop(site: &Site, flow_id: &str, node: &str, stop: &Stop) -> Result<Option<After>, String> {
    let after = site.backend.flow(flow_id).and_then(|flow| place_after(flow, stop));
    let mut copy = Document::new(site.clone());
    match copy.apply(Command::MoveNode { flow: flow_id.to_owned(), node: node.to_owned(), after: after.clone() }) {
        Ok(()) => Ok(after),
        Err(why) => Err(format!("{} {why}", tr("Can't move it there:"))),
    }
}

// -------------------------------------------------------------------------------------------
// Drawing

fn row_rect(rect: Rect, row_h: f32, index: usize) -> Rect {
    let top = rect.top() + index as f32 * row_h;
    Rect::from_min_max(Pos2::new(rect.left(), top), Pos2::new(rect.right(), top + row_h))
}

/// Text starting at `x`, centred in `band`; returns where it ends.
fn put(painter: &egui::Painter, font: &FontId, band: Rect, x: f32, text: &str, colour: Color32) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), colour);
    let width = galley.size().x;
    painter.galley(Pos2::new(x, band.center().y - galley.size().y / 2.0), galley, colour);
    x + width
}

fn paint(ui: &Ui, rect: Rect, row_h: f32, lines: &[Line], cursor: Option<&Stop>, focused: bool, drop: Option<(usize, usize)>) {
    let visuals = ui.visuals();
    let font = FontId::proportional(ui.text_style_height(&TextStyle::Body));
    let clip = ui.clip_rect();
    let painter = ui.painter().with_clip_rect(rect.intersect(clip));
    let (ink, weak) = (visuals.text_color(), visuals.weak_text_color());
    for (index, line) in lines.iter().enumerate() {
        let band = row_rect(rect, row_h, index);
        if !band.intersects(clip) {
            continue;
        }
        for level in 0..line.depth {
            let x = band.left() + level as f32 * INDENT + 6.0;
            painter.line_segment([Pos2::new(x, band.top()), Pos2::new(x, band.bottom())], Stroke::new(1.0, weak));
        }
        let left = band.left() + line.depth as f32 * INDENT;
        let body = Rect::from_min_max(Pos2::new(left + 2.0, band.top() + 1.0), Pos2::new(band.right() - 2.0, band.bottom() - 1.0));
        match &line.what {
            What::Hat(text) => {
                painter.rect_filled(body, 8.0, visuals.widgets.inactive.bg_fill);
                put(&painter, &font, band, left + 10.0, text, visuals.strong_text_color());
            }
            What::Block { glyph, summary } => {
                painter.rect_filled(body, 3.0, glyph.colour.gamma_multiply(0.22));
                painter.rect_filled(Rect::from_min_size(body.min, vec2(4.0, body.height())), 2.0, glyph.colour);
                paint_glyph(&painter, Pos2::new(body.left() + 16.0, band.center().y), 11.0, glyph);
                put(&painter, &font, band, body.left() + 28.0, summary, ink);
            }
            What::Slot { input, fill } => {
                let x = left + INDENT + 10.0;
                let end = put(&painter, &font, band, x, input, weak);
                let chip_left = end + 10.0;
                let (text, glyph, colour) = match fill {
                    Fill::Empty(word) => (word.as_str(), None, weak),
                    Fill::Literal(text) => (text.as_str(), None, ink),
                    Fill::Wire { text, glyph } => (text.as_str(), glyph.as_ref(), ink),
                };
                let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), colour);
                let lead = if glyph.is_some() { 20.0 } else { 8.0 };
                let chip = Rect::from_min_size(Pos2::new(chip_left, band.top() + 2.0), vec2(lead + galley.size().x + 8.0, band.height() - 4.0));
                let rounding = if matches!(fill, Fill::Wire { .. }) { 10.0 } else { 3.0 };
                painter.rect_filled(chip, rounding, visuals.extreme_bg_color);
                painter.rect_stroke(chip, rounding, Stroke::new(1.0, weak), StrokeKind::Inside);
                if let Some(glyph) = glyph {
                    paint_glyph(&painter, Pos2::new(chip.left() + 11.0, chip.center().y), 9.0, glyph);
                }
                painter.galley(Pos2::new(chip.left() + lead, band.center().y - galley.size().y / 2.0), galley, colour);
            }
            What::Branch { port, empty } => {
                painter.rect_filled(Rect::from_min_max(body.min, Pos2::new(body.left() + 4.0, body.bottom())), 2.0, weak);
                let end = put(&painter, &font, band, body.left() + 12.0, port_word(*port), visuals.strong_text_color());
                if *empty {
                    put(&painter, &font, band, end + 8.0, tr("empty"), weak);
                }
            }
            What::Rule(text) => {
                painter.line_segment([Pos2::new(band.left(), band.top() + 3.0), Pos2::new(band.right(), band.top() + 3.0)], Stroke::new(1.0, weak));
                put(&painter, &font, band, left + 2.0, text, visuals.strong_text_color());
            }
            What::Text(text) => {
                put(&painter, &font, band, left + 10.0, text, weak);
            }
        }
        if line.stop.is_some() && line.stop.as_ref() == cursor {
            let stroke = if focused { Stroke::new(2.0, visuals.selection.stroke.color) } else { Stroke::new(1.0, weak) };
            painter.rect_stroke(body, 3.0, stroke, StrokeKind::Inside);
        }
    }
    // Where a dragged block would land: a thick line with a notch at its start, so it doesn't rest on colour.
    if let Some((under, depth)) = drop {
        let band = row_rect(rect, row_h, under);
        let x = band.left() + depth as f32 * INDENT + 2.0;
        let y = band.bottom();
        let colour = visuals.selection.stroke.color;
        painter.line_segment([Pos2::new(x, y), Pos2::new(band.right() - 2.0, y)], Stroke::new(3.0, colour));
        painter.line_segment([Pos2::new(x, y - 5.0), Pos2::new(x, y + 5.0)], Stroke::new(3.0, colour));
    }
}

/// The nodes for assistive technology: the view as a group, then one node per line (a heading for the hat and the rule, a
/// group for a block and a branch, a button for a slot), a slot hanging from its block.
fn publish(ui: &mut Ui, view_id: Id, label: &str, rect: Rect, row_h: f32, lines: &[Line], cursor: Option<&Stop>) {
    let ctx = ui.ctx().clone();
    let id_of = |index: usize| -> Id {
        match lines.get(index).and_then(|l| l.stop.as_ref()) {
            Some(stop) => view_id.with(stop),
            None => view_id.with(("webcraft-blocks-line", index)),
        }
    };
    let active = lines.iter().position(|l| l.stop.is_some() && l.stop.as_ref() == cursor).map(|i| NodeId(id_of(i).value()));
    let name = label.to_owned();
    ctx.accesskit_node_builder(view_id, |node| {
        node.set_role(Role::Group);
        node.set_label(name);
        if let Some(active) = active {
            node.set_active_descendant(active);
        }
    });
    for (index, line) in lines.iter().enumerate() {
        let id = id_of(index);
        let parent = line.parent.map_or(view_id, id_of);
        let band = row_rect(rect, row_h, index);
        let holder = ui.new_child(UiBuilder::new().id_salt(("webcraft-blocks-holder", index)).max_rect(rect).accessibility_parent(parent));
        holder.interact(band, id, Sense::hover());
        let selected = line.stop.is_some() && line.stop.as_ref() == cursor;
        let (role, name, depth) = (
            match &line.what {
                What::Hat(_) | What::Rule(_) => Role::Heading,
                What::Block { .. } | What::Branch { .. } => Role::Group,
                What::Slot { .. } => Role::Button,
                What::Text(_) => Role::Label,
            },
            line.name.clone(),
            line.depth,
        );
        let acts = line.stop.is_some();
        ctx.accesskit_node_builder(id, |node| {
            node.set_role(role);
            node.set_label(name);
            node.set_bounds(accesskit::Rect { x0: band.min.x.into(), y0: band.min.y.into(), x1: band.max.x.into(), y1: band.max.y.into() });
            if matches!(role, Role::Heading) {
                node.set_level(3);
            } else {
                node.set_level(depth + 1);
            }
            if acts {
                node.set_selected(selected);
                node.add_action(accesskit::Action::Click);
            }
        });
    }
}

// -------------------------------------------------------------------------------------------
// The column

impl App {
    /// The block view of the flow `flow_id`, in the middle column of the Backend area.
    pub(crate) fn blocks_view(&mut self, ui: &mut Ui, flow_id: String) {
        let ctx = ui.ctx().clone();
        let dark = ui.visuals().dark_mode;
        let Some(flow) = self.doc.site().backend.flow(&flow_id) else { return };
        let lines = build(self.doc.site(), flow, dark);
        // The cursor follows what the list picks, and falls back to the hat when its place is gone.
        let pick = self.backend.pick.clone();
        if self.backend.blocks.followed != pick {
            self.backend.blocks.followed = pick.clone();
            self.backend.blocks.cursor = Some(match &pick {
                Some(Pick::Node(_, n)) => Stop::Block(n.clone()),
                _ => Stop::Hat,
            });
            self.backend.blocks.reveal = true;
        }
        let exists = |stop: &Stop| lines.iter().any(|l| l.stop.as_ref() == Some(stop));
        if !self.backend.blocks.cursor.as_ref().is_some_and(exists) {
            self.backend.blocks.cursor = Some(Stop::Hat);
        }
        let cursor = self.backend.blocks.cursor.clone().unwrap_or(Stop::Hat);
        let focus = std::mem::take(&mut self.backend.blocks.focus);
        let reveal = std::mem::take(&mut self.backend.blocks.reveal);
        let listening = self.lists_listening(&ctx);
        let label = format!("{} {}", tr("Blocks of"), flow_id);

        let acts = egui::ScrollArea::vertical()
            .id_salt("webcraft-blocks-scroll")
            .auto_shrink([false, false])
            // A drag in the view moves a block; the wheel and the bar scroll it.
            .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL | egui::scroll_area::ScrollSource::SCROLL_BAR)
            .show(ui, |ui| {
                let row_h = ui.text_style_height(&TextStyle::Body) + 2.0 * ui.spacing().button_padding.y;
                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), row_h * lines.len() as f32));
                let view_id = ui.scope_id().with("webcraft-blocks");
                let response = ui.interact(rect, view_id, Sense::click_and_drag());
                if focus {
                    response.request_focus();
                }
                // While a menu or dialog uses the keys, the keyboard is on that: the view lets go of egui's focus and takes it
                // back afterwards, as the list does.
                let held = view_id.with("held-for-others");
                let mut focused = response.has_focus();
                if !listening {
                    if focused {
                        ui.memory_mut(|m| m.surrender_focus(view_id));
                        ui.ctx().data_mut(|d| d.insert_temp(held, true));
                    }
                } else if ui.ctx().data_mut(|d| d.remove_temp::<bool>(held)).unwrap_or(false) {
                    response.request_focus();
                }
                focused = focused && listening;
                if focused {
                    let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..EventFilter::default() };
                    ui.memory_mut(|m| m.set_focus_lock_filter(view_id, filter));
                }
                let mut acts = Vec::new();
                if focused {
                    acts = keys(ui, &lines, &cursor);
                }
                // A click puts the cursor where it landed, the same as the keys would.
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    let slot = ((pos.y - rect.top()) / row_h).floor();
                    if slot >= 0.0
                        && let Some(stop) = lines.get(slot as usize).and_then(|l| l.stop.clone())
                    {
                        acts.push(Act::Go(stop));
                        response.request_focus();
                    }
                }
                // So does an assistive technology's Click on a block or slot.
                for line in &lines {
                    if let Some(stop) = &line.stop {
                        let id = view_id.with(stop);
                        if ui.input(|i| i.has_accesskit_action_request(id, accesskit::Action::Click)) {
                            acts.push(Act::Go(stop.clone()));
                            ui.memory_mut(|m| m.request_focus(view_id));
                        }
                    }
                }
                // A drag of a block: where it would land, a drop, or Escape.
                let row_at = |pos: Pos2| -> Option<Stop> {
                    let slot = ((pos.y - rect.top()) / row_h).floor();
                    if slot < 0.0 { None } else { lines.get(slot as usize).and_then(|l| l.stop.clone()) }
                };
                if response.drag_started()
                    && let Some(Stop::Block(node)) = ui.input(|i| i.pointer.press_origin()).and_then(row_at)
                {
                    self.backend.blocks.drag = Some(Drag { node: node.clone(), over: None });
                    acts.push(Act::Go(Stop::Block(node)));
                    response.request_focus();
                }
                let mut drop_at = None;
                if self.backend.blocks.drag.is_some() {
                    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                        self.backend.blocks.drag = None;
                        acts.push(Act::Say(tr("Move cancelled.").to_owned()));
                    } else if let Some(drag) = self.backend.blocks.drag.as_mut() {
                        let over = response.interact_pointer_pos().or_else(|| ui.input(|i| i.pointer.hover_pos())).and_then(row_at);
                        // A block over itself, or over the place it is in, stays where it is: no line, and nothing said.
                        let own = over
                            .as_ref()
                            .is_some_and(|stop| self.doc.site().backend.flow(&flow_id).is_none_or(|flow| where_it_is(flow, &drag.node, stop)));
                        let fresh = drag.over.as_ref().map(|(s, _)| s) != over.as_ref();
                        if fresh {
                            drag.over = match &over {
                                Some(stop) if !own => {
                                    let verdict = try_drop(self.doc.site(), &flow_id, &drag.node, stop);
                                    if let Err(why) = &verdict {
                                        acts.push(Act::Say(why.clone()));
                                    }
                                    Some((stop.clone(), verdict))
                                }
                                _ => None,
                            };
                        }
                        if let Some((stop, Ok(_))) = &drag.over {
                            drop_at = drop_line(&lines, stop);
                        }
                        if response.drag_stopped() {
                            if let Some((_, Ok(after))) = drag.over.take() {
                                acts.push(Act::Move(drag.node.clone(), after));
                            }
                            self.backend.blocks.drag = None;
                        }
                    }
                }
                let shown = acts.iter().rev().find_map(|a| if let Act::Go(s) = a { Some(s.clone()) } else { None }).unwrap_or_else(|| cursor.clone());
                paint(ui, rect, row_h, &lines, Some(&shown), focused, drop_at);
                publish(ui, view_id, &label, rect, row_h, &lines, Some(&shown));
                let moved = reveal || acts.iter().any(|a| matches!(a, Act::Go(_)));
                if moved && let Some(at) = lines.iter().position(|l| l.stop.as_ref() == Some(&shown)) {
                    ui.scroll_to_rect(row_rect(rect, row_h, at), None);
                }
                acts
            })
            .inner;
        for act in acts {
            self.blocks_act(&flow_id, act);
        }
    }

    /// Does what a key or a click asked for.
    fn blocks_act(&mut self, flow: &str, act: Act) {
        match act {
            Act::Go(stop) => self.backend.blocks.cursor = Some(stop),
            Act::Say(sentence) => self.status = sentence,
            Act::Pick(stop) => {
                let pick = match &stop {
                    Stop::Hat => Pick::Flow(flow.to_owned()),
                    other => match other.node() {
                        Some(node) => Pick::Node(flow.to_owned(), node.to_owned()),
                        None => return,
                    },
                };
                self.status = match &pick {
                    Pick::Node(_, n) => format!("{} {n}", tr("Picked")),
                    _ => {
                        let f = flow;
                        format!("{} {f}", tr("Picked"))
                    }
                };
                self.backend.blocks.followed = Some(pick.clone());
                self.backend.pick = Some(pick);
                self.backend.reveal = true;
                self.backend.blocks.cursor = Some(stop);
            }
            Act::Wire(node, input) => {
                let sources = self.doc.site().backend.flow(flow).map(|f| wire_sources(f, &node)).unwrap_or_default();
                self.open_wire(Asker::Blocks, flow, &node, &input, sources);
            }
            Act::Place(stop) => {
                let after = match &stop {
                    Stop::Hat => None,
                    Stop::Branch(node, port) => Some(After { node: node.clone(), port: *port }),
                    Stop::Block(node) | Stop::Slot(node, _) => {
                        let port = match self.doc.site().backend.flow(flow).and_then(|f| f.node(node)).map(|n| &n.kind) {
                            Some(NodeKind::ForEach) => Port::Done,
                            _ => Port::Next,
                        };
                        Some(After { node: node.clone(), port })
                    }
                };
                self.open_place(Asker::Blocks, flow, after);
            }
            Act::Move(node, after) => {
                let done = format!("{} {node}", tr("Moved"));
                if self.backend_apply(Command::MoveNode { flow: flow.to_owned(), node: node.clone(), after }, done) {
                    self.backend.blocks.cursor = Some(Stop::Block(node));
                    self.backend.blocks.reveal = true;
                }
            }
            Act::Lift(node, above) => {
                let done = format!("{} {node}", tr("Lifted"));
                if self.backend_apply(Command::LiftNode { flow: flow.to_owned(), node }, done) {
                    self.backend.blocks.cursor = Some(above);
                    self.backend.blocks.reveal = true;
                }
            }
        }
    }
}
