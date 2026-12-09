//! The commands that change a site's backend (WC-13b1, `docs/design.md` §18). Each is checked before it is applied, so a
//! name that isn't there is said so, and judged after it, by `webcraft_model::backend_ok`, so no command can leave a backend
//! a file would refuse (a node wired to a kind it can't fill, a loop that isn't a `forEach`, a collection a node still uses).

use webcraft_model::{Access, BackendError, Collection, Field, FieldKind, Flow, Input, NodeKind, Port, Response, Site, ValueSource, inputs_of};

use crate::command::{After, Command};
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

fn role(site: &Site, name: &str) -> Result<(), EditError> {
    site.backend.roles.iter().any(|r| r == name).then_some(()).ok_or_else(|| refused(format!("role {name}"), format!("there is no role {name:?}")))
}

/// The first flow or page, in words, whose `access` names the role `name`.
fn access_naming(site: &Site, name: &str) -> Option<String> {
    let names = |a: &Access| matches!(a, Access::Role { name: n } if n == name);
    site.backend
        .flows
        .iter()
        .find(|f| names(&f.access))
        .map(|f| format!("the flow {:?}", f.id))
        .or_else(|| site.pages.iter().find(|p| names(&p.access)).map(|p| format!("the page {:?}", p.slug)))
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
        Command::InsertNode { flow: f, node, after } => {
            let found = flow(site, f)?;
            if found.node(&node.id).is_some() {
                return Err(refused(format!("flow {f}"), format!("the flow already has a node {:?}", node.id)));
            }
            let old = match after {
                Some(After { node: from, port }) => {
                    let before = found.node(from).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {from:?}")))?;
                    if !before.kind.ports().contains(port) {
                        return Err(refused(
                            format!("flow {f}"),
                            format!("a {} node has no {} exit to put a node after", before.kind.word(), port.word()),
                        ));
                    }
                    before.next.get(port)
                }
                None => found.start.as_ref(),
            };
            match old {
                Some(old) if !node.kind.ports().contains(&Port::Next) => Err(refused(
                    format!("flow {f}"),
                    format!("a {} node has no next exit, so it can't go in front of {old:?}; put it at the end of a stack", node.kind.word()),
                )),
                _ => Ok(()),
            }
        }
        Command::AddProvider { .. } | Command::AddRole { .. } => Ok(()),
        Command::RemoveProvider { id } | Command::SetProvider { provider: webcraft_model::Provider { id, .. } } => site
            .backend
            .auth
            .iter()
            .any(|p| p.id == *id)
            .then_some(())
            .ok_or_else(|| refused(format!("provider {id}"), format!("there is no provider {id:?}"))),
        Command::RemoveRole { name } => {
            role(site, name)?;
            match access_naming(site, name) {
                Some(place) => Err(refused(format!("role {name}"), format!("{place} is for the role {name:?}; change who may ask for it first"))),
                None => Ok(()),
            }
        }
        Command::RenameRole { from, .. } => role(site, from),
        Command::SetFlowAccess { flow: f, .. } => flow(site, f).map(|_| ()),
        Command::SetPageAccess { index, .. } => {
            site.pages.get(*index).map(|_| ()).ok_or_else(|| refused(format!("page {index}"), format!("there is no page at {index}")))
        }
        Command::LiftNode { flow: f, node } => {
            let found = flow(site, f)?;
            let lifted = found.node(node).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {node:?}")))?;
            if let Some(reader) =
                found.nodes.iter().find(|n| n.id != *node && n.inputs.values().any(|i| matches!(i, Input::Wire { node: from, .. } if from == node)))
            {
                return Err(refused(format!("flow {f}"), format!("{:?} reads data from {node:?}; wire it to something else first", reader.id)));
            }
            if let Some((port, to)) = lifted.next.iter().find(|(port, _)| **port != Port::Next) {
                return Err(refused(
                    format!("flow {f}"),
                    format!("{node:?} still has blocks at its {} exit (going to {to:?}); empty them first", port.word()),
                ));
            }
            Ok(())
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
            | Command::InsertNode { .. }
            | Command::LiftNode { .. }
            | Command::AddProvider { .. }
            | Command::RemoveProvider { .. }
            | Command::SetProvider { .. }
            | Command::AddRole { .. }
            | Command::RemoveRole { .. }
            | Command::RenameRole { .. }
            | Command::SetFlowAccess { .. }
            | Command::SetPageAccess { .. }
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
        Command::InsertNode { flow: f, mut node, after } => {
            let flow = flow_mut(site, &f)?;
            let old = match &after {
                Some(After { node: from, port }) => flow.node(from).and_then(|n| n.next.get(port)).cloned(),
                None => flow.start.clone(),
            };
            if let Some(old) = old
                && node.kind.ports().contains(&Port::Next)
            {
                node.next.insert(Port::Next, old);
            }
            let id = node.id.clone();
            flow.nodes.push(node);
            match after {
                Some(After { node: from, port }) => {
                    node_mut(flow, &from)?.next.insert(port, id);
                }
                None => flow.start = Some(id),
            }
        }
        Command::AddProvider { provider } => site.backend.auth.push(provider),
        Command::RemoveProvider { id } => site.backend.auth.retain(|p| p.id != id),
        Command::SetProvider { provider } => {
            if let Some(slot) = site.backend.auth.iter_mut().find(|p| p.id == provider.id) {
                *slot = provider;
            }
        }
        Command::AddRole { name } => site.backend.roles.push(name),
        Command::RemoveRole { name } => site.backend.roles.retain(|r| *r != name),
        Command::RenameRole { from, to } => {
            for r in site.backend.roles.iter_mut().filter(|r| **r == from) {
                r.clone_from(&to);
            }
            let rename = |access: &mut Access| {
                if let Access::Role { name } = access
                    && *name == from
                {
                    name.clone_from(&to);
                }
            };
            site.backend.flows.iter_mut().for_each(|f| rename(&mut f.access));
            site.pages.iter_mut().for_each(|p| rename(&mut p.access));
        }
        Command::SetFlowAccess { flow: f, access } => flow_mut(site, &f)?.access = access,
        Command::SetPageAccess { index, access } => {
            if let Some(page) = site.pages.get_mut(index) {
                page.access = access;
            }
        }
        Command::LiftNode { flow: f, node } => {
            let flow = flow_mut(site, &f)?;
            let onward = flow.node(&node).and_then(|n| n.next.get(&Port::Next)).cloned();
            for other in &mut flow.nodes {
                match &onward {
                    Some(onward) => other.next.values_mut().filter(|to| **to == node).for_each(|to| to.clone_from(onward)),
                    None => other.next.retain(|_, to| *to != node),
                }
            }
            if flow.start.as_deref() == Some(node.as_str()) {
                flow.start = onward;
            }
            flow.nodes.retain(|n| n.id != node);
        }
        _ => {}
    }
    Ok(())
}
