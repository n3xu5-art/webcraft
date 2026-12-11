//! Sealing in the model (WC-35a, `docs/design.md` §27): where a value that a `Seal` node encrypts is allowed to go, and what a change to a
//! site takes away from its sealing ([`unsealing`]).
//!
//! The kinds do most of it: only a `Seal` makes a [`FieldKind::Sealed`], and nothing else fits a field of that kind, so plain text can't be
//! stored there. What the kinds can't say is judged here ([`seal_faults`]): the value that was sealed must not be written down anywhere else.
//! It is a problem while editing, so a flow can be built in any order, and export and `serve` refuse it ([`sealing_ok`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::backend::{BackendError, TRIGGER};
use crate::{Element, Field, FieldKind, Flow, Input, Method, Node, NodeKind, Site, Tag, Trigger, ValueSource};

/// The first line of a sealed value, and the last.
pub const SEALED_HEAD: &str = "-----BEGIN PGP MESSAGE-----";
pub const SEALED_TAIL: &str = "-----END PGP MESSAGE-----";
/// The most characters of a sealed value: 64 KiB sealed to eight keys is well under this.
pub const SEALED_MAX_CHARS: usize = 128 * 1024;

/// Whether `text` has the shape of a sealed value: an armoured OpenPGP message and nothing else. What is in it, and who can open it, only the
/// holder of a key can say.
pub fn sealed_ok(text: &str) -> bool {
    let body = text.strip_prefix(SEALED_HEAD).and_then(|t| t.trim_end().strip_suffix(SEALED_TAIL));
    let armour = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'\r' | b'\n');
    text.len() <= SEALED_MAX_CHARS && body.is_some_and(|b| b.starts_with(['\r', '\n']) && b.bytes().all(armour))
}

/// Why what a `Seal` protects is readable anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SealWhy {
    /// The value it seals is wired to this node as well, which writes it down or gives it away.
    GoesElsewhere,
    /// The value it seals was written down before it got here: it came in a message, which waits in the sender's database, or everything it
    /// seals was read from a collection.
    AlreadyStored,
    /// The value came in the address of a request (a `GET` or `DELETE`), which browsers remember and the servers on the way write down.
    InAddress,
}

/// One place where what is sealed is readable anyway.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealFault {
    pub flow: String,
    /// The node that gives the value away, or for [`SealWhy::AlreadyStored`] the `Seal` itself.
    pub node: String,
    /// The value, as where it comes from: `message` of the request, or `node.output`.
    pub value: String,
    pub why: SealWhy,
}

impl std::fmt::Display for SealFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { flow, node, value, why } = self;
        match why {
            SealWhy::GoesElsewhere => write!(
                f,
                "the flow {flow:?} seals {value:?}, and its node {node:?} is given the same value unsealed: wire that node to the sealed one, or leave it out"
            ),
            SealWhy::AlreadyStored => write!(
                f,
                "the node {node:?} of the flow {flow:?} seals {value:?} too late: it was already written down, readable, before this flow ran. Seal it in the flow that takes the form or request"
            ),
            SealWhy::InAddress => write!(
                f,
                "the node {node:?} of the flow {flow:?} seals {value:?}, which comes in the request's address, where browsers and servers on the way keep it: take it by post"
            ),
        }
    }
}

/// Where a value first comes from: a node and its output.
type Root = (String, String);

