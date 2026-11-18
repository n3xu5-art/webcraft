//! The site a new document starts as.

use webcraft_model::{Element, Page, Site, Tag};

use crate::tr;

/// One page, `index`, titled "Home", holding an empty `main`.
pub fn blank_site() -> Site {
    let home = Page { slug: "index".into(), title: tr("Home").into(), body: vec![Element::new(Tag::Main, "")] };
    Site { name: tr("Untitled").into(), lang: "en".into(), pages: vec![home], breakpoints: Vec::new() }
}
