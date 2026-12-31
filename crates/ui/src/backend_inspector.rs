//! The Backend area's inspector (WC-13b2, `docs/design.md` §19.1): the settings of the selected collection, field, flow or node
//! as ordinary labelled controls. The form is drawn from a copy of the site's backend and says what it wants changed as backend
//! commands, which [`App::backend_inspector`] then applies one by one, so each change is one undo step and each refusal is a
//! sentence in the status line.

use std::collections::HashMap;

use egui::accesskit::Role;
use egui::{Button, Id, Key, Label, Response as Reply, RichText, ScrollArea, TextEdit, Ui};
use webcraft_edit::Command;
use webcraft_model::{
    Access, Collection, Compare, Every, Field, FieldKind, Flow, Input, Literal, Method, Node, NodeKind, Provider, ProviderKind, Response, Site,
    TRIGGER, Trigger, ValueSource, Want, assignable, checkable, forms_naming, inputs_of, issuer_ok, name_ok, output_kind, seal_outputs,
    trigger_fields,
};

use crate::App;
use crate::backend_area::{Pick, kind_index, kind_labels, method_word, node_word, port_word, trigger_index, trigger_labels};
use crate::services;
use crate::tips::Tip;
use crate::{tf, tr};

/// What the inspector is drawing into: the changes it asks for, and what it wants said.
pub(crate) struct Form<'a> {
    texts: &'a mut HashMap<Id, String>,
    pub(crate) out: Vec<(Command, String)>,
    pub(crate) say: Option<String>,
    /// A link was followed: where it goes (WC-24d).
    go: Option<Go>,
    /// The next control drawn takes the keyboard.
    focus_first: bool,
}

/// Where a link in the inspector goes.
enum Go {
    /// The list's row for this flow.
    Flow(String),
    /// The page at this index, opened.
    Page(usize),
    /// The list's row for this collection.
    Collection(String),
    /// Ask for a new message's name, for this `Send` node of this flow.
    NewMessage(String, String),
}

impl Form<'_> {
    fn first(&mut self, reply: &Reply) {
        if std::mem::take(&mut self.focus_first) {
            reply.request_focus();
        }
    }

    fn ask(&mut self, command: Command, done: String) {
        self.out.push((command, done));
    }

    /// As [`Form::ask`], with what the status line says taken from `signin::said`.
    fn ask_said(&mut self, site: &Site, command: Command) {
        let done = crate::signin::said(site, &command).unwrap_or_default();
        self.out.push((command, done));
    }

    /// A single-line text field that applies when it is left (Enter, Tab or a click elsewhere) and not when Esc leaves it.
    fn text(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str) -> Option<String> {
        let id = ui.make_persistent_id(("webcraft-backend-text", key));
        let had_focus = ui.memory(|m| m.has_focus(id));
        let mut text = if had_focus { self.texts.get(&id).cloned().unwrap_or_else(|| current.to_owned()) } else { current.to_owned() };
        let name = ui.label(label);
        let reply = ui.add(TextEdit::singleline(&mut text).id(id).desired_width(f32::INFINITY)).labelled_by(name.id).tip(inspector_tip(key));
        self.first(&reply);
        self.leave(ui, id, &reply, text, current)
    }

    /// As [`Form::text`], for several lines (Enter makes a new line; the text applies when the keyboard leaves).
    fn lines(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str) -> Option<String> {
        let id = ui.make_persistent_id(("webcraft-backend-lines", key));
        let had_focus = ui.memory(|m| m.has_focus(id));
        let mut text = if had_focus { self.texts.get(&id).cloned().unwrap_or_else(|| current.to_owned()) } else { current.to_owned() };
        let name = ui.label(label);
        let reply =
            ui.add(TextEdit::multiline(&mut text).id(id).desired_rows(3).desired_width(f32::INFINITY)).labelled_by(name.id).tip(inspector_tip(key));
        self.first(&reply);
        self.leave(ui, id, &reply, text, current)
    }

    /// As [`Form::text`], and what the text is is judged each frame while it is typed, in words under the field: `judge` says `Ok`
    /// or why not. A text that is judged badly when the field is left is not applied, and the sentence is said in the status line.
    fn text_judged(&mut self, ui: &mut Ui, key: &str, label: &str, current: &str, judge: impl Fn(&str) -> Result<(), String>) -> Option<String> {
        let id = ui.make_persistent_id(("webcraft-backend-text", key));
        let had_focus = ui.memory(|m| m.has_focus(id));
        let mut text = if had_focus { self.texts.get(&id).cloned().unwrap_or_else(|| current.to_owned()) } else { current.to_owned() };
        let name = ui.label(label);
        let reply = ui.add(TextEdit::singleline(&mut text).id(id).desired_width(f32::INFINITY)).labelled_by(name.id).tip(inspector_tip(key));
        self.first(&reply);
        match judge(&text) {
            Ok(()) => note(ui, tr("This address can be used.")),
            Err(why) => {
                ui.label(RichText::new(format!("{} {why}", tr("It can't be used yet:"))).color(ui.visuals().error_fg_color));
            }
        };
        let left = self.leave(ui, id, &reply, text, current)?;
        match judge(&left) {
            Ok(()) => Some(left),
            Err(why) => {
                self.say = Some(format!("{} {why}", tr("Couldn't change the issuer:")));
                None
            }
        }
    }

    fn leave(&mut self, ui: &Ui, id: Id, reply: &Reply, text: String, current: &str) -> Option<String> {
        if reply.lost_focus() {
            let kept = self.texts.remove(&id).unwrap_or_else(|| text.clone());
            if !ui.input(|i| i.key_pressed(Key::Escape)) && kept != current {
                return Some(kept);
            }
        } else if reply.has_focus() {
            self.texts.insert(id, text);
        }
        None
    }

    /// A box that opens a list: the index chosen now, when it is not the one already chosen.
    fn pick(&mut self, ui: &mut Ui, key: &str, label: &str, entries: &[String], current: usize) -> Option<usize> {
        let chosen = current.min(entries.len().saturating_sub(1));
        let list = crate::pick::entries(entries);
        let (reply, picked) = crate::pick::Pick::new(("webcraft-backend-pick", key), label.to_owned(), &list, chosen).show(ui);
        let reply = reply.tip(inspector_tip(key));
        self.first(&reply);
        picked.filter(|at| *at != current)
    }

    fn tick(&mut self, ui: &mut Ui, label: &str, tip: &'static str, current: bool) -> Option<bool> {
        let mut on = current;
        let reply = ui.checkbox(&mut on, label).tip(tip);
        self.first(&reply);
        (reply.changed() && on != current).then_some(on)
    }

    fn button(&mut self, ui: &mut Ui, label: &str, tip: &'static str) -> bool {
        let reply = ui.add(Button::new(label)).tip(tip);
        self.first(&reply);
        reply.clicked()
    }
}

/// A labelled group of controls: a node for assistive technology, with a heading.
fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(6.0);
    ui.scope(|ui| {
        let label = title.to_owned();
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(Role::Group);
            node.set_label(label.clone());
        });
        let heading = ui.add(Label::new(RichText::new(title).heading()));
        ui.ctx().accesskit_node_builder(heading.id, |node| {
            node.set_role(Role::Heading);
            node.set_level(3);
            node.set_label(label);
        });
        add(ui);
    });
}

fn note(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).weak()));
}

/// "Field 2 kind" from "Field 2" and "Kind"; the word alone when there is no one to say.
fn named(who: &str, word: &str) -> String {
    if who.is_empty() { word.to_owned() } else { format!("{who} {}", word.to_lowercase()) }
}

// -------------------------------------------------------------------------------------------
// Kinds

/// Where [`kind_labels`] puts the list.
const LIST_AT: usize = 10;

