//! The block view (WC-13d1a, `docs/design.md` §19.2 and §19.4): the flow picked in the Backend list, drawn top to bottom as a
//! Scratch-like stack and worked entirely by keyboard. It sits in the middle column of the Backend area, beside the list and
//! the inspector.
//!
//! The view is one focusable widget, as [`crate::tree`] is: Tab enters and leaves it, and the block or slot that has the
//! keyboard is its "active descendant". Up and Down move through the stack and into and out of a C-block's branches, Right
//! goes into a block's slots and Left comes back, Enter on a block picks it (for the list and the inspector), and Enter on a
//! slot lists what fits there. Insert (or `/`) places a block after the one that has the keyboard, Delete lifts it. Every
//! change is a backend command (`InsertNode`, `LiftNode`, `WireInput`), so each is one undo step and each refusal is a
//! sentence in the status line, which is a live region. Nothing here is drag-only; a drag comes with WC-13d1b.
//!
//! Which nodes the view shows: the ones a walk from the flow's start reaches, in run order, with an `If`'s `then` and `else`
//! and a `ForEach`'s `each` inside their block and a `ForEach`'s `done` going on below it. The nodes nothing goes to come
//! after a rule, "Not run", one block each: their own slots can be filled, and they can be lifted, but nothing is inserted
//! after one (its exits are not drawn).

use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use egui::accesskit::{self, NodeId, Role};
use egui::{
    Color32, Context, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui, UiBuilder,
    vec2,
};
use webcraft_edit::{After, Command};
use webcraft_model::{
    Compare, Every, Flow, Input, Literal, Node, NodeKind, Port, Response, Site, TRIGGER, Trigger, ValueSource, Want, assignable, backend_ok,
    checkable, inputs_of, output_kind, trigger_fields,
};

use crate::App;
use crate::backend_area::{Making, Pick, field_glyph, kind_phrase, method_word, node_glyph, node_labels, node_of, port_word, run_order, suggest};
use crate::listbox::{Event as ListEvent, ListBox};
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
    dialog: Option<BlocksDialog>,
}

impl BlocksState {
    pub(crate) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }
}

enum BlocksDialog {
    Wire(WireDialog),
    Place(PlaceDialog),
}

/// The list of what fits a slot.
struct WireDialog {
    flow: String,
    node: String,
    input: String,
    /// What each row of the list wires: an output, or nothing (Clear).
    entries: Vec<(String, Option<Input>)>,
    active: usize,
    fresh: bool,
}

/// The search list of the node library.
struct PlaceDialog {
    flow: String,
    after: Option<After>,
    text: String,
    active: usize,
    fresh: bool,
    error: Option<String>,
}

// -------------------------------------------------------------------------------------------
// What is drawn

/// What fills a slot.
enum Fill {
    /// Nothing: "empty" for a required input, "not set" for the rest.
    Empty(String),
    Literal(String),
    /// Another node's output: a reporter chip, with the glyph of its kind.
    Wire {
        text: String,
        glyph: Option<Glyph>,
    },
}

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
    /// A block of the stack, as opposed to one of those nothing goes to.
    reached: bool,
}

