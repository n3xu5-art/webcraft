//! The commands that change a site's backend (WC-13b1, `docs/design.md` §18). Each is checked before it is applied, so a
//! name that isn't there is said so, and judged after it, by `webcraft_model::backend_ok`, so no command can leave a backend
//! a file would refuse (a node wired to a kind it can't fill, a loop that isn't a `forEach`, a collection a node still uses).

use webcraft_model::{
    Access, BackendError, Collection, Field, FieldKind, Flow, Input, NodeKind, Port, Response, RoleApart, Service, Site, Tag, ValueSource, inputs_of,
};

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

fn service<'a>(site: &'a Site, id: &str) -> Result<&'a Service, EditError> {
    site.backend.service(id).ok_or_else(|| refused(format!("service {id}"), format!("there is no service {id:?}")))
}

fn role(site: &Site, name: &str) -> Result<(), EditError> {
    site.backend.roles.iter().any(|r| r == name).then_some(()).ok_or_else(|| refused(format!("role {name}"), format!("there is no role {name:?}")))
}

/// The first flow or page, in words, whose `access` names the role `name`.
fn access_naming(site: &Site, name: &str) -> Option<String> {
    let names = |a: &Access| matches!(a, Access::Role { name: n } | Access::Named { role: Some(n), .. } if n == name);
    site.backend
        .flows
        .iter()
        .find(|f| names(&f.access))
        .map(|f| format!("the flow {:?}", f.id))
        .or_else(|| site.pages.iter().find(|p| names(&p.access)).map(|p| format!("the page {:?}", p.slug)))
        .or_else(|| site.backend.collections.iter().find(|c| c.shown_to.as_ref().is_some_and(names)).map(|c| format!("the collection {:?}", c.name)))
}

/// A component node a command brings in has no grants (WC-27a): a grant is the designer's, given by [`Command::SetGrants`] and by no
/// command that carries a node. `kept` is the settings the node had when the command replaces them: then its grants are to stay exactly as
/// they were, neither more nor fewer (taking one away is the designer's decision too).
fn starts_without_grants(kind: &NodeKind, kept: Option<&NodeKind>) -> Result<(), EditError> {
    let NodeKind::Component { grants, .. } = kind else { return Ok(()) };
    let fine = match kept {
        Some(NodeKind::Component { grants: before, .. }) => before == grants,
        _ => grants.is_empty(),
    };
    if fine {
        Ok(())
    } else {
        Err(refused(
            "component",
            "a command that carries a component can't set what it may reach: it is added with no grants and keeps the ones it has, and the designer grants in WebCraft's window",
        ))
    }
}

/// Says why `command` can't be applied to what is there, or `Ok`. Changes nothing.
/// The nodes inside `node`'s branches: those reached from its exits other than `next`, and onward from them.
fn inside(flow: &Flow, node: &str) -> std::collections::HashSet<String> {
    let mut seen = std::collections::HashSet::new();
    let mut todo: Vec<String> =
        flow.node(node).map(|n| n.next.iter().filter(|(port, _)| **port != Port::Next).map(|(_, to)| to.clone()).collect()).unwrap_or_default();
    while let Some(id) = todo.pop() {
        if id == node || !seen.insert(id.clone()) {
            continue;
        }
        if let Some(n) = flow.node(&id) {
            todo.extend(n.next.values().cloned());
        }
    }
    seen
}

/// Whether a chain of exits leads from `from` to `to`.
fn leads(flow: &Flow, from: &str, to: &str) -> bool {
    let mut seen = std::collections::HashSet::new();
    let mut todo: Vec<&str> = flow.node(from).map(|n| n.next.values().map(String::as_str).collect()).unwrap_or_default();
    while let Some(id) = todo.pop() {
        if id == to {
            return true;
        }
        if seen.insert(id)
            && let Some(n) = flow.node(id)
        {
            todo.extend(n.next.values().map(String::as_str));
        }
    }
    false
}

