//! The Properties of a form and what is in it (WC-13a): a form's action, a label and the control it points at, a field's type,
//! name, id and the rest of what its type has, a text area, a choice list and a choice. Every change is a `SetTag` with the
//! tag changed, so the document judges it (`webcraft_model::forms_ok`) and it undoes; the fields apply when they are left, so
//! a half-typed name is never a refusal.

use egui::Ui;
use webcraft_model::{Element, InputKind, Site, Tag, Trigger};

use super::{Edit, Facts, PropertiesState, note, text_on_leave};
use crate::tips::Tip;
use crate::tr;

/// What a type of field is called.
pub(crate) fn kind_name(kind: InputKind) -> &'static str {
    match kind {
        InputKind::Text => tr("Text"),
        InputKind::Email => tr("Email address"),
        InputKind::Url => tr("Web address"),
        InputKind::Tel => tr("Phone number"),
        InputKind::Number => tr("Number"),
        InputKind::Date => tr("Date"),
        InputKind::Checkbox => tr("Checkbox"),
        InputKind::Radio => tr("Radio button"),
        InputKind::Picture => tr("Picture"),
        InputKind::Hidden => tr("Hidden value"),
    }
}

/// `text` as the model keeps an optional field: nothing when it is empty.
fn some(text: String) -> Option<String> {
    let kept = text.trim().to_owned();
    (!kept.is_empty()).then_some(kept)
}

/// A field of one line that applies when it is left; `Some` is what was typed, once.
fn line(state: &mut PropertiesState, ui: &mut Ui, key: &'static str, label: &'static str, current: &str) -> Option<String> {
    text_on_leave(state, ui, key, label, current, true).commit
}

/// A box that is ticked or not; `Some` is the new state, once.
fn tick(ui: &mut Ui, label: &'static str, on: bool) -> Option<bool> {
    let mut now = on;
    ui.checkbox(&mut now, label).tip(tr("Says that people must fill this field in before they can send the form.")).changed().then_some(now)
}

/// The field changed to another type: what the new type doesn't have is dropped, and a radio or hidden field, which must have
/// a value, gets one.
pub(crate) fn with_kind(tag: &Tag, to: InputKind) -> Tag {
    let Tag::Input { kind, name, id, required, placeholder, value, min, max, from } = tag else { return tag.clone() };
    // What it starts from fits the kind it was; another kind starts empty.
    let from = from.clone().filter(|_| to == *kind);
    let value = match to {
        _ if from.is_some() => value.clone(),
        InputKind::Radio | InputKind::Hidden => Some(value.clone().filter(|v| !v.is_empty()).unwrap_or_else(|| "on".to_owned())),
        InputKind::Number | InputKind::Date | InputKind::Picture => None,
        _ => value.clone(),
    };
    Tag::Input {
        kind: to,
        name: name.clone(),
        id: if to.is_visible() { id.clone() } else { None },
        required: *required && to.is_visible(),
        placeholder: placeholder.clone().filter(|_| to.has_placeholder()),
        value,
        min: min.clone().filter(|_| to.has_range()),
        max: max.clone().filter(|_| to.has_range()),
        from,
    }
}

/// Which value of the site's data a field starts from, as a change of `tag`.
fn comes_from(ui: &mut Ui, facts: &Facts<'_>, tag: &Tag, now: &Option<String>, edits: &mut Vec<Edit>) {
    let Some(chosen) = super::data_fields::starts_from(ui, facts, now) else { return };
    let mut tag = tag.clone();
    match &mut tag {
        // What it starts from is instead of a value of its own.
        Tag::Input { from, value, .. } | Tag::Textarea { from, value, .. } => {
            *value = None;
            *from = chosen;
        }
        Tag::Select { from, .. } => *from = chosen,
        _ => return,
    }
    edits.push(Edit::Tag(tag));
}

