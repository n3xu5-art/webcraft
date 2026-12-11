//! Services in the editor (WC-26e, `docs/design.md` §22): the questions about services that the Backend list, the inspector, the
//! block view and the node view share, and the words they say them in. A site that lists no services is one service that holds
//! everything, and nothing here shows a service for it: every function that makes words for a service says nothing then.
//!
//! The changes themselves are WC-26a's commands (`AddService`, `RemoveService`, `RenameService`, `MoveToService`, `SetFront`);
//! this file only works out which command a choice stands for.

use webcraft_edit::Command;
use webcraft_model::{Backend, Flow, NodeKind, SITE_SERVICE, Site, Trigger};

use crate::tr;

/// Whether the site is split into services. When it is not, no service is shown anywhere.
pub(crate) fn split(site: &Site) -> bool {
    !site.backend.services.is_empty()
}

/// The service a flow is in, in a site that is split; `None` otherwise.
pub(crate) fn flow_service<'a>(site: &'a Site, flow: &str) -> Option<&'a str> {
    split(site).then(|| site.backend.service_of_flow(flow).unwrap_or(SITE_SERVICE))
}

/// `name` with ", in the service orders" said after it, for assistive technology, when the site is split: so every node, socket and
/// stub says its service in words. Nothing is added for a site with no services.
pub(crate) fn with_service(site: &Site, flow: &str, name: String) -> String {
    match flow_service(site, flow) {
        Some(service) => format!("{name}, {} {service}", tr("in the service")),
        None => name,
    }
}

/// The names of the messages the site's flows take, in the flows' order, each once.
pub(crate) fn message_names(backend: &Backend) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for flow in &backend.flows {
        if let Trigger::Message { name, .. } = &flow.trigger
            && !names.contains(name)
        {
            names.push(name.clone());
        }
    }
    names
}

/// The flow that takes `message` and the service it is in (`None` for the service when the site is not split).
pub(crate) fn receiver<'a>(site: &'a Site, message: &str) -> Option<(&'a Flow, Option<&'a str>)> {
    let flow = site.backend.flow_taking(message)?;
    Some((flow, flow_service(site, &flow.id)))
}

/// A `Send` node somewhere in the site: its flow, its id and its message.
pub(crate) struct Sending {
    pub flow: String,
    pub node: String,
    pub message: String,
}

/// Every `Send` in the site, flow by flow.
pub(crate) fn sendings(backend: &Backend) -> Vec<Sending> {
    let mut found = Vec::new();
    for flow in &backend.flows {
        for node in &flow.nodes {
            if let NodeKind::Send { message } = &node.kind {
                found.push(Sending { flow: flow.id.clone(), node: node.id.clone(), message: message.clone() });
            }
        }
    }
    found
}

/// What a `Send` block says: "Send order_placed to orders", or that nobody takes it. Without services it is the older sentence,
/// which names no service.
pub(crate) fn send_words(site: &Site, message: &str) -> String {
    if !split(site) {
        return format!("{} {message}", tr("Send the message"));
    }
    match receiver(site, message) {
        Some((_, Some(service))) => format!("{} {message} {} {service}", tr("Send"), tr("to")),
        _ => format!("{} {message}: {}", tr("Send"), tr("nobody takes it")),
    }
}

/// Where a stub leads, in words: "orders › take_order", or that nobody takes the message.
pub(crate) fn place_words(service: Option<&str>, flow: &str) -> String {
    match service {
        Some(service) => format!("{service} › {flow}"),
        None => flow.to_owned(),
    }
}

/// The collections a flow's nodes use, each once, in the order the nodes use them.
pub(crate) fn collections_used(flow: &Flow) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    for node in &flow.nodes {
        if let NodeKind::Store { collection } | NodeKind::Get { collection } | NodeKind::List { collection, .. } = &node.kind
            && !used.contains(collection)
        {
            used.push(collection.clone());
        }
    }
    used
}

/// The flows in `service` whose nodes use `collection`.
pub(crate) fn flows_using<'a>(backend: &'a Backend, collection: &str, service: &str) -> Vec<&'a Flow> {
    backend.flows.iter().filter(|f| backend.service_of_flow(&f.id) == Some(service) && collections_used(f).iter().any(|c| c == collection)).collect()
}

/// One entry of a "Service" choice: its words, the command it stands for and what the status line says once it is done.
pub(crate) struct Move {
    pub label: String,
    pub command: Command,
    pub done: String,
}

/// The entries of a flow's "Service" choice, and the place of the one it is in now. One entry per service, in the site's order.
/// After them, for each other service, "<service>: Move with <collection>" when the flow uses exactly one collection and that
/// collection is in the flow's own service: the two go in one command, which is how a flow and its data change service together.
pub(crate) fn flow_moves(site: &Site, flow: &Flow) -> (Vec<Move>, usize) {
    let backend = &site.backend;
    let here = backend.service_of_flow(&flow.id).unwrap_or(SITE_SERVICE).to_owned();
    let mut moves: Vec<Move> = backend
        .services
        .iter()
        .map(|s| Move {
            label: s.id.clone(),
            command: Command::MoveToService { flow: Some(flow.id.clone()), collection: None, service: s.id.clone() },
            done: format!("{} {} {} {}", tr("Moved the flow"), flow.id, tr("to the service"), s.id),
        })
        .collect();
    let at = backend.services.iter().position(|s| s.id == here).unwrap_or(0);
    if let [only] = collections_used(flow).as_slice()
        && backend.service_of_collection(only) == Some(here.as_str())
    {
        for s in backend.services.iter().filter(|s| s.id != here) {
            moves.push(Move {
                label: format!("{}: {} {only}", s.id, tr("Move with")),
                command: Command::MoveToService { flow: Some(flow.id.clone()), collection: Some(only.clone()), service: s.id.clone() },
                done: format!("{} {} {} {only} {} {}", tr("Moved the flow"), flow.id, tr("and the collection"), tr("to the service"), s.id),
            });
        }
    }
    (moves, at)
}

/// The entries of a collection's "Service" choice, as [`flow_moves`] makes a flow's: the "Move with" entries are for the one flow of
/// its own service that uses it.
pub(crate) fn collection_moves(site: &Site, collection: &str) -> (Vec<Move>, usize) {
    let backend = &site.backend;
    let here = backend.service_of_collection(collection).unwrap_or(SITE_SERVICE).to_owned();
    let mut moves: Vec<Move> = backend
        .services
        .iter()
        .map(|s| Move {
            label: s.id.clone(),
            command: Command::MoveToService { flow: None, collection: Some(collection.to_owned()), service: s.id.clone() },
            done: format!("{} {collection} {} {}", tr("Moved the collection"), tr("to the service"), s.id),
        })
        .collect();
    let at = backend.services.iter().position(|s| s.id == here).unwrap_or(0);
    if let [only] = flows_using(backend, collection, &here).as_slice() {
        for s in backend.services.iter().filter(|s| s.id != here) {
            moves.push(Move {
                label: format!("{}: {} {}", s.id, tr("Move with"), only.id),
                command: Command::MoveToService { flow: Some(only.id.clone()), collection: Some(collection.to_owned()), service: s.id.clone() },
                done: format!("{} {collection} {} {} {} {}", tr("Moved the collection"), tr("and the flow"), only.id, tr("to the service"), s.id),
            });
        }
    }
    (moves, at)
}