/// Each node that reads data from a node of the flow that doesn't run before it, with that node: what `serve` couldn't read.
fn read_too_soon(flow: &Flow) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for reader in &flow.nodes {
        for input in reader.wired().values() {
            if let Input::Wire { node: from, .. } = input
                && *from != reader.id
                && flow.node(from).is_some()
                && !leads(flow, from, &reader.id)
            {
                out.push((reader.id.clone(), from.clone()));
            }
        }
    }
    out
}

/// `flow` with `node` moved to `after` ([`Command::MoveNode`]), or why not.
fn moved(flow: &Flow, node: &str, after: Option<&After>) -> Result<Flow, EditError> {
    let f = &flow.id;
    let place = || format!("flow {f}");
    let found = flow.node(node).ok_or_else(|| refused(place(), format!("the flow has no node {node:?}")))?;
    let already = match after {
        Some(After { node: to, port }) => {
            let before = flow.node(to).ok_or_else(|| refused(place(), format!("the flow has no node {to:?}")))?;
            if !before.kind.ports().contains(port) {
                return Err(refused(place(), format!("a {} node has no {} exit to put a node after", before.kind.word(), port.word())));
            }
            if to == node && *port == Port::Next {
                return Err(refused(place(), format!("{node:?} is already there")));
            }
            if to == node || inside(flow, node).contains(to) {
                return Err(refused(place(), format!("{node:?} can't go inside itself")));
            }
            before.next.get(port).map(String::as_str) == Some(node)
        }
        None => flow.start.as_deref() == Some(node),
    };
    if already {
        return Err(refused(place(), format!("{node:?} is already there")));
    }
    let mut out = flow.clone();
    // Out, as LiftNode takes it out: what went to it goes where its next went.
    let onward = found.next.get(&Port::Next).cloned();
    for other in out.nodes.iter_mut().filter(|n| n.id != node) {
        match &onward {
            Some(onward) => other.next.values_mut().filter(|to| *to == node).for_each(|to| to.clone_from(onward)),
            None => other.next.retain(|_, to| to != node),
        }
    }
    if out.start.as_deref() == Some(node) {
        out.start.clone_from(&onward);
    }
    // In, as InsertNode puts it in.
    let old = match after {
        Some(After { node: to, port }) => out.node(to).and_then(|n| n.next.get(port)).cloned(),
        None => out.start.clone(),
    };
    let ends = !found.kind.ports().contains(&Port::Next);
    if let (Some(old), true) = (&old, ends) {
        return Err(refused(
            place(),
            format!("a {} node has no next exit, so it can't go in front of {old:?}; put it at the end of a stack", found.kind.word()),
        ));
    }
    let moving = node_mut(&mut out, node)?;
    match old {
        Some(old) => {
            moving.next.insert(Port::Next, old);
        }
        None => {
            moving.next.remove(&Port::Next);
        }
    }
    match after {
        Some(After { node: to, port }) => {
            node_mut(&mut out, to)?.next.insert(*port, node.to_owned());
        }
        None => out.start = Some(node.to_owned()),
    }
    // A move never leaves a node reading from one that no longer runs before it.
    let was = read_too_soon(flow);
    if let Some((reader, from)) = read_too_soon(&out).into_iter().find(|pair| !was.contains(pair)) {
        return Err(refused(place(), format!("{reader:?} reads data from {from:?}, which wouldn't run before it there")));
    }
    Ok(out)
}

