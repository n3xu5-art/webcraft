//! Pages that show data, in the model (WC-28a, `docs/design.md` §24): a page with holes, which `webcraft-cli serve` fills (WC-28b).
//!
//! - **A hole** ([`Tag::Hole`]) is an inline element that stands for one value as text. Holes also stand in a link's address
//!   ([`Href::Hole`]) and an image's source (`src` written `hole:<name>`, see [`hole_of_src`]); the model only checks that the name
//!   resolves, since the value is known when the page is drawn, and `serve` checks the address then.
//! - **A repeat** ([`Tag::Repeat`]) is a container drawn once for each row of a collection, optionally filtered by a page input
//!   and ordered by a field, at most [`MAX_REPEAT_LIMIT`] rows.
//! - **Page inputs** ([`Page::inputs`], at most [`MAX_PAGE_INPUTS`]) are filled by a flow's answer ([`crate::Response::Page`]'s
//!   `values`). **An item page** ([`Page::item`]) is reached at `/<slug>/<id>` and shows one row of its collection.
//!
//! [`data_pages_ok`], run by [`crate::backend_ok`], judges what the types can't say:
//!
//! - **What a hole names, by place:** inside a repeat, a field of that repeat's collection or `id`; on an item page, a field of the
//!   item collection or `id`; elsewhere, an input of the page. A hole that names none of these is refused, saying where it is.
//! - **Repeats:** the collection exists; a filter names a field of it and an input of the page, of a kind that fits the field; an
//!   order names a field; the limit is 1 to [`MAX_REPEAT_LIMIT`]; no repeat stands inside another.
//! - **Who may see it:** the collection of a repeat or an item page has a `shown_to` ([`crate::Collection::shown_to`]), and the
//!   page's `access` is at least as strict: `anyone` is less strict than `signedIn`, which is less strict than any role, and a role
//!   is only as strict as itself.
//! - **Answers:** a `Respond` page's `values` name only the page's inputs and every required one. An item page has no inputs and
//!   is never the answer of a flow: nobody can give it a row.
//! - `shown_to` names a role that exists, and needs a provider, like any other [`Access`].

use serde::{Deserialize, Serialize};

use crate::auth::access_ok;
use crate::backend::{BackendError, fields_ok};
use crate::{Access, Collection, Element, Field, Href, NodeKind, Page, Response, Site, Tag, assignable, kind_word};

/// The most inputs a page declares.
pub const MAX_PAGE_INPUTS: usize = 16;
/// The most rows a repeat draws, and the largest [`Tag::Repeat`] `limit`.
pub const MAX_REPEAT_LIMIT: u32 = 100;
/// What an image's `src` starts with when it names a hole: `hole:title`.
pub const HOLE_SRC_PREFIX: &str = "hole:";

/// The rows a repeat draws: those whose `field` equals the page input `value`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeatFilter {
    /// A field of the repeat's collection.
    pub field: String,
    /// An input of the page.
    pub value: String,
}

/// How a repeat orders its rows: newest first unless this says otherwise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeatOrder {
    /// A field of the repeat's collection.
    pub field: String,
    /// Largest first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub desc: bool,
}

/// The hole an image's `src` names (`hole:title` names `title`), or `None` for any other source.
pub fn hole_of_src(src: &str) -> Option<&str> {
    src.strip_prefix(HOLE_SRC_PREFIX)
}

/// Whether the element is itself a hole, a repeat, or has a hole in its address or source: what makes a page need `serve`.
fn is_data_element(el: &Element) -> bool {
    match &el.tag {
        Tag::Hole { .. } | Tag::Repeat { .. } | Tag::A { href: Href::Hole(_) } => true,
        Tag::Img { src, .. } => hole_of_src(src).is_some(),
        _ => false,
    }
}

/// Whether `page` shows data, so that only `serve` can fill it: it has an element that is a hole, a repeat or has a hole in an
/// address or source, or it is an item page. (A page with only inputs shows nothing; a flow's answer can still carry them.)
pub fn page_has_data(page: &Page) -> bool {
    page.item.is_some() || walk(&page.body).any(is_data_element)
}

/// Whether the file for `site` needs version 2: it uses anything of this module. An older build ignores `shown_to`, `inputs`, `item`
/// and `values` and reads an image's `hole:` source as a file name, so it must refuse the file instead.
pub fn site_has_data(site: &Site) -> bool {
    site.backend.collections.iter().any(|c| c.shown_to.is_some())
        || site
            .backend
            .flows
            .iter()
            .flat_map(|f| &f.nodes)
            .any(|n| matches!(&n.kind, NodeKind::Respond { response: Response::Page { values, .. } } if !values.is_empty()))
        || site.pages.iter().any(|p| !p.inputs.is_empty() || page_has_data(p))
}

