//! Who gets to see a visitor's data (`docs/design.md` §15.9): one of six answers for each catalogue entry, and for a page and a site the worst
//! of their parts, as with the digits. It rests on what the rating run saw (its record) and on what the site file says, and runs nothing.

use webcraft_model::{Element, FieldKind, Input, Node, NodeKind, Page, ProviderKind, Site, Tag, Trigger};

use crate::rating::part;
use crate::{Item, Part, PartKind, element_id, get};

/// The six answers, from the best to the worst.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sees {
    /// No one gets anything. What it keeps, if anything, stays on the visitor's own device.
    #[default]
    Nobody,
    /// What a visitor gives goes to the site's own server, and no one else is contacted.
    Site,
    /// Another party is contacted, so it has the visitor's network address and the time.
    Visit,
    /// Another party gets what a visitor types, picks or buys.
    Does,
    /// Another party gets a name, an account, or something it could know the same visitor by elsewhere.
    Who,
    /// Code nobody here can look into, with no record of a run.
    Unknown,
}

/// The answer for a page or a site, and the first part that made it no better. `None` when nothing on it is worse than [`Sees::Nobody`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub sees: Sees,
    pub by: Option<Part>,
}

impl Seen {
    fn add(&mut self, sees: Sees, by: impl FnOnce() -> Part) {
        if sees > self.sees {
            *self = Seen { sees, by: Some(by()) };
        }
    }
}

impl Item {
    /// Who sees a visitor's data because of this entry: what the run saw it contact, and what of its own a visitor fills in.
    pub fn sees(&self) -> Sees {
        let Some(record) = &self.record else { return Sees::Unknown };
        // Something is stored that isn't the page's own: a frame of the other party's, which the run can't look into. It may keep anything there.
        let keeps_unseen = record.rating().letters.d && record.storage.is_empty();
        let contacted = match (record.origins.is_empty() && self.entry.origins.is_empty(), keeps_unseen) {
            (true, _) => Sees::Nobody,
            (false, true) => Sees::Who,
            (false, false) => Sees::Visit,
        };
        elements(&self.fragment).map(|(_, el)| own(&el.tag)).fold(contacted, Sees::max)
    }

    /// Whether the run saw it contact no one until the visitor did something.
    pub fn waits(&self) -> bool {
        self.record.as_ref().is_some_and(|r| r.security >= 2)
    }

    /// Who made it: another party, or none for WebCraft's own.
    pub fn maker(&self) -> Option<&str> {
        self.entry.provider.as_deref()
    }
}

/// What a tag says by itself, whatever its record: a form gives the site something, and a file at another address is asked for there.
fn own(tag: &Tag) -> Sees {
    let elsewhere = |src: &str| src.contains("//");
    match tag {
        Tag::Form { .. } | Tag::Input { .. } | Tag::Textarea { .. } | Tag::Select { .. } | Tag::Submit | Tag::SignOut => Sees::Site,
        Tag::Img { src, .. } if elsewhere(src) => Sees::Visit,
        Tag::Island { .. } => Sees::Unknown,
        _ => Sees::Nobody,
    }
}

/// Who sees a visitor's data because of this one element.
fn of_element(el: &Element) -> Sees {
    let entry = element_id(&el.tag).and_then(get).map_or(Sees::Unknown, Item::sees);
    own(&el.tag).max(entry)
}

/// Every element of `roots` with its path, an element before its children, with an explicit stack.
fn elements(roots: &[Element]) -> impl Iterator<Item = (Vec<usize>, &Element)> {
    let mut todo: Vec<(Vec<usize>, &Element)> = roots.iter().enumerate().rev().map(|(i, e)| (vec![i], e)).collect();
    std::iter::from_fn(move || {
        let (path, el) = todo.pop()?;
        for (i, child) in el.children.iter().enumerate().rev() {
            let mut at = path.clone();
            at.push(i);
            todo.push((at, child));
        }
        Some((path, el))
    })
}

/// Who sees the data of someone who visits `page`.
pub fn page_sees(page: &Page) -> Seen {
    let mut seen = Seen::default();
    if page.code.is_some() {
        seen.add(Sees::Unknown, || Part { page: page.slug.clone(), path: Vec::new(), kind: PartKind::PageCode, name: String::new(), tag: None });
    }
    for (path, el) in elements(&page.body) {
        seen.add(of_element(el), || {
            let kind = if matches!(el.tag, Tag::Island { .. }) {
                PartKind::Island
            } else {
                PartKind::Element { id: element_id(&el.tag).unwrap_or_default().to_owned() }
            };
            part(&page.slug, &path, el, kind)
        });
    }
    seen
}

/// Who sees the data because of the element at `path` of `page` and what it holds; `None` when there is no such element.
pub fn element_sees(site: &Site, page: usize, path: &[usize]) -> Option<Sees> {
    let mut level = &site.pages.get(page)?.body;
    let mut found = None;
    for index in path {
        let el = level.get(*index)?;
        level = &el.children;
        found = Some(el);
    }
    Some(elements(std::slice::from_ref(found?)).map(|(_, el)| of_element(el)).max().unwrap_or_default())
}

/// Whether the value called `name` in the backend says who someone is: a value of whoever is signed in, or a field that holds a person or an
/// email anywhere on the site.
fn says_who(site: &Site, name: &str) -> bool {
    let person = |f: &webcraft_model::Field| f.name == name && matches!(f.kind, FieldKind::Email | FieldKind::Person);
    let checked = |n: &Node| matches!(&n.kind, NodeKind::Validate { fields } if fields.iter().any(person));
    let sent = |t: &Trigger| matches!(t, Trigger::Request { fields, .. } if fields.iter().any(person));
    name.starts_with("person.")
        || site.backend.collections.iter().flat_map(|c| &c.fields).any(person)
        || site.backend.flows.iter().any(|f| sent(&f.trigger) || f.nodes.iter().any(checked))
}

/// Who sees a visitor's data because of a component: with nowhere to send to, only the site; else whoever it may send to gets what is wired
/// into it, and what it may read.
fn of_component(site: &Site, node: &Node) -> Option<Sees> {
    let NodeKind::Component { grants, .. } = &node.kind else { return None };
    if grants.http.is_empty() {
        return Some(Sees::Site);
    }
    let wired = node.inputs.values().any(|input| matches!(input, Input::Wire { output, .. } if says_who(site, output)));
    let read = site.backend.collections.iter().filter(|c| grants.read.contains(&c.name)).flat_map(|c| &c.fields).any(|f| says_who(site, &f.name));
    Some(if wired || read { Sees::Who } else { Sees::Does })
}

/// Who sees the data of someone who uses `site`: the worst of its pages, of the ways to sign in and of the components of its flows.
pub fn site_sees(site: &Site) -> Seen {
    let mut seen = Seen::default();
    for page in site.pages.iter().map(page_sees) {
        if page.sees > seen.sees {
            seen = page;
        }
    }
    let nowhere = |kind, name: &str| Part { page: String::new(), path: Vec::new(), kind, name: name.to_owned(), tag: None };
    for p in site.backend.auth.iter().filter(|p| !matches!(p.kind, ProviderKind::Local { .. })) {
        seen.add(Sees::Who, || nowhere(PartKind::SignIn { id: p.id.clone() }, &p.label));
    }
    for (flow, node) in site.backend.flows.iter().flat_map(|f| f.nodes.iter().map(move |n| (f, n))) {
        if let Some(sees) = of_component(site, node) {
            seen.add(sees, || nowhere(PartKind::Component { flow: flow.id.clone(), node: node.id.clone() }, &node.id));
        }
    }
    seen
}
