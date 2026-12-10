//! The node view (WC-13d2a, `docs/design.md` §19.3 and §19.4): the flow picked in the Backend list drawn as boxes and wires, laid
//! out by [`crate::node_layout`] and worked entirely by keyboard. It shares the middle column with the block view, behind the
//! "Nodes" toggle (and Ctrl+2).
//!
//! Each node is a box with its title (the kind's word, its mark and its id), its input sockets on the left, its output sockets
//! on the right and a control strip: one "in" at the top and one exit per port at the bottom. The trigger is a box of its own
//! at the far left, with the request's fields as its outputs. A data wire is a curve from an output to an input, coloured by
//! the kind with the kind's shape at its middle and its end; a control wire is a straight neutral line, drawn behind.
//!
//! The view is one focusable widget, as [`crate::blocks`] is, and the node, socket or exit that has the keyboard is its "active
//! descendant". Down and Up go along `next` and back, Left to a node that feeds data in and Right to one that reads it; Tab and
//! Shift+Tab step through the focused node's own sockets and exits and then leave the view. PageDown and PageUp visit every node
//! in the order a screen reader reads them (trigger, the nodes in run order, then the rest), so a node nothing goes to is
//! reachable too, and Home and End go to the first and the last. Enter on a node picks it, on an input lists what fits, on an
//! exit lists where it may go; Insert (or `/`) places a node, Delete lifts one. Every change is a backend command, so each is
//! one undo step and each refusal is a sentence in the status line. Nothing here is drag-only: dragging a node or a wire comes
//! with WC-13d2c.
//!
//! Scrolling pans, Ctrl and the wheel (or Ctrl and `=` and `-`) zoom between 50% and 200%, F fits the flow and Space with a drag
//! pans. When the cursor moves, the view pans to keep it in sight.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use egui::accesskit::{self, NodeId, Role};
use egui::epaint::CubicBezierShape;
use egui::{Color32, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, Vec2, vec2};
use webcraft_edit::{After, Command};
use webcraft_model::{FieldKind, Flow, Input, Node, NodeKind, Port, Site, TRIGGER, Trigger, Want, inputs_of, output_kind};

use crate::App;
use crate::backend_area::{Pick, field_glyph, kind_phrase, node_glyph, node_word, port_word, run_order};
use crate::flow_edit::{Asker, Fill, capital, describe, hat_text, outputs_of, source_label, wire_sources};
use crate::node_layout::{How, Who, layout};
use crate::services;
use crate::tr;
use crate::tree::{Glyph, GlyphShape, paint_glyph};

/// How far the view may zoom out and in.
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 2.0;
/// What each press of Ctrl and `=` or `-` multiplies the zoom by.
const ZOOM_STEP: f32 = 1.25;
/// The width of a node's box, the space between columns and between boxes in a column, and the margin round everything, at
/// 100%, in points.
const WIDTH: f32 = 250.0;
const GAP_X: f32 = 90.0;
const GAP_Y: f32 = 28.0;
const MARGIN: f32 = 24.0;
/// How far a message wire's stub leaves a box's edge, at 100%: less than the margin, so a trigger's stub stays in the view.
const STUB: f32 = 22.0;

/// A place the keyboard can be in the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    /// The trigger's box.
    Trigger,
    /// A node's box, by id.
    Node(String),
    /// An input socket: the node and the input.
    In(String, String),
    /// An output socket: the node (or [`TRIGGER`] for a request value) and the output.
    Out(String, String),
    /// An exit: the node and the port.
    Exit(String, Port),
    /// The message wire leaving a `Send` node, by the node's id (WC-26e).
    Message(String),
    /// The message wire entering a trigger, from the `Send` node of another flow: the flow and the node.
    Sender(String, String),
}

impl Hash for Stop {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Stop::Trigger => 0u8.hash(state),
            Stop::Node(n) => (1u8, n).hash(state),
            Stop::In(n, i) => (2u8, n, i).hash(state),
            Stop::Out(n, o) => (3u8, n, o).hash(state),
            Stop::Exit(n, p) => (4u8, n, p.word()).hash(state),
            Stop::Message(n) => (5u8, n).hash(state),
            Stop::Sender(f, n) => (6u8, f, n).hash(state),
        }
    }
}

impl Stop {
    /// Whose box this place is in.
    fn owner(&self) -> Who {
        match self {
            Stop::Trigger => Who::Trigger,
            Stop::Out(n, _) if n == TRIGGER => Who::Trigger,
            Stop::Node(n) | Stop::In(n, _) | Stop::Out(n, _) | Stop::Exit(n, _) | Stop::Message(n) => Who::Node(n.clone()),
            Stop::Sender(..) => Who::Trigger,
        }
    }

    /// The box itself.
    fn of(who: &Who) -> Stop {
        match who {
            Who::Trigger => Stop::Trigger,
            Who::Node(n) => Stop::Node(n.clone()),
        }
    }
}

/// Whether Ctrl (Cmd on a Mac) and `key` were pressed: a keyboard sends Ctrl with or without the `command` flag, so both are
/// taken.
pub(crate) fn chord(input: &mut egui::InputState, key: Key) -> bool {
    input.consume_key(Modifiers::COMMAND, key) || input.consume_key(Modifiers::CTRL, key)
}

/// What the node view remembers. It goes when another document opens (it lives in the Backend area's state).
pub(crate) struct NodesState {
    /// Where the keyboard is in the view.
    cursor: Option<Stop>,
    /// The list's pick the cursor last followed, so a pick made from the view doesn't move the cursor.
    followed: Option<Pick>,
    /// Give the view the keyboard this frame.
    focus: bool,
    /// Pan so the cursor is in sight this frame.
    reveal: bool,
    /// The flow the pan and the zoom are for: another flow starts at 100% from its top left.
    flow: Option<String>,
    zoom: f32,
    /// Where the content's origin is, from the view's top left, in screen points.
    offset: Vec2,
}

impl Default for NodesState {
    fn default() -> Self {
        Self { cursor: None, followed: None, focus: false, reveal: false, flow: None, zoom: 1.0, offset: Vec2::ZERO }
    }
}