/// Every element of a tree, an element before its children, with an explicit stack.
fn walk(body: &[Element]) -> impl Iterator<Item = &Element> {
    let mut todo: Vec<&Element> = body.iter().rev().collect();
    std::iter::from_fn(move || {
        let el = todo.pop()?;
        todo.extend(el.children.iter().rev());
        Some(el)
    })
}

fn fail<T>(place: impl Into<String>, why: impl Into<String>) -> Result<T, BackendError> {
    Err(BackendError { place: place.into(), why: why.into() })
}

/// How strict an access is: `anyone` 0, `signedIn` 1, a role 2.
fn strictness(access: &Access) -> u8 {
    match access {
        Access::Anyone => 0,
        Access::SignedIn => 1,
        Access::Role { .. } => 2,
    }
}

/// Whether a page with `page` access is at least as strict as `shown_to`. `serve` asks it again when a page is drawn (WC-28b).
pub fn at_least_as_strict(page: &Access, shown_to: &Access) -> bool {
    match (page, shown_to) {
        (Access::Role { name: a }, Access::Role { name: b }) => a == b,
        _ => strictness(page) >= strictness(shown_to),
    }
}

/// Who an access is, in words, for sentences.
fn who(access: &Access) -> String {
    match access {
        Access::Anyone => "anyone".to_owned(),
        Access::SignedIn => "signed-in people".to_owned(),
        Access::Role { name } => format!("people with the role {name:?}"),
    }
}

