//! Sites to rate: a page with a main and an h1, and what a test puts in it.
#![allow(dead_code)]

use webcraft_catalogue::{Item, get, place};
use webcraft_model::{Alt, Element, Href, Page, Site, Tag, Theme};

pub fn site_of(body: Vec<Element>) -> Site {
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Rated".into(),
        lang: "en".into(),
        pages: vec![
            Page {
                slug: "index".into(),
                title: "Home".into(),
                body,
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
            Page {
                slug: "about".into(),
                title: "About".into(),
                body: vec![],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        ],
        breakpoints: vec![],
        tokens: vec![],
        theme: Theme::default(),
    }
}

/// The page's own `main`, with an `h1` and what is given: a page that has nothing of its own to fault.
pub fn page_with(inside: Vec<Element>) -> Site {
    let mut kids = vec![Element::new(Tag::Heading(1), "Title").with_text("Welcome")];
    kids.extend(inside);
    site_of(vec![Element::new(Tag::Main, "Content").with_children(kids)])
}

pub fn item(id: &str) -> &'static Item {
    get(id).unwrap_or_else(|| panic!("no entry {id}"))
}

/// A widget placed on the open page of an otherwise clean site, and the site.
pub fn with_widget(id: &str) -> Site {
    let base = page_with(vec![]);
    let el = place(item(id), &base, 0).expect("places");
    page_with(vec![el])
}

/// The path of the widget placed by [`with_widget`]: the first child of the main.
pub const WIDGET: [usize; 2] = [0, 1];

pub fn widget_mut(site: &mut Site) -> &mut Element {
    &mut site.pages[0].body[0].children[1]
}

pub fn link(text: &str) -> Element {
    Element::new(Tag::A { href: Href::Page("about".into()) }, "").with_text(text)
}

pub fn picture() -> Element {
    Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Text("A picture".into()) }, "Picture")
}