/// A kind of the n-th sort with settings that are valid, or why there is none.
fn default_kind(index: usize, site: &Site) -> Result<FieldKind, String> {
    Ok(match index {
        0 => FieldKind::Text { max: 100 },
        1 => FieldKind::LongText { max: 5000 },
        2 => FieldKind::Email,
        3 => FieldKind::Url,
        4 => FieldKind::Number { min: None, max: None, whole: false },
        5 => FieldKind::Bool,
        6 => FieldKind::Date,
        7 => FieldKind::DateTime,
        8 => FieldKind::Choice { options: vec![tr("first").to_owned()] },
        9 => FieldKind::Ref {
            collection: site
                .backend
                .collections
                .first()
                .map(|c| c.name.clone())
                .ok_or_else(|| tr("Add a collection first, for it to refer to.").to_owned())?,
        },
        10 => FieldKind::List { of: Box::new(FieldKind::Text { max: 100 }) },
        11 => FieldKind::Person,
        12 => FieldKind::Sealed,
        // Wide enough for any screen, and a tenth of what a phone takes.
        13 => FieldKind::Picture { side: Some(1600) },
        _ => FieldKind::SealedPicture,
    })
}

/// The controls of a kind: which kind, and its settings. `who` says whose, when there are several on the screen. Returns the new
/// kind once one control changed it.
fn kind_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, key: &str, who: &str, kind: &FieldKind, nested: bool) -> Option<FieldKind> {
    let mut labels: Vec<String> = kind_labels().iter().map(|s| (*s).to_owned()).collect();
    if nested {
        // A list is of one thing, never of lists: the list's own entry is left out of the choice.
        labels.remove(LIST_AT);
    }
    let shown = if nested && kind_index(kind) > LIST_AT { kind_index(kind) - 1 } else { kind_index(kind) };
    let mut result = None;
    if let Some(chosen) = form.pick(ui, &format!("{key}/kind"), &named(who, tr("Kind")), &labels, shown) {
        // What the choice's n-th entry stands for, in the order of [`kind_labels`].
        let chosen = if nested && chosen >= LIST_AT { chosen + 1 } else { chosen };
        match default_kind(chosen, site) {
            Ok(fresh) => result = Some(fresh),
            Err(why) => form.say = Some(why),
        }
    }
    match kind {
        FieldKind::Text { max } | FieldKind::LongText { max } => {
            if let Some(text) = form.text(ui, &format!("{key}/max"), &named(who, tr("Longest")), &max.to_string()) {
                match text.trim().parse::<u32>() {
                    Ok(n) => {
                        result =
                            Some(if matches!(kind, FieldKind::Text { .. }) { FieldKind::Text { max: n } } else { FieldKind::LongText { max: n } })
                    }
                    Err(_) => form.say = Some(tr("The longest is a whole number of characters.").to_owned()),
                }
            }
        }
        FieldKind::Number { min, max, whole } => {
            let shown = |n: &Option<f64>| n.map_or(String::new(), |n| n.to_string());
            for (end, label, current) in [(0, tr("Smallest"), min), (1, tr("Largest"), max)] {
                if let Some(text) = form.text(ui, &format!("{key}/{end}"), &named(who, label), &shown(current)) {
                    let parsed = if text.trim().is_empty() { Ok(None) } else { text.trim().parse::<f64>().map(Some) };
                    match parsed {
                        Ok(n) => {
                            let (lo, hi) = if end == 0 { (n, *max) } else { (*min, n) };
                            result = Some(FieldKind::Number { min: lo, max: hi, whole: *whole });
                        }
                        Err(_) => form.say = Some(tr("A smallest or largest is a number, or left empty.").to_owned()),
                    }
                }
            }
            if let Some(on) = form.tick(ui, &named(who, tr("Whole numbers only")), tr("Accepts only numbers with no decimals."), *whole) {
                result = Some(FieldKind::Number { min: *min, max: *max, whole: on });
            }
        }
        FieldKind::Choice { options } => {
            if let Some(text) = form.lines(ui, &format!("{key}/options"), &named(who, tr("Options, one per line")), &options.join("\n")) {
                result = Some(FieldKind::Choice { options: text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect() });
            }
        }
        FieldKind::Ref { collection } => {
            let names: Vec<String> = site.backend.collections.iter().map(|c| c.name.clone()).collect();
            let at = names.iter().position(|n| n == collection).unwrap_or(0);
            if let Some(chosen) = form.pick(ui, &format!("{key}/ref"), &named(who, tr("Refers to")), &names, at)
                && let Some(name) = names.get(chosen)
            {
                result = Some(FieldKind::Ref { collection: name.clone() });
            }
        }
        FieldKind::List { of } => {
            let inner = if who.is_empty() { tr("Item").to_owned() } else { format!("{who} {}", tr("item").to_owned()) };
            if let Some(changed) = kind_form(form, ui, site, &format!("{key}/of"), &inner, of, true) {
                result = Some(FieldKind::List { of: Box::new(changed) });
            }
        }
        FieldKind::Picture { side } => {
            let shown = side.map_or(String::new(), |n| n.to_string());
            if let Some(text) = form.text(ui, &format!("{key}/side"), &named(who, tr("Longer side in pixels")), &shown) {
                let parsed = if text.trim().is_empty() { Ok(None) } else { text.trim().parse::<u32>().map(Some) };
                match parsed {
                    Ok(side) => result = Some(FieldKind::Picture { side }),
                    Err(_) => form.say = Some(tr("The longer side is a whole number of pixels, or left empty to keep the size.").to_owned()),
                }
            }
        }
        FieldKind::Email
        | FieldKind::Url
        | FieldKind::Bool
        | FieldKind::Date
        | FieldKind::DateTime
        | FieldKind::Person
        | FieldKind::Sealed
        | FieldKind::SealedPicture => {}
    }
    result
}

/// A field's kind and whether it is required. The name is the caller's: a collection's field is renamed by a command of its own.
fn field_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, key: &str, who: &str, field: &Field) -> Option<Field> {
    let mut result = None;
    if let Some(kind) = kind_form(form, ui, site, key, who, &field.kind, false) {
        // A kind that can't be unique, or isn't a text that looks like something, drops it.
        let looks = field.looks.clone().filter(|_| matches!(kind, FieldKind::Text { .. } | FieldKind::LongText { .. }));
        result = Some(Field { unique: field.unique && webcraft_model::may_be_unique(&kind), looks, kind, ..field.clone() });
    }
    if let Some(on) = form.tick(ui, &named(who, tr("Required")), tr("Says that this field must be filled in."), field.required) {
        result = Some(Field { required: on, ..field.clone() });
    }
    result
}

/// A list of fields kept inside a flow (a request's fields, what a Validate checks, what a JSON response sends): each field's
/// name, kind and settings, and buttons to add and remove. Returns the new list once one control changed it.
fn fields_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, key: &str, fields: &[Field]) -> Option<Vec<Field>> {
    let mut result: Option<Vec<Field>> = None;
    for (i, field) in fields.iter().enumerate() {
        let who = format!("{} {}", tr("Field"), i + 1);
        ui.add_space(4.0);
        let mut next = fields.to_vec();
        if let Some(name) = form.text(ui, &format!("{key}/{i}/name"), &named(&who, tr("Name")), &field.name)
            && let Some(slot) = next.get_mut(i)
        {
            slot.name = name;
            result = Some(next.clone());
        }
        if let Some(changed) = field_form(form, ui, site, &format!("{key}/{i}"), &who, field)
            && let Some(slot) = next.get_mut(i)
        {
            *slot = changed;
            result = Some(next.clone());
        }
        if form.button(ui, &format!("{} {who}", tr("Remove")), tr("Takes this field out of the collection.")) {
            next.remove(i.min(next.len().saturating_sub(1)));
            result = Some(next);
            break;
        }
    }
    if result.is_none() && form.button(ui, tr("Add a field"), tr("Adds a new field to the collection.")) {
        let mut next = fields.to_vec();
        let name = (1..).map(|n| format!("field{n}")).find(|n| !fields.iter().any(|f| f.name == *n)).unwrap_or_default();
        next.push(Field::new(name, FieldKind::Text { max: 100 }));
        result = Some(next);
    }
    result
}

