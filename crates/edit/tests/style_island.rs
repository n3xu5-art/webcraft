//! SetStyleIsland: applied, cleared, refused, and one typing group is one undo step.

use webcraft_edit::{Command, Document};
use webcraft_model::{Element, MAX_STYLE_ISLAND_BYTES, Page, Site, Tag};

fn site() -> Site {
    Site {
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirror: None,
        mirrors: Vec::new(),
        style_island: None,
        name: "Notes".into(),
        lang: "en".into(),
        pages: vec![Page {
            inputs: Vec::new(),
            item: None,
            feed: None,
            slug: "index".into(),
            title: "Notes".into(),
            body: vec![Element::new(Tag::Main, "Main")],
            code: None,
            access: Default::default(),
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        theme: Default::default(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        host: None,
    }
}

#[test]
fn stylesheet_code_is_set_cleared_and_refused_and_one_stay_is_one_undo() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetStyleIsland { source: "a:hover { color: red; }\n".into(), group: Some(1) }).expect("applies");
    doc.apply(Command::SetStyleIsland { source: "a:hover { color: blue; }\n".into(), group: Some(1) }).expect("merges");
    assert_eq!(doc.site().style_island.as_deref(), Some("a:hover { color: blue; }\n"));
    doc.undo();
    assert_eq!(doc.site().style_island, None, "the whole stay is one undo step");

    let err = doc.apply(Command::SetStyleIsland { source: "@import \"x.css\";".into(), group: None }).expect_err("refused");
    assert!(err.to_string().contains("@import"), "{err}");
    assert_eq!(doc.site().style_island, None);

    let over = "a".repeat(MAX_STYLE_ISLAND_BYTES + 1);
    assert!(doc.apply(Command::SetStyleIsland { source: over, group: None }).is_err());

    doc.apply(Command::SetStyleIsland { source: "p:focus { outline: none; }\n".into(), group: None }).expect("applies");
    doc.apply(Command::SetStyleIsland { source: String::new(), group: None }).expect("clears");
    assert_eq!(doc.site().style_island, None);
}
