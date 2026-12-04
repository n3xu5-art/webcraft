//! The commands that change a site's backend (WC-13b1, `docs/design.md` §18). Each is checked before it is applied, so a
//! name that isn't there is said so, and judged after it, by `webcraft_model::backend_ok`, so no command can leave a backend
//! a file would refuse (a node wired to a kind it can't fill, a loop that isn't a `forEach`, a collection a node still uses).

use webcraft_model::{BackendError, Collection, Field, FieldKind, Flow, Input, NodeKind, Response, Site, ValueSource, inputs_of};

use crate::command::Command;
use crate::{Document, EditError};

fn refused(place: impl Into<String>, why: impl Into<String>) -> EditError {
    EditError::Backend(BackendError { place: place.into(), why: why.into() })
}

fn collection<'a>(site: &'a Site, name: &str) -> Result<&'a Collection, EditError> {
    site.backend.collection(name).ok_or_else(|| refused(format!("collection {name}"), format!("there is no collection {name:?}")))
}

fn flow<'a>(site: &'a Site, id: &str) -> Result<&'a Flow, EditError> {
    site.backend.flow(id).ok_or_else(|| refused(format!("flow {id}"), format!("there is no flow {id:?}")))
}

fn flow_mut<'a>(site: &'a mut Site, id: &str) -> Result<&'a mut Flow, EditError> {
    site.backend.flows.iter_mut().find(|f| f.id == id).ok_or_else(|| refused(format!("flow {id}"), format!("there is no flow {id:?}")))
}

fn node_mut<'a>(flow: &'a mut Flow, id: &str) -> Result<&'a mut webcraft_model::Node, EditError> {
    let name = flow.id.clone();
    flow.nodes.iter_mut().find(|n| n.id == id).ok_or_else(|| refused(format!("flow {name}"), format!("the flow has no node {id:?}")))
}

/// Says why `command` can't be applied to what is there, or `Ok`. Changes nothing.
pub(crate) fn validate(doc: &Document, command: &Command) -> Result<(), EditError> {
    let site = &doc.site;
    match command {
        Command::AddCollection { .. } | Command::AddFlow { .. } => Ok(()),
        Command::RenameCollection { from: name, .. } | Command::RemoveCollection { name } => collection(site, name).map(|_| ()),
        Command::AddField { collection: c, .. } => collection(site, c).map(|_| ()),
        Command::RenameField { collection: c, from: name, .. } | Command::RemoveField { collection: c, name } => collection(site, c)?
            .field(name)
            .map(|_| ())
            .ok_or_else(|| refused(format!("collection {c}"), format!("the collection has no field {name:?}"))),
        Command::RemoveFlow { id } => {
            flow(site, id)?;
            // A form may name a flow not made yet (#61), but removing one a form sends to is refused: point the form elsewhere first.
            if !webcraft_model::forms_naming(site, id).is_empty() {
                return Err(refused(format!("flow {id}"), format!("a form sends to the flow {id:?}; point it at another flow first")));
            }
            Ok(())
        }
        Command::AddNode { flow: f, .. } => flow(site, f).map(|_| ()),
        Command::RemoveNode { flow: f, node } | Command::WireInput { flow: f, node, .. } | Command::SetNext { flow: f, node, .. } => {
            flow(site, f)?.node(node).map(|_| ()).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {node:?}")))
        }
        Command::SetStart { flow: f, .. } | Command::SetTrigger { flow: f, .. } => flow(site, f).map(|_| ()),
        Command::SetField { collection: c, field } => collection(site, c)?.field(&field.name).map(|_| ()).ok_or_else(|| {
            refused(format!("collection {c}"), format!("the collection has no field {:?}; a field's name is changed by renaming it", field.name))
        }),
        Command::SetNodeKind { flow: f, node, kind } => {
            let found = flow(site, f)?.node(node).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {node:?}")))?;
            if std::mem::discriminant(&found.kind) == std::mem::discriminant(kind) {
                Ok(())
            } else {
                Err(refused(
                    format!("flow {f}"),
                    format!("a node's kind is chosen when it is added: remove {node:?} and add a {} node instead", kind.word()),
                ))
            }
        }
        _ => Ok(()),
    }
}

/// Whether `command` is one of the backend's.
pub(crate) fn is_backend(command: &Command) -> bool {
    matches!(
        command,
        Command::AddCollection { .. }
            | Command::RenameCollection { .. }
            | Command::RemoveCollection { .. }
            | Command::AddField { .. }
            | Command::RenameField { .. }
            | Command::RemoveField { .. }
            | Command::AddFlow { .. }
            | Command::RemoveFlow { .. }
            | Command::AddNode { .. }
            | Command::RemoveNode { .. }
            | Command::WireInput { .. }
            | Command::SetNext { .. }
            | Command::SetStart { .. }
            | Command::SetField { .. }
            | Command::SetTrigger { .. }
            | Command::SetNodeKind { .. }
    )
}