// -------------------------------------------------------------------------------------------
// What is selected

fn collection_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, collection: &Collection) {
    group(ui, tr("Collection"), |ui| {
        if let Some(to) = form.text(ui, "collection/name", tr("Collection name"), &collection.name) {
            form.ask(
                Command::RenameCollection { from: collection.name.clone(), to: to.clone() },
                format!("{} {to}", tr("Renamed the collection to")),
            );
        }
        note(ui, &format!("{} {}", collection.fields.len(), tr("fields. Insert in the list adds one.")));
        // Only the person at the window opens a collection to a page: no agent, file or script has this command (§24.1).
        let mut who = vec![(tr("Nobody: no page shows them").to_owned(), None)];
        who.extend(crate::signin::access_entries(site).into_iter().enumerate().map(|(at, words)| (words, Some(crate::signin::access_of(site, at)))));
        for field in collection.fields.iter().filter(|f| f.kind == FieldKind::Person) {
            who.push((
                tf("Whoever its {field} is, each only theirs", &[("field", &field.name)]),
                Some(Access::Named { fields: vec![field.name.clone()], role: None }),
            ));
        }
        // More than one field, or a role beside them, is said in the file.
        let at = who.iter().position(|(_, access)| *access == collection.shown_to).unwrap_or_else(|| {
            who.push((collection.shown_to.as_ref().map(crate::signin::who_words).unwrap_or_default(), collection.shown_to.clone()));
            who.len().saturating_sub(1)
        });
        let words: Vec<String> = who.iter().map(|(words, _)| words.clone()).collect();
        if let Some(chosen) = form.pick(ui, "collection/shown-to", tr("Pages may show its rows to"), &words, at) {
            let shown_to = who.into_iter().nth(chosen).and_then(|(_, access)| access);
            let done = match &shown_to {
                Some(access) => {
                    tf("Pages may show the rows of {name} to {who}.", &[("name", &collection.name), ("who", &crate::signin::who_words(access))])
                }
                None => tf("No page may show the rows of {name}.", &[("name", &collection.name)]),
            };
            form.ask(Command::SetShownTo { collection: collection.name.clone(), shown_to, designer: true }, done);
        }
        if collection.shown_to.is_some() {
            note(ui, tr("Insert… on a page has its rows, how many there are, and on the page of one row each value."));
        }
    });
}

/// A flow's or a collection's "Service" choice (WC-26e): the services, and "<service>: Move with <name>" where a flow and its one
/// collection go together. Only for a site that is split. A move the model refuses says its sentence in the status line.
fn service_choice(form: &mut Form<'_>, ui: &mut Ui, key: &str, moves: &[services::Move], at: usize, note_words: &str) {
    group(ui, tr("Service"), |ui| {
        let labels: Vec<String> = moves.iter().map(|m| m.label.clone()).collect();
        if let Some(chosen) = form.pick(ui, key, tr("Service"), &labels, at)
            && let Some(m) = moves.get(chosen)
        {
            form.ask(m.command.clone(), m.done.clone());
        }
        note(ui, note_words);
    });
}

/// A service's settings (WC-26e): its name, whether it serves the pages, what it owns and the messages it sends and takes, the last
/// two as links that pick the collection or the flow.
fn service_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, id: &str) {
    let Some(service) = site.backend.service(id) else { return };
    group(ui, tr("Service"), |ui| {
        if let Some(to) = form.text(ui, "service/name", tr("Service name"), id) {
            form.ask(Command::RenameService { from: id.to_owned(), to: to.clone() }, format!("{} {id} {} {to}", tr("Renamed the service"), tr("to")));
        }
        let front = site.backend.front.as_deref() == Some(id);
        if let Some(on) = form.tick(ui, tr("Serves the pages"), tr("Makes this the service that sends the site's pages to readers."), front) {
            let (service, done) = if on {
                (Some(id.to_owned()), format!("{} {id}", tr("The pages are served by the service")))
            } else {
                (None, tr("No service serves the pages now.").to_owned())
            };
            form.ask(Command::SetFront { service }, done);
        }
        note(ui, tr("F2 in the list changes the name. A service keeps its own data and talks to the others by messages."));
    });
    group(ui, tr("Owns"), |ui| {
        if service.collections.is_empty() && service.flows.is_empty() {
            note(ui, tr("Nothing yet. A collection's or a flow's Service choice moves it here."));
        }
        for c in &service.collections {
            if ui.link(format!("{} {c}", tr("Collection"))).tip(tr("Goes to this collection.")).clicked() {
                form.go = Some(Go::Collection(c.clone()));
            }
        }
        for f in &service.flows {
            if ui.link(format!("{} {f}", tr("Flow"))).tip(tr("Goes to this flow.")).clicked() {
                form.go = Some(Go::Flow(f.clone()));
            }
        }
    });
    group(ui, tr("Messages"), |ui| {
        let mut any = false;
        let mut said: Vec<(String, String)> = Vec::new();
        for sending in services::sendings(&site.backend) {
            if service.flows.contains(&sending.flow) && !said.contains(&(sending.message.clone(), sending.flow.clone())) {
                said.push((sending.message, sending.flow));
            }
        }
        for (message, flow) in said {
            any = true;
            if ui.link(format!("{} {message}, {} {flow}", tr("Sends"), tr("flow"))).tip(tr("Goes to the flow that sends this message.")).clicked() {
                form.go = Some(Go::Flow(flow));
            }
        }
        for flow in service.flows.iter().filter_map(|f| site.backend.flow(f)) {
            if let Trigger::Message { name, .. } = &flow.trigger {
                any = true;
                if ui
                    .link(format!("{} {name}, {} {}", tr("Takes"), tr("flow"), flow.id))
                    .tip(tr("Goes to the flow that takes this message."))
                    .clicked()
                {
                    form.go = Some(Go::Flow(flow.id.clone()));
                }
            }
        }
        if !any {
            note(ui, tr("It sends and takes no messages yet."));
        }
    });
}

fn field_group(form: &mut Form<'_>, ui: &mut Ui, site: &Site, collection: &Collection, field: &Field) {
    let c = collection.name.clone();
    group(ui, tr("Field"), |ui| {
        if let Some(to) = form.text(ui, "field/name", tr("Field name"), &field.name) {
            form.ask(
                Command::RenameField { collection: c.clone(), from: field.name.clone(), to: to.clone() },
                format!("{} {to}", tr("Renamed the field to")),
            );
        }
        if let Some(changed) = field_form(form, ui, site, "field", "", field) {
            form.ask(Command::SetField { collection: c.clone(), field: changed }, format!("{} {}", tr("Changed the field"), field.name));
        }
        if webcraft_model::may_be_unique(&field.kind)
            && let Some(on) = form.tick(ui, tr("Unique"), tr("Says that no two rows may have the same value here."), field.unique)
        {
            let changed = Field { unique: on, ..field.clone() };
            form.ask(Command::SetField { collection: c.clone(), field: changed }, format!("{} {}", tr("Changed the field"), field.name));
        }
    });
}