/// The fields for the selected element, when it is one of the form's.
pub(super) fn fields(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts<'_>, edits: &mut Vec<Edit>) {
    match &facts.element.tag {
        Tag::Form { action, flow } => {
            if let Some(typed) = line(state, ui, "form-action", tr("Action (a path like /contact)"), action) {
                edits.push(Edit::Tag(Tag::Form { action: typed.trim().to_owned(), flow: flow.clone() }));
            }
            if facts.is_search {
                note(ui, tr("A list on this page is searched by this form. It asks for the page again, so it needs no action."));
            } else if action.is_empty() {
                note(ui, tr("Not set. Until it is, the form posts to the page it is on, and Problems says so."));
            }
            flow_choice(ui, facts, action, flow.as_deref(), edits);
        }
        Tag::Label { control } => label_fields(ui, facts, control.as_deref(), edits),
        Tag::Input { kind, name, id, required, placeholder, value, min, max, from } => {
            let kinds: Vec<&'static str> = InputKind::ALL.iter().map(|k| kind_name(*k)).collect();
            let before = InputKind::ALL.iter().position(|k| k == kind).unwrap_or(0);
            let list = crate::pick::entries(&kinds);
            let (response, picked) = crate::pick::Pick::new("webcraft-field-type", tr("Type of field"), &list, before).show(ui);
            let _ = response.tip(tr("Chooses what kind of value people can give: text, number, date, a tick box and so on."));
            if let Some(chosen) = picked
                && let Some(to) = InputKind::ALL.get(chosen)
            {
                edits.push(Edit::Tag(with_kind(&facts.element.tag, *to)));
            }
            let rebuilt = |name: String, id: Option<String>, required: bool, placeholder: Option<String>, value: Option<String>, min, max| {
                Tag::Input { kind: *kind, name, id, required, placeholder, value, min, max, from: from.clone() }
            };
            if let Some(typed) = line(state, ui, "field-name", tr("Name it is sent as"), name) {
                edits.push(Edit::Tag(rebuilt(
                    typed.trim().to_owned(),
                    id.clone(),
                    *required,
                    placeholder.clone(),
                    value.clone(),
                    min.clone(),
                    max.clone(),
                )));
            }
            if kind.is_visible() {
                if let Some(typed) = line(state, ui, "field-id", tr("Id (for a label to point at)"), id.as_deref().unwrap_or_default()) {
                    edits.push(Edit::Tag(rebuilt(
                        name.clone(),
                        some(typed),
                        *required,
                        placeholder.clone(),
                        value.clone(),
                        min.clone(),
                        max.clone(),
                    )));
                }
                if let Some(on) = tick(ui, tr("Required"), *required) {
                    edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), on, placeholder.clone(), value.clone(), min.clone(), max.clone())));
                }
            }
            if kind.has_placeholder()
                && let Some(typed) = line(state, ui, "field-placeholder", tr("Placeholder"), placeholder.as_deref().unwrap_or_default())
            {
                edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), *required, some(typed), value.clone(), min.clone(), max.clone())));
            }
            let value_label = match kind {
                InputKind::Radio | InputKind::Checkbox => tr("Value sent when chosen"),
                InputKind::Hidden => tr("Value sent"),
                _ => tr("Starting value"),
            };
            if *kind == InputKind::Picture {
                note(
                    ui,
                    tr("People send a JPEG, PNG or WebP picture. It is written anew before it is kept, so where a photo was taken isn't in it."),
                );
                return;
            }
            comes_from(ui, facts, &facts.element.tag, from, edits);
            if (from.is_none() || matches!(kind, InputKind::Radio | InputKind::Checkbox))
                && let Some(typed) = line(state, ui, "field-value", value_label, value.as_deref().unwrap_or_default())
            {
                edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), *required, placeholder.clone(), some(typed), min.clone(), max.clone())));
            }
            if kind.has_range() {
                let (low, high) = if *kind == InputKind::Date {
                    (tr("Earliest day (YYYY-MM-DD)"), tr("Latest day (YYYY-MM-DD)"))
                } else {
                    (tr("Smallest number"), tr("Largest number"))
                };
                if let Some(typed) = line(state, ui, "field-min", low, min.as_deref().unwrap_or_default()) {
                    edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), *required, placeholder.clone(), value.clone(), some(typed), max.clone())));
                }
                if let Some(typed) = line(state, ui, "field-max", high, max.as_deref().unwrap_or_default()) {
                    edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), *required, placeholder.clone(), value.clone(), min.clone(), some(typed))));
                }
            }
            if kind.is_visible() && id.is_none() {
                note(ui, tr("A label names this field by wrapping it, or by pointing at its id."));
            }
        }
        Tag::Textarea { name, id, required, placeholder, value, from } => {
            let rebuilt = |name: String, id: Option<String>, required: bool, placeholder: Option<String>, value: Option<String>| Tag::Textarea {
                name,
                id,
                required,
                placeholder,
                value,
                from: from.clone(),
            };
            if let Some(typed) = line(state, ui, "field-name", tr("Name it is sent as"), name) {
                edits.push(Edit::Tag(rebuilt(typed.trim().to_owned(), id.clone(), *required, placeholder.clone(), value.clone())));
            }
            if let Some(typed) = line(state, ui, "field-id", tr("Id (for a label to point at)"), id.as_deref().unwrap_or_default()) {
                edits.push(Edit::Tag(rebuilt(name.clone(), some(typed), *required, placeholder.clone(), value.clone())));
            }
            if let Some(on) = tick(ui, tr("Required"), *required) {
                edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), on, placeholder.clone(), value.clone())));
            }
            if let Some(typed) = line(state, ui, "field-placeholder", tr("Placeholder"), placeholder.as_deref().unwrap_or_default()) {
                edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), *required, some(typed), value.clone())));
            }
            // More than one line: a text area's starting text may hold line breaks (#40).
            comes_from(ui, facts, &facts.element.tag, from, edits);
            if from.is_none()
                && let Some(typed) =
                    super::lines_on_leave(state, ui, "field-lines", tr("Starting text"), value.as_deref().unwrap_or_default(), true, 3).commit
            {
                edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), *required, placeholder.clone(), some(typed))));
            }
            note(ui, tr("Enter starts a new line. Tab leaves the field, and what you typed is kept."));
        }
        Tag::Select { name, id, required, from, rows } => {
            let rebuilt = |name: String, id, required| Tag::Select { name, id, required, from: from.clone(), rows: rows.clone() };
            if let Some(typed) = line(state, ui, "field-name", tr("Name it is sent as"), name) {
                edits.push(Edit::Tag(rebuilt(typed.trim().to_owned(), id.clone(), *required)));
            }
            if let Some(typed) = line(state, ui, "field-id", tr("Id (for a label to point at)"), id.as_deref().unwrap_or_default()) {
                edits.push(Edit::Tag(rebuilt(name.clone(), some(typed), *required)));
            }
            if let Some(on) = tick(ui, tr("Required"), *required) {
                edits.push(Edit::Tag(rebuilt(name.clone(), id.clone(), on)));
            }
            comes_from(ui, facts, &facts.element.tag, from, edits);
            if let Some(rows) = super::data_fields::choices_from(ui, facts, rows) {
                edits.push(Edit::Tag(Tag::Select { name: name.clone(), id: id.clone(), required: *required, from: from.clone(), rows }));
            }
            if rows.is_none() {
                note(ui, tr("Add choices with Insert, Element, Choice."));
            }
        }
        Tag::SelectOption { value } => {
            if let Some(typed) = line(state, ui, "option-value", tr("Value sent when chosen"), value) {
                edits.push(Edit::Tag(Tag::SelectOption { value: typed.trim().to_owned() }));
            }
            note(ui, tr("The words a reader sees are this element's Text."));
        }
        _ => {}
    }
}