pub(crate) fn validate(doc: &Document, command: &Command) -> Result<(), EditError> {
    let site = &doc.site;
    match command {
        // Who may see a collection's rows on a page is the designer's choice and no agent's (WC-28a): a collection comes in as
        // hidden, and `SetShownTo` is the one command that opens it.
        Command::AddCollection { collection: c } if c.shown_to.is_some() => Err(refused(
            format!("collection {}", c.name),
            "who may see a collection on a page is set by the designer in WebCraft's window (setShownTo), not carried in with the collection",
        )),
        Command::AddCollection { .. } => Ok(()),
        Command::AddFlow { flow: added } => added.nodes.iter().try_for_each(|n| starts_without_grants(&n.kind, None)),
        Command::RenameCollection { from: name, .. } | Command::RemoveCollection { name } => collection(site, name).map(|_| ()),
        Command::AddField { collection: c, .. } => collection(site, c).map(|_| ()),
        Command::RenameField { collection: c, from: name, .. } | Command::RemoveField { collection: c, name } => collection(site, c)?
            .field(name)
            .map(|_| ())
            .ok_or_else(|| refused(format!("collection {c}"), format!("the collection has no field {name:?}"))),
        Command::RenameFlow { from: id, .. } => flow(site, id).map(|_| ()),
        Command::RemoveFlow { id } => {
            flow(site, id)?;
            // A form may name a flow not made yet (#61), but removing one a form sends to is refused: point the form elsewhere first.
            if !webcraft_model::forms_naming(site, id).is_empty() {
                return Err(refused(format!("flow {id}"), format!("a form sends to the flow {id:?}; point it at another flow first")));
            }
            Ok(())
        }
        Command::AddNode { flow: f, node } => {
            flow(site, f)?;
            starts_without_grants(&node.kind, None)
        }
        Command::RenameNode { flow: f, from: node, .. }
        | Command::RemoveNode { flow: f, node }
        | Command::WireInput { flow: f, node, .. }
        | Command::SetNext { flow: f, node, .. } => {
            flow(site, f)?.node(node).map(|_| ()).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {node:?}")))
        }
        Command::SetStart { flow: f, .. } | Command::SetTrigger { flow: f, .. } => flow(site, f).map(|_| ()),
        Command::SetField { collection: c, field } => collection(site, c)?.field(&field.name).map(|_| ()).ok_or_else(|| {
            refused(format!("collection {c}"), format!("the collection has no field {:?}; a field's name is changed by renaming it", field.name))
        }),
        Command::SetNodeKind { flow: f, node, kind } => {
            let found = flow(site, f)?.node(node).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {node:?}")))?;
            if std::mem::discriminant(&found.kind) == std::mem::discriminant(kind) {
                starts_without_grants(kind, Some(&found.kind))
            } else {
                Err(refused(
                    format!("flow {f}"),
                    format!("a node's kind is chosen when it is added: remove {node:?} and add a {} node instead", kind.word()),
                ))
            }
        }
        Command::InsertNode { flow: f, node, after } => {
            starts_without_grants(&node.kind, None)?;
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
        Command::MoveNode { flow: f, node, after } => moved(flow(site, f)?, node, after.as_ref()).map(|_| ()),
        Command::SetComponent { flow: f, node, .. } | Command::SetGrants { flow: f, node, .. } => {
            let found = flow(site, f)?.node(node).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {node:?}")))?;
            match found.kind {
                NodeKind::Component { .. } => Ok(()),
                _ => Err(refused(format!("flow {f}"), format!("the node {node:?} is a {} node, not a component", found.kind.word()))),
            }
        }
        Command::AddProvider { .. } | Command::AddRole { .. } => Ok(()),
        Command::SetPageInputs { index, .. } | Command::SetPageItem { index, .. } | Command::SetPageFeed { index, .. } => {
            site.pages.get(*index).map(|_| ()).ok_or_else(|| refused(format!("page {index}"), format!("there is no page at {index}")))
        }
        Command::SetShownTo { collection: c, .. } => collection(site, c).map(|_| ()),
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
                // Taking it out of the rule without a word could leave a rule that keeps nobody apart.
                None if site.backend.roles_apart.iter().any(|a| a.role == *name || a.not_with.contains(name)) => {
                    Err(refused(format!("role {name}"), format!("the role {name:?} is kept apart from another; let that go first")))
                }
                None => Ok(()),
            }
        }
        Command::RenameRole { from, .. } => role(site, from),
        Command::KeepRoleApart { role: name, .. } => role(site, name),
        Command::SetFlowAccess { flow: f, .. } => flow(site, f).map(|_| ()),
        Command::SetPageAccess { index, .. } => {
            site.pages.get(*index).map(|_| ()).ok_or_else(|| refused(format!("page {index}"), format!("there is no page at {index}")))
        }
        Command::AddService { id } => match site.backend.service(id) {
            Some(_) => Err(refused(format!("service {id}"), format!("there is already a service {id:?}"))),
            None => Ok(()),
        },
        Command::RemoveService { id } => {
            let s = service(site, id)?;
            match (s.collections.first(), s.flows.first()) {
                (Some(c), _) => Err(refused(
                    format!("service {id}"),
                    format!("the service {id:?} owns the collection {c:?}; move what it owns to another service first"),
                )),
                (None, Some(f)) => Err(refused(
                    format!("service {id}"),
                    format!("the service {id:?} owns the flow {f:?}; move what it owns to another service first"),
                )),
                (None, None) => Ok(()),
            }
        }
        Command::RenameService { from, to } => {
            service(site, from)?;
            if from != to && site.backend.service(to).is_some() {
                return Err(refused(format!("service {from}"), format!("there is already a service {to:?}")));
            }
            Ok(())
        }
        Command::MoveToService { flow: f, collection: c, service: to } => {
            service(site, to)?;
            if f.is_none() && c.is_none() {
                return Err(refused("move", "give the flow or the collection to move"));
            }
            // A flow and the collection it uses may go together: either alone would leave the flow reading another service's data.
            if let Some(f) = f {
                flow(site, f)?;
                if site.backend.service_of_flow(f) == Some(to.as_str()) {
                    return Err(refused(format!("flow {f}"), format!("it is already in the service {to:?}")));
                }
            }
            if let Some(c) = c {
                collection(site, c)?;
                if site.backend.service_of_collection(c) == Some(to.as_str()) {
                    return Err(refused(format!("collection {c}"), format!("it is already in the service {to:?}")));
                }
            }
            Ok(())
        }
        Command::SetFront { service: Some(id) } => service(site, id).map(|_| ()),
        Command::SealForm { flow: f, to } => crate::sealing::seal_form_ok(site, f, to),
        Command::LiftNode { flow: f, node } => {
            let found = flow(site, f)?;
            let lifted = found.node(node).ok_or_else(|| refused(format!("flow {f}"), format!("the flow has no node {node:?}")))?;
            if let Some(reader) =
                found.nodes.iter().find(|n| n.id != *node && n.wired().values().any(|i| matches!(i, Input::Wire { node: from, .. } if from == node)))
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
            | Command::RenameFlow { .. }
            | Command::RemoveFlow { .. }
            | Command::AddNode { .. }
            | Command::RenameNode { .. }
            | Command::RemoveNode { .. }
            | Command::WireInput { .. }
            | Command::SetNext { .. }
            | Command::SetStart { .. }
            | Command::SetField { .. }
            | Command::SetTrigger { .. }
            | Command::SetNodeKind { .. }
            | Command::SetComponent { .. }
            | Command::SetGrants { .. }
            | Command::InsertNode { .. }
            | Command::LiftNode { .. }
            | Command::MoveNode { .. }
            | Command::SealForm { .. }
            | Command::AddProvider { .. }
            | Command::RemoveProvider { .. }
            | Command::SetProvider { .. }
            | Command::AddRole { .. }
            | Command::RemoveRole { .. }
            | Command::RenameRole { .. }
            | Command::KeepRoleApart { .. }
            | Command::SetFlowAccess { .. }
            | Command::SetPageAccess { .. }
            | Command::SetPageInputs { .. }
            | Command::SetPageItem { .. }
            | Command::SetPageFeed { .. }
            | Command::SetShownTo { .. }
            | Command::AddService { .. }
            | Command::RemoveService { .. }
            | Command::RenameService { .. }
            | Command::MoveToService { .. }
            | Command::SetFront { .. }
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
                NodeKind::Validate { fields: list }
                | NodeKind::Seal { fields: list, .. }
                | NodeKind::Respond { response: Response::Json { fields: list } } => fields(list, &mut change),
                NodeKind::Value { source: ValueSource::Literal { kind, .. } } => walk(kind, &mut change),
                NodeKind::Component { inputs, outputs, .. } => {
                    fields(inputs, &mut change);
                    fields(outputs, &mut change);
                }
                _ => {}
            }
        }
    }
}