fn trigger_group(form: &mut Form<'_>, ui: &mut Ui, site: &Site, flow: &Flow) {
    let id = flow.id.clone();
    let set = |form: &mut Form<'_>, trigger: Trigger| {
        form.ask(Command::SetTrigger { flow: id.clone(), trigger }, format!("{} {id}", tr("Changed the trigger of")));
    };
    group(ui, tr("Trigger"), |ui| {
        let labels: Vec<String> = trigger_labels().iter().map(|s| (*s).to_owned()).collect();
        if let Some(chosen) = form.pick(ui, "trigger/kind", tr("Trigger"), &labels, trigger_index(&flow.trigger)) {
            let fresh = match chosen {
                0 => Trigger::Form,
                1 => Trigger::Request { method: Method::Post, path: format!("/{id}"), fields: Vec::new() },
                2 => Trigger::Schedule { every: Every::Day },
                _ => Trigger::Message { name: id.clone(), fields: Vec::new() },
            };
            set(form, fresh);
        }
        match &flow.trigger {
            Trigger::Form => {
                let forms = forms_naming(site, &flow.id).len();
                note(ui, &format!("{forms} {}", tr("forms name this flow; their controls are its fields.")));
                seal_form_group(form, ui, site, flow);
            }
            Trigger::Request { method, path, fields } => {
                let methods: Vec<String> =
                    [Method::Get, Method::Post, Method::Put, Method::Delete].iter().map(|m| method_word(*m).to_owned()).collect();
                let at = [Method::Get, Method::Post, Method::Put, Method::Delete].iter().position(|m| m == method).unwrap_or(0);
                if let Some(chosen) = form.pick(ui, "trigger/method", tr("Method"), &methods, at) {
                    let method = [Method::Get, Method::Post, Method::Put, Method::Delete].get(chosen).copied().unwrap_or(Method::Post);
                    set(form, Trigger::Request { method, path: path.clone(), fields: fields.clone() });
                }
                if let Some(text) = form.text(ui, "trigger/path", tr("Path"), path) {
                    set(form, Trigger::Request { method: *method, path: text, fields: fields.clone() });
                }
                ui.strong(tr("Request fields"));
                if let Some(next) = fields_form(form, ui, site, "trigger/fields", fields) {
                    set(form, Trigger::Request { method: *method, path: path.clone(), fields: next });
                }
            }
            Trigger::Schedule { every } => {
                let all = [Every::Hour, Every::Day, Every::Week];
                let labels = [tr("Hour"), tr("Day"), tr("Week")].map(str::to_owned);
                let at = all.iter().position(|e| e == every).unwrap_or(1);
                if let Some(chosen) = form.pick(ui, "trigger/every", tr("Runs every"), &labels, at) {
                    set(form, Trigger::Schedule { every: all.get(chosen).copied().unwrap_or(Every::Day) });
                }
                let when = match every {
                    Every::Hour => tr("On the hour."),
                    Every::Day => tr("At midnight, UTC."),
                    Every::Week => tr("At midnight as Monday begins, UTC."),
                };
                let missed = tr("A time missed while the site was stopped runs once, when it starts again.");
                note(ui, &format!("{} {}", when, missed));
            }
            Trigger::Message { name, fields } => {
                if let Some(text) = form.text(ui, "trigger/message", tr("Message name"), name) {
                    set(form, Trigger::Message { name: text, fields: fields.clone() });
                }
                ui.strong(tr("Message fields"));
                if let Some(next) = fields_form(form, ui, site, "trigger/fields", fields) {
                    set(form, Trigger::Message { name: name.clone(), fields: next });
                }
            }
        }
    });
    who_may_ask(form, ui, site, flow);
    if services::split(site) {
        let (moves, at) = services::flow_moves(site, flow);
        service_choice(
            form,
            ui,
            "flow/service",
            &moves,
            at,
            tr("A flow uses only the collections of its own service. \"Move with\" sends the flow and its collection together."),
        );
    }
    group(ui, tr("Start"), |ui| {
        let mut entries = vec![tr("No node yet").to_owned()];
        entries.extend(flow.nodes.iter().map(|n| n.id.clone()));
        let at = flow.start.as_ref().and_then(|s| flow.nodes.iter().position(|n| n.id == *s)).map_or(0, |i| i + 1);
        if let Some(chosen) = form.pick(ui, "flow/start", tr("Starts at"), &entries, at) {
            let to = chosen.checked_sub(1).and_then(|i| flow.nodes.get(i)).map(|n| n.id.clone());
            let done = match &to {
                Some(node) => format!("{} {node}", tr("The flow starts at")),
                None => tr("The flow has no start.").to_owned(),
            };
            form.ask(Command::SetStart { flow: id.clone(), to }, done);
        }
    });
}

/// A flow's "Who may ask" choice (WC-24d): anyone, signed-in people, or a role by name. A flow that a schedule or a message starts
/// is for anyone, since nobody is asking, and the choice shows that and can't change it. While the site has no way to sign in the
/// choice is there and greyed out, with the words to say why.
fn who_may_ask(form: &mut Form<'_>, ui: &mut Ui, site: &Site, flow: &Flow) {
    group(ui, tr("Who may ask"), |ui| {
        if matches!(flow.trigger, Trigger::Schedule { .. } | Trigger::Message { .. }) {
            ui.add_enabled_ui(false, |ui| {
                form.pick(ui, "flow/access", tr("Who may ask"), &[tr("Anyone (nobody is asking)").to_owned()], 0);
            });
            return;
        }
        let entries = crate::signin::access_entries(site);
        let at = crate::signin::access_index(site, &flow.access);
        let signing_in = !site.backend.auth.is_empty();
        let chosen = ui.add_enabled_ui(signing_in, |ui| form.pick(ui, "flow/access", tr("Who may ask"), &entries, at)).inner;
        if !signing_in {
            note(ui, tr("Add a way to sign in first"));
        }
        if let Some(index) = chosen {
            let command = Command::SetFlowAccess { flow: flow.id.clone(), access: crate::signin::access_of(site, index) };
            form.ask_said(site, command);
        }
    });
}

/// A provider's settings (WC-24d): its label, how people sign in, an issuer for another OpenID provider, and where the site's
/// client id and secret are set.
fn provider_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, provider: &Provider) {
    let set = |form: &mut Form<'_>, site: &Site, new: &Provider| form.ask_said(site, Command::SetProvider { provider: new.clone() });
    group(ui, tr("Sign-in provider"), |ui| {
        ui.label(format!("{} {}", tr("Id:"), provider.id));
        note(ui, tr("F2 in the list changes the id."));
        if let Some(label) = form.text(ui, "provider/label", tr("Label"), &provider.label) {
            set(form, site, &Provider { label, ..provider.clone() });
        }
        let kinds = crate::signin::kind_choices(site, provider);
        if let Some(chosen) = form.pick(ui, "provider/kind", tr("Kind"), &kinds, crate::signin::kind_index(&provider.kind)) {
            set(form, site, &Provider { kind: crate::signin::kind_of(chosen, &provider.kind), ..provider.clone() });
        }
        match &provider.kind {
            ProviderKind::OpenId { issuer } => {
                if let Some(text) = form.text_judged(ui, "provider/issuer", tr("Issuer"), issuer, issuer_ok) {
                    set(form, site, &Provider { kind: ProviderKind::OpenId { issuer: text }, ..provider.clone() });
                }
            }
            ProviderKind::Github => {
                note(ui, tr("Signing in with GitHub can be chosen here, and webcraft-cli serve refuses to start with it until it is built."));
            }
            ProviderKind::Local { sign_up } => {
                let words: Vec<String> = crate::signin::sign_up_words().iter().map(|s| (*s).to_owned()).collect();
                if let Some(chosen) = form.pick(ui, "provider/sign-up", tr("Who may make an account"), &words, crate::signin::sign_up_index(*sign_up))
                {
                    set(form, site, &Provider { kind: ProviderKind::Local { sign_up: crate::signin::sign_up_of(chosen) }, ..provider.clone() });
                }
                for sentence in crate::signin::sign_up_sentences() {
                    note(ui, sentence);
                }
                note(
                    ui,
                    tr(
                        "The codes are made on the server's machine: webcraft-cli people add <name> makes one for a name, and webcraft-cli people invite makes an invite code.",
                    ),
                );
                note(ui, tr("There is no email, so a person who loses both their password and their recovery code can't get the account back."));
            }
            ProviderKind::N3xu5 | ProviderKind::Google => {}
        }
        if crate::signin::other_local(site, provider).is_some() {
            // "Accounts on this site" is left out of the Kind list; the choice it would bring is shown greyed out, with the reason.
            ui.add_enabled_ui(false, |ui| {
                form.pick(ui, "provider/sign-up-taken", tr("Who may make an account"), &[crate::signin::sign_up_words()[0].to_owned()], 0);
            });
            note(ui, tr("Another provider of this site already has accounts on this site (name and password). A site has only one."));
        }
        if provider.is_local() {
            return;
        }
        note(ui, tr("The client id and secret are set where the site is served, never in the site file, in these two variables:"));
        note(ui, &crate::signin::variable(&provider.id, "CLIENT_ID"));
        note(ui, &crate::signin::variable(&provider.id, "SECRET"));
    });
}