impl NodesState {
    /// Puts the cursor on `stop` and pans to it.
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

/// What [`build`] works out about a box before it has a place: its title, mark, name for assistive technology, input and output
/// sockets, exits' ports and stubs.
type Parts = (String, Glyph, String, Vec<Pin>, Vec<Pin>, &'static [Port], Vec<StubSpec>);

/// A socket: a data input or output.
struct Pin {
    stop: Stop,
    label: String,
    /// What assistive technology reads: what it is and what it's wired to.
    name: String,
    /// The kind, in words.
    kind_words: String,
    glyph: Glyph,
    input: bool,
    centre: Pos2,
    rect: Rect,
}

/// The stub of a message wire (WC-26e): a dashed line leaving a `Send` node's right edge, or entering a trigger's left edge, with
/// the other end in words. A flow can only show itself, so the wire is a labelled stub and not a line across flows.
struct Stub {
    stop: Stop,
    /// "to orders › take_order", "from web › place_order", or that nobody takes the message.
    label: String,
    /// What assistive technology reads: the message, where it goes or comes from, and the service of this node.
    name: String,
    /// Whether the wire enters the box (a trigger's) and not leaves it (a `Send`'s).
    incoming: bool,
    /// Where the dashed line meets the box's edge.
    centre: Pos2,
    rect: Rect,
}

/// What [`build`] knows of a stub before the box has a place.
struct StubSpec {
    stop: Stop,
    label: String,
    name: String,
    incoming: bool,
}

/// An exit of a node.
struct Exit {
    stop: Stop,
    port: Port,
    name: String,
    centre: Pos2,
    rect: Rect,
}

/// A node's box, or the trigger's.
struct NodeBox {
    who: Who,
    how: How,
    stop: Stop,
    rect: Rect,
    title: String,
    glyph: Glyph,
    /// The name for assistive technology: what it is and what it reads.
    name: String,
    pins: Vec<Pin>,
    stubs: Vec<Stub>,
    exits: Vec<Exit>,
    /// The service, in words, as a small label above the title; only when the site has services.
    tag: Option<String>,
    /// The height of the tag's line, inside the title band (0 without a tag).
    tag_h: f32,
    /// Where control comes in: the top strip's dot. A trigger has none.
    entry: Option<Pos2>,
    /// Where control leaves a trigger, toward the node the flow starts at.
    start_from: Option<Pos2>,
    /// The height of the title band.
    band: f32,
}

impl NodeBox {
    /// The places in this box, in the order Tab visits them: the box, its inputs, its outputs, its exits.
    fn stops(&self) -> Vec<Stop> {
        let mut stops = vec![self.stop.clone()];
        stops.extend(self.pins.iter().filter(|p| p.input).map(|p| p.stop.clone()));
        stops.extend(self.pins.iter().filter(|p| !p.input).map(|p| p.stop.clone()));
        stops.extend(self.stubs.iter().map(|s| s.stop.clone()));
        stops.extend(self.exits.iter().map(|e| e.stop.clone()));
        stops
    }
}

struct Wire {
    from: Pos2,
    to: Pos2,
    glyph: Glyph,
}

/// The flow as boxes and wires, in content coordinates (100%, from the content's top left).
struct Geo {
    /// In the order a screen reader reads them: the trigger, the nodes in run order, then the rest.
    boxes: Vec<NodeBox>,
    heading: Option<(String, Rect)>,
    bounds: Rect,
    data: Vec<Wire>,
    control: Vec<(Pos2, Pos2)>,
}

impl Geo {
    fn box_of(&self, who: &Who) -> Option<&NodeBox> {
        self.boxes.iter().find(|b| &b.who == who)
    }

    fn stops(&self) -> impl Iterator<Item = Stop> + '_ {
        self.boxes.iter().flat_map(NodeBox::stops)
    }

    fn rect_of(&self, stop: &Stop) -> Option<Rect> {
        let b = self.box_of(&stop.owner())?;
        match stop {
            Stop::Trigger | Stop::Node(_) => Some(b.rect),
            Stop::In(..) | Stop::Out(..) => b.pins.iter().find(|p| &p.stop == stop).map(|p| p.rect),
            Stop::Exit(..) => b.exits.iter().find(|e| &e.stop == stop).map(|e| e.rect),
            Stop::Message(_) | Stop::Sender(..) => b.stubs.iter().find(|s| &s.stop == stop).map(|s| s.rect),
        }
    }

    fn pin(&self, stop: &Stop) -> Option<&Pin> {
        self.box_of(&stop.owner())?.pins.iter().find(|p| &p.stop == stop)
    }

    fn has(&self, stop: &Stop) -> bool {
        self.rect_of(stop).is_some()
    }
}

/// The kind of what a socket wants or holds, if it has one.
fn socket_kind(site: &Site, flow: &Flow, node: &Node, want: &Want, name: &str) -> Option<FieldKind> {
    match want {
        Want::Kind(k) | Want::Check(k) => Some(k.clone()),
        Want::AnyList => Some(FieldKind::List { of: Box::new(FieldKind::Text { max: 1 }) }),
        Want::Any => match node.inputs.get(name) {
            Some(Input::Wire { node: from, output }) => output_kind(site, flow, from, output),
            _ => None,
        },
    }
}

fn neutral(dark: bool) -> Glyph {
    let level = if dark { 0xB0 } else { 0x55 };
    Glyph { shape: GlyphShape::Circle, colour: Color32::from_gray(level) }
}

/// The nodes that read an output of `from`, as "Store › email" (the node and the input), in the flow's order. With `output`,
/// only those that read that one.
fn readers(flow: &Flow, from: &str, output: Option<&str>) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for node in &flow.nodes {
        for (input, value) in &node.inputs {
            if let Input::Wire { node: n, output: o } = value
                && n == from
                && output.is_none_or(|wanted| wanted == o)
            {
                found.push((node.id.clone(), input.clone()));
            }
        }
    }
    found
}

/// Every node and the trigger, in the order a screen reader reads them and PageDown visits them.
fn flat(flow: &Flow) -> Vec<Who> {
    let (reached, rest) = run_order(flow);
    let mut all = vec![Who::Trigger];
    all.extend(reached.into_iter().map(|n| Who::Node(n.id.clone())));
    all.extend(rest.into_iter().map(|n| Who::Node(n.id.clone())));
    all
}