/// Every form that named the flow `from` now names `to`. Walked without recursion, as [`webcraft_model::forms_naming`] is.
fn rename_forms(site: &mut Site, from: &str, to: &str) {
    for page in &mut site.pages {
        let mut todo: Vec<&mut webcraft_model::Element> = page.body.iter_mut().collect();
        while let Some(el) = todo.pop() {
            if let Tag::Form { flow: Some(id), .. } = &mut el.tag
                && id == from
            {
                *id = to.to_owned();
            }
            todo.extend(el.children.iter_mut());
        }
    }
}

/// The service that takes what is added to a backend that has services: the front, or the first. `None` for one without.
fn new_owner(site: &mut Site) -> Option<&mut Service> {
    let front = site.backend.front.clone();
    let at = front.and_then(|f| site.backend.services.iter().position(|s| s.id == f)).unwrap_or(0);
    site.backend.services.get_mut(at)
}

/// The change itself. Called after [`validate`]; the backend's rules are judged by the caller afterwards.
pub(crate) fn perform(doc: &mut Document, command: Command) -> Result<(), EditError> {
    let site = &mut doc.site;
    match command {
        Command::AddCollection { collection } => {
            // A site split into services never has a collection that nobody owns: it goes where the pages are served, or the first.
            if let Some(owner) = new_owner(site) {
                owner.collections.push(collection.name.clone());
            }
            site.backend.collections.push(collection);
        }
        Command::RenameCollection { from, to } => {
            if let Some(c) = site.backend.collections.iter_mut().find(|c| c.name == from) {
                c.name.clone_from(&to);
            }
            for s in &mut site.backend.services {
                s.collections.iter_mut().filter(|c| **c == from).for_each(|c| c.clone_from(&to));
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
                    if let Some(collection) = node.kind.collection_mut()
                        && *collection == from
                    {
                        collection.clone_from(&to);
                    }
                    // A grant names the collection too; the same access under the new name, nothing added.
                    if let NodeKind::Component { grants, .. } = &mut node.kind {
                        for name in grants.read.iter_mut().chain(grants.write.iter_mut()).filter(|n| **n == from) {
                            name.clone_from(&to);
                        }
                    }
                }
            }
        }
        Command::RemoveCollection { name } => {
            site.backend.collections.retain(|c| c.name != name);
            site.backend.services.iter_mut().for_each(|s| s.collections.retain(|c| *c != name));
        }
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
            for x in site.backend.collections.iter_mut().filter(|x| x.name == c) {
                if let Some(Access::Named { fields, .. }) = &mut x.shown_to {
                    fields.iter_mut().filter(|f| **f == from).for_each(|f| f.clone_from(&to));
                }
            }
            for page in site.pages.iter_mut().filter(|p| p.item.as_ref() == Some(&c)) {
                page.title = page.title.replace(&format!("{{{from}}}"), &format!("{{{to}}}"));
            }
            for flow in &mut site.backend.flows {
                // The nodes that read this collection, and so the ids whose outputs are its fields.
                let reads: Vec<String> =
                    flow.nodes.iter().filter(|n| matches!(&n.kind, NodeKind::Get { collection } if *collection == c)).map(|n| n.id.clone()).collect();
                for node in &mut flow.nodes {
                    match &mut node.kind {
                        NodeKind::List { collection, filter: Some(filter), .. } if *collection == c && *filter == from => filter.clone_from(&to),
                        NodeKind::Total { collection, filter, sum } if *collection == c => {
                            sum.iter_mut().filter(|s| **s == from).for_each(|s| s.clone_from(&to));
                            let mut at = filter.as_mut();
                            while let Some(f) = at {
                                if f.field == from {
                                    f.field.clone_from(&to);
                                }
                                at = f.and.as_deref_mut();
                            }
                        }
                        NodeKind::Store { collection } | NodeKind::Update { collection } if *collection == c => {
                            if let Some(input) = node.inputs.remove(&from) {
                                node.inputs.insert(to.clone(), input);
                            }
                        }
                        _ => {}
                    }
                    for input in node.wired_mut().values_mut() {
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
        Command::AddFlow { flow } => {
            if let Some(owner) = new_owner(site) {
                owner.flows.push(flow.id.clone());
            }
            site.backend.flows.push(flow);
        }
        Command::RenameFlow { from, to } => {
            if let Some(flow) = site.backend.flows.iter_mut().find(|f| f.id == from) {
                flow.id.clone_from(&to);
            }
            for s in &mut site.backend.services {
                s.flows.iter_mut().filter(|f| **f == from).for_each(|f| f.clone_from(&to));
            }
            rename_forms(site, &from, &to);
        }
        Command::RemoveFlow { id } => {
            site.backend.flows.retain(|f| f.id != id);
            site.backend.services.iter_mut().for_each(|s| s.flows.retain(|f| *f != id));
        }
        Command::AddNode { flow: f, node } => flow_mut(site, &f)?.nodes.push(node),
        Command::RenameNode { flow: f, from, to } => {
            let flow = flow_mut(site, &f)?;
            if let Some(n) = flow.nodes.iter_mut().find(|n| n.id == from) {
                n.id.clone_from(&to);
            }
            if flow.start.as_deref() == Some(from.as_str()) {
                flow.start = Some(to.clone());
            }
            for n in &mut flow.nodes {
                n.next.values_mut().filter(|id| **id == from).for_each(|id| id.clone_from(&to));
                for input in n.wired_mut().values_mut() {
                    if let Input::Wire { node, .. } = input
                        && *node == from
                    {
                        node.clone_from(&to);
                    }
                }
            }
        }
        Command::RemoveNode { flow: f, node } => flow_mut(site, &f)?.nodes.retain(|n| n.id != node),
        Command::WireInput { flow: f, node, input, from } => {
            // A page answer's wires are its `values` (WC-28a); every other node's are its `inputs`.
            let wired = node_mut(flow_mut(site, &f)?, &node)?.wired_mut();
            match from {
                Some(source) => {
                    wired.insert(input, source);
                }
                None => {
                    wired.remove(&input);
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
            let keep: Option<Vec<String>> = inputs_of(&kind, site).ok().map(|sockets| sockets.into_iter().map(|s| s.name).collect());
            let n = node_mut(flow_mut(site, &f)?, &node)?;
            n.kind = kind;
            if let Some(keep) = keep {
                n.inputs.retain(|name, _| keep.contains(name));
            }
        }
        Command::SetComponent { flow: f, node, file, sha256, inputs: new_inputs, outputs: new_outputs } => {
            let n = node_mut(flow_mut(site, &f)?, &node)?;
            if let NodeKind::Component { file: held_file, sha256: held_sha, inputs, outputs, .. } = &mut n.kind {
                *held_file = file;
                *held_sha = sha256;
                *inputs = new_inputs;
                *outputs = new_outputs;
                // Wires into inputs the component no longer declares go with them; wires out of a dropped output are the judgment's.
                let keep: Vec<String> = inputs.iter().map(|i| i.name.clone()).collect();
                n.inputs.retain(|name, _| keep.contains(name));
            }
        }
        Command::SetGrants { flow: f, node, grants, .. } => {
            let n = node_mut(flow_mut(site, &f)?, &node)?;
            if let NodeKind::Component { grants: held, .. } = &mut n.kind {
                *held = grants;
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
            for r in site.backend.roles_apart.iter_mut().flat_map(|a| std::iter::once(&mut a.role).chain(&mut a.not_with)).filter(|r| **r == from) {
                r.clone_from(&to);
            }
            let rename = |access: &mut Access| {
                if let Access::Role { name } | Access::Named { role: Some(name), .. } = access
                    && *name == from
                {
                    name.clone_from(&to);
                }
            };
            site.backend.flows.iter_mut().for_each(|f| rename(&mut f.access));
            site.pages.iter_mut().for_each(|p| rename(&mut p.access));
            for shown_to in site.backend.collections.iter_mut().filter_map(|c| c.shown_to.as_mut()) {
                rename(shown_to);
            }
        }
        Command::KeepRoleApart { role, not_with } => {
            site.backend.roles_apart.retain(|a| a.role != role);
            if !not_with.is_empty() {
                site.backend.roles_apart.push(RoleApart { role, not_with });
            }
        }
        Command::SetFlowAccess { flow: f, access } => flow_mut(site, &f)?.access = access,
        Command::SetPageAccess { index, access } => {
            if let Some(page) = site.pages.get_mut(index) {
                page.access = access;
            }
        }
        Command::SetPageInputs { index, inputs } => {
            if let Some(page) = site.pages.get_mut(index) {
                page.inputs = inputs;
            }
        }
        Command::SetPageItem { index, item } => {
            if let Some(page) = site.pages.get_mut(index) {
                page.item = item;
            }
        }
        Command::SetPageFeed { index, feed } => {
            if let Some(page) = site.pages.get_mut(index) {
                page.feed = feed;
            }
        }
        Command::SetShownTo { collection: c, shown_to, .. } => {
            if let Some(found) = site.backend.collections.iter_mut().find(|x| x.name == c) {
                found.shown_to = shown_to;
            }
        }
        Command::AddService { id } => {
            let mut fresh = Service::new(id);
            // The first service takes everything, so the site is never half in a service and half in none.
            if site.backend.services.is_empty() {
                fresh.collections = site.backend.collections.iter().map(|c| c.name.clone()).collect();
                fresh.flows = site.backend.flows.iter().map(|f| f.id.clone()).collect();
            }
            site.backend.services.push(fresh);
        }
        Command::RemoveService { id } => {
            site.backend.services.retain(|s| s.id != id);
            if site.backend.front.as_deref() == Some(id.as_str()) {
                site.backend.front = None;
            }
        }
        Command::RenameService { from, to } => {
            if let Some(s) = site.backend.services.iter_mut().find(|s| s.id == from) {
                s.id.clone_from(&to);
            }
            if site.backend.front.as_deref() == Some(from.as_str()) {
                site.backend.front = Some(to);
            }
        }
        Command::MoveToService { flow: f, collection: c, service: to } => {
            // Moving into a service that owns it is refused by `validate`, so each is in exactly one place afterwards.
            for s in &mut site.backend.services {
                if let Some(f) = &f {
                    s.flows.retain(|x| x != f);
                }
                if let Some(c) = &c {
                    s.collections.retain(|x| x != c);
                }
            }
            if let Some(s) = site.backend.services.iter_mut().find(|s| s.id == to) {
                s.flows.extend(f);
                s.collections.extend(c);
            }
        }
        Command::SetFront { service } => site.backend.front = service,
        Command::SealForm { flow: f, to } => {
            crate::sealing::seal_form(site, &f, &to)?;
        }
        Command::MoveNode { flow: f, node, after } => {
            let flow = flow_mut(site, &f)?;
            *flow = moved(flow, &node, after.as_ref())?;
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