/// Follows a wire back through the nodes that pass a value on to where it comes from. A `Validate`, a request's `Value` and a `ForEach` pass one
/// on as it is. What a component gives may hold anything it was given, so it comes from all of that, and from itself.
fn roots_of(flow: &Flow, from: &str, output: &str) -> BTreeSet<Root> {
    let mut out = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut todo = vec![(from.to_owned(), output.to_owned())];
    while let Some(at) = todo.pop() {
        if !seen.insert(at.clone()) {
            continue;
        }
        let (from, output) = &at;
        let Some(node) = flow.node(from) else {
            out.insert(at);
            continue;
        };
        let wired = |input: Option<&Input>| match input {
            Some(Input::Wire { node, output }) => Some((node.clone(), output.clone())),
            _ => None,
        };
        match &node.kind {
            NodeKind::Validate { .. } => todo.extend(wired(node.inputs.get(output))),
            NodeKind::ForEach => todo.extend(wired(node.inputs.get("items"))),
            NodeKind::Value { source: ValueSource::Request { field } } => {
                out.insert((TRIGGER.to_owned(), field.clone()));
            }
            NodeKind::Component { .. } => {
                todo.extend(node.inputs.values().filter_map(|i| wired(Some(i))));
                out.insert(at);
            }
            _ => {
                out.insert(at);
            }
        }
    }
    out
}

/// Where everything wired to `node` comes from.
fn roots(flow: &Flow, node: &Node) -> BTreeSet<Root> {
    let mut out = BTreeSet::new();
    for input in node.wired().values() {
        if let Input::Wire { node, output } = input {
            out.extend(roots_of(flow, node, output));
        }
    }
    out
}

/// Whether a node only looks at what is wired to it, and keeps and shows nothing of it.
fn only_looks(kind: &NodeKind) -> bool {
    matches!(kind, NodeKind::Validate { .. } | NodeKind::If { .. } | NodeKind::ForEach | NodeKind::Value { .. })
}

/// Every place where what a flow seals is readable anyway, flow by flow, node by node.
pub fn seal_faults(site: &Site) -> Vec<SealFault> {
    let mut out = Vec::new();
    for flow in &site.backend.flows {
        let seals: Vec<&Node> = flow.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Seal { .. })).collect();
        let sealed: BTreeSet<Root> = seals.iter().flat_map(|n| roots(flow, n)).collect();
        if sealed.is_empty() {
            continue;
        }
        let mut say = |node: &Node, (from, output): &Root, why: SealWhy| {
            let value = if from == TRIGGER { output.clone() } else { format!("{from}.{output}") };
            out.push(SealFault { flow: flow.id.clone(), node: node.id.clone(), value, why });
        };
        let stored = |(from, _): &Root| flow.node(from).is_some_and(|n| matches!(n.kind, NodeKind::Get { .. } | NodeKind::List { .. }));
        let in_address = matches!(&flow.trigger, Trigger::Request { method: Method::Get | Method::Delete, .. });
        for node in &flow.nodes {
            let from = roots(flow, node);
            if matches!(node.kind, NodeKind::Seal { .. }) {
                // A row's reference sealed beside what a form sent takes nothing away; a seal of nothing but rows is too late.
                let all_stored = !from.is_empty() && from.iter().all(stored);
                for at in &from {
                    if at.0 != TRIGGER {
                        if all_stored {
                            say(node, at, SealWhy::AlreadyStored);
                        }
                    } else if matches!(flow.trigger, Trigger::Message { .. }) {
                        say(node, at, SealWhy::AlreadyStored);
                    } else if in_address && !at.1.starts_with(PERSON) {
                        say(node, at, SealWhy::InAddress);
                    }
                }
            } else if !only_looks(&node.kind) {
                for at in from.intersection(&sealed) {
                    say(node, at, SealWhy::GoesElsewhere);
                }
            }
        }
    }
    out
}

/// How the values of who is asking begin (`person.id`): the session's, not the request's.
const PERSON: &str = "person.";

/// No flow gives away what it seals; the first that does is returned. Run by export and `serve`, not by [`crate::backend_ok`]: see
/// [`seal_faults`].
pub fn sealing_ok(site: &Site) -> Result<(), BackendError> {
    match seal_faults(site).into_iter().next() {
        Some(fault) => Err(BackendError { place: format!("flow {}, node {}", fault.flow, fault.node), why: fault.to_string() }),
        None => Ok(()),
    }
}