/// Draws nothing: works out where everything goes. `row` is the height of one row of a box at 100%.
fn build(site: &Site, flow: &Flow, dark: bool, row: f32) -> Geo {
    let placed = layout(flow);
    let pad = 6.0;
    // A site with services puts each box's service above its title, in a line of its own.
    let tag_h = if services::split(site) { row * 0.8 } else { 0.0 };
    let band = row + 6.0 + tag_h;
    let head = if placed.not_run.is_some() { row + 4.0 } else { 0.0 };
    let mut boxes: HashMap<Who, NodeBox> = HashMap::new();
    let mut tops: HashMap<usize, f32> = HashMap::new();
    for place in &placed.places {
        let top = tops.entry(place.column).or_insert(MARGIN + head);
        let left = MARGIN + place.column as f32 * (WIDTH + GAP_X);
        let (title, glyph, name, inputs, outputs, ports, specs): Parts = match &place.who {
            Who::Trigger => {
                let outs = outputs_of(site, flow, TRIGGER);
                let pins = outs.iter().map(|o| out_pin(site, flow, TRIGGER, o, dark)).collect();
                let name = services::with_service(site, &flow.id, hat_text(flow));
                (format!("{} {}", tr("Trigger"), flow.id), neutral(dark), name, Vec::new(), pins, &[], trigger_stubs(site, flow))
            }
            Who::Node(id) => {
                let Some(node) = flow.node(id) else { continue };
                let described = describe(site, flow, node, dark);
                let sockets = inputs_of(&node.kind, &site.backend).unwrap_or_default();
                let ins = described
                    .slots
                    .iter()
                    .zip(&sockets)
                    .map(|(slot, socket)| {
                        let kind = socket_kind(site, flow, node, &socket.want, &socket.name);
                        let words = match &slot.fill {
                            Fill::Wire { text, .. } => format!("{} {}", tr("from"), text),
                            Fill::Literal(text) | Fill::Empty(text) => text.clone(),
                        };
                        Pin {
                            stop: Stop::In(id.clone(), slot.input.clone()),
                            label: slot.input.clone(),
                            name: services::with_service(site, &flow.id, format!("{} {}, {}", slot.input, tr("input"), words)),
                            kind_words: kind.as_ref().map_or_else(|| tr("any value").to_owned(), kind_phrase),
                            glyph: kind.as_ref().map_or_else(|| neutral(dark), |k| field_glyph(k, dark)),
                            input: true,
                            centre: Pos2::ZERO,
                            rect: Rect::NOTHING,
                        }
                    })
                    .collect();
                let outs = outputs_of(site, flow, id).iter().map(|o| out_pin(site, flow, id, o, dark)).collect();
                let name = services::with_service(site, &flow.id, described.name);
                (
                    format!("{} · {}", node_word(&node.kind), node.id),
                    node_glyph(&node.kind, dark),
                    name,
                    ins,
                    outs,
                    node.kind.ports(),
                    send_stub(site, flow, node),
                )
            }
        };
        // Stubs have rows of their own, below the sockets.
        let rows = inputs.len().max(outputs.len()) + specs.len();
        let is_node = matches!(place.who, Who::Node(_));
        let strip = if is_node { row } else { 0.0 };
        let exits_h = if ports.is_empty() { 0.0 } else { row };
        let height = band + strip + rows as f32 * row + exits_h + pad;
        let (inputs_len, outputs_len) = (inputs.len(), outputs.len());
        let rect = Rect::from_min_size(Pos2::new(left, *top), vec2(WIDTH, height));
        *top += height + GAP_Y;
        let first = rect.top() + band + strip;
        let mut pins = Vec::new();
        for (i, mut pin) in inputs.into_iter().enumerate() {
            let y = first + (i as f32 + 0.5) * row;
            pin.centre = Pos2::new(rect.left(), y);
            pin.rect = Rect::from_min_max(Pos2::new(rect.left() - 8.0, y - row / 2.0), Pos2::new(rect.center().x - 2.0, y + row / 2.0));
            pins.push(pin);
        }
        for (i, mut pin) in outputs.into_iter().enumerate() {
            let y = first + (i as f32 + 0.5) * row;
            pin.centre = Pos2::new(rect.right(), y);
            pin.rect = Rect::from_min_max(Pos2::new(rect.center().x + 2.0, y - row / 2.0), Pos2::new(rect.right() + 8.0, y + row / 2.0));
            pins.push(pin);
        }
        let mut stubs = Vec::new();
        for (i, spec) in specs.into_iter().enumerate() {
            let y = first + ((inputs_len.max(outputs_len) + i) as f32 + 0.5) * row;
            let (x, rect) = if spec.incoming {
                (rect.left(), Rect::from_min_max(Pos2::new(rect.left() - STUB, y - row / 2.0), Pos2::new(rect.right(), y + row / 2.0)))
            } else {
                (rect.right(), Rect::from_min_max(Pos2::new(rect.left(), y - row / 2.0), Pos2::new(rect.right() + STUB, y + row / 2.0)))
            };
            stubs.push(Stub { stop: spec.stop, label: spec.label, name: spec.name, incoming: spec.incoming, centre: Pos2::new(x, y), rect });
        }
        let stop = Stop::of(&place.who);
        let mut exits = Vec::new();
        let y = rect.bottom() - pad - row / 2.0;
        for (i, port) in ports.iter().enumerate() {
            let slot = WIDTH / ports.len() as f32;
            let x = rect.left() + slot * i as f32;
            let target = match &place.who {
                Who::Node(id) => flow.node(id).and_then(|n| n.next.get(port)).filter(|t| flow.node(t).is_some()),
                Who::Trigger => None,
            };
            let to = target.map_or_else(|| tr("goes nowhere").to_owned(), |t| format!("{} {}", tr("goes to"), capital(t)));
            let id = match &place.who {
                Who::Node(id) => id.clone(),
                Who::Trigger => String::new(),
            };
            exits.push(Exit {
                stop: Stop::Exit(id, *port),
                port: *port,
                name: format!("{} {}, {}", port_word(*port), tr("exit"), to),
                centre: Pos2::new(x + 12.0, y),
                rect: Rect::from_min_max(Pos2::new(x + 2.0, y - row / 2.0), Pos2::new(x + slot - 2.0, y + row / 2.0)),
            });
        }
        let entry = is_node.then(|| Pos2::new(rect.left(), rect.top() + band + row / 2.0));
        let start_from = matches!(place.who, Who::Trigger).then(|| Pos2::new(rect.right(), rect.top() + band / 2.0));
        boxes.insert(
            place.who.clone(),
            NodeBox {
                who: place.who.clone(),
                how: place.how,
                stop,
                rect,
                title,
                glyph,
                name,
                pins,
                stubs,
                exits,
                tag: (tag_h > 0.0).then(|| flow_tag(site, flow)),
                tag_h,
                entry,
                start_from,
                band,
            },
        );
    }

    // The wires: data from an output to an input, and control from an exit to the node it goes to.
    let mut data = Vec::new();
    let mut control = Vec::new();
    for node in &flow.nodes {
        let Some(user) = boxes.get(&Who::Node(node.id.clone())) else { continue };
        for (input, value) in &node.inputs {
            let Input::Wire { node: from, output } = value else { continue };
            let source = if from == TRIGGER { Who::Trigger } else { Who::Node(from.clone()) };
            let start = boxes.get(&source).and_then(|b| b.pins.iter().find(|p| p.stop == Stop::Out(from.clone(), output.clone())));
            let end = user.pins.iter().find(|p| p.stop == Stop::In(node.id.clone(), input.clone()));
            if let (Some(a), Some(b)) = (start, end) {
                data.push(Wire { from: a.centre, to: b.centre, glyph: a.glyph });
            }
        }
        for exit in &user.exits {
            let target = node.next.get(&exit.port).and_then(|t| boxes.get(&Who::Node(t.clone()))).and_then(|t| t.entry);
            if let Some(to) = target {
                control.push((Pos2::new(exit.centre.x, user.rect.bottom() - 2.0), to));
            }
        }
    }
    if let (Some(trigger), Some(start)) = (boxes.get(&Who::Trigger), flow.start.as_ref().and_then(|s| boxes.get(&Who::Node(s.clone()))))
        && let (Some(from), Some(to)) = (trigger.start_from, start.entry)
    {
        control.push((from, to));
    }

    let heading = placed.not_run.map(|column| {
        let left = MARGIN + column as f32 * (WIDTH + GAP_X);
        (tr("Not run").to_owned(), Rect::from_min_size(Pos2::new(left, MARGIN), vec2(WIDTH, row)))
    });
    let mut ordered: Vec<NodeBox> = Vec::new();
    for who in flat(flow) {
        if let Some(b) = boxes.remove(&who) {
            ordered.push(b);
        }
    }
    let mut bounds = Rect::from_min_size(Pos2::ZERO, vec2(2.0 * MARGIN, 2.0 * MARGIN));
    for b in &ordered {
        bounds = bounds.union(b.rect.expand(MARGIN));
    }
    if let Some((_, rect)) = &heading {
        bounds = bounds.union(rect.expand(MARGIN));
    }
    Geo { boxes: ordered, heading, bounds, data, control }
}