/// A role's settings (WC-24d): its name, and the pages and flows that name it, as links that pick them.
fn role_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, name: &str) {
    group(ui, tr("Role"), |ui| {
        if let Some(to) = form.text(ui, "role/name", tr("Role name"), name) {
            form.ask_said(site, Command::RenameRole { from: name.to_owned(), to });
        }
        let names = |access: &Access| matches!(access, Access::Role { name: n } if n == name);
        let flows: Vec<&Flow> = site.backend.flows.iter().filter(|f| names(&f.access)).collect();
        let pages: Vec<(usize, &str)> = site.pages.iter().enumerate().filter(|(_, p)| names(&p.access)).map(|(i, p)| (i, p.title.as_str())).collect();
        if flows.is_empty() && pages.is_empty() {
            note(ui, tr("No page or flow is for this role yet."));
            return;
        }
        ui.strong(tr("Used by"));
        for (index, title) in pages {
            if ui.link(format!("{} {title}", tr("Page"))).tip(tr("Goes to this page.")).clicked() {
                form.go = Some(Go::Page(index));
            }
        }
        for flow in flows {
            if ui.link(format!("{} {}", tr("Flow"), flow.id)).tip(tr("Goes to this flow.")).clicked() {
                form.go = Some(Go::Flow(flow.id.clone()));
            }
        }
    });
}

/// What sealing promises and doesn't, in the one sentence of `docs/design.md` §27.2, with "not yet post-quantum" in words.
pub(crate) fn seal_promise() -> &'static str {
    tr(
        "Sealed values stay unreadable to anyone who copies the disk, a backup or the database, or breaks in later; not to someone who controls the server while one arrives. Not yet post-quantum.",
    )
}

/// "Seal what this form sends" for a flow a form starts (WC-35d): one command, undone in one step. A flow that already seals what
/// its form sends says so, with the list it seals for.
fn seal_form_group(form: &mut Form<'_>, ui: &mut Ui, site: &Site, flow: &Flow) {
    match seals_form(flow) {
        Some(to) => note(ui, &format!("{} {}", tr("What this form sends is sealed for the list"), crate::i18n::stop(&to))),
        None => {
            let to = fresh_list(site);
            if form.button(ui, tr("Seal what this form sends"), tr("Encrypts what the form sends as soon as it arrives, and keeps only that.")) {
                form.ask(
                    Command::SealForm { flow: flow.id.clone(), to: to.clone() },
                    format!("{} {to}", tr("Sealed what the form sends for the list")),
                );
            }
        }
    }
    note(ui, seal_promise());
}

/// The list a flow's seal is for, when a `Seal` in it takes what the request carries.
pub(crate) fn seals_form(flow: &Flow) -> Option<String> {
    flow.nodes.iter().find_map(|n| match &n.kind {
        NodeKind::Seal { to, .. } if n.inputs.values().any(|i| matches!(i, Input::Wire { node, .. } if node == TRIGGER)) => Some(to.clone()),
        _ => None,
    })
}

/// The list a new seal is for: the one the site's seals already use, or `tips`.
pub(crate) fn fresh_list(site: &Site) -> String {
    site.backend
        .flows
        .iter()
        .flat_map(|f| &f.nodes)
        .find_map(|n| match &n.kind {
            NodeKind::Seal { to, .. } => Some(to.clone()),
            _ => None,
        })
        .unwrap_or_else(|| "tips".to_owned())
}

