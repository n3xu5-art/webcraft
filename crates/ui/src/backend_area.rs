//! The Backend area (WC-13b2, `docs/design.md` §19.1): the site's collections and flows as a tree you walk by keyboard, and an
//! inspector for what is selected (`backend_inspector.rs`). Everything changes through the backend's commands (WC-13b1), so each
//! change is one undo step and each refusal is a sentence in the status line. The block and node views are WC-13d.
//!
//! The list is [`crate::tree`]: arrows move, Enter moves the keyboard to the inspector, F2 renames, Delete removes (the document
//! refuses while something uses it), Insert asks what to add and what to call it.

use std::collections::{HashMap, HashSet};

use egui::accesskit::Role;
use egui::{Color32, Context, Id, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};
use webcraft_edit::Command;
use webcraft_model::{Collection, Field, FieldKind, Flow, Method, Node, NodeKind, Port, Provider, ProviderKind, Response, Site, Trigger, name_ok};

use crate::App;
use crate::listbox::{Event as ListEvent, ListBox};
use crate::tr;
use crate::tree::{Event, Glyph, GlyphShape, Row, Tree};

/// A row of the list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Pick {
    Collections,
    Collection(String),
    Field(String, String),
    Flows,
    Flow(String),
    Node(String, String),
    /// The Sign-in group (WC-24d), and a provider in it by id.
    Providers,
    Provider(String),
    /// The Roles group, and a role in it by name.
    Roles,
    Role(String),
}

/// What the Backend area remembers. It is dropped when another document opens.
#[derive(Default)]
pub(crate) struct BackendState {
    /// The selected row.
    pub(crate) pick: Option<Pick>,
    /// The rows that are closed (everything is open until closed).
    closed: HashSet<Pick>,
    /// Give the list the keyboard this frame.
    pub(crate) focus: bool,
    /// Give the inspector's first control the keyboard this frame.
    pub(crate) focus_inspector: bool,
    /// Scroll the selected row into view this frame.
    pub(crate) reveal: bool,
    dialog: Option<Dialog>,
    /// The block view in the middle column (WC-13d1a).
    pub(crate) blocks: crate::blocks::BlocksState,
    /// The node view in the middle column (WC-13d2a).
    pub(crate) nodes: crate::nodes::NodesState,
    /// The view each flow was last shown in, for the session; a flow not here is shown in `idle_mode`.
    modes: HashMap<String, Mode>,
    /// The view chosen while no flow is picked, which a flow with no choice of its own is shown in.
    idle_mode: Mode,
    /// The question a view is asking: what fills a socket, where an exit goes, or which node to place.
    pub(crate) flow_dialog: Option<crate::flow_edit::FlowDialog>,
    /// What each inspector text field that applies when it is left is showing, by field.
    pub(crate) texts: HashMap<Id, String>,
}

impl BackendState {
    pub(crate) fn dialog_open(&self) -> bool {
        self.dialog.is_some() || self.flow_dialog.is_some()
    }
}

/// The two views of a flow (`docs/design.md` §19.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Blocks,
    Nodes,
}

enum Dialog {
    Add(AddDialog),
    Rename(RenameDialog),
}

/// What the Insert question can add.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Making {
    Collection,
    Field(String),
    /// A flow with the n-th kind of trigger.
    Flow(usize),
    /// A node of the n-th kind in this flow.
    Node(String, usize),
    /// A way to sign in (WC-24d): n3xu5's, which the inspector then changes.
    Provider,
    /// A role.
    Role,
}