/// The ids of the flows a form triggers, in the order the backend has them.
pub(crate) fn form_flows(site: &Site) -> Vec<String> {
    site.backend.flows.iter().filter(|f| matches!(f.trigger, Trigger::Form)).map(|f| f.id.clone()).collect()
}

/// The ids of the flows a form triggers that already seal what the form sends.
pub(crate) fn sealed_flows(site: &Site) -> Vec<String> {
    site.backend
        .flows
        .iter()
        .filter(|f| matches!(f.trigger, Trigger::Form) && crate::backend_inspector::seals_form(f).is_some())
        .map(|f| f.id.clone())
        .collect()
}

/// Where a form sends what it is sent with: no flow, a flow a form triggers, or a new one. The model judges the choice, and when
/// it refuses, the status line says why.
fn flow_choice(ui: &mut Ui, facts: &Facts<'_>, action: &str, flow: Option<&str>, edits: &mut Vec<Edit>) {
    let mut entries: Vec<String> = vec![tr("None").to_owned()];
    entries.extend(facts.form_flows.iter().cloned());
    // A form that names a flow that is gone or isn't triggered by a form still shows where it points.
    if let Some(f) = flow
        && !entries.iter().any(|e| e == f)
    {
        entries.push(f.to_owned());
    }
    let new = entries.len();
    entries.push(tr("A new flow…").to_owned());
    let before = flow.and_then(|f| entries.iter().position(|e| e == f)).unwrap_or(0);
    let list = crate::pick::entries(&entries);
    let (response, picked) = crate::pick::Pick::new("webcraft-form-flow", tr("Sends to flow"), &list, before).show(ui);
    let _ = response.tip(tr("Chooses the flow that runs when someone sends this form."));
    if let Some(chosen) = picked {
        if chosen == new {
            edits.push(Edit::NewFormFlow);
        } else {
            let to = if chosen == 0 { None } else { entries.get(chosen).cloned() };
            edits.push(Edit::Tag(Tag::Form { action: action.to_owned(), flow: to }));
        }
    }
    if facts.form_flows.is_empty() && flow.is_none() {
        note(ui, tr("No flow is started by a form yet. Choose A new flow to make one."));
    }
    // Sealing is offered on the form as well as on its flow (WC-35d), with what it promises beside it.
    if let Some(f) = flow.filter(|f| facts.form_flows.iter().any(|e| e == f)) {
        if facts.sealed_flows.iter().any(|e| e == f) {
            note(ui, tr("What this form sends is sealed as soon as it arrives."));
        } else if ui
            .button(tr("Seal what this form sends"))
            .tip(tr("Encrypts what the form sends as soon as it arrives, and keeps only that."))
            .clicked()
        {
            edits.push(Edit::SealForm(f.to_owned()));
        }
        note(ui, crate::backend_inspector::seal_promise());
    }
}