/// A node's settings.
fn settings_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, flow: &Flow, node: &Node) {
    let set = |form: &mut Form<'_>, kind: NodeKind| {
        form.ask(
            Command::SetNodeKind { flow: flow.id.clone(), node: node.id.clone(), kind },
            format!("{} {}", tr("Changed the settings of"), node.id),
        );
    };
    let collections: Vec<String> = site.backend.collections.iter().map(|c| c.name.clone()).collect();
    let collection_box = |form: &mut Form<'_>, ui: &mut Ui, current: &str| -> Option<String> {
        let at = collections.iter().position(|c| c == current).unwrap_or(0);
        form.pick(ui, "node/collection", tr("Collection"), &collections, at).and_then(|i| collections.get(i).cloned())
    };
    match &node.kind {
        NodeKind::Validate { fields } => {
            ui.strong(tr("Fields to check"));
            if let Some(next) = fields_form(form, ui, site, "node/fields", fields) {
                set(form, NodeKind::Validate { fields: next });
            }
        }
        NodeKind::Store { collection } => {
            if let Some(c) = collection_box(form, ui, collection) {
                set(form, NodeKind::Store { collection: c });
            }
        }
        NodeKind::Get { collection } => {
            if let Some(c) = collection_box(form, ui, collection) {
                set(form, NodeKind::Get { collection: c });
            }
        }
        NodeKind::Update { collection } => {
            if let Some(c) = collection_box(form, ui, collection) {
                set(form, NodeKind::Update { collection: c });
            }
        }
        NodeKind::Delete { collection, with_referrers } => {
            if let Some(c) = collection_box(form, ui, collection) {
                set(form, NodeKind::Delete { collection: c, with_referrers: *with_referrers });
            }
            let tip = tr("Removes the rows that refer to this one as well. Without it, a row that others refer to is not removed.");
            if let Some(on) = form.tick(ui, tr("Remove what refers to it too"), tip, *with_referrers) {
                set(form, NodeKind::Delete { collection: collection.clone(), with_referrers: on });
            }
        }
        NodeKind::List { collection, filter, limit } => {
            if let Some(c) = collection_box(form, ui, collection) {
                set(form, NodeKind::List { collection: c, filter: None, limit: *limit });
            }
            let mut entries = vec![tr("No filter").to_owned()];
            let names: Vec<String> =
                site.backend.collection(collection).map(|c| c.fields.iter().map(|f| f.name.clone()).collect()).unwrap_or_default();
            entries.extend(names.iter().cloned());
            let at = filter.as_ref().and_then(|f| names.iter().position(|n| n == f)).map_or(0, |i| i + 1);
            if let Some(chosen) = form.pick(ui, "node/filter", tr("Filter by field"), &entries, at) {
                let filter = chosen.checked_sub(1).and_then(|i| names.get(i)).cloned();
                set(form, NodeKind::List { collection: collection.clone(), filter, limit: *limit });
            }
            if let Some(text) = form.text(ui, "node/limit", tr("Read at most"), &limit.to_string()) {
                match text.trim().parse::<u32>() {
                    Ok(n) => set(form, NodeKind::List { collection: collection.clone(), filter: filter.clone(), limit: n }),
                    Err(_) => form.say = Some(tr("How many rows to read is a whole number.").to_owned()),
                }
            }
        }
        NodeKind::Respond { response } => {
            let labels = [tr("A page"), tr("A redirect"), tr("JSON")].map(str::to_owned);
            let at = match response {
                Response::Page { .. } => 0,
                Response::Redirect { .. } => 1,
                Response::Json { .. } => 2,
            };
            if let Some(chosen) = form.pick(ui, "node/response", tr("Responds with"), &labels, at) {
                let fresh = match chosen {
                    0 => Response::Page { page: site.pages.first().map(|p| p.slug.clone()).unwrap_or_default(), values: Default::default() },
                    1 => Response::Redirect { to: "/".to_owned() },
                    _ => Response::Json { fields: Vec::new() },
                };
                set(form, NodeKind::Respond { response: fresh });
            }
            match response {
                Response::Page { page, .. } => {
                    let slugs: Vec<String> = site.pages.iter().map(|p| p.slug.clone()).collect();
                    let at = slugs.iter().position(|s| s == page).unwrap_or(0);
                    if let Some(chosen) = form.pick(ui, "node/page", tr("Page"), &slugs, at)
                        && let Some(slug) = slugs.get(chosen)
                    {
                        set(form, NodeKind::Respond { response: Response::Page { page: slug.clone(), values: Default::default() } });
                    }
                }
                Response::Redirect { to } => {
                    if let Some(text) = form.text(ui, "node/redirect", tr("Go to"), to) {
                        set(form, NodeKind::Respond { response: Response::Redirect { to: text } });
                    }
                }
                Response::Json { fields } => {
                    ui.strong(tr("Fields sent"));
                    if let Some(next) = fields_form(form, ui, site, "node/json", fields) {
                        set(form, NodeKind::Respond { response: Response::Json { fields: next } });
                    }
                }
            }
        }
        NodeKind::Total { collection, filter, sum } => {
            if let Some(c) = collection_box(form, ui, collection) {
                set(form, NodeKind::Total { collection: c, filter: None, sum: None });
            }
            let mut entries = vec![tr("Nothing: count the rows").to_owned()];
            let numbers = |f: &&Field| matches!(f.kind, FieldKind::Number { .. });
            let names: Vec<String> =
                site.backend.collection(collection).map(|c| c.fields.iter().filter(numbers).map(|f| f.name.clone()).collect()).unwrap_or_default();
            entries.extend(names.iter().cloned());
            let at = sum.as_ref().and_then(|f| names.iter().position(|n| n == f)).map_or(0, |i| i + 1);
            if let Some(chosen) = form.pick(ui, "node/sum", tr("Adds up"), &entries, at) {
                let sum = chosen.checked_sub(1).and_then(|i| names.get(i)).cloned();
                set(form, NodeKind::Total { collection: collection.clone(), filter: filter.clone(), sum });
            }
            if filter.is_some() {
                note(ui, tr("It keeps only some rows. The site file says which; the window can't change that yet."));
            }
        }
        NodeKind::Text { text } => {
            if let Some(text) = form.text(ui, "node/text", tr("Text"), text) {
                set(form, NodeKind::Text { text });
            }
            note(ui, tr("A name between braces, such as {name}, is an input: its value stands there."));
        }
        NodeKind::Notify { subject } => {
            if let Some(text) = form.text(ui, "node/subject", tr("Subject"), subject) {
                set(form, NodeKind::Notify { subject: text });
            }
        }
        NodeKind::Send { message } => {
            // The message as a choice of the names the site's flows take; one nobody takes is listed first, so it shows.
            let mut entries = services::message_names(&site.backend);
            let at = match entries.iter().position(|n| n == message) {
                Some(i) => i,
                None => {
                    entries.insert(0, message.clone());
                    0
                }
            };
            entries.push(tr("A new message…").to_owned());
            if let Some(chosen) = form.pick(ui, "node/message-choice", tr("Message"), &entries, at) {
                if chosen + 1 == entries.len() {
                    form.go = Some(Go::NewMessage(flow.id.clone(), node.id.clone()));
                } else if let Some(name) = entries.get(chosen) {
                    set(form, NodeKind::Send { message: name.clone() });
                }
            }
            // Typing a name still works.
            if let Some(text) = form.text(ui, "node/message", tr("Message name"), message) {
                set(form, NodeKind::Send { message: text });
            }
            match services::receiver(site, message) {
                Some((taker, Some(service))) => {
                    if ui
                        .link(format!("{} {service}, {} {}", tr("Taken in the service"), tr("flow"), taker.id))
                        .tip(tr("Goes to the flow that takes this message."))
                        .clicked()
                    {
                        form.go = Some(Go::Flow(taker.id.clone()));
                    }
                }
                Some((taker, None)) => {
                    if ui.link(format!("{} {}", tr("Taken by the flow"), taker.id)).tip(tr("Goes to the flow that takes this message.")).clicked() {
                        form.go = Some(Go::Flow(taker.id.clone()));
                    }
                }
                None => note(ui, tr("No flow takes this message yet.")),
            }
        }
        NodeKind::If { op } => {
            let all = [Compare::Eq, Compare::Ne, Compare::Lt, Compare::Le, Compare::Gt, Compare::Ge];
            let labels = [tr("is equal to"), tr("is not equal to"), tr("is less than"), tr("is at most"), tr("is more than"), tr("is at least")]
                .map(str::to_owned);
            let at = all.iter().position(|o| o == op).unwrap_or(0);
            if let Some(chosen) = form.pick(ui, "node/op", tr("Compare"), &labels, at) {
                set(form, NodeKind::If { op: all.get(chosen).copied().unwrap_or(Compare::Eq) });
            }
        }
        NodeKind::ForEach => note(ui, tr("Goes through each item of the list wired to its input.")),
        NodeKind::Seal { to, fields } => {
            note(
                ui,
                tr(
                    "Encrypts what is wired to it, so that only the holder of a key in the list can read it. The server keeps the list in its data folder, as seal/<list>.pub.asc.",
                ),
            );
            if let Some(text) = form.text(ui, "node/seal-to", tr("List of keys"), to) {
                match name_ok(tr("the list of keys"), &text) {
                    Ok(()) => set(form, NodeKind::Seal { to: text, fields: fields.clone() }),
                    Err(why) => form.say = Some(why),
                }
            }
            ui.strong(tr("Fields to seal"));
            if let Some(next) = fields_form(form, ui, site, "node/fields", fields) {
                set(form, NodeKind::Seal { to: to.clone(), fields: next });
            }
            note(ui, seal_promise());
        }
        NodeKind::Component { file, .. } => note(ui, &format!("{} {file}", tr("A component, kept in the file"))),
        NodeKind::Value { source } => {
            let labels = [tr("A value written here"), tr("A value of the request")].map(str::to_owned);
            let at = usize::from(matches!(source, ValueSource::Request { .. }));
            if let Some(chosen) = form.pick(ui, "node/source", tr("Value from"), &labels, at) {
                let fresh = if chosen == 0 {
                    ValueSource::Literal { kind: FieldKind::Text { max: 100 }, value: Literal::Text(String::new()) }
                } else {
                    let first = trigger_fields(site, flow).ok().and_then(|f| f.first().map(|f| f.name.clone()));
                    match first {
                        Some(field) => ValueSource::Request { field },
                        None => {
                            form.say = Some(tr("The request has no fields to take a value from.").to_owned());
                            return;
                        }
                    }
                };
                set(form, NodeKind::Value { source: fresh });
            }
            match source {
                ValueSource::Literal { kind, value } => {
                    if let Some(changed) = kind_form(form, ui, site, "node/value", "", kind, false) {
                        let value = match &changed {
                            FieldKind::Bool => Literal::Bool(false),
                            FieldKind::Number { .. } => Literal::Number(0.0),
                            FieldKind::Choice { options } => Literal::Text(options.first().cloned().unwrap_or_default()),
                            _ => Literal::Text(String::new()),
                        };
                        set(form, NodeKind::Value { source: ValueSource::Literal { kind: changed, value } });
                    }
                    if let Some(text) = form.text(ui, "node/literal", tr("Value"), &literal_text(value)) {
                        match literal_of(kind, &text) {
                            Ok(value) => set(form, NodeKind::Value { source: ValueSource::Literal { kind: kind.clone(), value } }),
                            Err(why) => form.say = Some(why),
                        }
                    }
                }
                ValueSource::Request { field } => {
                    let names: Vec<String> = trigger_fields(site, flow).map(|f| f.into_iter().map(|f| f.name).collect()).unwrap_or_default();
                    let at = names.iter().position(|n| n == field).unwrap_or(0);
                    if let Some(chosen) = form.pick(ui, "node/request", tr("Request field"), &names, at)
                        && let Some(name) = names.get(chosen)
                    {
                        set(form, NodeKind::Value { source: ValueSource::Request { field: name.clone() } });
                    }
                }
            }
        }
    }
}