struct AddDialog {
    choices: Vec<(&'static str, Making)>,
    active: usize,
    name: String,
    /// The name has been typed by hand, so it no longer follows the choice.
    touched: bool,
    fresh: bool,
    error: Option<String>,
}

struct RenameDialog {
    pick: Pick,
    name: String,
    fresh: bool,
    error: Option<String>,
}

// -------------------------------------------------------------------------------------------
// Kinds, in words, colours and shapes (`docs/design.md` §19.5)

/// The field kinds a person can choose, in the order of [`kind_index`].
pub(crate) fn kind_labels() -> [&'static str; 12] {
    [
        tr("Text"),
        tr("Long text"),
        tr("Email"),
        tr("Address"),
        tr("Number"),
        tr("Yes or no"),
        tr("Date"),
        tr("Date and time"),
        tr("Choice"),
        tr("Reference"),
        tr("List"),
        tr("Person"),
    ]
}

pub(crate) fn kind_index(kind: &FieldKind) -> usize {
    match kind {
        FieldKind::Text { .. } => 0,
        FieldKind::LongText { .. } => 1,
        FieldKind::Email => 2,
        FieldKind::Url => 3,
        FieldKind::Number { .. } => 4,
        FieldKind::Bool => 5,
        FieldKind::Date => 6,
        FieldKind::DateTime => 7,
        FieldKind::Choice { .. } => 8,
        FieldKind::Ref { .. } => 9,
        FieldKind::List { .. } => 10,
        FieldKind::Person => 11,
    }
}

/// A kind as a short phrase: "text", "reference to messages", "list of numbers".
pub(crate) fn kind_phrase(kind: &FieldKind) -> String {
    let word = kind_labels()[kind_index(kind)].to_lowercase();
    match kind {
        FieldKind::Ref { collection } => format!("{word} {} {collection}", tr("to")),
        FieldKind::List { of } => format!("{word} {} {}", tr("of"), kind_phrase(of)),
        _ => word,
    }
}

/// The shape and colour of a kind: a circle for text, a diamond for a number, a square for yes or no, a hexagon for a date, a
/// rounded bar for a reference, a ringed dot for a list and a pentagon for a person. The row's words say the kind too, so colour is never the only sign.
pub(crate) fn field_glyph(kind: &FieldKind, dark: bool) -> Glyph {
    let pick = |light: [u8; 3], bright: [u8; 3]| {
        let [r, g, b] = if dark { bright } else { light };
        Color32::from_rgb(r, g, b)
    };
    match kind {
        FieldKind::Text { .. } | FieldKind::LongText { .. } | FieldKind::Email | FieldKind::Url | FieldKind::Choice { .. } => {
            Glyph { shape: GlyphShape::Circle, colour: pick([0x1A, 0x5F, 0xB4], [0x7F, 0xB2, 0xF5]) }
        }
        FieldKind::Number { .. } => Glyph { shape: GlyphShape::Diamond, colour: pick([0xA0, 0x40, 0x00], [0xF0, 0xA0, 0x60]) },
        FieldKind::Bool => Glyph { shape: GlyphShape::Square, colour: pick([0x7A, 0x2E, 0x9E], [0xC9, 0x9B, 0xE8]) },
        FieldKind::Date | FieldKind::DateTime => Glyph { shape: GlyphShape::Hexagon, colour: pick([0x0B, 0x6B, 0x4F], [0x5F, 0xD0, 0xA8]) },
        FieldKind::Ref { .. } => Glyph { shape: GlyphShape::Rounded, colour: pick([0xA3, 0x19, 0x5B], [0xF0, 0x8C, 0xB8]) },
        FieldKind::List { .. } => Glyph { shape: GlyphShape::Double, colour: pick([0x4A, 0x4A, 0x4A], [0xC8, 0xC8, 0xC8]) },
        FieldKind::Person => Glyph { shape: GlyphShape::Pentagon, colour: pick([0x00, 0x6A, 0x7A], [0x6F, 0xD3, 0xE0]) },
    }
}

/// A node's mark: a triangle, coloured by the group the palette puts it in (§19.2): data, logic, response, notice.
pub(crate) fn node_glyph(kind: &NodeKind, dark: bool) -> Glyph {
    let pick = |light: [u8; 3], bright: [u8; 3]| {
        let [r, g, b] = if dark { bright } else { light };
        Color32::from_rgb(r, g, b)
    };
    let colour = match kind {
        NodeKind::Validate { .. } | NodeKind::Store { .. } | NodeKind::Get { .. } | NodeKind::List { .. } | NodeKind::Value { .. } => {
            pick([0x1A, 0x5F, 0xB4], [0x7F, 0xB2, 0xF5])
        }
        NodeKind::If { .. } | NodeKind::ForEach => pick([0x8A, 0x5A, 0x00], [0xE8, 0xC0, 0x60]),
        NodeKind::Respond { .. } => pick([0x0B, 0x6B, 0x4F], [0x5F, 0xD0, 0xA8]),
        NodeKind::Notify { .. } => pick([0xA3, 0x19, 0x5B], [0xF0, 0x8C, 0xB8]),
        NodeKind::Send { .. } => pick([0x5A, 0x3E, 0xA8], [0xB9, 0xA3, 0xF0]),
        // Code WebCraft can't see inside: the warning colour, as the rating's `X` is.
        NodeKind::Component { .. } => pick([0x9C, 0x2B, 0x1F], [0xF2, 0x8B, 0x7E]),
    };
    Glyph { shape: GlyphShape::Triangle, colour }
}

/// The node kinds' words, in the order of `webcraft_model::NODE_KINDS`. A person can add the first ten; a `Component` has no place in
/// the editor until WC-27d, so no menu lists it.
pub(crate) fn node_labels() -> [&'static str; 11] {
    [
        tr("Validate"),
        tr("Store"),
        tr("Get"),
        tr("List"),
        tr("Respond"),
        tr("Notify"),
        tr("If"),
        tr("For each"),
        tr("Value"),
        tr("Send"),
        tr("Component"),
    ]
}

/// The word for a node's kind, as the list says it.
pub(crate) fn node_word(kind: &NodeKind) -> &'static str {
    let at = match kind {
        NodeKind::Validate { .. } => 0,
        NodeKind::Store { .. } => 1,
        NodeKind::Get { .. } => 2,
        NodeKind::List { .. } => 3,
        NodeKind::Respond { .. } => 4,
        NodeKind::Notify { .. } => 5,
        NodeKind::If { .. } => 6,
        NodeKind::ForEach => 7,
        NodeKind::Value { .. } => 8,
        NodeKind::Send { .. } => 9,
        NodeKind::Component { .. } => 10,
    };
    node_labels()[at]
}

