//! Sealing in the model (WC-35a, `docs/design.md` §27): where a value that a `Seal` node encrypts is allowed to go, and what a change to a
//! site takes away from its sealing ([`unsealing`]).
//!
//! The kinds do most of it: only a `Seal` makes a [`FieldKind::Sealed`], and nothing else fits a field of that kind, so plain text can't be
//! stored there. What the kinds can't say is judged here ([`seal_faults`]): the value that was sealed must not be written down anywhere else.
//! It is a problem while editing, so a flow can be built in any order, and export and `serve` refuse it ([`sealing_ok`]).

use std::collections::BTreeSet;

use crate::backend::{BackendError, Port, TRIGGER};
use crate::served::Idle;
use crate::{Access, Element, Field, FieldKind, Flow, Input, Method, Node, NodeKind, Profile, Site, Tag, Trigger, ValueSource, output_kind};

/// The first line of a sealed value, and the last.
pub const SEALED_HEAD: &str = "-----BEGIN PGP MESSAGE-----";
pub const SEALED_TAIL: &str = "-----END PGP MESSAGE-----";
/// The most characters of a sealed value: 64 KiB sealed to eight keys is well under this.
pub const SEALED_MAX_CHARS: usize = 128 * 1024;

/// A row id that can name a file in a parcel (`docs/design.md` §28.3): 1 to 64 letters, digits, `-` and `_`. `serve` and the parcel both judge
/// by it.
pub fn tip_id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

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
            // Words hold every value put in them.
            NodeKind::Text { .. } => todo.extend(node.inputs.values().filter_map(|i| wired(Some(i)))),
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

/// The list of keys that `flow` seals to, and the names of what is sent to it that it seals; or why a page can't say that everything is sealed.
///
/// This asks more than [`seal_faults`], because the page makes a promise (`docs/design.md` §48.5). Every send must reach a `Seal` before the flow
/// takes one way or another, or a send could be kept with no key. Nothing may choose by what is sealed, since which way was taken tells what was
/// sent. And nothing may keep who sent it.
pub(crate) fn sealed_by(flow: &Flow) -> Result<(&str, BTreeSet<String>), Idle> {
    let mut to = None;
    let mut sealed = BTreeSet::new();
    for node in &flow.nodes {
        let NodeKind::Seal { to: list, .. } = &node.kind else { continue };
        if to.is_some_and(|other| other != list) {
            return Err(Idle::ManyLists);
        }
        to = Some(list.as_str());
        sealed.extend(roots(flow, node).into_iter().filter(|(from, _)| from == TRIGGER));
    }
    let to = to.ok_or(Idle::NotSealed)?;
    let mut at = flow.start.as_deref();
    let mut seen = BTreeSet::new();
    loop {
        let node = at.filter(|id| seen.insert(*id)).and_then(|id| flow.node(id)).ok_or(Idle::NotSealed)?;
        match &node.kind {
            NodeKind::Seal { .. } => break,
            NodeKind::If { .. } | NodeKind::ForEach => return Err(Idle::Chooses),
            _ => at = node.next.get(&Port::Next).map(String::as_str),
        }
    }
    for node in &flow.nodes {
        let from = roots(flow, node);
        if matches!(node.kind, NodeKind::If { .. } | NodeKind::ForEach) && !from.is_disjoint(&sealed) {
            return Err(Idle::Chooses);
        }
        let keeps = !matches!(node.kind, NodeKind::Seal { .. }) && !only_looks(&node.kind);
        if keeps && from.iter().any(|(from, name)| from == TRIGGER && name.starts_with(PERSON)) {
            return Err(Idle::KeepsWho);
        }
    }
    Ok((to, sealed.into_iter().map(|(_, name)| name).collect()))
}