/// Every field kind in the backend, one by one (a list's own kind too), for a rename to reach.
fn each_kind(site: &mut Site, mut change: impl FnMut(&mut FieldKind)) {
    fn walk(kind: &mut FieldKind, change: &mut impl FnMut(&mut FieldKind)) {
        change(kind);
        if let FieldKind::List { of } = kind {
            walk(of, change);
        }
    }
    fn fields(list: &mut [Field], change: &mut impl FnMut(&mut FieldKind)) {
        for f in list {
            walk(&mut f.kind, change);
        }
    }
    for c in &mut site.backend.collections {
        fields(&mut c.fields, &mut change);
    }
    for flow in &mut site.backend.flows {
        match &mut flow.trigger {
            webcraft_model::Trigger::Request { fields: list, .. } | webcraft_model::Trigger::Message { fields: list, .. } => {
                fields(list, &mut change)
            }
            webcraft_model::Trigger::Form | webcraft_model::Trigger::Schedule { .. } => {}
        }
        for node in &mut flow.nodes {
            match &mut node.kind {
                NodeKind::Validate { fields: list } | NodeKind::Respond { response: Response::Json { fields: list } } => fields(list, &mut change),
                NodeKind::Value { source: ValueSource::Literal { kind, .. } } => walk(kind, &mut change),
                _ => {}
            }
        }
    }
}

/// The change itself. Called after [`validate`]; the backend's rules are judged by the caller afterwards.
pub(crate) fn perform(doc: &mut Document, command: Command) -> Result<(), EditError> {
    let site = &mut doc.site;
    match command {
        Command::AddCollection { collection } => site.backend.collections.push(collection),
        Command::RenameCollection { from, to } => {
            if let Some(c) = site.backend.collections.iter_mut().find(|c| c.name == from) {
                c.name.clone_from(&to);
            }
            each_kind(site, |kind| {
                if let FieldKind::Ref { collection } = kind
                    && *collection == from
                {
                    collection.clone_from(&to);
                }
            });
            for flow in &mut site.backend.flows {
                for node in &mut flow.nodes {
                    if let NodeKind::Store { collection } | NodeKind::Get { collection } | NodeKind::List { collection, .. } = &mut node.kind
                        && *collection == from
                    {
                        collection.clone_from(&to);
                    }
                }
            }
        }
        Command::RemoveCollection { name } => site.backend.collections.retain(|c| c.name != name),
        Command::AddField { collection: c, field } => {
            let found = site.backend.collections.iter_mut().find(|x| x.name == c);
            found.ok_or_else(|| refused(format!("collection {c}"), "there is no such collection"))?.fields.push(field);
        }
        Command::RenameField { collection: c, from, to } => {
            if let Some(field) =
                site.backend.collections.iter_mut().filter(|x| x.name == c).flat_map(|x| x.fields.iter_mut()).find(|f| f.name == from)
            {
                field.name.clone_from(&to);
            }
            for flow in &mut site.backend.flows {
                // The nodes that read this collection, and so the ids whose outputs are its fields.
                let reads: Vec<String> =
                    flow.nodes.iter().filter(|n| matches!(&n.kind, NodeKind::Get { collection } if *collection == c)).map(|n| n.id.clone()).collect();
                for node in &mut flow.nodes {
                    match &mut node.kind {
                        NodeKind::List { collection, filter: Some(filter), .. } if *collection == c && *filter == from => filter.clone_from(&to),
                        NodeKind::Store { collection } if *collection == c => {
                            if let Some(input) = node.inputs.remove(&from) {
                                node.inputs.insert(to.clone(), input);
                            }
                        }
                        _ => {}
                    }
                    for input in node.inputs.values_mut() {
                        if let Input::Wire { node: source, output } = input
                            && *output == from
                            && reads.contains(source)
                        {
                            output.clone_from(&to);
                        }
                    }
                }
            }
        }
        Command::RemoveField { collection: c, name } => {
            for x in site.backend.collections.iter_mut().filter(|x| x.name == c) {
                x.fields.retain(|f| f.name != name);
            }
        }
        Command::AddFlow { flow } => site.backend.flows.push(flow),
        Command::RemoveFlow { id } => site.backend.flows.retain(|f| f.id != id),
        Command::AddNode { flow: f, node } => flow_mut(site, &f)?.nodes.push(node),
        Command::RemoveNode { flow: f, node } => flow_mut(site, &f)?.nodes.retain(|n| n.id != node),
        Command::WireInput { flow: f, node, input, from } => {
            let n = node_mut(flow_mut(site, &f)?, &node)?;
            match from {
                Some(source) => {
                    n.inputs.insert(input, source);
                }
                None => {
                    n.inputs.remove(&input);
                }
            }
        }
        Command::SetNext { flow: f, node, port, to } => {
            let n = node_mut(flow_mut(site, &f)?, &node)?;
            match to {
                Some(target) => {
                    n.next.insert(port, target);
                }
                None => {
                    n.next.remove(&port);
                }
            }
        }
        Command::SetStart { flow: f, to } => flow_mut(site, &f)?.start = to,
        Command::SetField { collection: c, field } => {
            let x = site.backend.collections.iter_mut().find(|x| x.name == c);
            if let Some(slot) = x.and_then(|x| x.fields.iter_mut().find(|f| f.name == field.name)) {
                *slot = field;
            }
        }
        Command::SetTrigger { flow: f, trigger } => flow_mut(site, &f)?.trigger = trigger,
        Command::SetNodeKind { flow: f, node, kind } => {
            // The inputs the new settings have, when they can be worked out (else the judgment after refuses the settings).
            let keep: Option<Vec<String>> = inputs_of(&kind, &site.backend).ok().map(|sockets| sockets.into_iter().map(|s| s.name).collect());
            let n = node_mut(flow_mut(site, &f)?, &node)?;
            n.kind = kind;
            if let Some(keep) = keep {
                n.inputs.retain(|name, _| keep.contains(name));
            }
        }
        _ => {}
    }
    Ok(())
}