pub(crate) fn trigger_labels() -> [&'static str; 4] {
    [tr("A form is sent"), tr("A request arrives"), tr("A schedule"), tr("A message")]
}

pub(crate) fn trigger_index(trigger: &Trigger) -> usize {
    match trigger {
        Trigger::Form => 0,
        Trigger::Request { .. } => 1,
        Trigger::Schedule { .. } => 2,
        Trigger::Message { .. } => 3,
    }
}

pub(crate) fn port_word(port: Port) -> &'static str {
    match port {
        Port::Next => tr("next"),
        Port::Then => tr("then"),
        Port::Else => tr("else"),
        Port::Each => tr("each"),
        Port::Done => tr("done"),
    }
}

pub(crate) fn method_word(method: Method) -> &'static str {
    match method {
        Method::Get => tr("GET"),
        Method::Post => tr("POST"),
        Method::Put => tr("PUT"),
        Method::Delete => tr("DELETE"),
    }
}

fn trigger_of(index: usize, id: &str) -> Trigger {
    match index {
        0 => Trigger::Form,
        1 => Trigger::Request { method: Method::Post, path: format!("/{id}"), fields: Vec::new() },
        2 => Trigger::Schedule { every: webcraft_model::Every::Day },
        _ => Trigger::Message { name: id.to_owned(), fields: Vec::new() },
    }
}

// -------------------------------------------------------------------------------------------
// The rows

/// The nodes of a flow in the order they run, from the start, each exit in turn; then those no exit reaches, which the list marks.
pub(crate) fn run_order(flow: &Flow) -> (Vec<&Node>, Vec<&Node>) {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut reached: Vec<&Node> = Vec::new();
    let mut todo: Vec<&str> = flow.start.iter().map(String::as_str).collect();
    todo.reverse();
    while let Some(id) = todo.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(node) = flow.node(id) else { continue };
        reached.push(node);
        let mut exits: Vec<&str> = node.next.values().map(String::as_str).collect();
        exits.reverse();
        todo.extend(exits);
    }
    let rest = flow.nodes.iter().filter(|n| !seen.contains(n.id.as_str())).collect();
    (reached, rest)
}

fn rows_of(site: &Site, dark: bool) -> Vec<Row<Pick>> {
    let backend = &site.backend;
    let plain = |id: Pick, depth: usize, label: String, has_children: bool| Row { id, depth, label, has_children, glyph: None };
    let mut rows = vec![plain(Pick::Collections, 0, tr("Collections").to_owned(), !backend.collections.is_empty())];
    for c in &backend.collections {
        rows.push(plain(Pick::Collection(c.name.clone()), 1, c.name.clone(), !c.fields.is_empty()));
        for f in &c.fields {
            let mut label = format!("{}: {}", f.name, kind_phrase(&f.kind));
            if f.required {
                label.push_str(", ");
                label.push_str(tr("required"));
            }
            rows.push(Row {
                id: Pick::Field(c.name.clone(), f.name.clone()),
                depth: 2,
                label,
                has_children: false,
                glyph: Some(field_glyph(&f.kind, dark)),
            });
        }
    }
    rows.push(plain(Pick::Flows, 0, tr("Flows").to_owned(), !backend.flows.is_empty()));
    for flow in &backend.flows {
        let label = format!("{}: {}", flow.id, trigger_labels()[trigger_index(&flow.trigger)].to_lowercase());
        rows.push(plain(Pick::Flow(flow.id.clone()), 1, label, !flow.nodes.is_empty()));
        let (reached, rest) = run_order(flow);
        for (node, unreached) in reached.into_iter().map(|n| (n, false)).chain(rest.into_iter().map(|n| (n, true))) {
            let mut label = format!("{}: {}", node.id, node_word(&node.kind).to_lowercase());
            if unreached {
                label.push_str(", ");
                label.push_str(tr("not reached"));
            }
            rows.push(Row {
                id: Pick::Node(flow.id.clone(), node.id.clone()),
                depth: 2,
                label,
                has_children: false,
                glyph: Some(node_glyph(&node.kind, dark)),
            });
        }
    }
    rows.push(plain(Pick::Providers, 0, tr("Sign-in").to_owned(), !backend.auth.is_empty()));
    for p in &backend.auth {
        rows.push(plain(Pick::Provider(p.id.clone()), 1, format!("{}, {}", p.label, crate::signin::kind_word(&p.kind)), false));
    }
    rows.push(plain(Pick::Roles, 0, tr("Roles").to_owned(), !backend.roles.is_empty()));
    for role in &backend.roles {
        rows.push(plain(Pick::Role(role.clone()), 1, role.clone(), false));
    }
    rows
}