/// "Service orders": the small label above a box's title. `Flow` is the flow the box is in.
fn flow_tag(site: &Site, flow: &Flow) -> String {
    format!("{} {}", tr("Service"), services::flow_service(site, &flow.id).unwrap_or_default())
}

/// The message wire of a `Send` node: where its message goes, in words.
fn send_stub(site: &Site, flow: &Flow, node: &Node) -> Vec<StubSpec> {
    let NodeKind::Send { message } = &node.kind else { return Vec::new() };
    let (label, goes) = match services::receiver(site, message) {
        Some((taker, service)) => {
            let place = services::place_words(service, &taker.id);
            (format!("{} {place}", tr("to")), format!("{} {place}", tr("to")))
        }
        None => (tr("to nobody: no flow takes it").to_owned(), tr("nobody takes it").to_owned()),
    };
    let name = services::with_service(site, &flow.id, format!("{} {message}, {goes}", tr("Message wire")));
    vec![StubSpec { stop: Stop::Message(node.id.clone()), label, name, incoming: false }]
}

/// The message wires entering a message-triggered flow's trigger: one for each flow that sends its message, in words.
fn trigger_stubs(site: &Site, flow: &Flow) -> Vec<StubSpec> {
    let Trigger::Message { name: message, .. } = &flow.trigger else { return Vec::new() };
    let mut specs: Vec<StubSpec> = Vec::new();
    for sending in services::sendings(&site.backend).into_iter().filter(|s| s.message == *message) {
        if specs.iter().any(|s| matches!(&s.stop, Stop::Sender(f, _) if *f == sending.flow)) {
            continue;
        }
        let place = services::place_words(services::flow_service(site, &sending.flow), &sending.flow);
        let label = format!("{} {place}", tr("from"));
        let name = services::with_service(site, &flow.id, format!("{} {message}, {label}", tr("Message wire")));
        specs.push(StubSpec { stop: Stop::Sender(sending.flow, sending.node), label, name, incoming: true });
    }
    specs
}

/// An output socket of `node` (or of the trigger when `node` is [`TRIGGER`]).
fn out_pin(site: &Site, flow: &Flow, node: &str, output: &str, dark: bool) -> Pin {
    let flow_id = flow.id.as_str();
    let kind = output_kind(site, flow, node, output);
    let users = readers(flow, node, Some(output));
    let words = if users.is_empty() {
        tr("not used").to_owned()
    } else {
        let places: Vec<String> = users.iter().map(|(n, i)| source_label(n, i)).collect();
        format!("{} {}", tr("goes to"), places.join(", "))
    };
    Pin {
        stop: Stop::Out(node.to_owned(), output.to_owned()),
        label: output.to_owned(),
        name: services::with_service(site, flow_id, format!("{} {}, {}", output, tr("output"), words)),
        kind_words: kind.as_ref().map_or_else(|| tr("any value").to_owned(), kind_phrase),
        glyph: kind.as_ref().map_or_else(|| neutral(dark), |k| field_glyph(k, dark)),
        input: false,
        centre: Pos2::ZERO,
        rect: Rect::NOTHING,
    }
}

// -------------------------------------------------------------------------------------------
// Moving

/// The nodes `who` goes on to along `next`, in the order of its exits, with the exit each is at the end of.
fn successors(flow: &Flow, who: &Who) -> Vec<String> {
    match who {
        Who::Trigger => flow.start.iter().filter(|s| flow.node(s).is_some()).cloned().collect(),
        Who::Node(id) => flow
            .node(id)
            .map(|n| n.kind.ports().iter().filter_map(|p| n.next.get(p)).filter(|t| flow.node(t).is_some()).cloned().collect())
            .unwrap_or_default(),
    }
}

/// What goes to `who` along `next`: a node with an exit that does, else the trigger when the flow starts there.
fn predecessor(flow: &Flow, who: &Who) -> Option<Who> {
    let Who::Node(id) = who else { return None };
    flow.nodes
        .iter()
        .find(|n| n.next.values().any(|t| t == id))
        .map(|n| Who::Node(n.id.clone()))
        .or_else(|| (flow.start.as_deref() == Some(id.as_str())).then_some(Who::Trigger))
}

/// The nodes whose outputs go into `who`, as the trigger or ids, in the order of its inputs.
fn sources(flow: &Flow, who: &Who, input: Option<&str>) -> Vec<Who> {
    let Who::Node(id) = who else { return Vec::new() };
    let Some(node) = flow.node(id) else { return Vec::new() };
    let mut found: Vec<Who> = Vec::new();
    for (name, value) in &node.inputs {
        if input.is_some_and(|wanted| wanted != name) {
            continue;
        }
        if let Input::Wire { node: from, .. } = value {
            let source = if from == TRIGGER { Who::Trigger } else { Who::Node(from.clone()) };
            if (source == Who::Trigger || flow.node(from).is_some()) && !found.contains(&source) {
                found.push(source);
            }
        }
    }
    found
}

/// The nodes that read `who`'s outputs (or one output), in the flow's order.
fn users(flow: &Flow, who: &Who, output: Option<&str>) -> Vec<Who> {
    let from = match who {
        Who::Trigger => TRIGGER.to_owned(),
        Who::Node(id) => id.clone(),
    };
    let mut found: Vec<Who> = Vec::new();
    for (node, _) in readers(flow, &from, output) {
        let user = Who::Node(node);
        if !found.contains(&user) {
            found.push(user);
        }
    }
    found
}

fn words_of(who: &Who) -> String {
    match who {
        Who::Trigger => tr("the trigger").to_owned(),
        Who::Node(id) => capital(id),
    }
}