/// Whether a node only looks at what is wired to it, and keeps and shows nothing of it.
fn only_looks(kind: &NodeKind) -> bool {
    matches!(kind, NodeKind::Validate { .. } | NodeKind::If { .. } | NodeKind::ForEach | NodeKind::Value { .. } | NodeKind::Text { .. })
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
        // Collections this flow itself puts what was sent into: reading it back and sealing that is too late, whatever is sealed beside it.
        let kept_here: BTreeSet<&str> = flow
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                NodeKind::Store { collection } | NodeKind::Update { collection } if roots(flow, n).iter().any(|(from, _)| from == TRIGGER) => {
                    Some(collection.as_str())
                }
                _ => None,
            })
            .collect();
        let read_back = |(from, output): &Root| matches!(flow.node(from).map(|n| &n.kind), Some(NodeKind::Get { collection }) if output != "id" && kept_here.contains(collection.as_str()));
        // A picture is only there to be sealed while the request that brought it is: one that a row names was written down as it was.
        let picture = |(from, output): &Root| matches!(output_kind(site, flow, from, output), Some(FieldKind::Picture { .. }));
        let in_address = matches!(&flow.trigger, Trigger::Request { method: Method::Get | Method::Delete, .. });
        for node in &flow.nodes {
            let from = roots(flow, node);
            if matches!(node.kind, NodeKind::Seal { .. }) {
                // A row of something else (what is ordered, its price) sealed beside what a form sent takes nothing away; a seal of nothing but
                // rows is too late.
                let all_stored = !from.is_empty() && from.iter().all(stored);
                for at in &from {
                    if at.0 != TRIGGER {
                        if all_stored || read_back(at) || picture(at) {
                            say(node, at, SealWhy::AlreadyStored);
                        }
                    } else if matches!(flow.trigger, Trigger::Message { .. }) {
                        say(node, at, SealWhy::AlreadyStored);
                    } else if in_address && !OWN.iter().any(|own| at.1.starts_with(own)) {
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

/// How the values begin that are the session's or the server's, not the request's: who is asking (`person.id`), and when (`time.now`).
const OWN: [&str; 2] = [PERSON, "time."];
const PERSON: &str = "person.";

/// No flow gives away what it seals; the first that does is returned. Run by export and `serve`, not by [`crate::backend_ok`]: see
/// [`seal_faults`].
pub fn sealing_ok(site: &Site) -> Result<(), BackendError> {
    match seal_faults(site).into_iter().next() {
        Some(fault) => Err(BackendError { place: format!("flow {}, node {}", fault.flow, fault.node), why: fault.to_string() }),
        None => Ok(()),
    }
}

/// What a change from `before` to `after` alters of what a visitor of a site that seals relies on, as a sentence, or `None` for nothing. For a change
/// an agent asks for. On a site that seals anything, these are the designer's, and stay exactly as they are:
/// - **every form, and every part that `serve` draws:** its controls, its words, where it sends and which versions show it. One more form, or one fewer, is a change;
/// - **who may open a form's page:** one that asks for signing in tells the server who writes;
/// - **code:** an HTML island or a page's code can hold a form or send one elsewhere, so none is added or changed, none is moved to a form's page,
///   and scripts that are blocked stay blocked. Code may be taken away;
/// - **the profile and the ways to sign in,** the site's and each mirror's. A profile may be put on, and a mirror added;
/// - **every flow that seals,** or takes a message that holds something sealed: its trigger, who may ask, its first node, its nodes and wires;
/// - **every collection those flows store into or read:** one more required field, for one, would make every tip fail, while the visitor is
///   thanked;
/// - **every field that takes only what is sealed.**
///
/// How a form looks, the words around it, pages, colours and every other flow are still anyone's. The list says what is kept, not what is harmful,
/// because there was always one more way round a list of harms (the review of WC-35a found seven). What the words of a page promise, and where its
/// links lead, no rule here can judge.
pub fn unsealing(before: &Site, after: &Site) -> Option<String> {
    let (was, is) = (Relied::of(before), Relied::of(after));
    if was.flows.is_empty() && was.fields.is_empty() {
        return None;
    }
    for flow in &was.flows {
        if after.backend.flow(&flow.id) != Some(*flow) {
            return Some(format!("the flow {:?}, which seals or carries what visitors send, would change", flow.id));
        }
        for node in &flow.nodes {
            if let Some(collection) = node.kind.collection()
                && before.backend.collection(collection) != after.backend.collection(collection)
            {
                return Some(format!("the collection {collection:?}, which keeps what visitors send, would change"));
            }
        }
    }
    if let Some((what, _, field)) = was.fields.iter().find(|f| !is.fields.contains(f)) {
        return Some(format!("{field:?} of {what:?}, which takes only sealed values, would take others or be gone"));
    }
    let sealed = |what: &str| Some(format!("this site seals what visitors send, and {what}"));
    if was.forms.len() != is.forms.len() || !within(&is.forms, &was.forms, |i, w| i.form == w.form) {
        return sealed("one of its forms would change, be added or be gone");
    }
    if !within(&is.forms, &was.forms, |i, w| i.form == w.form && i.access == w.access) {
        return sealed("who may open the page of one of its forms would change");
    }
    if !within(&is.code, &was.code, PartialEq::eq) {
        return sealed("code that could send it elsewhere would be added or changed");
    }
    if !within(&is.forms, &was.forms, |i, w| i.form == w.form && i.access == w.access && within(&i.code, &w.code, PartialEq::eq)) {
        return sealed("code that could send it elsewhere would be moved to the page of one of its forms");
    }
    if before.island_scripts.is_blocked() && !after.island_scripts.is_blocked() {
        return sealed("scripts that are blocked would run");
    }
    let looser = |was: Profile, is: Profile| was != is && !was.is_none();
    if looser(before.profile, after.profile)
        || before.mirrors.iter().any(|m| after.mirrors.iter().all(|a| a.id != m.id || looser(m.profile, a.profile)))
    {
        return sealed("a profile it holds itself to would be taken off, or a mirror would be gone");
    }
    if before.backend.auth != after.backend.auth
        || before.mirrors.iter().any(|m| after.mirrors.iter().any(|a| a.id == m.id && a.sign_in != m.sign_in))
    {
        return sealed("the ways to sign in to it would change");
    }
    None
}

/// What a visitor of a site that seals relies on ([`unsealing`]).
struct Relied<'a> {
    flows: Vec<&'a Flow>,
    /// The fields that take only what is sealed, by their collection's name or their message's.
    fields: Vec<(&'a str, &'a FieldKind, &'a str)>,
    forms: Vec<Placed<'a>>,
    /// The source of each island and of each page's code.
    code: Vec<&'a str>,
}

/// A form, less how it looks, and what its page adds to it: who may open the page, and the code on it.
struct Placed<'a> {
    form: Element,
    access: &'a Access,
    code: Vec<&'a str>,
}

impl<'a> Relied<'a> {
    fn of(site: &'a Site) -> Self {
        let sealed = |owner: &'a str, fields: &'a [Field]| {
            fields.iter().filter(|f| f.kind.is_sealed()).map(move |f| (owner, &f.kind, f.name.as_str())).collect::<Vec<_>>()
        };
        let mut out = Self { flows: Vec::new(), fields: Vec::new(), forms: Vec::new(), code: Vec::new() };
        for c in &site.backend.collections {
            out.fields.extend(sealed(&c.name, &c.fields));
        }
        for flow in &site.backend.flows {
            let carried = match &flow.trigger {
                Trigger::Message { name, fields } => sealed(name, fields),
                _ => Vec::new(),
            };
            if !carried.is_empty() || flow.nodes.iter().any(|n| matches!(n.kind, NodeKind::Seal { .. })) {
                out.flows.push(flow);
            }
            out.fields.extend(carried);
        }
        for page in &site.pages {
            let mut code: Vec<&str> = page.code.iter().map(|c| c.source.as_str()).collect();
            let mut forms = Vec::new();
            let mut todo: Vec<&Element> = page.body.iter().collect();
            while let Some(el) = todo.pop() {
                match &el.tag {
                    // A part that serve draws sends a form too, or says what is sealed.
                    Tag::Form { .. } | Tag::Served { .. } => forms.push(essence(el)),
                    Tag::Island { source, .. } => code.push(source),
                    _ => {}
                }
                todo.extend(el.children.iter());
            }
            out.forms.extend(forms.into_iter().map(|form| Placed { form, access: &page.access, code: code.clone() }));
            out.code.extend(code);
        }
        out
    }
}

/// An element and what is in it, less its layer names and how it looks.
fn essence(el: &Element) -> Element {
    let mut out = Element::new(el.tag.clone(), "");
    out.text.clone_from(&el.text);
    out.shown_on.clone_from(&el.shown_on);
    out.review.clone_from(&el.review);
    out.children = el.children.iter().map(essence).collect();
    out
}

/// Whether every one of `some` fits one of `all`, each matched once.
fn within<T>(some: &[T], all: &[T], fits: impl Fn(&T, &T) -> bool) -> bool {
    let mut left: Vec<&T> = all.iter().collect();
    some.iter().all(|s| left.iter().position(|l| fits(s, l)).map(|at| left.swap_remove(at)).is_some())
}