/// Whether the row is still there.
fn exists(site: &Site, pick: &Pick) -> bool {
    let backend = &site.backend;
    match pick {
        Pick::Collections | Pick::Flows => true,
        Pick::Collection(c) => backend.collection(c).is_some(),
        Pick::Field(c, f) => backend.collection(c).is_some_and(|c| c.field(f).is_some()),
        Pick::Flow(f) => backend.flow(f).is_some(),
        Pick::Node(f, n) => backend.flow(f).is_some_and(|f| f.node(n).is_some()),
        Pick::Providers | Pick::Roles => true,
        Pick::Provider(id) => backend.auth.iter().any(|p| p.id == *id),
        Pick::Role(name) => backend.roles.contains(name),
    }
}

/// The row that holds this one, for when it goes.
fn parent_of(pick: &Pick) -> Option<Pick> {
    match pick {
        Pick::Collections | Pick::Flows | Pick::Providers | Pick::Roles => None,
        Pick::Provider(_) => Some(Pick::Providers),
        Pick::Role(_) => Some(Pick::Roles),
        Pick::Collection(_) => Some(Pick::Collections),
        Pick::Field(c, _) => Some(Pick::Collection(c.clone())),
        Pick::Flow(_) => Some(Pick::Flows),
        Pick::Node(f, _) => Some(Pick::Flow(f.clone())),
    }
}

/// A name that no `taken` has: `base`, else `base2`, `base3` and so on.
fn fresh_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_owned();
    }
    (2..).map(|n| format!("{base}{n}")).find(|name| !taken(name)).unwrap_or_else(|| base.to_owned())
}

/// A starting name for what is being made.
pub(crate) fn suggest(site: &Site, making: &Making) -> String {
    let backend = &site.backend;
    match making {
        Making::Collection => fresh_name("collection", |n| backend.collection(n).is_some()),
        Making::Field(c) => fresh_name("field", |n| backend.collection(c).is_some_and(|c| c.field(n).is_some())),
        Making::Flow(_) => fresh_name("flow", |n| backend.flow(n).is_some()),
        Making::Provider => fresh_name("provider", |n| backend.auth.iter().any(|p| p.id == n)),
        Making::Role => fresh_name("role", |n| backend.roles.iter().any(|r| r == n)),
        Making::Node(f, kind) => {
            let base = ["validate", "store", "get", "list", "respond", "notify", "if", "foreach", "value"].get(*kind).copied().unwrap_or("node");
            fresh_name(base, |n| backend.flow(f).is_some_and(|f| f.node(n).is_some()))
        }
    }
}

