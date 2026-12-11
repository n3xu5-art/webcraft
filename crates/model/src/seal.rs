//! Sealing in the model (WC-35a, `docs/design.md` §27): where a value that a `Seal` node encrypts is allowed to go, and how much sealing a
//! site has.
//!
//! The kinds do most of it: only a `Seal` makes a [`FieldKind::Sealed`], and nothing else fits a field of that kind, so plain text can't be
//! stored there. What the kinds can't say is judged here ([`seal_faults`]): the value that was sealed must not be written down anywhere else.
//! It is a problem while editing, so a flow can be built in any order, and export and `serve` refuse it ([`sealing_ok`]).

use std::collections::BTreeSet;

use crate::backend::{BackendError, TRIGGER};
use crate::{Field, FieldKind, Flow, Input, Node, NodeKind, Site, Trigger, ValueSource};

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
    /// The value it seals was written down before it got here: it came in a message, which waits in the sender's database, or was read from a
    /// collection.
    AlreadyStored,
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
        }
    }
}

/// Where a value first comes from: a node and its output.
type Root = (String, String);

/// Follows a wire back through the nodes that only pass a value on (`Validate`, a request's `Value`, `ForEach`) to where it comes from.
fn root(flow: &Flow, mut from: String, mut output: String) -> Root {
    // Each step goes to another node, and the wires have no circle (`backend_ok`); the bound is for a site that wasn't judged.
    for _ in 0..=flow.nodes.len() {
        let Some(node) = flow.node(&from) else { break };
        let input = match &node.kind {
            NodeKind::Validate { .. } => node.inputs.get(&output),
            NodeKind::ForEach => node.inputs.get("items"),
            NodeKind::Value { source: ValueSource::Request { field } } => {
                output.clone_from(field);
                TRIGGER.clone_into(&mut from);
                break;
            }
            _ => None,
        };
        let Some(Input::Wire { node: next, output: out }) = input else { break };
        (from, output) = (next.clone(), out.clone());
    }
    (from, output)
}

fn roots<'a>(flow: &'a Flow, node: &'a Node) -> impl Iterator<Item = Root> + 'a {
    node.wired().values().filter_map(|input| match input {
        Input::Wire { node, output } => Some(root(flow, node.clone(), output.clone())),
        Input::Literal(_) => None,
    })
}

/// Every place where what a flow seals is readable anyway, flow by flow, node by node.
pub fn seal_faults(site: &Site) -> Vec<SealFault> {
    let mut out = Vec::new();
    for flow in &site.backend.flows {
        let is_seal = |n: &&Node| matches!(n.kind, NodeKind::Seal { .. });
        let sealed: BTreeSet<Root> = flow.nodes.iter().filter(is_seal).flat_map(|n| roots(flow, n)).collect();
        if sealed.is_empty() {
            continue;
        }
        let said = |(node, output): &Root| if node == TRIGGER { output.clone() } else { format!("{node}.{output}") };
        for node in &flow.nodes {
            let why = match &node.kind {
                NodeKind::Seal { .. } => SealWhy::AlreadyStored,
                // These read a value and keep nothing of it.
                NodeKind::Validate { .. } | NodeKind::If { .. } | NodeKind::ForEach | NodeKind::Value { .. } => continue,
                _ => SealWhy::GoesElsewhere,
            };
            let mut seen = BTreeSet::new();
            for from in roots(flow, node) {
                let fault = match why {
                    SealWhy::GoesElsewhere => sealed.contains(&from),
                    SealWhy::AlreadyStored if from.0 == TRIGGER => matches!(flow.trigger, Trigger::Message { .. }),
                    SealWhy::AlreadyStored => flow.node(&from.0).is_some_and(|n| matches!(n.kind, NodeKind::Get { .. } | NodeKind::List { .. })),
                };
                if fault && seen.insert(from.clone()) {
                    out.push(SealFault { flow: flow.id.clone(), node: node.id.clone(), value: said(&from), why });
                }
            }
        }
    }
    out
}

/// No flow gives away what it seals; the first that does is returned. Run by export and `serve`, not by [`crate::backend_ok`]: see
/// [`seal_faults`].
pub fn sealing_ok(site: &Site) -> Result<(), BackendError> {
    match seal_faults(site).into_iter().next() {
        Some(fault) => Err(BackendError { place: format!("flow {}, node {}", fault.flow, fault.node), why: fault.to_string() }),
        None => Ok(()),
    }
}

/// How much of a site is sealed: its `Seal` nodes, the values wired into them, and the `Sealed` fields of its collections and messages. An
/// agent may raise it and never lower it (`webcraft-edit`).
pub fn sealing_count(site: &Site) -> usize {
    let fields = |fields: &[Field]| fields.iter().filter(|f| f.kind == FieldKind::Sealed).count();
    let collections: usize = site.backend.collections.iter().map(|c| fields(&c.fields)).sum();
    let flows: usize = site
        .backend
        .flows
        .iter()
        .map(|flow| {
            let carried = match &flow.trigger {
                Trigger::Message { fields: f, .. } => fields(f),
                _ => 0,
            };
            let seals = flow.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Seal { .. }));
            carried + seals.map(|n| 1 + n.inputs.values().filter(|i| matches!(i, Input::Wire { .. })).count()).sum::<usize>()
        })
        .sum();
    collections + flows
}
