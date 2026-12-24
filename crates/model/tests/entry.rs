//! WC-17b: `Element.entry`, the link from a placed widget to the catalogue.

use webcraft_model::file::{from_json, to_json};
use webcraft_model::{Element, EntryRef, Page, Site, Tag, Theme};

fn site(body: Vec<Element>) -> Site {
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
        name: "S".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: Theme::default(),
    }
}

#[test]
fn an_element_without_an_entry_writes_none_and_a_file_from_before_opens_unchanged() {
    let s = site(vec![Element::new(Tag::P, "Text").with_text("x")]);
    let text = to_json(&s).expect("saves");
    assert!(!text.contains("entry"), "nothing is written for no entry: {text}");
    assert_eq!(from_json(&text), Ok(s));
}

#[test]
fn an_entry_is_written_and_read_back() {
    let mut el = Element::new(Tag::Nav, "Menu");
    el.entry = Some(EntryRef { id: "navigation-bar".into(), hash: "ab".repeat(32) });
    let s = site(vec![el]);
    let text = to_json(&s).expect("saves");
    assert!(text.contains("\"entry\"") && text.contains("\"navigation-bar\""), "{text}");
    assert_eq!(from_json(&text), Ok(s));
}
