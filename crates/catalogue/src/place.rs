//! Placing a widget: what Insert → Widget… and `insert_widget` put on a page.

use webcraft_model::{Element, EntryRef, Href, Site, Tag};

use crate::{Item, Kind};

/// Why an entry can't be placed. Holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceError(pub String);

impl std::fmt::Display for PlaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PlaceError {}

/// The element Insert places for `item` on the page `page` of `site`: a copy of the entry's fragment with `entry` set on its
/// outermost element, so it rates as the entry until its structure changes.
///
/// A link in the fragment to a page the site doesn't have (the catalogue's links go to the fixture's one page, `index`) is
/// pointed at the open page instead: a link to a page that isn't there would stop the site exporting. A link's address is
/// not part of the structural signature, so this keeps the entry's rating.
///
/// Only a widget is placed: an element is placed by choosing its tag, and a third-party feature asks the person first
/// (WC-17c), which no code path here may skip.
pub fn place(item: &Item, site: &Site, page: usize) -> Result<Element, PlaceError> {
    match item.entry.kind {
        Kind::Widget => {}
        Kind::Element => return Err(PlaceError(format!("{} is an element: choose its tag instead", item.entry.name))),
        Kind::ThirdParty => return Err(PlaceError("Third-party features are added in WebCraft's window".to_owned())),
    }
    let mut element = match item.fragment.as_slice() {
        [one] => one.clone(),
        _ => return Err(PlaceError(format!("{} isn't one element, so it can't be placed", item.entry.name))),
    };
    if item.signature.is_empty() {
        return Err(PlaceError(format!("{} has no structure to rate", item.entry.name)));
    }
    let open = site.pages.get(page).map(|p| p.slug.as_str());
    let mut stack: Vec<&mut Element> = vec![&mut element];
    while let Some(el) = stack.pop() {
        if let Tag::A { href: Href::Page(slug) } = &mut el.tag
            && !site.pages.iter().any(|p| &p.slug == slug)
            && let Some(open) = open
        {
            *slug = open.to_owned();
        }
        stack.extend(el.children.iter_mut());
    }
    element.entry = Some(EntryRef { id: item.entry.id.clone(), hash: item.signature.clone() });
    Ok(element)
}