/// A new node of the n-th kind, with settings that are valid on this site, or why there are none.
pub(crate) fn node_of(site: &Site, kind: usize, id: &str) -> Result<Node, String> {
    let first_collection = || site.backend.collections.first().map(|c| c.name.clone()).ok_or_else(|| tr("Add a collection first.").to_owned());
    let kind = match kind {
        0 => NodeKind::Validate { fields: Vec::new() },
        1 => NodeKind::Store { collection: first_collection()? },
        2 => NodeKind::Get { collection: first_collection()? },
        3 => NodeKind::List { collection: first_collection()?, filter: None, limit: 20 },
        4 => NodeKind::Respond { response: Response::Page { page: site.pages.first().map(|p| p.slug.clone()).unwrap_or_default() } },
        5 => NodeKind::Notify { subject: tr("A message from the site").to_owned() },
        6 => NodeKind::If { op: webcraft_model::Compare::Eq },
        7 => NodeKind::ForEach,
        9 => NodeKind::Send {
            message: site
                .backend
                .flows
                .iter()
                .find_map(|f| match &f.trigger {
                    Trigger::Message { name, .. } => Some(name.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| "message".to_owned()),
        },
        _ => NodeKind::Value {
            source: webcraft_model::ValueSource::Literal { kind: FieldKind::Text { max: 100 }, value: webcraft_model::Literal::Text(String::new()) },
        },
    };
    Ok(Node::new(id, kind))
}

impl App {
    /// The Backend area's contents: the list on the left, the inspector on the right.
    pub(crate) fn backend_panel(&mut self, ui: &mut Ui) {
        if let Some(pick) = self.backend.pick.clone()
            && !exists(self.doc.site(), &pick)
        {
            let mut fallback = parent_of(&pick);
            while let Some(p) = fallback.clone().filter(|p| !exists(self.doc.site(), p)) {
                fallback = parent_of(&p);
            }
            self.backend.pick = fallback;
        }
        ui.columns(3, |columns| {
            let [list, blocks, inspector] = columns else { return };
            self.backend_list(list);
            self.middle_column(blocks);
            self.backend_inspector(inspector);
        });
    }

    /// The middle column: the "Blocks" and "Nodes" toggles (Ctrl+1 and Ctrl+2 too) and the view of the flow picked in the list.
    fn middle_column(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let flow_id = match &self.backend.pick {
            Some(Pick::Flow(f) | Pick::Node(f, _)) => Some(f.clone()),
            _ => None,
        };
        let mode = flow_id.as_ref().and_then(|f| self.backend.modes.get(f)).copied().unwrap_or(self.backend.idle_mode);
        let mut chosen: Option<Mode> = None;
        // While a menu or a dialog uses the keys, these are not ours.
        if self.lists_listening(&ctx) {
            if ctx.input_mut(|i| crate::nodes::chord(i, Key::Num1)) {
                chosen = Some(Mode::Blocks);
                self.backend.blocks.give_focus();
            }
            if ctx.input_mut(|i| crate::nodes::chord(i, Key::Num2)) {
                chosen = Some(Mode::Nodes);
                self.backend.nodes.give_focus();
            }
        }
        ui.horizontal(|ui| {
            if ui.selectable_label(mode == Mode::Blocks, tr("Blocks")).clicked() {
                chosen = Some(Mode::Blocks);
            }
            if ui.selectable_label(mode == Mode::Nodes, tr("Nodes")).clicked() {
                chosen = Some(Mode::Nodes);
            }
        });
        let mode = match chosen {
            Some(to) if to != mode => {
                match &flow_id {
                    Some(f) => {
                        self.backend.modes.insert(f.clone(), to);
                    }
                    None => self.backend.idle_mode = to,
                }
                self.status = if to == Mode::Blocks { tr("Showing the blocks.") } else { tr("Showing the nodes.") }.to_owned();
                to
            }
            _ => mode,
        };
        let Some(flow_id) = flow_id else {
            ui.label(tr("Pick a flow or a node of one in the list to see it."));
            return;
        };
        match mode {
            Mode::Blocks => self.blocks_view(ui, flow_id),
            Mode::Nodes => self.nodes_view(ui, flow_id),
        }
    }

    fn backend_list(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let rows = rows_of(self.doc.site(), ui.visuals().dark_mode);
        let expanded: HashSet<Pick> = rows.iter().filter(|r| r.has_children && !self.backend.closed.contains(&r.id)).map(|r| r.id.clone()).collect();
        let focus = std::mem::take(&mut self.backend.focus);
        let reveal = std::mem::take(&mut self.backend.reveal);
        let listening = self.lists_listening(&ctx);
        let selected = self.backend.pick.clone();
        let events = ScrollArea::vertical()
            .id_salt("webcraft-backend-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Tree::new(tr("Backend list"), &rows, selected.as_ref(), &expanded)
                    .reveal_selected(reveal)
                    .request_focus(focus)
                    .listening(listening)
                    .show(ui)
            })
            .inner;
        for event in events {
            self.backend_event(event);
        }
    }

    fn backend_event(&mut self, event: Event<Pick>) {
        match event {
            Event::Select(pick) => {
                self.backend.pick = Some(pick);
                self.backend.reveal = true;
            }
            Event::Expand(pick) => {
                self.backend.closed.remove(&pick);
            }
            Event::Collapse(pick) => {
                self.backend.closed.insert(pick);
            }
            Event::Activate(pick) => {
                self.backend.pick = Some(pick.clone());
                if matches!(pick, Pick::Collections | Pick::Flows) {
                    self.status = tr("Choose a collection or a flow to see its settings.").to_owned();
                } else if matches!(pick, Pick::Providers | Pick::Roles) {
                    self.status = tr("Choose a provider or a role to see its settings.").to_owned();
                } else {
                    self.backend.focus_inspector = true;
                }
            }
            Event::Delete(pick) => self.backend_remove(&pick),
            Event::Rename(pick) => self.backend_rename(pick),
            Event::Insert(pick) => self.backend_add(Some(pick)),
            Event::Shift(..) => {}
        }
    }

    /// Applies a backend command and says what it did, or why not. `true` when it was applied.
    pub(crate) fn backend_apply(&mut self, command: Command, done: String) -> bool {
        match self.doc.apply(command) {
            Ok(()) => {
                self.status = done;
                true
            }
            Err(why) => {
                self.status = format!("{} {why}", tr("Couldn't change the backend:"));
                false
            }
        }
    }

    fn backend_remove(&mut self, pick: &Pick) {
        let (command, what) = match pick {
            Pick::Collections | Pick::Flows => {
                self.status = tr("Choose a collection, a field, a flow or a node to remove.").to_owned();
                return;
            }
            Pick::Providers | Pick::Roles => {
                self.status = tr("Choose a provider or a role to remove.").to_owned();
                return;
            }
            Pick::Provider(id) => {
                let command = Command::RemoveProvider { id: id.clone() };
                let done = crate::signin::said(self.doc.site(), &command).unwrap_or_default();
                (command, done)
            }
            Pick::Role(name) => {
                let command = Command::RemoveRole { name: name.clone() };
                let done = crate::signin::said(self.doc.site(), &command).unwrap_or_default();
                (command, done)
            }
            Pick::Collection(c) => (Command::RemoveCollection { name: c.clone() }, format!("{} {c}", tr("Removed the collection"))),
            Pick::Field(c, f) => (Command::RemoveField { collection: c.clone(), name: f.clone() }, format!("{} {f}", tr("Removed the field"))),
            Pick::Flow(f) => (Command::RemoveFlow { id: f.clone() }, format!("{} {f}", tr("Removed the flow"))),
            Pick::Node(f, n) => (Command::RemoveNode { flow: f.clone(), node: n.clone() }, format!("{} {n}", tr("Removed the node"))),
        };
        if self.backend_apply(command, what) {
            self.backend.pick = parent_of(pick);
            self.backend.reveal = true;
        }
    }

    fn backend_rename(&mut self, pick: Pick) {
        let name = match &pick {
            Pick::Collection(c) => c.clone(),
            Pick::Field(_, f) => f.clone(),
            Pick::Flow(_) | Pick::Node(..) => {
                self.status = tr("A flow or a node keeps the name it was given: remove it and add another to change it.").to_owned();
                return;
            }
            Pick::Provider(id) => id.clone(),
            Pick::Role(name) => name.clone(),
            Pick::Collections | Pick::Flows => {
                self.status = tr("Choose a collection or a field to rename.").to_owned();
                return;
            }
            Pick::Providers | Pick::Roles => {
                self.status = tr("Choose a provider or a role to rename.").to_owned();
                return;
            }
        };
        self.backend.dialog = Some(Dialog::Rename(RenameDialog { pick, name, fresh: true, error: None }));
    }

    /// Insert: asks what to add where the selection is, and what to call it.
    fn backend_add(&mut self, at: Option<Pick>) {
        let nodes = |f: &String| (0..10).map(|i| (node_labels()[i], Making::Node(f.clone(), i))).collect::<Vec<_>>();
        let flows = || (0..4).map(|i| (trigger_labels()[i], Making::Flow(i))).collect::<Vec<_>>();
        let choices: Vec<(&'static str, Making)> = match &at {
            Some(Pick::Collections) => vec![(tr("A collection"), Making::Collection)],
            Some(Pick::Collection(c) | Pick::Field(c, _)) => {
                vec![(tr("A field"), Making::Field(c.clone())), (tr("A collection"), Making::Collection)]
            }
            Some(Pick::Flows) => flows(),
            Some(Pick::Flow(f) | Pick::Node(f, _)) => nodes(f).into_iter().chain(flows()).collect(),
            Some(Pick::Providers | Pick::Provider(_)) => vec![(tr("A way to sign in"), Making::Provider)],
            Some(Pick::Roles | Pick::Role(_)) => vec![(tr("A role"), Making::Role)],
            None => vec![(tr("A collection"), Making::Collection)].into_iter().chain(flows()).collect(),
        };
        let name = choices.first().map(|(_, making)| suggest(self.doc.site(), making)).unwrap_or_default();
        self.backend.dialog = Some(Dialog::Add(AddDialog { choices, active: 0, name, touched: false, fresh: true, error: None }));
    }

    /// Makes what the Add question chose. The sentence is what to say, or why not.
    fn answer_add(&mut self, making: &Making, name: &str) -> Result<String, String> {
        let site = self.doc.site().clone();
        let (command, pick, done) = match making {
            Making::Collection => (
                Command::AddCollection { collection: Collection { name: name.to_owned(), fields: Vec::new() } },
                Pick::Collection(name.to_owned()),
                format!("{} {name}", tr("Added the collection")),
            ),
            Making::Field(c) => (
                Command::AddField { collection: c.clone(), field: Field::new(name, FieldKind::Text { max: 100 }) },
                Pick::Field(c.clone(), name.to_owned()),
                format!("{} {name}", tr("Added the field")),
            ),
            Making::Flow(kind) => (
                Command::AddFlow {
                    flow: Flow { id: name.to_owned(), trigger: trigger_of(*kind, name), start: None, nodes: Vec::new(), access: Default::default() },
                },
                Pick::Flow(name.to_owned()),
                format!("{} {name}", tr("Added the flow")),
            ),
            Making::Node(f, kind) => (
                Command::AddNode { flow: f.clone(), node: node_of(&site, *kind, name)? },
                Pick::Node(f.clone(), name.to_owned()),
                format!("{} {name}", tr("Added the node")),
            ),
            Making::Provider => {
                let provider = Provider { id: name.to_owned(), kind: ProviderKind::N3xu5, label: tr("Sign in with n3xu5").to_owned() };
                let command = Command::AddProvider { provider };
                let done = crate::signin::said(&site, &command).unwrap_or_default();
                (command, Pick::Provider(name.to_owned()), done)
            }
            Making::Role => {
                let command = Command::AddRole { name: name.to_owned() };
                let done = crate::signin::said(&site, &command).unwrap_or_default();
                (command, Pick::Role(name.to_owned()), done)
            }
        };
        name_ok(tr("name"), name)?;
        self.doc.apply(command).map_err(|why| why.to_string())?;
        self.backend.pick = Some(pick);
        self.backend.reveal = true;
        Ok(done)
    }

    /// The Insert and F2 questions, while there is one: a modal with the name field, and for Insert a list of what can be added.
    /// Enter answers, Esc cancels, and either way the keyboard goes back to the list.
    pub(crate) fn backend_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.backend.dialog.take() else { return };
        let mut answer = None;
        let site = self.doc.site().clone();
        egui::Modal::new(Id::unique("webcraft-backend-dialog")).show(ctx, |ui| {
            let title = match &dialog {
                Dialog::Add(_) => tr("Add to the backend"),
                Dialog::Rename(_) => tr("Rename"),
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
            let mut enter = false;
            let error = match &mut dialog {
                Dialog::Add(add) => {
                    let labels: Vec<String> = add.choices.iter().map(|(label, _)| (*label).to_owned()).collect();
                    let several = labels.len() > 1;
                    let mut fresh_list = several && add.fresh;
                    if several {
                        ui.label(tr("Choose what to add. Arrow keys choose, Enter adds it."));
                        let events = ListBox::new(tr("Add"), &labels, Some(add.active))
                            .click_activates(false)
                            .request_focus(std::mem::take(&mut fresh_list))
                            .show(ui)
                            .into_iter();
                        for event in events {
                            match event {
                                ListEvent::Move(index) => {
                                    add.active = index;
                                    if !add.touched
                                        && let Some((_, making)) = add.choices.get(index)
                                    {
                                        add.name = suggest(&site, making);
                                    }
                                    add.error = None;
                                }
                                ListEvent::Activate(_) => enter = true,
                                ListEvent::Delete(_) | ListEvent::Shift(..) => {}
                            }
                        }
                    }
                    let prompt = ui.label(tr("Name"));
                    let field = ui.add(TextEdit::singleline(&mut add.name).desired_width(320.0)).labelled_by(prompt.id);
                    if !several && std::mem::take(&mut add.fresh) {
                        field.request_focus();
                    }
                    add.fresh = false;
                    if field.changed() {
                        add.touched = true;
                        add.error = None;
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        enter = true;
                    }
                    add.error.clone()
                }
                Dialog::Rename(rename) => {
                    let prompt = ui.label(tr("New name"));
                    let field = ui.add(TextEdit::singleline(&mut rename.name).desired_width(320.0)).labelled_by(prompt.id);
                    if std::mem::take(&mut rename.fresh) {
                        field.request_focus();
                    }
                    if field.changed() {
                        rename.error = None;
                    }
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        enter = true;
                    }
                    rename.error.clone()
                }
            };
            ui.label(tr("A name starts with a letter a to z and has only a to z, 0 to 9 and _, up to 32 characters."));
            if let Some(error) = error {
                ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let button = if matches!(dialog, Dialog::Add(_)) { tr("Add") } else { tr("Rename") };
                if ui.button(button).clicked() {
                    enter = true;
                }
                if ui.button(tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
            if enter && answer.is_none() {
                answer = Some(true);
            }
        });
        match answer {
            None => self.backend.dialog = Some(dialog),
            Some(false) => {
                self.backend.focus = true;
                self.status = tr("Cancelled.").to_owned();
            }
            Some(true) => match &mut dialog {
                Dialog::Add(add) => {
                    let making = add.choices.get(add.active).map(|(_, m)| m.clone());
                    let name = add.name.clone();
                    let result = match making {
                        Some(making) => self.answer_add(&making, &name),
                        None => Err(tr("Nothing to add.").to_owned()),
                    };
                    match result {
                        Ok(done) => {
                            self.backend.focus = true;
                            self.status = done;
                        }
                        Err(why) => {
                            self.status = format!("{} {why}", tr("Couldn't add it:"));
                            add.error = Some(why);
                            add.fresh = true;
                            self.backend.dialog = Some(dialog);
                        }
                    }
                }
                Dialog::Rename(rename) => {
                    let to = rename.name.clone();
                    let site = self.doc.site().clone();
                    let (commands, pick, done): (Vec<Command>, Pick, String) = match &rename.pick {
                        Pick::Collection(c) => (
                            vec![Command::RenameCollection { from: c.clone(), to: to.clone() }],
                            Pick::Collection(to.clone()),
                            format!("{} {to}", tr("Renamed to")),
                        ),
                        Pick::Field(c, f) => (
                            vec![Command::RenameField { collection: c.clone(), from: f.clone(), to: to.clone() }],
                            Pick::Field(c.clone(), to.clone()),
                            format!("{} {to}", tr("Renamed to")),
                        ),
                        Pick::Role(from) => {
                            let command = Command::RenameRole { from: from.clone(), to: to.clone() };
                            let done = crate::signin::said(&site, &command).unwrap_or_default();
                            (vec![command], Pick::Role(to.clone()), done)
                        }
                        // There is no command that changes a provider's id (it names the environment variables `serve` reads), so
                        // the provider is made again under the new id and the old one removed. It goes to the end of the list.
                        Pick::Provider(from) => match site.backend.auth.iter().find(|p| p.id == *from) {
                            Some(old) => (
                                vec![
                                    Command::AddProvider { provider: Provider { id: to.clone(), kind: old.kind.clone(), label: old.label.clone() } },
                                    Command::RemoveProvider { id: from.clone() },
                                ],
                                Pick::Provider(to.clone()),
                                format!("{} {from} {} {to}", tr("Renamed the provider"), tr("to")),
                            ),
                            None => return,
                        },
                        _ => return,
                    };
                    let mut failed = None;
                    for command in commands {
                        if let Err(why) = self.doc.apply(command) {
                            failed = Some(why);
                            break;
                        }
                    }
                    match failed {
                        None => {
                            self.backend.pick = Some(pick);
                            self.backend.focus = true;
                            self.backend.reveal = true;
                            self.status = done;
                        }
                        Some(why) => {
                            self.status = format!("{} {why}", tr("Couldn't rename it:"));
                            rename.error = Some(why.to_string());
                            rename.fresh = true;
                            self.backend.dialog = Some(dialog);
                        }
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of each kind, in the order of `webcraft_model::FIELD_KINDS`.
    fn every_kind() -> Vec<FieldKind> {
        vec![
            FieldKind::Text { max: 1 },
            FieldKind::LongText { max: 1 },
            FieldKind::Email,
            FieldKind::Url,
            FieldKind::Number { min: None, max: None, whole: false },
            FieldKind::Bool,
            FieldKind::Date,
            FieldKind::DateTime,
            FieldKind::Choice { options: vec![] },
            FieldKind::Ref { collection: String::new() },
            FieldKind::List { of: Box::new(FieldKind::Bool) },
            FieldKind::Person,
        ]
    }

    #[test]
    fn every_kind_has_a_place_in_the_list_and_the_person_has_its_own_word_and_shape() {
        let kinds = every_kind();
        assert_eq!(kinds.len(), webcraft_model::FIELD_KINDS.len());
        assert_eq!(kinds.len(), kind_labels().len());
        for (at, kind) in kinds.iter().enumerate() {
            assert_eq!(kind_index(kind), at, "{kind:?}");
        }
        assert_eq!(kind_labels()[kind_index(&FieldKind::Person)], tr("Person"));
        assert_eq!(kind_phrase(&FieldKind::Person), "person");
        assert_eq!(kind_phrase(&FieldKind::List { of: Box::new(FieldKind::Person) }), "list of person");
        let person = field_glyph(&FieldKind::Person, false).shape;
        for kind in kinds.iter().filter(|k| **k != FieldKind::Person) {
            assert_ne!(field_glyph(kind, false).shape, person, "{kind:?} shares the person's shape");
        }
        // A node's mark is a triangle too, so a person is never mistaken for a step.
        assert_ne!(node_glyph(&NodeKind::ForEach, false).shape, person);
        assert_ne!(field_glyph(&FieldKind::Person, true).colour, field_glyph(&FieldKind::Person, false).colour);
    }
}
