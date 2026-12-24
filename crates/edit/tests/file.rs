//! Saving and opening: a saved site opens equal, saving clears dirty, and bad files are refused.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::file::FileError;
use webcraft_model::{Align, Alt, Breakpoint, Direction, Element, Href, Layout, Overrides, Page, Site, Stack, Tag};

fn site() -> Site {
    let mut menu = Element::new(Tag::Ul, "Menu")
        .with_layout(Layout::Stack(Stack {
            direction: Direction::Row,
            gap: 8.0,
            wrap: false,
            padding: [0.0; 4],
            main: Align::Start,
            cross: Align::Center,
        }))
        .with_children(vec![
            Element::new(Tag::Li, "Item").with_children(vec![Element::new(Tag::A { href: Href::Page("about".into()) }, "Link").with_text("About")]),
        ]);
    menu.at.insert("wide".into(), Overrides { layout: None, width: None });
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![
            Element::new(Tag::Nav, "").with_children(vec![menu]),
            Element::new(Tag::Img { src: "hero.png".into(), alt: Alt::Text("A page being drawn".into()) }, "Hero"),
        ],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Heading(1), "").with_text("About")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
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
        name: "Slice".into(),
        lang: "en".into(),
        pages: vec![home, about],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

#[test]
fn a_saved_site_opens_equal_to_the_site_it_was_saved_from() {
    let doc = Document::new(site());
    let text = doc.to_json().unwrap();
    let opened = Document::open_json(&text).unwrap();
    assert_eq!(opened.site(), doc.site());
}

#[test]
fn an_edited_site_round_trips_through_the_file() {
    let mut doc = Document::new(site());
    // The link in the menu: an image has no text.
    doc.apply(Command::SetText { path: vec![0, 0, 0, 0], text: Some("Hero text".into()), group: None }).unwrap();
    doc.apply(Command::Duplicate { path: vec![0] }).unwrap();
    let text = doc.to_json().unwrap();
    let opened = Document::open_json(&text).unwrap();
    assert_eq!(opened.site(), doc.site());
}

#[test]
fn marking_saved_clears_dirty_and_keeps_the_revision() {
    let mut doc = Document::new(site());
    assert!(!doc.is_dirty());
    doc.apply(Command::SetName { path: vec![1], name: "Picture".into(), group: None }).unwrap();
    assert!(doc.is_dirty());
    let revision = doc.revision();
    doc.to_json().unwrap();
    doc.mark_saved();
    assert!(!doc.is_dirty());
    assert_eq!(doc.revision(), revision);
}

#[test]
fn an_opened_document_is_clean_with_no_history() {
    let text = Document::new(site()).to_json().unwrap();
    let mut doc = Document::open_json(&text).unwrap();
    assert!(!doc.is_dirty());
    assert_eq!(doc.revision(), 0);
    assert_eq!(doc.page(), 0);
    assert_eq!(doc.selection(), None);
    assert!(!doc.undo());
}

#[test]
fn a_file_that_is_not_webcraft_is_refused() {
    let text = r#"{"format":"something-else","version":1,"site":{}}"#;
    assert_eq!(Document::open_json(text).unwrap_err(), EditError::File(FileError::BadFormat));
}

#[test]
fn a_file_from_a_newer_version_is_refused() {
    let text = Document::new(site()).to_json().unwrap().replacen("\"version\": 1", "\"version\": 7", 1);
    assert_eq!(Document::open_json(&text).unwrap_err(), EditError::File(FileError::TooNew(7)));
}

#[test]
fn text_that_is_not_json_is_refused() {
    let err = Document::open_json("this is not a site").unwrap_err();
    assert!(matches!(err, EditError::File(FileError::Json(_))), "got {err:?}");
}

#[test]
fn producing_the_text_does_not_mark_the_document_saved() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetName { path: vec![1], name: "Picture".into(), group: None }).unwrap();
    doc.to_json().unwrap();
    assert!(doc.is_dirty(), "only mark_saved, after a real write, clears dirty");
}

#[test]
fn a_host_is_set_checked_saved_and_left_alone_by_undo() {
    use webcraft_model::HostRef;
    let mut doc = Document::new(site());
    let host = HostRef::Folder { id: "chairs".into(), path: "/tmp/chairs".into(), gate: false, live_at_top: false, public: None };
    doc.set_host(Some(host.clone())).unwrap();
    assert!(doc.is_dirty());
    assert_eq!(Document::open_json(&doc.to_json().unwrap()).unwrap().site().host, Some(host.clone()));
    assert!(doc.set_host(Some(HostRef::Folder { id: "BAD".into(), path: "/x".into(), gate: false, live_at_top: false, public: None })).is_err());
    assert_eq!(doc.site().host, Some(host.clone()));
    // An edit, then undo and redo: the host stays connected.
    doc.apply(Command::EditSite { name: "Other".into(), lang: "en".into() }).unwrap();
    assert!(doc.undo());
    assert_eq!(doc.site().host, Some(host.clone()));
    assert!(doc.redo());
    assert_eq!(doc.site().host, Some(host));
    doc.set_host(None).unwrap();
    assert_eq!(doc.site().host, None);
}