/// What a hole may name where it stands.
enum Scope<'a> {
    /// Inside a repeat of this collection.
    Repeat(&'a Collection),
    /// On an item page of this collection, outside any repeat.
    Item(&'a Collection),
    /// Elsewhere: an input of the page.
    Page(&'a [Field]),
}

fn resolves(scope: &Scope<'_>, name: &str) -> Result<(), String> {
    let field_of = |c: &Collection, place: &str| {
        if name == "id" || c.field(name).is_some() {
            Ok(())
        } else {
            Err(format!("names no field of {:?}, and isn't id: {place} a hole is a field of the collection", c.name))
        }
    };
    match scope {
        Scope::Repeat(c) => field_of(c, "inside a repeat"),
        Scope::Item(c) => field_of(c, "on an item page"),
        Scope::Page(inputs) => {
            if inputs.iter().any(|f| f.name == name) {
                Ok(())
            } else {
                Err("names no input of the page: outside a repeat and an item page a hole is an input of the page, so declare it first".to_owned())
            }
        }
    }
}

/// Judges the data pages of a site (see the module's list); the first break is returned. Run by [`crate::backend_ok`], after the
/// flows are judged. Walks with its own stack, so a deep tree can't overflow.
pub fn data_pages_ok(site: &Site) -> Result<(), BackendError> {
    let backend = &site.backend;
    for c in &backend.collections {
        if let Some(access) = &c.shown_to {
            access_ok(site, access, &format!("collection {}", c.name))?;
        }
    }
    for page in &site.pages {
        page_data_ok(site, page)?;
    }
    for flow in &backend.flows {
        for node in &flow.nodes {
            let NodeKind::Respond { response: Response::Page { page, values } } = &node.kind else { continue };
            let place = format!("flow {}, node {}", flow.id, node.id);
            let Some(target) = site.pages.iter().find(|p| p.slug == *page) else { continue };
            if target.item.is_some() {
                return fail(place, format!("the page {page:?} is an item page, reached at its row's id: a flow can't answer with it"));
            }
            for name in values.keys() {
                if !target.inputs.iter().any(|f| f.name == *name) {
                    return fail(place, format!("the answer gives {name:?}, and the page {page:?} has no such input"));
                }
            }
            for input in target.inputs.iter().filter(|f| f.required) {
                if !values.contains_key(&input.name) {
                    return fail(place, format!("the page {page:?} needs the input {:?}, and the answer doesn't give it", input.name));
                }
            }
        }
    }
    Ok(())
}

fn page_data_ok(site: &Site, page: &Page) -> Result<(), BackendError> {
    let backend = &site.backend;
    let place = format!("page {:?}", page.slug);
    if page.inputs.len() > MAX_PAGE_INPUTS {
        return fail(place, format!("a page has at most {MAX_PAGE_INPUTS} inputs, not {}", page.inputs.len()));
    }
    fields_ok(&page.inputs, backend).or_else(|why| fail(place.clone(), format!("the page's inputs: {why}")))?;
    let item = match &page.item {
        None => None,
        Some(name) => {
            let Some(c) = backend.collection(name) else {
                return fail(place, format!("the page shows one row of the collection {name:?}, which the site doesn't have"));
            };
            if !page.inputs.is_empty() {
                return fail(place, "an item page is filled from its row, so it has no inputs: nobody could give it values");
            }
            shown_to_page(&place, page, c)?;
            Some(c)
        }
    };
    // Each element, with the collection of the repeat it is inside (if any).
    let mut todo: Vec<(&Element, Option<&Collection>)> = page.body.iter().rev().map(|e| (e, None)).collect();
    while let Some((el, in_repeat)) = todo.pop() {
        let scope = match (in_repeat, item) {
            (Some(c), _) => Scope::Repeat(c),
            (None, Some(c)) => Scope::Item(c),
            (None, None) => Scope::Page(&page.inputs),
        };
        let name = match &el.tag {
            Tag::Hole { name } | Tag::A { href: Href::Hole(name) } => Some(name.as_str()),
            Tag::Img { src, .. } => hole_of_src(src),
            _ => None,
        };
        if let Some(name) = name {
            resolves(&scope, name).or_else(|why| fail(place.clone(), format!("the hole {name:?} {why}")))?;
        }
        let mut inner = in_repeat;
        if let Tag::Repeat { collection, filter, order, limit } = &el.tag {
            if in_repeat.is_some() {
                return fail(place, "a repeat stands inside another repeat; in this release a repeat holds no repeat");
            }
            let Some(c) = backend.collection(collection) else {
                return fail(place, format!("the repeat shows rows of the collection {collection:?}, which the site doesn't have"));
            };
            if !(1..=MAX_REPEAT_LIMIT).contains(limit) {
                return fail(place, format!("a repeat draws 1 to {MAX_REPEAT_LIMIT} rows, not {limit}"));
            }
            if let Some(f) = filter {
                let Some(field) = c.field(&f.field) else {
                    return fail(place, format!("the repeat of {collection:?} filters by {:?}, which isn't a field of it", f.field));
                };
                let Some(input) = page.inputs.iter().find(|i| i.name == f.value) else {
                    return fail(
                        place,
                        format!("the repeat of {collection:?} filters by the page input {:?}, which the page doesn't declare", f.value),
                    );
                };
                if !assignable(&input.kind, &field.kind) {
                    return fail(
                        place,
                        format!(
                            "the repeat of {collection:?} filters {} {:?} by the page input {:?}, which is {}",
                            kind_word(&field.kind),
                            f.field,
                            f.value,
                            kind_word(&input.kind)
                        ),
                    );
                }
            }
            let by = filter.iter().map(|f| &f.field).chain(order.iter().map(|o| &o.field));
            if let Some(name) = by.into_iter().find(|n| c.field(n).is_some_and(|f| f.kind == crate::FieldKind::Sealed)) {
                return fail(place, format!("the field {name:?} of {collection:?} is sealed, so the repeat can't find or order rows by it"));
            }
            if let Some(o) = order
                && c.field(&o.field).is_none()
            {
                return fail(place, format!("the repeat of {collection:?} is ordered by {:?}, which isn't a field of it", o.field));
            }
            shown_to_page(&place, page, c)?;
            inner = Some(c);
        }
        todo.extend(el.children.iter().rev().map(|e| (e, inner)));
    }
    Ok(())
}

/// A page that shows rows of `c` is at least as strict as `c.shown_to`, which must be set.
fn shown_to_page(place: &str, page: &Page, c: &Collection) -> Result<(), BackendError> {
    let Some(shown_to) = &c.shown_to else {
        return fail(
            place,
            format!("the page shows rows of {0:?}, and {0:?} isn't shown to anyone: choose who may see it first (a designer's choice)", c.name),
        );
    };
    if !at_least_as_strict(&page.access, shown_to) {
        return fail(
            place,
            format!(
                "the page is for {}, and it shows rows of {:?}, which are shown only to {}: make the page at least as strict",
                who(&page.access),
                c.name,
                who(shown_to)
            ),
        );
    }
    Ok(())
}