/// What sealing a visitor of the site can rely on, for telling whether a change takes some away.
struct Promise {
    /// Each field of a form or request that is sealed, with the lists of keys it is sealed to: who can read it.
    sealed: BTreeMap<(String, String), BTreeSet<String>>,
    /// Each field of a form or request that is kept or handed on unsealed, by its flow.
    plain: BTreeSet<(String, String)>,
    /// How many forms send to a flow that keeps something unsealed, or to no flow of the site.
    plain_forms: usize,
    /// How many fields of collections and messages take only what is sealed.
    fields: usize,
}

impl Promise {
    fn of(site: &Site) -> Self {
        let count = |fields: &[Field]| fields.iter().filter(|f| f.kind == FieldKind::Sealed).count();
        let mut fields: usize = site.backend.collections.iter().map(|c| count(&c.fields)).sum();
        let mut sealed: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        let mut plain = BTreeSet::new();
        for flow in &site.backend.flows {
            match &flow.trigger {
                Trigger::Message { fields: f, .. } => {
                    fields += count(f);
                    continue;
                }
                Trigger::Schedule { .. } => continue,
                Trigger::Form | Trigger::Request { .. } => {}
            }
            for node in &flow.nodes {
                let sent = roots(flow, node).into_iter().filter(|(from, name)| from == TRIGGER && !name.starts_with(PERSON));
                let sent = sent.map(|(_, name)| (flow.id.clone(), name));
                match &node.kind {
                    NodeKind::Seal { to, .. } => sent.for_each(|at| {
                        sealed.entry(at).or_default().insert(to.clone());
                    }),
                    kind if only_looks(kind) => {}
                    // An answer goes back to the one who sent it.
                    NodeKind::Respond { .. } => {}
                    _ => plain.extend(sent),
                }
            }
        }
        let mut plain_forms = 0usize;
        for page in &site.pages {
            let mut todo: Vec<&Element> = page.body.iter().collect();
            while let Some(el) = todo.pop() {
                if let Tag::Form { flow, .. } = &el.tag {
                    let safe = flow.as_ref().is_some_and(|id| {
                        site.backend.flow(id).is_some_and(|f| f.trigger == Trigger::Form) && !plain.iter().any(|(flow, _)| flow == id)
                    });
                    plain_forms += usize::from(!safe);
                }
                todo.extend(el.children.iter());
            }
        }
        Self { sealed, plain, plain_forms, fields }
    }
}

/// What a change from `before` to `after` takes away from the sealing a visitor can rely on, as a sentence, or `None` when it takes nothing. For a
/// change an agent asks for: on a site that seals anything, only the designer may
/// - leave a value unsealed that was sealed, or change which keys it is sealed to;
/// - let a field take plain text that took only sealed values;
/// - add a place where what a visitor sends is kept unsealed, or a form that sends to one.
///
/// The last is wider than what was sealed before on purpose: a form can be copied and the copy pointed elsewhere, and nothing in a site says which of
/// the two the visitor means. What the words of a page promise, no rule here can judge.
pub fn unsealing(before: &Site, after: &Site) -> Option<String> {
    let (was, is) = (Promise::of(before), Promise::of(after));
    if was.sealed.is_empty() && was.fields == 0 {
        return None;
    }
    for ((flow, field), lists) in &was.sealed {
        match is.sealed.get(&(flow.clone(), field.clone())) {
            None => return Some(format!("{field:?}, which the flow {flow:?} seals, would no longer be sealed")),
            Some(now) if now != lists => return Some(format!("{field:?}, which the flow {flow:?} seals, would be sealed to other keys")),
            Some(_) => {}
        }
    }
    if is.fields < was.fields {
        return Some("a field that takes only sealed values would take others, or be gone".to_owned());
    }
    if let Some((flow, field)) = is.plain.difference(&was.plain).next() {
        return Some(format!("this site seals what visitors send, and the flow {flow:?} would keep {field:?} unsealed"));
    }
    if is.plain_forms > was.plain_forms {
        return Some("this site seals what visitors send, and there would be another form whose answers aren't sealed".to_owned());
    }
    None
}