/// The first of `found` as a place, and a note naming the others when there are some.
fn first_of(found: &[Who], empty: &str) -> Result<(Stop, Option<String>), String> {
    let Some(first) = found.first() else { return Err(empty.to_owned()) };
    let rest: Vec<String> = found.iter().skip(1).map(words_of).collect();
    let note = (!rest.is_empty()).then(|| format!("{} {}", tr("Also:"), rest.join(", ")));
    Ok((Stop::of(first), note))
}

/// Where a key takes the cursor, and a note for the status line, or why it doesn't.
fn step(flow: &Flow, at: &Stop, key: Key) -> Result<(Stop, Option<String>), String> {
    let who = at.owner();
    let order = flat(flow);
    let index = order.iter().position(|w| *w == who).unwrap_or(0);
    let go = |to: Option<&Who>| to.map(|w| (Stop::of(w), None)).ok_or_else(String::new);
    match key {
        Key::ArrowDown => match at {
            Stop::Exit(node, port) => match flow.node(node).and_then(|n| n.next.get(port)).filter(|t| flow.node(t).is_some()) {
                Some(to) => Ok((Stop::Node(to.clone()), None)),
                None => Err(tr("This exit goes nowhere. Enter chooses where.").to_owned()),
            },
            _ => {
                let next: Vec<Who> = successors(flow, &who).into_iter().map(Who::Node).collect();
                first_of(
                    &next,
                    if who == Who::Trigger { tr("Nothing runs yet. Insert adds the first node.") } else { tr("Nothing runs after this node.") },
                )
            }
        },
        Key::ArrowUp => match at {
            Stop::Exit(node, _) => Ok((Stop::Node(node.clone()), None)),
            _ => predecessor(flow, &who)
                .map(|w| (Stop::of(&w), None))
                .ok_or_else(|| if who == Who::Trigger { String::new() } else { tr("Nothing goes to this node.").to_owned() }),
        },
        Key::ArrowLeft => {
            let input = if let Stop::In(_, input) = at { Some(input.as_str()) } else { None };
            first_of(
                &sources(flow, &who, input),
                if input.is_some() { tr("Nothing is wired to this input.") } else { tr("No data comes from another node.") },
            )
        }
        Key::ArrowRight => {
            let output = if let Stop::Out(_, output) = at { Some(output.as_str()) } else { None };
            first_of(
                &users(flow, &who, output),
                if output.is_some() { tr("Nothing reads this output.") } else { tr("No node reads this node's data.") },
            )
        }
        Key::Home => go(order.first()),
        Key::End => go(order.last()),
        Key::PageDown => go(order.get(index + 1)),
        Key::PageUp => go(index.checked_sub(1).and_then(|i| order.get(i))),
        _ => Err(String::new()),
    }
}

/// What a frame's keys and clicks asked for.
enum Act {
    Go(Stop),
    Pick(Stop),
    /// Enter on a message wire's stub: pick the flow at its other end.
    Follow(Stop),
    Wire(String, String),
    Exit(String, Port),
    Place(Stop),
    /// Lift this node, and put the cursor on this stop afterwards.
    Lift(String, Stop),
    Say(String),
}

/// The keys the view owns while it has the keyboard.
fn keys(ui: &mut Ui, geo: &Geo, flow: &Flow, at: &Stop, acts: &mut Vec<Act>) {
    let mut at = at.clone();
    for key in [Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::ArrowLeft, Key::ArrowRight] {
        while ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
            match step(flow, &at, key) {
                Ok((to, note)) => {
                    if to != at {
                        at = to.clone();
                        acts.push(Act::Go(to));
                    }
                    if let Some(note) = note {
                        acts.push(Act::Say(note));
                    }
                }
                Err(why) if !why.is_empty() => acts.push(Act::Say(why)),
                Err(_) => {}
            }
        }
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        acts.push(match &at {
            Stop::In(node, input) => Act::Wire(node.clone(), input.clone()),
            Stop::Exit(node, port) => Act::Exit(node.clone(), *port),
            Stop::Out(..) => Act::Say(geo.pin(&at).map(|p| p.name.clone()).unwrap_or_default()),
            Stop::Message(_) | Stop::Sender(..) => Act::Follow(at.clone()),
            other => Act::Pick(other.clone()),
        });
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Insert) || i.consume_key(Modifiers::NONE, Key::Slash)) {
        acts.push(Act::Place(at.clone()));
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
        acts.push(match &at {
            Stop::Node(node) => {
                // After a lift the cursor goes to what ran before it, or the trigger.
                let above = predecessor(flow, &Who::Node(node.clone())).map_or(Stop::Trigger, |w| Stop::of(&w));
                Act::Lift(node.clone(), above)
            }
            Stop::Trigger => Act::Say(tr("The trigger stays: it is the flow's trigger. Change it in the inspector.").to_owned()),
            _ => Act::Say(tr("Delete lifts a node. Move to the node you want to lift.").to_owned()),
        });
    }
}

// -------------------------------------------------------------------------------------------
// Drawing

/// Text starting at `x`, centred on `y`; returns where it ends.
fn put(painter: &egui::Painter, font: &FontId, y: f32, x: f32, text: &str, colour: Color32) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), colour);
    let width = galley.size().x;
    painter.galley(Pos2::new(x, y - galley.size().y / 2.0), galley, colour);
    x + width
}

/// Text ending at `x`.
fn put_right(painter: &egui::Painter, font: &FontId, y: f32, x: f32, text: &str, colour: Color32) {
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), colour);
    let width = galley.size().x;
    painter.galley(Pos2::new(x - width, y - galley.size().y / 2.0), galley, colour);
}

struct View {
    rect: Rect,
    zoom: f32,
    offset: Vec2,
}

impl View {
    fn at(&self, p: Pos2) -> Pos2 {
        self.rect.min + self.offset + p.to_vec2() * self.zoom
    }

    fn rect_at(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.at(r.min), self.at(r.max))
    }
}