fn literal_text(value: &Literal) -> String {
    match value {
        Literal::Text(t) => t.clone(),
        Literal::Number(n) => n.to_string(),
        Literal::Bool(b) => b.to_string(),
    }
}

/// What is typed as a value of `kind`.
fn literal_of(kind: &FieldKind, text: &str) -> Result<Literal, String> {
    match kind {
        FieldKind::Number { .. } => text.trim().parse::<f64>().map(Literal::Number).map_err(|_| tr("A number is written with digits.").to_owned()),
        FieldKind::Bool => match text.trim() {
            "true" => Ok(Literal::Bool(true)),
            "false" => Ok(Literal::Bool(false)),
            _ => Err(tr("A yes or no is written true or false.").to_owned()),
        },
        _ => Ok(Literal::Text(text.to_owned())),
    }
}

/// Every output a node of the flow could be wired from, with its kind: the request's values, and each other node's.
fn outputs(site: &Site, flow: &Flow, except: &str) -> Vec<(String, String, FieldKind)> {
    let mut all: Vec<(String, String, FieldKind)> = Vec::new();
    let mut add = |node: &str, output: &str| {
        if let Some(kind) = output_kind(site, flow, node, output) {
            all.push((node.to_owned(), output.to_owned(), kind));
        }
    };
    for field in trigger_fields(site, flow).unwrap_or_default() {
        add(TRIGGER, &field.name);
    }
    for other in flow.nodes.iter().filter(|n| n.id != except) {
        let names: Vec<String> = match &other.kind {
            NodeKind::Validate { fields } => fields.iter().map(|f| f.name.clone()).collect(),
            NodeKind::Store { .. } | NodeKind::Update { .. } => vec!["id".to_owned()],
            NodeKind::Get { collection } => {
                let mut names = vec!["id".to_owned()];
                names.extend(
                    site.backend.collection(collection).map(|c| c.fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>()).unwrap_or_default(),
                );
                names
            }
            NodeKind::List { .. } => vec!["items".to_owned()],
            NodeKind::Total { .. } => vec!["total".to_owned()],
            NodeKind::Text { .. } => vec!["text".to_owned()],
            NodeKind::ForEach => vec!["item".to_owned()],
            NodeKind::Value { .. } => vec!["value".to_owned()],
            NodeKind::Seal { fields, .. } => seal_outputs(fields).map(|(name, _)| name.to_owned()).collect(),
            NodeKind::Component { outputs, .. } => outputs.iter().map(|f| f.name.clone()).collect(),
            NodeKind::Respond { .. } | NodeKind::Notify { .. } | NodeKind::If { .. } | NodeKind::Send { .. } | NodeKind::Delete { .. } => Vec::new(),
        };
        for name in names {
            add(&other.id, &name);
        }
    }
    all
}

/// The inputs of a node: for each, where its value comes from (an output that fits, chosen from a list) or a value written here.
fn inputs_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, flow: &Flow, node: &Node) {
    let sockets = match inputs_of(&node.kind, site) {
        Ok(sockets) => sockets,
        Err(why) => {
            note(ui, &why);
            return;
        }
    };
    if sockets.is_empty() {
        note(ui, tr("This node takes no inputs."));
        return;
    }
    let candidates = outputs(site, flow, &node.id);
    for socket in sockets {
        let fits: Vec<&(String, String, FieldKind)> = candidates
            .iter()
            .filter(|(_, _, got)| match &socket.want {
                Want::Kind(want) => assignable(got, want),
                Want::Check(want) => checkable(got, want),
                Want::AnyList => matches!(got, FieldKind::List { .. }),
                Want::Any => true,
            })
            .collect();
        let current = node.wired().get(&socket.name);
        let mut entries = vec![tr("Not set").to_owned()];
        entries.extend(fits.iter().map(|(n, o, _)| format!("{} {n}.{o}", tr("from"))));
        let at = match current {
            Some(Input::Wire { node: from, output }) => fits.iter().position(|(n, o, _)| n == from && o == output).map_or(0, |i| i + 1),
            _ => 0,
        };
        let label = format!("{} {}", tr("Input"), socket.name);
        let wire = |to: Option<Input>, done: String| {
            (Command::WireInput { flow: flow.id.clone(), node: node.id.clone(), input: socket.name.clone(), from: to }, done)
        };
        if let Some(chosen) = form.pick(ui, &format!("{}/{}/{}", flow.id, node.id, socket.name), &label, &entries, at) {
            let (command, done) = match chosen.checked_sub(1).and_then(|i| fits.get(i)) {
                Some((from, output, _)) => wire(Some(Input::wire(from, output)), format!("{} {from}.{output}", tr("Wired from"))),
                None => wire(None, format!("{} {}", tr("Cleared the input"), socket.name)),
            };
            form.ask(command, done);
        }
        // A value written here, for what can be written: not for a row, a list or a person.
        let literal_kind = match &socket.want {
            Want::Kind(k) | Want::Check(k) if !matches!(k, FieldKind::Ref { .. } | FieldKind::List { .. } | FieldKind::Person) => Some(k.clone()),
            Want::Any => Some(FieldKind::Text { max: webcraft_model::MAX_TEXT }),
            _ => None,
        };
        if let (Some(kind), true) = (literal_kind, !matches!(current, Some(Input::Wire { .. }))) {
            let shown = match current {
                Some(Input::Literal(value)) => literal_text(value),
                _ => String::new(),
            };
            let label = format!("{} {} {}", tr("Input"), socket.name, tr("value"));
            if let Some(text) = form.text(ui, &format!("{}/{}/{}/value", flow.id, node.id, socket.name), &label, &shown) {
                let (command, done) = if text.is_empty() {
                    wire(None, format!("{} {}", tr("Cleared the input"), socket.name))
                } else {
                    // Anything compared by an `if` is a number when it reads as one.
                    let value = match (&socket.want, text.trim().parse::<f64>()) {
                        (Want::Any, Ok(n)) => Ok(Literal::Number(n)),
                        (Want::Any, Err(_)) => Ok(Literal::Text(text.clone())),
                        _ => literal_of(&kind, &text),
                    };
                    match value {
                        Ok(value) => wire(Some(Input::Literal(value)), format!("{} {}", tr("Set the input"), socket.name)),
                        Err(why) => {
                            form.say = Some(why);
                            continue;
                        }
                    }
                };
                form.ask(command, done);
            }
        }
    }
}

/// Where a node goes on to: one box for each exit its kind has.
fn exits_form(form: &mut Form<'_>, ui: &mut Ui, flow: &Flow, node: &Node) {
    let ports = node.kind.ports();
    if ports.is_empty() {
        note(ui, tr("This node ends the flow: it has no exit."));
        return;
    }
    for port in ports {
        let mut entries = vec![tr("Nowhere").to_owned()];
        entries.extend(flow.nodes.iter().map(|n| n.id.clone()));
        let at = node.next.get(port).and_then(|to| flow.nodes.iter().position(|n| n.id == *to)).map_or(0, |i| i + 1);
        let label = format!("{} {}", port_word(*port), tr("goes to"));
        if let Some(chosen) = form.pick(ui, &format!("{}/{}/exit/{}", flow.id, node.id, port.word()), &label, &entries, at) {
            let to = chosen.checked_sub(1).and_then(|i| flow.nodes.get(i)).map(|n| n.id.clone());
            let done = match &to {
                Some(target) => format!("{} {} {target}", port_word(*port), tr("goes to")),
                None => format!("{} {}", port_word(*port), tr("goes nowhere")),
            };
            form.ask(Command::SetNext { flow: flow.id.clone(), node: node.id.clone(), port: *port, to }, done);
        }
    }
}

fn node_form(form: &mut Form<'_>, ui: &mut Ui, site: &Site, flow: &Flow, node: &Node) {
    group(ui, tr("Node"), |ui| {
        ui.label(format!("{} {}", tr("Kind:"), node_word(&node.kind)));
        settings_form(form, ui, site, flow, node);
    });
    group(ui, tr("Inputs"), |ui| inputs_form(form, ui, site, flow, node));
    group(ui, tr("Exits"), |ui| exits_form(form, ui, flow, node));
}

