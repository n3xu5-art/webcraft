//! A part that pages share (`docs/design.md` §40): a header, a footer, anything that is the same wherever it stands and is changed in one place.
//!
//! - **In a site** each place holds a whole copy of the part, an element with a [`crate::Element::part`]. Copies of one part are equal
//!   ([`parts_ok`]), so everything that reads a page finds plain elements and knows nothing of parts. `edit` gives a change of one copy to the others.
//! - **In a file** a part is written once, in `parts` beside the site, and each place holds `{"part": "header"}`.
//!
//! What a copy is drawn as ([`crate::Element::drawn`]) belongs to its place, not to the part.

use std::collections::BTreeMap;

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};

use crate::{Element, EntryRef, Layout, Length, Overrides, Rect, ReviewMark, Role, Site, Style, Tag};

/// The parts of a site by name, each as one of its copies.
pub type Parts = BTreeMap<String, Element>;

impl Element {
    /// Whether this is the same as `other` wherever they stand.
    pub fn same(&self, other: &Element) -> bool {
        self == other || (self.drawn != other.drawn && Element { drawn: other.drawn.clone(), ..self.clone() } == *other)
    }

    /// A place for the part `name` and nothing in it yet, as a file has it.
    fn place(name: &str) -> Self {
        Self { part: Some(name.to_owned()), ..Self::new(Tag::Div, "") }
    }

    /// Whether this is a place for a part, with nothing in it.
    pub fn is_place(&self) -> bool {
        self.part.as_deref().is_some_and(|name| self.same(&Self::place(name)))
    }
}

/// Every element of the site that is a copy of a part, or a place for one. What is in a copy isn't looked at.
fn copies(site: &Site) -> impl Iterator<Item = (&str, &Element)> {
    let mut todo: Vec<&Element> = site.pages.iter().rev().flat_map(|p| p.body.iter().rev()).collect();
    std::iter::from_fn(move || {
        loop {
            let el = todo.pop()?;
            match &el.part {
                Some(name) => return Some((name.as_str(), el)),
                None => todo.extend(el.children.iter().rev()),
            }
        }
    })
}

/// Runs `change` on every element of the site that is in no copy of a part, and on the copies themselves.
pub fn each_outside(site: &mut Site, mut change: impl FnMut(&mut Element)) {
    let mut todo: Vec<&mut Element> = site.pages.iter_mut().flat_map(|p| &mut p.body).collect();
    while let Some(el) = todo.pop() {
        change(el);
        if el.part.is_none() {
            todo.extend(&mut el.children);
        }
    }
}

/// The parts of a site, each as its first copy.
pub fn parts(site: &Site) -> Parts {
    let mut out = Parts::new();
    for (name, el) in copies(site) {
        if !out.contains_key(name) {
            out.insert(name.to_owned(), el.clone());
        }
    }
    out
}

/// How many places have the part `name`.
pub fn places(site: &Site, name: &str) -> usize {
    copies(site).filter(|(n, _)| *n == name).count()
}

/// Gives a copy that a change left unlike the part it `was` to the other places of that part. When the change only `adds` elements, one of a
/// part that is there already becomes that part, whatever it holds.
pub fn keep_parts(site: &mut Site, was: &Parts, adds: bool) {
    let change = |(name, old): (&String, &Element)| {
        let new = if adds { Some(old) } else { copies(site).find(|(n, el)| n == name && !el.same(old)).map(|(_, el)| el) };
        Some((name.clone(), new?.clone()))
    };
    let changed: Parts = was.iter().filter_map(change).collect();
    if !changed.is_empty() {
        fill_parts(site, &changed);
    }
}

/// Gives every place of each of `parts` that part.
fn fill_parts(site: &mut Site, parts: &Parts) {
    each_outside(site, |el| {
        if let Some(part) = el.part.as_ref().and_then(|name| parts.get(name)) {
            *el = Element { drawn: el.drawn.take(), ..part.clone() };
        }
    });
}

