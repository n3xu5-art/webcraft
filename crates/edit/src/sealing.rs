//! What an agent may not undo (WC-35a, `docs/design.md` §27.3): sealing. An agent may add a `Seal` node or a `Sealed` field; taking any away, sending
//! the value round it or changing whose keys open it is the designer's ([`webcraft_model::unsealing`] has the rule). It is judged over everything an
//! agent asks for at once, so it can still rebuild a flow.

use std::collections::BTreeMap;

use webcraft_model::{
    BackendError, Field, FieldKind, Flow, Input, Node, NodeKind, Port, Response, Site, TRIGGER, Trigger, name_ok, trigger_fields, unsealing,
};

use crate::EditError;

fn refused(place: impl Into<String>, why: impl Into<String>) -> EditError {
    EditError::Backend(BackendError { place: place.into(), why: why.into() })
}

/// Refuses what an agent did to `before` if `after` is sealed less.
pub fn agent_keeps_sealing(before: &Site, after: &Site) -> Result<(), EditError> {
    match unsealing(before, after) {
        Some(what) => Err(EditError::Protected(format!("{what}; only the designer can do that, in WebCraft's window."))),
        None => Ok(()),
    }
}

/// The node's id a sealed form's `Seal` takes, the field's name a store or a message takes it in: the word, or the word and a number when it is
/// used.
fn fresh(word: &str, used: impl Fn(&str) -> bool) -> String {
    if !used(word) {
        return word.to_owned();
    }
    (2..).map(|n| format!("{word}_{n}")).find(|name| !used(name)).unwrap_or_else(|| word.to_owned())
}

/// What a form sends that can be sealed: every field of the form, and not who sent it.
fn form_values(site: &Site, flow: &Flow) -> Result<Vec<Field>, String> {
    Ok(trigger_fields(site, flow)?.into_iter().filter(|f| !f.name.contains('.')).collect())
}

/// The field of the form a wire carries, followed back through the nodes that pass a value on as it is (a `Validate`, a request's `Value`).
fn form_value(flow: &Flow, input: &Input) -> Option<String> {
    let Input::Wire { node, output } = input else { return None };
    let (mut node, mut output) = (node.clone(), output.clone());
    // Each step goes to an earlier node; a flow has at most `MAX_NODES` of them, so this ends.
    for _ in 0..=webcraft_model::MAX_NODES {
        if node == TRIGGER {
            return Some(output);
        }
        let at = flow.node(&node)?;
        match &at.kind {
            NodeKind::Validate { .. } => match at.inputs.get(&output)? {
                Input::Wire { node: from, output: out } => (node, output) = (from.clone(), out.clone()),
                Input::Literal(_) => return None,
            },
            NodeKind::Value { source: webcraft_model::ValueSource::Request { field } } => return Some(field.clone()),
            _ => return None,
        }
    }
    None
}

/// Says why "Seal what this form sends" can't be done to the flow `id`, or `Ok`. Changes nothing.
pub(crate) fn seal_form_ok(site: &Site, id: &str, to: &str) -> Result<(), EditError> {
    let place = || format!("flow {id}");
    let flow = site.backend.flow(id).ok_or_else(|| refused(place(), format!("there is no flow {id:?}")))?;
    if !matches!(flow.trigger, Trigger::Form) {
        return Err(refused(place(), "only a flow a form starts can seal what the form sends"));
    }
    name_ok("the list of keys", to).map_err(|why| refused(place(), why))?;
    let values = form_values(site, flow).map_err(|why| refused(place(), why))?;
    if values.is_empty() {
        return Err(refused(place(), "no form sends anything to it yet: add a form's controls first"));
    }
    let sealed_here = flow
        .nodes
        .iter()
        .any(|n| matches!(n.kind, NodeKind::Seal { .. }) && n.inputs.values().any(|i| matches!(i, Input::Wire { node, .. } if node == TRIGGER)));
    if sealed_here {
        return Err(refused(place(), "it already seals what its form sends"));
    }
    Ok(())
}