/// A label points at a control of the page by its id, or at nothing because it wraps its control.
fn label_fields(ui: &mut Ui, facts: &Facts<'_>, control: Option<&str>, edits: &mut Vec<Edit>) {
    let mut entries: Vec<String> = vec![tr("Nothing: it wraps its control").to_owned()];
    entries.extend(facts.control_ids.iter().cloned());
    // A reference to an id that is gone still shows where it points.
    if let Some(c) = control
        && !entries.iter().any(|e| e == c)
    {
        entries.push(c.to_owned());
    }
    let before = control.and_then(|c| entries.iter().position(|e| e == c)).unwrap_or(0);
    let list = crate::pick::entries(&entries);
    let (response, picked) = crate::pick::Pick::new("webcraft-label-for", tr("Points at the control with id"), &list, before).show(ui);
    let _ = response.tip(tr("Chooses the field this label describes."));
    if let Some(chosen) = picked {
        let to = if chosen == 0 { None } else { entries.get(chosen).cloned() };
        edits.push(Edit::Tag(Tag::Label { control: to }));
    }
    if facts.control_ids.is_empty() {
        note(ui, tr("No control has an id yet: give a field an id to point a label at it, or put the field inside the label."));
    }
}

/// The ids of the controls of a page, in document order: what a label can point at.
pub(crate) fn control_ids(body: &[Element]) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo: Vec<&Element> = body.iter().rev().collect();
    while let Some(el) = todo.pop() {
        if let Tag::Input { id: Some(id), .. } | Tag::Textarea { id: Some(id), .. } | Tag::Select { id: Some(id), .. } = &el.tag {
            out.push(id.clone());
        }
        todo.extend(el.children.iter().rev());
    }
    out
}