fn paint(ui: &Ui, view: &View, geo: &Geo, cursor: Option<&Stop>, focused: bool, fh: f32) {
    let visuals = ui.visuals();
    let z = view.zoom;
    let font = FontId::proportional(fh * z);
    let clip = ui.clip_rect().intersect(view.rect);
    let painter = ui.painter().with_clip_rect(clip);
    let (ink, weak, strong) = (visuals.text_color(), visuals.weak_text_color(), visuals.strong_text_color());
    // Control wires are neutral and behind everything.
    for (from, to) in &geo.control {
        painter.line_segment([view.at(*from), view.at(*to)], Stroke::new(1.5 * z, weak));
    }
    for wire in &geo.data {
        let (a, b) = (view.at(wire.from), view.at(wire.to));
        let lead = ((b.x - a.x).abs() * 0.5).max(40.0 * z);
        let (c1, c2) = (a + vec2(lead, 0.0), b - vec2(lead, 0.0));
        let curve = CubicBezierShape::from_points_stroke([a, c1, c2, b], false, Color32::TRANSPARENT, Stroke::new(2.0 * z, wire.glyph.colour));
        painter.add(curve);
        // The kind's shape in the middle and at the end, so the colour is never the only sign.
        let middle = Pos2::new((a.x + 3.0 * c1.x + 3.0 * c2.x + b.x) / 8.0, (a.y + 3.0 * c1.y + 3.0 * c2.y + b.y) / 8.0);
        paint_glyph(&painter, middle, 9.0 * z, &wire.glyph);
        paint_glyph(&painter, b - vec2(9.0 * z, 0.0), 8.0 * z, &wire.glyph);
    }
    if let Some((text, rect)) = &geo.heading {
        let r = view.rect_at(*rect);
        put(&painter, &font, r.center().y, r.left(), text, strong);
        painter.line_segment([Pos2::new(r.left(), r.bottom()), Pos2::new(r.right(), r.bottom())], Stroke::new(1.0, weak));
    }
    for b in &geo.boxes {
        let r = view.rect_at(b.rect);
        if !r.expand(20.0 * z).intersects(clip) {
            continue;
        }
        let dim = if matches!(b.how, How::NotRun) { 0.6 } else { 1.0 };
        painter.rect_filled(r, 4.0 * z, visuals.extreme_bg_color);
        let band = Rect::from_min_size(r.min, vec2(r.width(), b.band * z));
        painter.rect_filled(band, 4.0 * z, b.glyph.colour.gamma_multiply(0.22 * dim));
        painter.rect_stroke(r, 4.0 * z, Stroke::new(1.0, weak), StrokeKind::Inside);
        {
            let inner = ui.painter().with_clip_rect(r.intersect(clip));
            // The service is a small line of its own above the title, in words.
            let title_y = band.bottom() - (b.band - b.tag_h) * z / 2.0;
            if let Some(tag) = &b.tag {
                let small = FontId::proportional(fh * 0.8 * z);
                put(&inner, &small, band.top() + b.tag_h * z / 2.0 + 2.0 * z, r.left() + 28.0 * z, tag, weak);
            }
            paint_glyph(&inner, Pos2::new(r.left() + 14.0 * z, title_y), 12.0 * z, &b.glyph);
            put(&inner, &font, title_y, r.left() + 28.0 * z, &b.title, strong);
            // A message wire's stub is labelled inside the box, on its own row, with its dashed line leaving the edge.
            for stub in &b.stubs {
                let at = view.at(stub.centre);
                if stub.incoming {
                    put(&inner, &font, at.y, at.x + 12.0 * z, &stub.label, ink);
                } else {
                    put_right(&inner, &font, at.y, at.x - 12.0 * z, &stub.label, ink);
                }
            }
            if let Some(entry) = b.entry {
                let at = view.at(entry);
                put(&inner, &font, at.y, at.x + 12.0 * z, tr("in"), weak);
            }
            for pin in &b.pins {
                let at = view.at(pin.centre);
                if pin.input {
                    put(&inner, &font, at.y, at.x + 12.0 * z, &pin.label, ink);
                } else {
                    put_right(&inner, &font, at.y, at.x - 12.0 * z, &pin.label, ink);
                }
            }
            for exit in &b.exits {
                let at = view.at(exit.centre);
                put(&inner, &font, at.y, at.x + 8.0 * z, port_word(exit.port), ink);
            }
        }
        // Control sockets are small neutral discs, ringed; data sockets wear their kind's shape and colour.
        if let Some(entry) = b.entry {
            let at = view.at(entry);
            painter.circle_filled(at, 4.0 * z, visuals.extreme_bg_color);
            painter.circle_stroke(at, 4.0 * z, Stroke::new(1.5 * z, weak));
        }
        for exit in &b.exits {
            let at = view.at(exit.centre);
            painter.circle_filled(at, 4.0 * z, visuals.extreme_bg_color);
            painter.circle_stroke(at, 4.0 * z, Stroke::new(1.5 * z, weak));
        }
        for pin in &b.pins {
            paint_glyph(&painter, view.at(pin.centre), 11.0 * z, &pin.glyph);
        }
        for stub in &b.stubs {
            let from = view.at(stub.centre);
            let to = from + vec2(if stub.incoming { -STUB } else { STUB } * z, 0.0);
            painter.extend(egui::Shape::dashed_line(&[from, to], Stroke::new(2.0 * z, weak), 5.0 * z, 3.0 * z));
            paint_glyph(&painter, to, 8.0 * z, &neutral(visuals.dark_mode));
        }
    }
    if let Some(stop) = cursor
        && let Some(rect) = geo.rect_of(stop)
    {
        let r = view.rect_at(rect);
        let stroke = if focused { Stroke::new(2.0, visuals.selection.stroke.color) } else { Stroke::new(1.0, weak) };
        painter.rect_stroke(r.expand(1.0), 3.0, stroke, StrokeKind::Outside);
    }
}

/// The nodes for assistive technology: the view as a group, then a group per box (the trigger's too) with a button per socket
/// and exit hanging from it, and a heading for the nodes not run.
fn publish(ui: &mut Ui, view_id: Id, label: &str, view: &View, geo: &Geo, cursor: Option<&Stop>) {
    let ctx = ui.ctx().clone();
    let id_of = |stop: &Stop| view_id.with(stop);
    let active = cursor.filter(|s| geo.has(s)).map(|s| NodeId(id_of(s).value()));
    let name = label.to_owned();
    ctx.accesskit_node_builder(view_id, |node| {
        node.set_role(Role::Group);
        node.set_label(name);
        node.set_bounds(accesskit::Rect {
            x0: view.rect.min.x.into(),
            y0: view.rect.min.y.into(),
            x1: view.rect.max.x.into(),
            y1: view.rect.max.y.into(),
        });
        if let Some(active) = active {
            node.set_active_descendant(active);
        }
    });
    let bounds = |r: Rect| accesskit::Rect { x0: r.min.x.into(), y0: r.min.y.into(), x1: r.max.x.into(), y1: r.max.y.into() };
    let one = |ui: &mut Ui, id: Id, parent: Id, role: Role, name: String, description: Option<String>, rect: Rect, stop: Option<&Stop>| {
        let holder = ui.new_child(UiBuilder::new().id_salt(("webcraft-nodes-holder", id)).max_rect(view.rect).accessibility_parent(parent));
        holder.interact(rect, id, Sense::hover());
        let selected = stop.is_some() && stop == cursor;
        let acts = stop.is_some();
        ctx.accesskit_node_builder(id, |node| {
            node.set_role(role);
            node.set_label(name);
            if let Some(description) = description {
                node.set_description(description);
            }
            node.set_bounds(bounds(rect));
            if acts {
                node.set_selected(selected);
                node.add_action(accesskit::Action::Click);
            }
        });
    };
    if let Some((text, rect)) = &geo.heading {
        let id = view_id.with("webcraft-nodes-heading");
        one(ui, id, view_id, Role::Heading, text.clone(), None, view.rect_at(*rect), None);
        ctx.accesskit_node_builder(id, |node| node.set_level(3));
    }
    for b in &geo.boxes {
        let box_id = id_of(&b.stop);
        one(ui, box_id, view_id, Role::Group, b.name.clone(), None, view.rect_at(b.rect), Some(&b.stop));
        for pin in &b.pins {
            one(ui, id_of(&pin.stop), box_id, Role::Button, pin.name.clone(), Some(pin.kind_words.clone()), view.rect_at(pin.rect), Some(&pin.stop));
        }
        for stub in &b.stubs {
            let help = tr("A message wire. Enter picks the flow at its other end.").to_owned();
            one(ui, id_of(&stub.stop), box_id, Role::Button, stub.name.clone(), Some(help), view.rect_at(stub.rect), Some(&stub.stop));
        }
        for exit in &b.exits {
            one(ui, id_of(&exit.stop), box_id, Role::Button, exit.name.clone(), None, view.rect_at(exit.rect), Some(&exit.stop));
        }
    }
}