/// The rule for parts: a name is written as a page's is, the copies of one part are the same, no place is empty, and no part holds another.
pub fn parts_ok(site: &Site) -> Result<(), String> {
    let mut first: BTreeMap<&str, &Element> = BTreeMap::new();
    for (name, el) in copies(site) {
        if !crate::valid_slug(name) {
            return Err(format!("the part name {name:?} is empty or uses characters other than a-z, 0-9 and -"));
        }
        if el.is_place() {
            return Err(format!("a page has a place for the part {name:?}, which the site doesn't have"));
        }
        if !first.entry(name).or_insert(el).same(el) {
            return Err(format!("two copies of the part {name:?} aren't the same"));
        }
        let mut todo: Vec<&Element> = el.children.iter().collect();
        while let Some(el) = todo.pop() {
            if let Some(inner) = &el.part {
                return Err(format!("the part {name:?} holds the part {inner:?}; a part holds no other"));
            }
            todo.extend(&el.children);
        }
    }
    Ok(())
}

/// Takes the parts out of a site for its file, and leaves a place where each stood.
pub(crate) fn fold(site: &mut Site) -> Parts {
    let parts = parts(site).into_iter().map(|(name, el)| (name, Element { drawn: None, ..el })).collect();
    each_outside(site, |el| {
        if let Some(name) = &el.part {
            *el = Element { drawn: el.drawn.take(), ..Element::place(name) };
        }
    });
    parts
}

/// Puts the parts of a file where they stand. One that stands nowhere would be lost with the next save, so it is refused.
pub(crate) fn unfold(site: &mut Site, mut parts: Parts) -> Result<(), String> {
    for (name, el) in &mut parts {
        el.part = Some(name.clone());
    }
    fill_parts(site, &parts);
    match parts.keys().find(|name| places(site, name) == 0) {
        Some(name) => Err(format!("the file has the part {name:?}, and no page has a place for it")),
        None => parts_ok(site),
    }
}

/// An element as it is read: a place for a part has nothing but its name.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Written {
    part: Option<String>,
    tag: Option<Tag>,
    name: Option<String>,
    text: Option<String>,
    layout: Option<Layout>,
    width: Option<Length>,
    height: Option<Length>,
    style: Option<Style>,
    at: Option<BTreeMap<String, Overrides>>,
    children: Option<Vec<Element>>,
    drawn: Option<Rect>,
    review: Option<ReviewMark>,
    #[serde(default)]
    role: Role,
    entry: Option<EntryRef>,
    #[serde(default)]
    shown_on: Vec<String>,
}

impl TryFrom<Written> for Element {
    type Error = String;

    fn try_from(w: Written) -> Result<Self, String> {
        if let (Some(name), None) = (&w.part, &w.tag) {
            return Ok(Self { drawn: w.drawn, ..Self::place(name) });
        }
        let missing = |field: &str| format!("missing field `{field}`");
        Ok(Self {
            part: w.part,
            tag: w.tag.ok_or_else(|| missing("tag"))?,
            name: w.name.ok_or_else(|| missing("name"))?,
            text: w.text,
            layout: w.layout.ok_or_else(|| missing("layout"))?,
            width: w.width.ok_or_else(|| missing("width"))?,
            height: w.height.ok_or_else(|| missing("height"))?,
            style: w.style.ok_or_else(|| missing("style"))?,
            at: w.at.ok_or_else(|| missing("at"))?,
            children: w.children.ok_or_else(|| missing("children"))?,
            drawn: w.drawn,
            review: w.review,
            role: w.role,
            entry: w.entry,
            shown_on: w.shown_on,
        })
    }
}

/// Elements as a file has them: a place for a part is only its name, and where it is drawn if it is.
pub(crate) fn write_placed<S: Serializer>(elements: &[Element], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(elements.iter().map(Placed))
}

struct Placed<'a>(&'a Element);

impl Serialize for Placed<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if !self.0.is_place() {
            return self.0.serialize(s);
        }
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("part", &self.0.part)?;
        if let Some(rect) = &self.0.drawn {
            map.serialize_entry("drawn", rect)?;
        }
        map.end()
    }
}