/// "Seal what this form sends" (WC-35d, `docs/design.md` §27.6): a `Seal` of every field the form sends becomes the flow's first node, to the
/// list `to`, and nothing in the flow is given those values unsealed any more. In one step, so one undo takes it all back:
///
/// - a `Store` is given the sealed value instead, in its collection's field of the `Sealed` kind, which is added (`sealed`) when there is
///   none, and each sealed picture in one of the `SealedPicture` kind, added as `sealed_<name>`; the fields it no longer fills stop being
///   required, and stay, since a page may show them;
/// - a `Send` likewise, in the field of that kind of the flow that takes the message, added when there is none;
/// - a `Notify` mails the sealed value;
/// - a `Validate` and an `If` keep theirs, as sealing allows; every other node loses those wires, and the problems list says what it needs.
///
/// Returns the id of the `Seal`.
pub(crate) fn seal_form(site: &mut Site, id: &str, to: &str) -> Result<String, EditError> {
    seal_form_ok(site, id, to)?;
    let place = || format!("flow {id}");
    let flow = site.backend.flow(id).ok_or_else(|| refused(place(), format!("there is no flow {id:?}")))?.clone();
    let values = form_values(site, &flow).map_err(|why| refused(place(), why))?;
    let names: Vec<String> = values.iter().map(|f| f.name.clone()).collect();
    let seal = fresh("seal", |n| flow.node(n).is_some());
    let sealed_wire = Input::wire(&seal, "sealed");
    let plain = |input: &Input| form_value(&flow, input).is_some_and(|v| names.contains(&v));

    let mut changed = flow.clone();
    // What each store and message is given, besides, is worked out first; the collections and the messages' flows change after.
    let photos: Vec<&str> = values.iter().filter(|f| matches!(f.kind, FieldKind::Picture { .. })).map(|f| f.name.as_str()).collect();
    // The pictures each store is given, as the field it was kept in and the form's own.
    let mut pictures: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut stores: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut sends: Vec<(String, String, Vec<String>)> = Vec::new();
    for node in &mut changed.nodes {
        if matches!(node.kind, NodeKind::Validate { .. } | NodeKind::If { .. }) {
            continue;
        }
        // A page that answers is given its values apart from its inputs.
        if let NodeKind::Respond { response: Response::Page { values, .. } } = &mut node.kind {
            values.retain(|_, i| !plain(i));
        }
        let dropped: Vec<String> = node.inputs.iter().filter(|(_, i)| plain(i)).map(|(name, _)| name.clone()).collect();
        if dropped.is_empty() {
            continue;
        }
        let sent = node.inputs.iter().filter_map(|(at, i)| Some((at.clone(), form_value(&flow, i)?)));
        pictures.insert(node.id.clone(), sent.filter(|(_, sent)| photos.contains(&sent.as_str())).collect());
        node.inputs.retain(|_, i| !plain(i));
        match &node.kind {
            NodeKind::Store { collection } | NodeKind::Update { collection } => {
                stores.push((node.id.clone(), collection.clone(), dropped));
            }
            NodeKind::Send { message } => sends.push((node.id.clone(), message.clone(), dropped)),
            NodeKind::Notify { .. } => {
                node.inputs.insert("message".to_owned(), sealed_wire.clone());
            }
            _ => {}
        }
    }
    changed.nodes.insert(
        0,
        Node {
            id: seal.clone(),
            kind: NodeKind::Seal { to: to.to_owned(), fields: values.clone() },
            inputs: names.iter().map(|n| (n.clone(), Input::wire(TRIGGER, n))).collect(),
            next: changed.start.iter().map(|s| (Port::Next, s.clone())).collect(),
        },
    );
    changed.start = Some(seal.clone());

    // A field of the `Sealed` kind in `fields`, made when there is none; the fields `dropped` named stop being required.
    let take_sealed = |fields: &mut Vec<Field>, dropped: &[String]| -> String {
        for f in fields.iter_mut().filter(|f| dropped.contains(&f.name)) {
            f.required = false;
        }
        match fields.iter().find(|f| f.kind == FieldKind::Sealed) {
            Some(f) => f.name.clone(),
            None => {
                let name = fresh("sealed", |n| fields.iter().any(|f| f.name == n));
                fields.push(Field::new(&name, FieldKind::Sealed).required());
                name
            }
        }
    };
    for (node, collection, dropped) in stores {
        let c = site
            .backend
            .collections
            .iter_mut()
            .find(|c| c.name == collection)
            .ok_or_else(|| refused(place(), format!("there is no collection {collection:?}")))?;
        let mut wires = Vec::new();
        let pictures = pictures.remove(&node).unwrap_or_default();
        for (at, sent) in &pictures {
            let mut name = format!("sealed_{at}");
            // Another store of the flow into this collection made it already.
            if c.field(&name).is_none_or(|f| f.kind != FieldKind::SealedPicture) {
                name = fresh(&name, |n| c.fields.iter().any(|f| f.name == n));
                // As required as it was: a form that must have a picture still does.
                let required = c.field(at).is_some_and(|f| f.required);
                c.fields.push(Field { required, ..Field::new(&name, FieldKind::SealedPicture) });
            }
            wires.push((name, Input::wire(&seal, sent)));
        }
        // Where only pictures were kept, the words aren't.
        if pictures.len() < dropped.len() {
            wires.push((take_sealed(&mut c.fields, &dropped), sealed_wire.clone()));
        }
        c.fields.iter_mut().filter(|f| dropped.contains(&f.name)).for_each(|f| f.required = false);
        if let Some(n) = changed.nodes.iter_mut().find(|n| n.id == node) {
            n.inputs.extend(wires);
        }
    }
    for (node, message, dropped) in sends {
        let taker = site.backend.flows.iter_mut().find(|f| matches!(&f.trigger, Trigger::Message { name, .. } if *name == message));
        if let Some(Flow { trigger: Trigger::Message { fields, .. }, .. }) = taker {
            let field = take_sealed(fields, &dropped);
            if let Some(n) = changed.nodes.iter_mut().find(|n| n.id == node) {
                n.inputs.insert(field, sealed_wire.clone());
            }
        }
    }
    if let Some(at) = site.backend.flows.iter_mut().find(|f| f.id == id) {
        *at = changed;
    }
    Ok(seal)
}
