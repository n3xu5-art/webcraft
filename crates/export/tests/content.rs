//! WC-10a: export refuses a site that has an element where HTML doesn't allow it, before it writes
//! anything: the HTML written would be read by a browser as another tree.

use webcraft_export::{ExportError, export, export_with_map};
use webcraft_model::{Element, Page, Site, Tag};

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
        theme: webcraft_model::Theme::default(),
    }
}

#[test]
fn a_div_in_a_paragraph_is_refused_with_the_sentence() {
    let p = Element::new(Tag::P, "").with_text("a").with_children(vec![Element::new(Tag::Div, "Card").with_text("b")]);
    let err = export(&site(vec![p.clone()])).expect_err("refused");
    let ExportError::Content(content) = &err else { panic!("{err:?}") };
    assert_eq!(content.page, "index");
    assert_eq!(content.element, "Card");
    assert_eq!(
        err.to_string(),
        "\"Card\" (a div) can't be inside a paragraph: a paragraph holds only text, links, buttons and images (on page \"index\")"
    );
    assert!(export_with_map(&site(vec![p])).is_err(), "the map version refuses it too");
}

#[test]
fn each_kind_of_break_is_refused_on_any_page() {
    let breaks = [
        Element::new(Tag::Ul, "").with_children(vec![Element::new(Tag::Div, "")]),
        Element::new(Tag::Li, ""),
        Element::new(Tag::Table, "").with_children(vec![Element::new(Tag::Td, "")]),
        Element::new(Tag::Header, "").with_children(vec![Element::new(Tag::Main, "")]),
        Element::new(Tag::Ul, "").with_text("loose"),
    ];
    for bad in breaks {
        let mut s = site(vec![]);
        s.pages.push(Page {
            slug: "second".into(),
            title: "Two".into(),
            body: vec![bad.clone()],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        });
        let err = export(&s).expect_err("refused");
        assert!(matches!(&err, ExportError::Content(c) if c.page == "second"), "{bad:?}: {err:?}");
    }
}

#[test]
fn a_site_that_obeys_the_rules_is_written() {
    let ul = Element::new(Tag::Ul, "").with_children(vec![Element::new(Tag::Li, "").with_text("a")]);
    assert_eq!(export(&site(vec![ul])).expect("written").len(), 2);
}