/// "validate" as "Validate": a node's name as a reporter shows it.
fn capital(id: &str) -> String {
    let mut chars = id.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// "Validate › email": where a value comes from.
fn source_label(from: &str, output: &str) -> String {
    let who = if from == TRIGGER { tr("Request").to_owned() } else { capital(from) };
    format!("{} › {}", who, output)
}

fn literal_text(value: &Literal) -> String {
    match value {
        Literal::Bool(true) => tr("yes").to_owned(),
        Literal::Bool(false) => tr("no").to_owned(),
        Literal::Number(n) => n.to_string(),
        Literal::Text(text) => format!("“{}”", text),
    }
}

fn hat_text(flow: &Flow) -> String {
    match &flow.trigger {
        Trigger::Form => format!("{} {} {}", tr("When the"), flow.id, tr("form is sent")),
        Trigger::Request { method, path, .. } => format!("{} {} {} {}", tr("When"), method_word(*method), path, tr("is asked")),
        Trigger::Schedule { every } => {
            let word = match every {
                Every::Hour => tr("hour"),
                Every::Day => tr("day"),
                Every::Week => tr("week"),
            };
            format!("{} {}", tr("When it is time: every"), word)
        }
        Trigger::Message { name, .. } => format!("{} {} {}", tr("When the message"), name, tr("arrives")),
    }
}

/// What a block says it does, in a few words.
fn summary(kind: &NodeKind) -> String {
    match kind {
        NodeKind::Validate { .. } => tr("Validate").to_owned(),
        NodeKind::Store { collection: c } => format!("{} {c}", tr("Store into")),
        NodeKind::Get { collection: c } => format!("{} {c}", tr("Get from")),
        NodeKind::List { collection: c, .. } => format!("{} {c}", tr("List")),
        NodeKind::Respond { response } => match response {
            Response::Page { page: to } => format!("{} {to}", tr("Respond with the page")),
            Response::Redirect { to } => format!("{} {to}", tr("Respond with a redirect to")),
            Response::Json { .. } => tr("Respond with JSON").to_owned(),
        },
        NodeKind::Notify { subject } => {
            let name = subject;
            format!("{} {name}", tr("Notify the owner:"))
        }
        NodeKind::If { op } => {
            let how = match op {
                Compare::Eq => tr("left equals right"),
                Compare::Ne => tr("left differs from right"),
                Compare::Lt => tr("left is less than right"),
                Compare::Le => tr("left is at most right"),
                Compare::Gt => tr("left is more than right"),
                Compare::Ge => tr("left is at least right"),
            };
            format!("{} {}", tr("If"), how)
        }
        NodeKind::ForEach => tr("For each").to_owned(),
        NodeKind::Value { source } => match source {
            ValueSource::Literal { value, .. } => {
                let name = literal_text(value);
                format!("{} {name}", tr("Value:"))
            }
            ValueSource::Request { field: to } => format!("{} {to}", tr("Value from the request:")),
        },
    }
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
    fn block(&mut self, node: &Node, depth: usize, reached: bool) -> usize {
        let sockets = inputs_of(&node.kind, &self.site.backend).unwrap_or_default();
        let mut slots: Vec<(String, Fill, String)> = Vec::new();
        for socket in &sockets {
            let (fill, words) = match node.inputs.get(&socket.name) {
                Some(Input::Wire { node: from, output }) => {
                    let text = source_label(from, output);
                    let glyph = output_kind(self.site, self.flow, from, output).map(|k| field_glyph(&k, self.dark));
                    let words = format!("{} {}", tr("from"), text);
                    (Fill::Wire { text, glyph }, words)
                }
                Some(Input::Literal(value)) => {
                    let text = literal_text(value);
                    (Fill::Literal(text.clone()), text)
                }
                None => {
                    let word = if socket.required { tr("empty") } else { tr("not set") };
                    (Fill::Empty(word.to_owned()), word.to_owned())
                }
            };
            slots.push((socket.name.clone(), fill, format!("{} {}", socket.name, words)));
        }
        let what = summary(&node.kind);
        let name = if slots.is_empty() {
            what.clone()
        } else {
            let pieces: Vec<&str> = slots.iter().map(|(_, _, piece)| piece.as_str()).collect();
            format!("{}: {}", what, pieces.join(", "))
        };
        let block = self.push(Line {
            stop: Some(Stop::Block(node.id.clone())),
            depth,
            parent: None,
            what: What::Block { glyph: node_glyph(&node.kind, self.dark), summary: what },
            name,
            reached,
        });
        for (input, fill, name) in slots {
            self.push(Line {
                stop: Some(Stop::Slot(node.id.clone(), input.clone())),
                depth,
                parent: Some(block),
                what: What::Slot { input, fill },
                name,
                reached,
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
            let block = self.block(node, depth, true);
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
            reached: true,
        });
        self.chain(target, depth + 1);
    }
}

/// The view of a flow, top to bottom.
fn build(site: &Site, flow: &Flow, dark: bool) -> Vec<Line> {
    let mut b = Builder { site, flow, dark, lines: Vec::new(), seen: HashSet::new() };
    let hat = hat_text(flow);
    b.push(Line { stop: Some(Stop::Hat), depth: 0, parent: None, what: What::Hat(hat.clone()), name: hat, reached: true });
    if flow.start.is_none() {
        let text = tr("Nothing runs yet. Insert adds the first block.").to_owned();
        b.push(Line { stop: None, depth: 0, parent: None, what: What::Text(text.clone()), name: text, reached: true });
    }
    b.chain(flow.start.as_deref(), 0);
    let (_, rest) = run_order(flow);
    let rest: Vec<&Node> = rest.into_iter().filter(|n| !b.seen.contains(&n.id)).collect();
    if !rest.is_empty() {
        let text = tr("Not run").to_owned();
        b.push(Line { stop: None, depth: 0, parent: None, what: What::Rule(text.clone()), name: text, reached: true });
        for node in rest {
            b.block(node, 0, false);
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

fn paint(ui: &Ui, rect: Rect, row_h: f32, lines: &[Line], cursor: Option<&Stop>, focused: bool) {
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

/// The outputs a node has, by name: what a slot may be wired from.
fn outputs_of(site: &Site, flow: &Flow, node: &str) -> Vec<String> {
    if node == TRIGGER {
        return trigger_fields(site, flow).map(|fields| fields.into_iter().map(|f| f.name).collect()).unwrap_or_default();
    }
    let Some(n) = flow.node(node) else { return Vec::new() };
    match &n.kind {
        NodeKind::Validate { fields } => fields.iter().map(|f| f.name.clone()).collect(),
        NodeKind::Store { .. } => vec!["id".to_owned()],
        NodeKind::Get { collection } => {
            let mut names = vec!["id".to_owned()];
            names
                .extend(site.backend.collection(collection).map(|c| c.fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>()).unwrap_or_default());
            names
        }
        NodeKind::List { .. } => vec!["items".to_owned()],
        NodeKind::Value { .. } => vec!["value".to_owned()],
        NodeKind::ForEach => vec!["item".to_owned()],
        NodeKind::Respond { .. } | NodeKind::Notify { .. } | NodeKind::If { .. } => Vec::new(),
    }
}

/// The ids of the blocks that run before `node`: those above it in the stack, or every block of the stack for one that
/// isn't in it.
fn before(lines: &[Line], node: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in lines {
        if let Some(Stop::Block(id)) = &line.stop {
            if id == node {
                if line.reached {
                    return ids;
                }
                break;
            }
            if line.reached {
                ids.push(id.clone());
            }
        }
    }
    lines
        .iter()
        .filter(|l| l.reached)
        .filter_map(|l| match &l.stop {
            Some(Stop::Block(id)) if id != node => Some(id.clone()),
            _ => None,
        })
        .collect()
}

impl App {
    /// The middle column of the Backend area: the "Blocks" toggle and the view of the flow picked in the list.
    pub(crate) fn blocks_column(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // The only view in this slice; "Nodes" comes with WC-13d2.
        if ui.selectable_label(true, tr("Blocks")).clicked() {
            self.status = tr("Blocks is the only view so far.").to_owned();
        }
        let flow_id = match &self.backend.pick {
            Some(Pick::Flow(f) | Pick::Node(f, _)) => f.clone(),
            _ => {
                ui.label(tr("Pick a flow or a node of one in the list to see its blocks."));
                return;
            }
        };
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
            .show(ui, |ui| {
                let row_h = ui.text_style_height(&TextStyle::Body) + 2.0 * ui.spacing().button_padding.y;
                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), row_h * lines.len() as f32));
                let view_id = ui.scope_id().with("webcraft-blocks");
                let response = ui.interact(rect, view_id, Sense::click());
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
                let shown = acts.iter().rev().find_map(|a| if let Act::Go(s) = a { Some(s.clone()) } else { None }).unwrap_or_else(|| cursor.clone());
                paint(ui, rect, row_h, &lines, Some(&shown), focused);
                publish(ui, view_id, &label, rect, row_h, &lines, Some(&shown));
                let moved = reveal || acts.iter().any(|a| matches!(a, Act::Go(_)));
                if moved && let Some(at) = lines.iter().position(|l| l.stop.as_ref() == Some(&shown)) {
                    ui.scroll_to_rect(row_rect(rect, row_h, at), None);
                }
                acts
            })
            .inner;
        for act in acts {
            self.blocks_act(&flow_id, act, &lines);
        }
    }

    /// Does what a key or a click asked for.
    fn blocks_act(&mut self, flow: &str, act: Act, lines: &[Line]) {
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
            Act::Wire(node, input) => self.open_wire(flow, &node, &input, lines),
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
                self.backend.blocks.dialog =
                    Some(BlocksDialog::Place(PlaceDialog { flow: flow.to_owned(), after, text: String::new(), active: 0, fresh: true, error: None }));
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

    /// Enter on a slot: lists the outputs of what runs before it that fit, and Clear.
    fn open_wire(&mut self, flow_id: &str, node_id: &str, input: &str, lines: &[Line]) {
        let site = self.doc.site();
        let Some(flow) = site.backend.flow(flow_id) else { return };
        let Some(node) = flow.node(node_id) else { return };
        let Some(socket) = inputs_of(&node.kind, &site.backend).ok().and_then(|s| s.into_iter().find(|s| s.name == input)) else { return };
        let mut sources = vec![TRIGGER.to_owned()];
        sources.extend(before(lines, node_id));
        let mut trial = site.clone();
        let mut entries: Vec<(String, Option<Input>)> = Vec::new();
        for source in sources {
            for output in outputs_of(site, flow, &source) {
                let Some(kind) = output_kind(site, flow, &source, &output) else { continue };
                let fits = match &socket.want {
                    Want::Kind(to) => assignable(&kind, to),
                    Want::Check(to) => checkable(&kind, to),
                    Want::AnyList => matches!(kind, webcraft_model::FieldKind::List { .. }),
                    Want::Any => true,
                };
                if !fits {
                    continue;
                }
                // What the model's own checks say about it, so only what the document would accept is offered.
                let wire = Input::wire(&source, &output);
                let node_in_trial =
                    trial.backend.flows.iter_mut().find(|f| f.id == flow_id).and_then(|f| f.nodes.iter_mut().find(|n| n.id == node_id));
                if let Some(n) = node_in_trial {
                    n.inputs.insert(input.to_owned(), wire.clone());
                }
                if backend_ok(&trial).is_err() {
                    continue;
                }
                entries.push((format!("{} ({})", source_label(&source, &output), kind_phrase(&kind)), Some(wire)));
            }
        }
        let count = entries.len();
        entries.push((tr("Clear").to_owned(), None));
        self.status = if count == 1 { format!("{count} {}", tr("output fits")) } else { format!("{count} {}", tr("outputs fit")) };
        self.backend.blocks.dialog = Some(BlocksDialog::Wire(WireDialog {
            flow: flow_id.to_owned(),
            node: node_id.to_owned(),
            input: input.to_owned(),
            entries,
            active: 0,
            fresh: true,
        }));
    }

    /// The two questions the view asks, while there is one: what fills a slot, and what block to place.
    pub(crate) fn blocks_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.backend.blocks.dialog.take() else { return };
        let mut answer: Option<bool> = None;
        let site = self.doc.site().clone();
        egui::Modal::new(Id::unique("webcraft-blocks-dialog")).show(ctx, |ui| {
            let title = match &dialog {
                BlocksDialog::Wire(_) => tr("Fill the slot"),
                BlocksDialog::Place(_) => tr("Place a block"),
            };
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(false);
            }
            ui.heading(title);
            ui.add_space(4.0);
            match &mut dialog {
                BlocksDialog::Wire(wire) => {
                    ui.label(format!("{} {}", tr("Choose what goes into"), wire.input));
                    let labels: Vec<String> = wire.entries.iter().map(|(label, _)| label.clone()).collect();
                    for event in ListBox::new(tr("Fits here"), &labels, Some(wire.active)).request_focus(std::mem::take(&mut wire.fresh)).show(ui) {
                        match event {
                            ListEvent::Move(index) => wire.active = index,
                            ListEvent::Activate(index) => {
                                wire.active = index;
                                answer = Some(true);
                            }
                            ListEvent::Delete(_) | ListEvent::Shift(..) => {}
                        }
                    }
                }
                BlocksDialog::Place(place) => {
                    let entries = library();
                    // Up and Down choose in the list while the keyboard is in the search field.
                    let mut shift = 0i32;
                    while ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                        shift += 1;
                    }
                    while ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                        shift -= 1;
                    }
                    ui.label(tr("Type to search the blocks. Arrow keys choose, Enter places the block."));
                    let prompt = ui.label(tr("Search"));
                    let field = ui.add(TextEdit::singleline(&mut place.text).desired_width(320.0)).labelled_by(prompt.id);
                    if std::mem::take(&mut place.fresh) {
                        field.request_focus();
                    }
                    if field.changed() {
                        place.active = 0;
                        place.error = None;
                    }
                    let wanted = place.text.trim().to_lowercase();
                    let shown: Vec<&(usize, &'static str, String)> = entries
                        .iter()
                        .filter(|(_, group, label)| {
                            wanted.is_empty() || label.to_lowercase().contains(&wanted) || group.to_lowercase().contains(&wanted)
                        })
                        .collect();
                    let last = shown.len().saturating_sub(1) as i32;
                    place.active = (place.active as i32 + shift).clamp(0, last) as usize;
                    let rows: Vec<String> = shown.iter().map(|(_, group, label)| format!("{} ({})", label, group)).collect();
                    if rows.is_empty() {
                        ui.label(tr("No block matches."));
                    }
                    let mut enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    for event in ListBox::new(tr("Blocks to place"), &rows, Some(place.active)).show(ui) {
                        match event {
                            ListEvent::Move(index) => place.active = index,
                            ListEvent::Activate(index) => {
                                place.active = index;
                                enter = true;
                            }
                            ListEvent::Delete(_) | ListEvent::Shift(..) => {}
                        }
                    }
                    if let Some(error) = &place.error {
                        ui.label(RichText::new(error.as_str()).color(ui.visuals().error_fg_color));
                    }
                    if enter && answer.is_none() {
                        answer = Some(true);
                    }
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let button = if matches!(dialog, BlocksDialog::Wire(_)) { tr("Fill") } else { tr("Place") };
                if ui.button(button).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            None => self.backend.blocks.dialog = Some(dialog),
            Some(false) => {
                self.backend.blocks.focus = true;
                self.status = tr("Cancelled.").to_owned();
            }
            Some(true) => {
                match &mut dialog {
                    BlocksDialog::Wire(wire) => {
                        self.backend.blocks.focus = true;
                        let from = wire.entries.get(wire.active).and_then(|(_, input)| input.clone());
                        let done =
                            if from.is_some() { format!("{} {}", tr("Filled"), wire.input) } else { format!("{} {}", tr("Cleared"), wire.input) };
                        let command = Command::WireInput { flow: wire.flow.clone(), node: wire.node.clone(), input: wire.input.clone(), from };
                        self.backend_apply(command, done);
                    }
                    BlocksDialog::Place(place) => {
                        let wanted = place.text.trim().to_lowercase();
                        let entries = library();
                        let shown: Vec<&(usize, &'static str, String)> = entries
                            .iter()
                            .filter(|(_, group, label)| {
                                wanted.is_empty() || label.to_lowercase().contains(&wanted) || group.to_lowercase().contains(&wanted)
                            })
                            .collect();
                        let Some((kind, _, _)) = shown.get(place.active) else {
                            place.error = Some(tr("No block matches.").to_owned());
                            place.fresh = true;
                            self.status = tr("No block matches.").to_owned();
                            self.backend.blocks.dialog = Some(dialog);
                            return;
                        };
                        let id = suggest(&site, &Making::Node(place.flow.clone(), *kind));
                        match node_of(&site, *kind, &id) {
                            Ok(node) => {
                                let done = format!("{} {id}", tr("Placed"));
                                let command = Command::InsertNode { flow: place.flow.clone(), node, after: place.after.clone() };
                                if self.backend_apply(command, done) {
                                    self.backend.blocks.cursor = Some(Stop::Block(id));
                                    self.backend.blocks.reveal = true;
                                    self.backend.blocks.focus = true;
                                } else {
                                    // The refusal is in the status line; the keyboard goes back to the view where it was.
                                    self.backend.blocks.focus = true;
                                }
                            }
                            Err(why) => {
                                self.status = format!("{} {why}", tr("Couldn't place it:"));
                                self.backend.blocks.focus = true;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The node library as the palette groups it (`docs/design.md` §19.2): each kind's index in [`node_labels`], its group and its
/// name.
fn library() -> Vec<(usize, &'static str, String)> {
    let labels = node_labels();
    let pick = |kind: usize, group: &'static str| (kind, group, labels.get(kind).copied().unwrap_or_default().to_owned());
    vec![
        pick(0, tr("Data")),
        pick(1, tr("Data")),
        pick(2, tr("Data")),
        pick(3, tr("Data")),
        pick(8, tr("Data")),
        pick(6, tr("Logic")),
        pick(7, tr("Logic")),
        pick(4, tr("Respond")),
        pick(5, tr("Notify")),
    ]
}
