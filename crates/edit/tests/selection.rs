//! The selection after each command, the open page after page commands, and what selecting or
//! opening a page does not do (no undo step, not dirty, no revision).

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Breakpoint, Element, Overrides, Page, Site, Tag};

fn site() -> Site {
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "Content").with_children(vec![
            Element::new(Tag::Heading(1), "Title").with_text("Hello"),
            Element::new(Tag::Section, "Box").with_children(vec![Element::new(Tag::P, "Para").with_text("One")]),
            Element::new(Tag::P, "Last").with_text("Two"),
        ])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Main, "Main")],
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
        name: "Test".into(),
        lang: "en".into(),
        pages: vec![home, about],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn page(slug: &str) -> Page {
    Page { slug: slug.into(), title: slug.into(), body: vec![], code: None, access: Default::default(), inputs: Vec::new(), item: None, feed: None }
}

#[test]
fn add_selects_the_new_element() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![0, 1], index: 0, element: Element::new(Tag::P, "New") }).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0, 1, 0]));
}

#[test]
fn delete_selects_the_parent_or_nothing_at_the_top_level() {
    let mut doc = Document::new(site());
    doc.apply(Command::Delete { path: vec![0, 2] }).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0]));
    doc.apply(Command::Delete { path: vec![0] }).unwrap();
    assert_eq!(doc.selection(), None);
}

#[test]
fn duplicate_selects_the_copy() {
    let mut doc = Document::new(site());
    doc.apply(Command::Duplicate { path: vec![0, 0] }).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0, 1]));
}

#[test]
fn move_selects_the_moved_element_at_its_new_path() {
    let mut doc = Document::new(site());
    // Title moves into Box (at [0, 1] before the move, [0, 0] after Title has left).
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![0, 1], index: 1 }).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0, 0, 1]));
}

#[test]
fn a_setter_leaves_the_selection_alone() {
    let mut doc = Document::new(site());
    doc.select(Some(vec![0, 1])).unwrap();
    doc.apply(Command::SetText { path: vec![0, 0], text: None, group: None }).unwrap();
    doc.apply(Command::SetOverride { path: vec![0, 2], breakpoint: "wide".into(), overrides: Some(Overrides::default()) }).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0, 1]));
}

#[test]
fn remove_page_of_the_open_page_opens_the_one_before_it() {
    let mut doc = Document::new(site());
    let story = Page {
        slug: "news".into(),
        title: "News".into(),
        body: vec![Element::new(Tag::P, "Story")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    doc.apply(Command::AddPage { index: 2, page: story }).unwrap();
    doc.set_page(2).unwrap();
    doc.select(Some(vec![0])).unwrap();
    doc.apply(Command::RemovePage { index: 2 }).unwrap();
    assert_eq!(doc.page(), 1);
    assert_eq!(doc.open_page().unwrap().slug, "about");
    assert_eq!(doc.selection(), None);
}

#[test]
fn remove_page_of_the_first_open_page_opens_the_first_page_left() {
    let mut doc = Document::new(site());
    doc.apply(Command::RemovePage { index: 0 }).unwrap();
    assert_eq!(doc.page(), 0);
    assert_eq!(doc.open_page().unwrap().slug, "about");
}

#[test]
fn remove_page_before_the_open_page_keeps_it_open() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddPage { index: 2, page: page("news") }).unwrap();
    doc.set_page(2).unwrap();
    doc.apply(Command::RemovePage { index: 0 }).unwrap();
    assert_eq!(doc.page(), 1);
    assert_eq!(doc.open_page().unwrap().slug, "news");
}

#[test]
fn remove_page_after_the_open_page_leaves_it_open() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddPage { index: 2, page: page("news") }).unwrap();
    doc.apply(Command::RemovePage { index: 2 }).unwrap();
    assert_eq!(doc.page(), 0);
    assert_eq!(doc.open_page().unwrap().slug, "index");
}

#[test]
fn add_page_at_or_before_the_open_page_moves_the_open_index_up() {
    let mut doc = Document::new(site());
    doc.set_page(1).unwrap();
    doc.apply(Command::AddPage { index: 1, page: page("news") }).unwrap();
    assert_eq!(doc.open_page().unwrap().slug, "about");
    assert_eq!(doc.page(), 2);
    doc.apply(Command::AddPage { index: 3, page: page("end") }).unwrap();
    assert_eq!(doc.page(), 2);
}

#[test]
fn move_page_keeps_the_same_page_open() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddPage { index: 2, page: page("news") }).unwrap();
    doc.set_page(1).unwrap();
    // [index, about, news] -> [about, news, index]: the open page is "about", now at 0.
    doc.apply(Command::MovePage { from: 0, to: 2 }).unwrap();
    assert_eq!(doc.open_page().unwrap().slug, "about");
    assert_eq!(doc.page(), 0);
    // Moving the open page itself follows it.
    doc.apply(Command::MovePage { from: 0, to: 2 }).unwrap();
    assert_eq!(doc.open_page().unwrap().slug, "about");
    assert_eq!(doc.page(), 2);
}

#[test]
fn set_page_opens_a_page_and_clears_the_selection() {
    let mut doc = Document::new(site());
    doc.select(Some(vec![0, 0])).unwrap();
    doc.set_page(1).unwrap();
    assert_eq!(doc.page(), 1);
    assert_eq!(doc.selection(), None);
}

#[test]
fn set_page_and_select_are_not_undoable_and_do_not_dirty_the_document() {
    let mut doc = Document::new(site());
    doc.set_page(1).unwrap();
    doc.select(Some(vec![])).unwrap_err();
    doc.select(None).unwrap();
    assert!(!doc.is_dirty());
    assert_eq!(doc.revision(), 0);
    assert!(!doc.undo(), "selecting is not an undo step");
}

#[test]
fn set_page_refuses_a_page_that_does_not_exist() {
    let mut doc = Document::new(site());
    doc.select(Some(vec![0, 0])).unwrap();
    assert_eq!(doc.set_page(2), Err(EditError::NoPage(2)));
    assert_eq!(doc.page(), 0);
    assert_eq!(doc.selection(), Some(&vec![0, 0]));
}

#[test]
fn select_refuses_a_path_that_does_not_exist_and_keeps_the_old_selection() {
    let mut doc = Document::new(site());
    doc.select(Some(vec![0, 1])).unwrap();
    assert_eq!(doc.select(Some(vec![0, 9])), Err(EditError::NoElement(vec![0, 9])));
    assert_eq!(doc.select(Some(vec![])), Err(EditError::BodyPath));
    assert_eq!(doc.selection(), Some(&vec![0, 1]));
}

#[test]
fn select_takes_a_path_in_the_open_page_only() {
    let mut doc = Document::new(site());
    doc.set_page(1).unwrap();
    assert_eq!(doc.select(Some(vec![0, 0])), Err(EditError::NoElement(vec![0, 0])));
    doc.select(Some(vec![0])).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0]));
}

#[test]
fn undo_restores_the_selection_from_before_the_command() {
    let mut doc = Document::new(site());
    doc.select(Some(vec![0, 0])).unwrap();
    doc.apply(Command::SetTag { path: vec![0, 0], tag: Tag::Button }).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0, 0]));
    doc.select(None).unwrap();
    assert!(doc.undo());
    assert_eq!(doc.selection(), Some(&vec![0, 0]));
}