/// The offset that puts the whole flow in view, and the zoom it needs: as large as fits, between the limits, centred when it
/// is smaller than the view and at the top left when it is not.
fn fit(bounds: Rect, area: Vec2) -> (f32, Vec2) {
    let zoom = (area.x / bounds.width()).min(area.y / bounds.height()).clamp(ZOOM_MIN, ZOOM_MAX);
    let spare = (area - bounds.size() * zoom).max(Vec2::ZERO) / 2.0;
    (zoom, spare - bounds.min.to_vec2() * zoom)
}

/// Moves `offset` the least that puts `target` (in view coordinates) inside `view`, with a margin.
fn bring_into_view(view: Rect, target: Rect, offset: Vec2) -> Vec2 {
    let margin = 12.0;
    let axis = |lo: f32, hi: f32, t_lo: f32, t_hi: f32| -> f32 {
        if t_hi - t_lo + 2.0 * margin > hi - lo || t_lo < lo + margin {
            lo + margin - t_lo
        } else if t_hi > hi - margin {
            hi - margin - t_hi
        } else {
            0.0
        }
    };
    offset + vec2(axis(view.left(), view.right(), target.left(), target.right()), axis(view.top(), view.bottom(), target.top(), target.bottom()))
}

// -------------------------------------------------------------------------------------------
// The column

