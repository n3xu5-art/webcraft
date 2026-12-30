//! What the block view ([`crate::blocks`]) and the node view ([`crate::nodes`]) share (WC-13d2a): the words a node is described
//! in, the lists they ask questions with (what fills a socket, where an exit goes, which node to place) and the one dialog that
//! asks them. Both views edit the same flow through the same backend commands (`WireInput`, `SetNext`, `InsertNode`), so each
//! change is one undo step and each refusal is a sentence in the status line.

use egui::accesskit::Role;
use egui::{Context, Key, Modifiers, RichText, TextEdit};
use webcraft_edit::{After, Command};
use webcraft_model::{
    Compare, Every, Flow, Input, Literal, Node, NodeKind, Port, Response, Site, TRIGGER, Trigger, ValueSource, Want, assignable, backend_ok,
    checkable, inputs_of, output_kind, seal_outputs, trigger_fields,
};

use crate::App;
use crate::backend_area::{Making, field_glyph, kind_phrase, method_word, node_labels, node_of, port_word, suggest};
use crate::listbox::{Event as ListEvent, ListBox};
use crate::tips::Tip;
use crate::tr;
use crate::tree::Glyph;

// -------------------------------------------------------------------------------------------
// Words

/// "validate" as "Validate": a node's name as a reporter shows it.
pub(crate) fn capital(id: &str) -> String {
    let mut chars = id.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// "Validate › email": where a value comes from.
pub(crate) fn source_label(from: &str, output: &str) -> String {
    let who = if from == TRIGGER { tr("Request").to_owned() } else { capital(from) };
    format!("{} › {}", who, output)
}

pub(crate) fn literal_text(value: &Literal) -> String {
    match value {
        Literal::Bool(true) => tr("yes").to_owned(),
        Literal::Bool(false) => tr("no").to_owned(),
        Literal::Number(n) => n.to_string(),
        Literal::Text(text) => format!("“{}”", text),
    }
}

pub(crate) fn hat_text(flow: &Flow) -> String {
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
pub(crate) fn summary(kind: &NodeKind) -> String {
    match kind {
        NodeKind::Validate { .. } => tr("Validate").to_owned(),
        NodeKind::Store { collection: c } => format!("{} {c}", tr("Store into")),
        NodeKind::Get { collection: c } => format!("{} {c}", tr("Get from")),
        NodeKind::Update { collection: c } => format!("{} {c}", tr("Change a row of")),
        NodeKind::Delete { collection: c, .. } => format!("{} {c}", tr("Remove a row of")),
        NodeKind::List { collection: c, .. } => format!("{} {c}", tr("List")),
        NodeKind::Total { collection: c, sum: None, .. } => format!("{} {c}", tr("Count")),
        NodeKind::Total { collection: c, .. } => format!("{} {c}", tr("Add up")),
        NodeKind::Text { text: name } => format!("{} {name}", tr("Text:")),
        NodeKind::Respond { response } => match response {
            Response::Page { page: to, .. } => format!("{} {to}", tr("Respond with the page")),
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
        NodeKind::Send { message } => format!("{} {message}", tr("Send the message")),
        NodeKind::Seal { to, .. } => format!("{} {}", tr("Seal for"), to),
        NodeKind::Component { file, .. } => format!("{} {file}", tr("Component")),
        NodeKind::Value { source } => match source {
            ValueSource::Literal { value, .. } => {
                let name = literal_text(value);
                format!("{} {name}", tr("Value:"))
            }
            ValueSource::Request { field: to } => format!("{} {to}", tr("Value from the request:")),
        },
    }
}

/// What fills a slot.
pub(crate) enum Fill {
    /// Nothing: "empty" for a required input, "not set" for the rest.
    Empty(String),
    Literal(String),
    /// Another node's output: a reporter chip, with the glyph of its kind.
    Wire {
        text: String,
        glyph: Option<Glyph>,
    },
}

/// One input of a node, as both views name it.
pub(crate) struct SlotInfo {
    pub input: String,
    pub fill: Fill,
    /// What assistive technology reads in the block view: the input and what fills it ("email from Validate › email").
    pub name: String,
}

/// A node as both views say it: what it does, its inputs, and the name the block view gives it.
pub(crate) struct Described {
    pub summary: String,
    pub slots: Vec<SlotInfo>,
    /// "Store into messages: name from Validate › name, ...", or just the summary for a node with no inputs.
    pub name: String,
}

pub(crate) fn describe(site: &Site, flow: &Flow, node: &Node, dark: bool) -> Described {
    let sockets = inputs_of(&node.kind, site).unwrap_or_default();
    let mut slots: Vec<SlotInfo> = Vec::new();
    for socket in &sockets {
        let (fill, words) = match node.wired().get(&socket.name) {
            Some(Input::Wire { node: from, output }) => {
                let text = source_label(from, output);
                let glyph = output_kind(site, flow, from, output).map(|k| field_glyph(&k, dark));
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
        slots.push(SlotInfo { input: socket.name.clone(), fill, name: format!("{} {}", socket.name, words) });
    }
    // A `Send` says where its message goes when the site has services (WC-26e).
    let what = match &node.kind {
        NodeKind::Send { message } => crate::services::send_words(site, message),
        kind => summary(kind),
    };
    let name = if slots.is_empty() {
        what.clone()
    } else {
        let pieces: Vec<&str> = slots.iter().map(|s| s.name.as_str()).collect();
        format!("{}: {}", what, pieces.join(", "))
    };
    Described { summary: what, slots, name }
}

/// The outputs a node has, by name: what a slot may be wired from.
pub(crate) fn outputs_of(site: &Site, flow: &Flow, node: &str) -> Vec<String> {
    if node == TRIGGER {
        return trigger_fields(site, flow).map(|fields| fields.into_iter().map(|f| f.name).collect()).unwrap_or_default();
    }
    let Some(n) = flow.node(node) else { return Vec::new() };
    match &n.kind {
        NodeKind::Validate { fields } => fields.iter().map(|f| f.name.clone()).collect(),
        NodeKind::Store { .. } | NodeKind::Update { .. } => vec!["id".to_owned()],
        NodeKind::Get { collection } => {
            let mut names = vec!["id".to_owned()];
            names
                .extend(site.backend.collection(collection).map(|c| c.fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>()).unwrap_or_default());
            names
        }
        NodeKind::List { .. } => vec!["items".to_owned()],
        NodeKind::Total { .. } => vec!["total".to_owned()],
        NodeKind::Text { .. } => vec!["text".to_owned()],
        NodeKind::Value { .. } => vec!["value".to_owned()],
        NodeKind::ForEach => vec!["item".to_owned()],
        NodeKind::Seal { fields, .. } => seal_outputs(fields).map(|(name, _)| name.to_owned()).collect(),
        NodeKind::Component { outputs, .. } => outputs.iter().map(|f| f.name.clone()).collect(),
        NodeKind::Respond { .. } | NodeKind::Notify { .. } | NodeKind::If { .. } | NodeKind::Send { .. } | NodeKind::Delete { .. } => Vec::new(),
    }
}

/// The node library as the palette groups it (`docs/design.md` §19.2): each kind's index in [`node_labels`], its group and its
/// name.
pub(crate) fn library() -> Vec<(usize, &'static str, String)> {
    let labels = node_labels();
    let pick = |kind: usize, group: &'static str| (kind, group, labels.get(kind).copied().unwrap_or_default().to_owned());
    vec![
        pick(0, tr("Data")),
        pick(1, tr("Data")),
        pick(2, tr("Data")),
        pick(3, tr("Data")),
        pick(12, tr("Data")),
        pick(13, tr("Data")),
        pick(14, tr("Data")),
        pick(8, tr("Data")),
        pick(15, tr("Data")),
        pick(11, tr("Data")),
        pick(6, tr("Logic")),
        pick(7, tr("Logic")),
        pick(4, tr("Respond")),
        pick(5, tr("Notify")),
        pick(9, tr("Services")),
    ]
}

/// The library entries a search text matches.
fn matching<'a>(entries: &'a [(usize, &'static str, String)], text: &str) -> Vec<&'a (usize, &'static str, String)> {
    let wanted = text.trim().to_lowercase();
    entries
        .iter()
        .filter(|(_, group, label)| wanted.is_empty() || label.to_lowercase().contains(&wanted) || group.to_lowercase().contains(&wanted))
        .collect()
}

/// Whether the output `output` of `source` may go into `socket`'s want.
fn fits(want: &Want, kind: &webcraft_model::FieldKind) -> bool {
    match want {
        Want::Kind(to) => assignable(kind, to),
        Want::Check(to) => checkable(kind, to),
        Want::AnyList => matches!(kind, webcraft_model::FieldKind::List { .. }),
        Want::Any => true,
    }
}

/// The nodes whose outputs an input of `node` may be wired from, the ones `serve` can read when the node runs: the request, the
/// nodes that run before it (those from which a chain of exits leads to it, so for a node in a branch the nodes on its path),
/// and every `Value` node wherever it sits, since that one is pure and gives its value whether or not a chain reached it.
pub(crate) fn wire_sources(flow: &Flow, node: &str) -> Vec<String> {
    let mut before: Vec<&str> = vec![node];
    let mut grown = true;
    while grown {
        grown = false;
        for n in &flow.nodes {
            if !before.contains(&n.id.as_str()) && n.next.values().any(|to| before.contains(&to.as_str())) {
                before.push(&n.id);
                grown = true;
            }
        }
    }
    let mut sources = vec![TRIGGER.to_owned()];
    sources.extend(
        flow.nodes
            .iter()
            .filter(|n| n.id != node && (before.contains(&n.id.as_str()) || matches!(n.kind, NodeKind::Value { .. })))
            .map(|n| n.id.clone()),
    );
    sources
}

/// What fills an input: every output of `sources` that fits it and that the document would accept, each as the row's words and
/// the wire it makes, then Clear (`None`). `None` when the node or input isn't there.
pub(crate) fn wire_entries(site: &Site, flow_id: &str, node_id: &str, input: &str, sources: &[String]) -> Option<Vec<(String, Option<Input>)>> {
    let flow = site.backend.flow(flow_id)?;
    let node = flow.node(node_id)?;
    let socket = inputs_of(&node.kind, site).ok().and_then(|s| s.into_iter().find(|s| s.name == input))?;
    let mut trial = site.clone();
    let mut entries: Vec<(String, Option<Input>)> = Vec::new();
    for source in sources {
        for output in outputs_of(site, flow, source) {
            let Some(kind) = output_kind(site, flow, source, &output) else { continue };
            if !fits(&socket.want, &kind) {
                continue;
            }
            // What the model's own checks say about it, so only what the document would accept is offered.
            let wire = Input::wire(source, &output);
            let node_in_trial = trial.backend.flows.iter_mut().find(|f| f.id == flow_id).and_then(|f| f.nodes.iter_mut().find(|n| n.id == node_id));
            if let Some(n) = node_in_trial {
                n.wired_mut().insert(input.to_owned(), wire.clone());
            }
            if backend_ok(&trial).is_err() {
                continue;
            }
            entries.push((format!("{} ({})", source_label(source, &output), kind_phrase(&kind)), Some(wire)));
        }
    }
    Some(entries)
}

/// The nodes an exit may go to: every other node of the flow, each as its id and what it does. A choice that would make the
/// nodes run in a circle is refused by `SetNext` with its sentence, not left out.
pub(crate) fn exit_entries(flow: &Flow, node_id: &str) -> Vec<(String, String)> {
    flow.nodes.iter().filter(|n| n.id != node_id).map(|n| (n.id.clone(), format!("{} ({})", capital(&n.id), summary(&n.kind)))).collect()
}

// -------------------------------------------------------------------------------------------
// The dialog

/// Which view asked, so the keyboard goes back to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asker {
    Blocks,
    Nodes,
}

/// What a list fills.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Aim {
    /// An input of the node.
    Input(String),
    /// An exit of the node.
    Exit(Port),
}

/// What a row of the list does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row {
    Wire(Option<Input>),
    Goes(Option<String>),
}

/// The list of what fits a slot, or of where an exit may go.
pub(crate) struct FillDialog {
    asker: Asker,
    flow: String,
    node: String,
    aim: Aim,
    /// The row's words and what choosing it does.
    entries: Vec<(String, Row)>,
    active: usize,
    fresh: bool,
}

/// The search list of the node library.
pub(crate) struct PlaceDialog {
    pub asker: Asker,
    pub flow: String,
    pub after: Option<After>,
    text: String,
    active: usize,
    fresh: bool,
    error: Option<String>,
}

impl PlaceDialog {
    pub(crate) fn new(asker: Asker, flow: &str, after: Option<After>) -> Self {
        Self { asker, flow: flow.to_owned(), after, text: String::new(), active: 0, fresh: true, error: None }
    }
}

pub(crate) enum FlowDialog {
    Fill(FillDialog),
    Place(PlaceDialog),
}

impl App {
    /// Enter on an input: lists the outputs of `sources` that fit it, and Clear.
    pub(crate) fn open_wire(&mut self, asker: Asker, flow_id: &str, node_id: &str, input: &str, sources: Vec<String>) {
        let Some(mut entries) = wire_entries(self.doc.site(), flow_id, node_id, input, &sources) else { return };
        let count = entries.len();
        entries.push((tr("Clear").to_owned(), None));
        self.status = if count == 1 { format!("{count} {}", tr("output fits")) } else { format!("{count} {}", tr("outputs fit")) };
        let entries = entries.into_iter().map(|(words, wire)| (words, Row::Wire(wire))).collect();
        self.backend.flow_dialog = Some(FlowDialog::Fill(FillDialog {
            asker,
            flow: flow_id.to_owned(),
            node: node_id.to_owned(),
            aim: Aim::Input(input.to_owned()),
            entries,
            active: 0,
            fresh: true,
        }));
    }

    /// Enter on an exit: lists the nodes it may go to, and Clear. The row for where it goes now is the one chosen first.
    pub(crate) fn open_exit(&mut self, asker: Asker, flow_id: &str, node_id: &str, port: Port) {
        let Some(flow) = self.doc.site().backend.flow(flow_id) else { return };
        let Some(node) = flow.node(node_id) else { return };
        let now = node.next.get(&port).cloned();
        let mut entries: Vec<(String, Row)> = exit_entries(flow, node_id).into_iter().map(|(id, words)| (words, Row::Goes(Some(id)))).collect();
        let active = entries.iter().position(|(_, row)| matches!(row, Row::Goes(Some(id)) if Some(id) == now.as_ref())).unwrap_or(0);
        let count = entries.len();
        entries.push((tr("Clear").to_owned(), Row::Goes(None)));
        self.status = if count == 1 { format!("{count} {}", tr("node to go to")) } else { format!("{count} {}", tr("nodes to go to")) };
        self.backend.flow_dialog = Some(FlowDialog::Fill(FillDialog {
            asker,
            flow: flow_id.to_owned(),
            node: node_id.to_owned(),
            aim: Aim::Exit(port),
            entries,
            active,
            fresh: true,
        }));
    }

    /// Insert or `/`: the search list of the node library, to place a node at `after`.
    pub(crate) fn open_place(&mut self, asker: Asker, flow: &str, after: Option<After>) {
        self.backend.flow_dialog = Some(FlowDialog::Place(PlaceDialog::new(asker, flow, after)));
    }

    /// Gives the keyboard back to the view that asked.
    fn give_back(&mut self, asker: Asker) {
        match asker {
            Asker::Blocks => self.backend.blocks.give_focus(),
            Asker::Nodes => self.backend.nodes.give_focus(),
        }
    }

    /// The two questions the views ask, while there is one: what fills a socket (or where an exit goes), and what node to place.
    pub(crate) fn flow_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.backend.flow_dialog.take() else { return };
        let mut answer: Option<bool> = None;
        let site = self.doc.site().clone();
        crate::dialog::show(ctx, "webcraft-blocks-dialog", |ui| {
            let title = match &dialog {
                FlowDialog::Fill(FillDialog { aim: Aim::Input(_), .. }) => tr("Fill the slot"),
                FlowDialog::Fill(FillDialog { aim: Aim::Exit(_), .. }) => tr("Choose where it goes"),
                FlowDialog::Place(_) => tr("Place a block"),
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
                FlowDialog::Fill(fill) => {
                    let (prompt, list) = match &fill.aim {
                        Aim::Input(input) => (format!("{} {}", tr("Choose what goes into"), input), tr("Fits here")),
                        Aim::Exit(port) => (format!("{} {}", tr("Choose where this exit goes:"), port_word(*port)), tr("Goes to")),
                    };
                    ui.label(prompt);
                    let labels: Vec<String> = fill.entries.iter().map(|(label, _)| label.clone()).collect();
                    for event in
                        ListBox::new(list, &labels, Some(fill.active)).request_focus(std::mem::take(&mut fill.fresh)).reveal_active(true).show(ui)
                    {
                        match event {
                            ListEvent::Move(index) => fill.active = index,
                            ListEvent::Activate(index) => {
                                fill.active = index;
                                answer = Some(true);
                            }
                            ListEvent::Delete(_) | ListEvent::Shift(..) => {}
                        }
                    }
                }
                FlowDialog::Place(place) => {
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
                    let field = ui
                        .add(TextEdit::singleline(&mut place.text).desired_width(320.0))
                        .labelled_by(prompt.id)
                        .tip(tr("Type a word to find a block."));
                    if std::mem::take(&mut place.fresh) {
                        field.request_focus();
                    }
                    if field.changed() {
                        place.active = 0;
                        place.error = None;
                    }
                    let shown = matching(&entries, &place.text);
                    let last = shown.len().saturating_sub(1) as i32;
                    place.active = (place.active as i32 + shift).clamp(0, last) as usize;
                    let rows: Vec<String> = shown.iter().map(|(_, group, label)| format!("{} ({})", label, group)).collect();
                    if rows.is_empty() {
                        ui.label(tr("No block matches."));
                    }
                    let mut enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    for event in ListBox::new(tr("Blocks to place"), &rows, Some(place.active)).reveal_active(true).show(ui) {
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
                        crate::dialog::answer(ui, RichText::new(error.as_str()).color(ui.visuals().error_fg_color));
                    }
                    if enter && answer.is_none() {
                        answer = Some(true);
                    }
                }
            }
            ui.add_space(4.0);
            crate::dialog::last_row(ui, |ui| {
                let button = if matches!(dialog, FlowDialog::Fill(_)) { tr("Fill") } else { tr("Place") };
                if ui.button(button).tip(tr("Puts the chosen block in the flow.")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            None => self.backend.flow_dialog = Some(dialog),
            Some(false) => {
                let asker = match &dialog {
                    FlowDialog::Fill(f) => f.asker,
                    FlowDialog::Place(p) => p.asker,
                };
                self.give_back(asker);
                self.status = tr("Cancelled.").to_owned();
            }
            Some(true) => match &mut dialog {
                FlowDialog::Fill(fill) => {
                    self.give_back(fill.asker);
                    let row = fill.entries.get(fill.active).map(|(_, row)| row.clone());
                    match (&fill.aim, row) {
                        (Aim::Input(input), Some(Row::Wire(from))) => {
                            let done = if from.is_some() { format!("{} {}", tr("Filled"), input) } else { format!("{} {}", tr("Cleared"), input) };
                            let command = Command::WireInput { flow: fill.flow.clone(), node: fill.node.clone(), input: input.clone(), from };
                            self.backend_apply(command, done);
                        }
                        (Aim::Exit(port), Some(Row::Goes(to))) => {
                            let done = match &to {
                                Some(id) => format!("{} {} {}", port_word(*port), tr("exit now goes to"), id),
                                None => format!("{} {}", port_word(*port), tr("exit now goes nowhere")),
                            };
                            let command = Command::SetNext { flow: fill.flow.clone(), node: fill.node.clone(), port: *port, to };
                            self.backend_apply(command, done);
                        }
                        _ => {}
                    }
                }
                FlowDialog::Place(place) => {
                    let entries = library();
                    let shown = matching(&entries, &place.text);
                    let Some((kind, _, _)) = shown.get(place.active) else {
                        place.error = Some(tr("No block matches.").to_owned());
                        place.fresh = true;
                        self.status = tr("No block matches.").to_owned();
                        self.backend.flow_dialog = Some(dialog);
                        return;
                    };
                    let id = suggest(&site, &Making::Node(place.flow.clone(), *kind));
                    let asker = place.asker;
                    match node_of(&site, *kind, &id) {
                        Ok(node) => {
                            let done = format!("{} {id}", tr("Placed"));
                            let command = Command::InsertNode { flow: place.flow.clone(), node, after: place.after.clone() };
                            if self.backend_apply(command, done) {
                                match asker {
                                    Asker::Blocks => self.backend.blocks.go_to(crate::blocks::Stop::Block(id)),
                                    Asker::Nodes => self.backend.nodes.go_to(crate::nodes::Stop::Node(id)),
                                }
                            }
                            // A refusal is in the status line; the keyboard goes back to the view where it was.
                            self.give_back(asker);
                        }
                        Err(why) => {
                            self.status = format!("{} {why}", tr("Couldn't place it:"));
                            self.give_back(asker);
                        }
                    }
                }
            },
        }
    }
}