impl App {
    /// The inspector: the selected row's settings, drawn from a copy and applied as commands.
    pub(crate) fn backend_inspector(&mut self, ui: &mut Ui) {
        let site = self.doc.site().clone();
        let Some(pick) = self.backend.pick.clone() else {
            ui.label(tr("Select a collection or a flow in the list to see its settings."));
            return;
        };
        let focus_first = std::mem::take(&mut self.backend.focus_inspector);
        let mut form = Form { texts: &mut self.backend.texts, out: Vec::new(), say: None, go: None, focus_first };
        ScrollArea::vertical().id_salt("webcraft-backend-inspector").animated(!self.still).auto_shrink([false, false]).show(ui, |ui| {
match &pick {
            Pick::Collections => {
                ui.label(tr("Collections hold rows of fields. Insert adds a collection."));
            }
            Pick::Flows => {
                ui.label(tr("A flow runs when its trigger happens. Insert adds a flow."));
            }
            Pick::Providers => {
                ui.label(tr("A provider is a way for people to sign in. Insert adds one."));
            }
            Pick::Roles => {
                ui.label(tr("A role is a name that some signed-in people have. Insert adds one."));
            }
            Pick::Services | Pick::AddService => {
                ui.label(tr("A service is a named part of the backend. It owns collections and flows and talks to the others by messages. Insert adds one."));
            }
            Pick::ServiceCollections(_) | Pick::ServiceFlows(_) => {
                ui.label(tr("Insert adds a collection or a flow to this service."));
            }
            Pick::Service(id) => service_form(&mut form, ui, &site, id),
            Pick::Provider(id) => {
                if let Some(provider) = site.backend.auth.iter().find(|p| p.id == *id) {
                    provider_form(&mut form, ui, &site, provider);
                }
            }
            Pick::Role(name) => {
                if site.backend.roles.contains(name) {
                    role_form(&mut form, ui, &site, name);
                }
            }
            Pick::Collection(c) => {
                if let Some(collection) = site.backend.collection(c) {
                    collection_form(&mut form, ui, &site, collection);
                    if services::split(&site) {
                        let (moves, at) = services::collection_moves(&site, c);
                        service_choice(
                            &mut form,
                            ui,
                            "collection/service",
                            &moves,
                            at,
                            tr("A collection belongs to one service, and only that service's flows use it. \"Move with\" sends the collection and its flow together."),
                        );
                    }
                }
            }
            Pick::Field(c, f) => {
                if let Some((collection, field)) = site.backend.collection(c).and_then(|x| x.field(f).map(|field| (x, field))) {
                    field_group(&mut form, ui, &site, collection, field);
                }
            }
            Pick::Flow(f) => {
                if let Some(flow) = site.backend.flow(f) {
                    trigger_group(&mut form, ui, &site, flow);
                }
            }
            Pick::Node(f, n) => {
                if let Some((flow, node)) = site.backend.flow(f).and_then(|x| x.node(n).map(|node| (x, node))) {
                    node_form(&mut form, ui, &site, flow, node);
                }
            }
}
crate::narrow::keep_field_in_view(ui);
        });
        let (out, say, go) = (form.out, form.say, form.go);
        if let Some(sentence) = say {
            self.status = sentence;
        }
        match go {
            Some(Go::Flow(id)) => {
                self.status = format!("{} {id}", tr("Picked the flow"));
                self.backend.pick = Some(Pick::Flow(id));
                self.backend.reveal = true;
            }
            Some(Go::Collection(name)) => {
                self.status = format!("{} {name}", tr("Picked the collection"));
                self.backend.pick = Some(Pick::Collection(name));
                self.backend.reveal = true;
            }
            Some(Go::NewMessage(flow, node)) => self.backend_new_message(flow, node),
            Some(Go::Page(index)) => match self.doc.set_page(index) {
                Ok(()) => self.status = format!("{} {}", tr("Opened the page"), self.doc.open_page().map(|p| p.title.clone()).unwrap_or_default()),
                Err(why) => self.status = format!("{} {why}", tr("Couldn't open the page:")),
            },
            None => {}
        }
        for (command, done) in out {
            // A renamed row stays selected under its new name.
            let renamed = match &command {
                Command::RenameCollection { to, .. } => Some(Pick::Collection(to.clone())),
                Command::RenameField { collection, to, .. } => Some(Pick::Field(collection.clone(), to.clone())),
                Command::RenameFlow { to, .. } => Some(Pick::Flow(to.clone())),
                Command::RenameNode { flow, to, .. } => Some(Pick::Node(flow.clone(), to.clone())),
                Command::RenameRole { to, .. } => Some(Pick::Role(to.clone())),
                Command::RenameService { to, .. } => Some(Pick::Service(to.clone())),
                _ => None,
            };
            if self.backend_apply(command, done)
                && let Some(pick) = renamed
            {
                self.backend.pick = Some(pick);
            }
        }
    }
}

/// What a field of the inspector sets, by the key it is made with. A key may start with the ids of the flow and node it belongs
/// to, so the end of it is what says which field it is.
fn inspector_tip(key: &str) -> &'static str {
    match key {
        "collection/name" => tr("The name of this collection."),
        "service/name" => tr("The name of this service."),
        "field/name" => tr("The name of this field."),
        "role/name" => tr("The name of this role."),
        "service" => tr("Chooses the service that keeps this item\'s data and runs it."),
        "trigger/kind" => tr("Chooses what makes this flow start."),
        "trigger/method" => tr("Chooses the kind of web request that starts this flow."),
        "trigger/path" => tr("The path of the web request that starts this flow."),
        "trigger/every" => tr("Chooses how often this flow runs."),
        "trigger/message" => tr("The name of the message that starts this flow."),
        "flow/start" => tr("Chooses the step this flow starts at."),
        "node/seal-to" => tr("The name of the list of public keys this node seals for."),
        "flow/access" => tr("Chooses who may start this flow."),
        "provider/label" => tr("The name people see on the sign-in button."),
        "provider/kind" => tr("Chooses the kind of sign-in this provider offers."),
        "provider/issuer" => tr("The web address of the provider that checks who people are."),
        "provider/sign-up" | "provider/sign-up-taken" => tr("Chooses who may make a new account with this provider."),
        "node/collection" => tr("Chooses the collection this step works on."),
        "node/filter" => tr("Chooses the field a row must match to be read."),
        "node/limit" => tr("The most rows this step reads."),
        "node/response" => tr("Chooses what this step answers with."),
        "node/page" => tr("Chooses the page this step shows."),
        "node/redirect" => tr("The address this step sends the reader to."),
        "node/subject" => tr("The subject line of the message this step sends."),
        "node/message-choice" => tr("Chooses the message this step sends."),
        "node/message" => tr("The name of the message this step sends."),
        "node/op" => tr("Chooses how this step compares the two values."),
        "node/source" => tr("Chooses where this step gets the value it compares."),
        "node/literal" => tr("The value this step compares with."),
        "node/request" => tr("Chooses the part of the request this step reads."),
        _ if key.ends_with("/options") => tr("The choices people can pick from, one on each line."),
        _ if key.ends_with("/name") => tr("The name of this field."),
        _ if key.ends_with("/kind") => tr("Chooses the kind of value this field holds."),
        _ if key.ends_with("/max") => tr("The most characters this field holds."),
        _ if key.ends_with("/ref") => tr("Chooses the collection this field points at."),
        _ if key.ends_with("/0") => tr("The smallest number this field accepts."),
        _ if key.ends_with("/1") => tr("The largest number this field accepts."),
        _ if key.contains("/exit/") => tr("Chooses the step that runs next on this path."),
        _ if key.ends_with("/value") => tr("A value written here for this input, in place of a wire."),
        _ => tr("Chooses where this input gets its value."),
    }
}