impl App {
    /// The node view of the flow `flow_id`, in the middle column of the Backend area.
    pub(crate) fn nodes_view(&mut self, ui: &mut Ui, flow_id: String) {
        let ctx = ui.ctx().clone();
        let dark = ui.visuals().dark_mode;
        let fh = ui.text_style_height(&TextStyle::Body);
        let Some(flow) = self.doc.site().backend.flow(&flow_id) else { return };
        let geo = build(self.doc.site(), flow, dark, fh + 6.0);
        // The cursor follows what the list picks, and falls back to the trigger when its place is gone.
        let pick = self.backend.pick.clone();
        let state = &mut self.backend.nodes;
        if state.followed != pick {
            state.followed = pick.clone();
            state.cursor = Some(match &pick {
                Some(Pick::Node(_, n)) => Stop::Node(n.clone()),
                _ => Stop::Trigger,
            });
            state.reveal = true;
        }
        if state.flow.as_deref() != Some(flow_id.as_str()) {
            state.flow = Some(flow_id.clone());
            state.zoom = 1.0;
            state.offset = Vec2::ZERO;
            state.reveal = true;
        }
        if !state.cursor.as_ref().is_some_and(|s| geo.has(s)) {
            state.cursor = Some(Stop::Trigger);
        }
        let cursor = state.cursor.clone().unwrap_or(Stop::Trigger);
        let focus = std::mem::take(&mut state.focus);
        let reveal = std::mem::take(&mut state.reveal);
        let (mut zoom, mut offset) = (state.zoom, state.offset);
        let listening = self.lists_listening(&ctx);
        let label = format!("{} {}", tr("Nodes of"), flow_id);

        let size = ui.available_size();
        let size = vec2(if size.x.is_finite() { size.x.max(60.0) } else { 600.0 }, if size.y.is_finite() { size.y.max(60.0) } else { 400.0 });
        let (_, rect) = ui.allocate_space(size);
        let view_id = ui.scope_id().with("webcraft-nodes");
        let mut acts: Vec<Act> = Vec::new();
        let mut at = cursor.clone();

        // Tab and Shift+Tab step through the sockets and exits of the node that has the keyboard, then leave the view the way
        // they would leave any widget. egui hands them over only after the view asked for them, so leaving is done by hand.
        let mut leaving: Option<bool> = None;
        if listening && ui.memory(|m| m.has_focus(view_id)) {
            let presses: Vec<bool> = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } => Some(modifiers.shift),
                        _ => None,
                    })
                    .collect()
            });
            for back in presses {
                let list: Vec<Stop> = geo.box_of(&at.owner()).map(NodeBox::stops).unwrap_or_default();
                let here = list.iter().position(|s| *s == at).unwrap_or(0);
                let to = if back { here.checked_sub(1) } else { (here + 1 < list.len()).then_some(here + 1) };
                match to.and_then(|i| list.get(i)) {
                    Some(stop) => {
                        at = stop.clone();
                        acts.push(Act::Go(stop.clone()));
                    }
                    None => {
                        leaving = Some(back);
                        break;
                    }
                }
            }
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key: Key::Tab, .. })));
            if let Some(back) = leaving {
                let direction = if back { egui::FocusDirection::Previous } else { egui::FocusDirection::Next };
                ui.memory_mut(|m| m.move_focus(direction));
            }
        }

        let response = ui.interact(rect, view_id, Sense::click_and_drag());
        if focus {
            response.request_focus();
        }
        // While a menu or dialog uses the keys, the keyboard is on that: the view lets go of egui's focus and takes it back
        // afterwards, as the list does.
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
            let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, ..EventFilter::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(view_id, filter));
        }

        let flow = self.doc.site().backend.flow(&flow_id).cloned();
        let Some(flow) = flow else { return };
        if focused {
            keys(ui, &geo, &flow, &at, &mut acts);
        }

        // Zoom and fit. The keys zoom about the middle of the view, the wheel about the pointer.
        let mut said: Option<String> = None;
        let zoom_about = |zoom: &mut f32, offset: &mut Vec2, factor: f32, anchor: Pos2| {
            let to = (*zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
            let held = (anchor - rect.min - *offset) / *zoom;
            *zoom = to;
            *offset = anchor - rect.min - held * to;
        };
        if focused {
            let mut factor = 1.0;
            while ui.input_mut(|i| chord(i, Key::Equals) || chord(i, Key::Plus)) {
                factor *= ZOOM_STEP;
            }
            while ui.input_mut(|i| chord(i, Key::Minus)) {
                factor /= ZOOM_STEP;
            }
            if factor != 1.0 {
                zoom_about(&mut zoom, &mut offset, factor, rect.center());
                said = Some(format!("{} {}%", tr("Zoom"), (zoom * 100.0).round()));
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F)) {
                (zoom, offset) = fit(geo.bounds, rect.size());
                said = Some(format!("{} {}%", tr("Fitted the flow at"), (zoom * 100.0).round()));
            }
        }
        let hovered = ui.rect_contains_pointer(rect);
        if hovered {
            let wheel = ui.input(|i| i.zoom_delta());
            if wheel != 1.0 {
                let anchor = ui.input(|i| i.pointer.hover_pos()).unwrap_or_else(|| rect.center());
                zoom_about(&mut zoom, &mut offset, wheel, anchor);
            }
            let scroll = ui.input(|i| i.smooth_scroll_delta);
            if scroll != Vec2::ZERO {
                offset += scroll;
                ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
            }
        }
        // Space and a drag pans.
        if response.dragged() && ui.input(|i| i.key_down(Key::Space)) {
            offset += response.drag_delta();
        }
        if response.hovered() && ui.input(|i| i.key_down(Key::Space)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        // A click puts the cursor where it landed, the same as the keys would.
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let view = View { rect, zoom, offset };
            let hit = geo
                .stops()
                .filter_map(|s| geo.rect_of(&s).map(|r| (s, view.rect_at(r))))
                .filter(|(_, r)| r.contains(pos))
                .min_by(|a, b| (a.1.width() * a.1.height()).total_cmp(&(b.1.width() * b.1.height())));
            if let Some((stop, _)) = hit {
                acts.push(Act::Go(stop));
                response.request_focus();
            }
        }
        // So does an assistive technology's Click on a node, socket or exit.
        for stop in geo.stops() {
            let id = view_id.with(&stop);
            if ui.input(|i| i.has_accesskit_action_request(id, accesskit::Action::Click)) {
                acts.push(Act::Go(stop));
                ui.memory_mut(|m| m.request_focus(view_id));
            }
        }

        let shown = acts.iter().rev().find_map(|a| if let Act::Go(s) = a { Some(s.clone()) } else { None }).unwrap_or_else(|| cursor.clone());
        let moved = reveal || acts.iter().any(|a| matches!(a, Act::Go(_)));
        if moved && let Some(target) = geo.rect_of(&shown) {
            let view = View { rect, zoom, offset };
            offset = bring_into_view(rect, view.rect_at(target), offset);
        }
        let view = View { rect, zoom, offset };
        paint(ui, &view, &geo, Some(&shown), focused, fh);
        publish(ui, view_id, &label, &view, &geo, Some(&shown));
        {
            let state = &mut self.backend.nodes;
            state.zoom = zoom;
            state.offset = offset;
        }
        if let Some(text) = said {
            self.status = text;
        }
        for act in acts {
            self.nodes_act(&flow_id, act);
        }
    }

    /// Does what a key or a click asked for.
    fn nodes_act(&mut self, flow_id: &str, act: Act) {
        match act {
            Act::Go(stop) => self.backend.nodes.cursor = Some(stop),
            Act::Say(sentence) => self.status = sentence,
            Act::Pick(stop) => {
                let pick = match &stop {
                    Stop::Trigger => Pick::Flow(flow_id.to_owned()),
                    Stop::Node(node) => Pick::Node(flow_id.to_owned(), node.clone()),
                    _ => return,
                };
                self.status = match &pick {
                    Pick::Node(_, n) => format!("{} {n}", tr("Picked")),
                    _ => format!("{} {flow_id}", tr("Picked")),
                };
                self.backend.nodes.followed = Some(pick.clone());
                self.backend.pick = Some(pick);
                self.backend.reveal = true;
                self.backend.nodes.cursor = Some(stop);
            }
            Act::Follow(stop) => {
                let site = self.doc.site();
                let target = match &stop {
                    Stop::Message(node) => {
                        let message = site.backend.flow(flow_id).and_then(|f| f.node(node)).and_then(|n| match &n.kind {
                            NodeKind::Send { message } => Some(message.clone()),
                            _ => None,
                        });
                        match message.as_deref().and_then(|m| services::receiver(site, m)) {
                            Some((taker, _)) => Some(Pick::Flow(taker.id.clone())),
                            None => {
                                self.status = tr("No flow takes this message yet. Add a flow in the list whose trigger is a message with this name.")
                                    .to_owned();
                                None
                            }
                        }
                    }
                    Stop::Sender(flow, node) => Some(Pick::Node(flow.clone(), node.clone())),
                    _ => None,
                };
                if let Some(pick) = target {
                    // The wire was followed in the node view, so the flow at its other end is shown there too.
                    if let Pick::Flow(f) | Pick::Node(f, _) = &pick {
                        self.backend.show_in_nodes(f);
                    }
                    self.status = match &pick {
                        Pick::Node(f, n) => format!("{} {n} {} {f}", tr("Picked"), tr("of the flow")),
                        Pick::Flow(f) => format!("{} {f}", tr("Picked the flow")),
                        _ => String::new(),
                    };
                    self.backend.pick = Some(pick);
                    self.backend.reveal = true;
                }
            }
            Act::Wire(node, input) => {
                let sources = self.doc.site().backend.flow(flow_id).map(|f| wire_sources(f, &node)).unwrap_or_default();
                self.open_wire(Asker::Nodes, flow_id, &node, &input, sources);
            }
            Act::Exit(node, port) => self.open_exit(Asker::Nodes, flow_id, &node, port),
            Act::Place(stop) => {
                let port_of = |this: &Self, node: &str| match this.doc.site().backend.flow(flow_id).and_then(|f| f.node(node)).map(|n| &n.kind) {
                    Some(NodeKind::ForEach) => Port::Done,
                    Some(kind) => kind.ports().first().copied().unwrap_or(Port::Next),
                    None => Port::Next,
                };
                let after = match &stop {
                    Stop::Trigger => None,
                    Stop::Out(node, _) if node == TRIGGER => None,
                    Stop::Sender(..) => None,
                    Stop::Exit(node, port) => Some(After { node: node.clone(), port: *port }),
                    Stop::Node(node) | Stop::In(node, _) | Stop::Out(node, _) | Stop::Message(node) => {
                        Some(After { node: node.clone(), port: port_of(self, node) })
                    }
                };
                self.open_place(Asker::Nodes, flow_id, after);
            }
            Act::Lift(node, above) => {
                let done = format!("{} {node}", tr("Lifted"));
                if self.backend_apply(Command::LiftNode { flow: flow_id.to_owned(), node }, done) {
                    self.backend.nodes.go_to(above);
                }
            }
        }
    }
}
