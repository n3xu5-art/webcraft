//! Each refusal names its reason and leaves the site exactly as it was.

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
    };
    let about = Page { slug: "about".into(), title: "About".into(), body: vec![Element::new(Tag::Main, "Main")] };
    Site { name: "Test".into(), lang: "en".into(), pages: vec![home, about], breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }] }
}

/// Applies `command`, which must be refused: the site, the revision and the dirty flag are
/// unchanged, and the refusal is returned for the test to check.
fn refused(doc: &mut Document, command: Command) -> EditError {
    let before = doc.site().clone();
    let revision = doc.revision();
    let err = doc.apply(command).expect_err("the command should be refused");
    assert_eq!(doc.site(), &before, "a refused command changed the site");
    assert_eq!(doc.revision(), revision, "a refused command changed the revision");
    assert!(!doc.is_dirty(), "a refused command made the document dirty");
    err
}

fn element_with_breakpoint_override(name: &str, id: &str) -> Element {
    let mut el = Element::new(Tag::P, name).with_text("Overridden");
    el.at.insert(id.to_owned(), Overrides::default());
    el
}

#[test]
fn a_path_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::Delete { path: vec![9] });
    assert_eq!(err, EditError::NoElement(vec![9]));
    let err = refused(&mut doc, Command::SetText { path: vec![0, 9], text: None, group: None });
    assert_eq!(err, EditError::NoElement(vec![0, 9]));
    let err = refused(&mut doc, Command::SetTag { path: vec![0, 0, 0], tag: Tag::P });
    assert_eq!(err, EditError::NoElement(vec![0, 0, 0]));
}

#[test]
fn the_page_body_is_refused_where_an_element_is_needed() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::Delete { path: vec![] }), EditError::BodyPath);
    assert_eq!(refused(&mut doc, Command::SetName { path: vec![], name: "x".into(), group: None }), EditError::BodyPath);
    assert_eq!(refused(&mut doc, Command::Duplicate { path: vec![] }), EditError::BodyPath);
    assert_eq!(refused(&mut doc, Command::SetOverride { path: vec![], breakpoint: "wide".into(), overrides: None }), EditError::BodyPath);
}

#[test]
fn a_parent_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let element = Element::new(Tag::P, "New");
    let err = refused(&mut doc, Command::Add { parent: vec![9], index: 0, element });
    assert_eq!(err, EditError::NoElement(vec![9]));
}

#[test]
fn an_index_past_the_end_is_refused() {
    let mut doc = Document::new(site());
    let element = Element::new(Tag::P, "New");
    let err = refused(&mut doc, Command::Add { parent: vec![0], index: 4, element: element.clone() });
    assert_eq!(err, EditError::NoPosition { index: 4, len: 3 });
    let err = refused(&mut doc, Command::Add { parent: vec![], index: 2, element });
    assert_eq!(err, EditError::NoPosition { index: 2, len: 1 });
    // Moving within the same list: the element leaves first, so there are two places, not three.
    let err = refused(&mut doc, Command::Move { path: vec![0, 0], parent: vec![0], index: 3 });
    assert_eq!(err, EditError::NoPosition { index: 3, len: 2 });
}

#[test]
fn moving_an_element_into_itself_or_its_children_is_refused() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::Move { path: vec![0, 1], parent: vec![0, 1], index: 0 }), EditError::MoveIntoItself);
    assert_eq!(refused(&mut doc, Command::Move { path: vec![0], parent: vec![0, 1], index: 0 }), EditError::MoveIntoItself);
    assert_eq!(refused(&mut doc, Command::Move { path: vec![0, 1], parent: vec![0, 1, 0], index: 0 }), EditError::MoveIntoItself);
}

#[test]
fn moving_into_a_parent_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::Move { path: vec![0, 0], parent: vec![0, 9], index: 0 });
    assert_eq!(err, EditError::NoElement(vec![0, 9]));
}

#[test]
fn a_bad_page_name_is_refused() {
    let mut doc = Document::new(site());
    for slug in ["", "About", "two words", "under_score", "café"] {
        let page = Page { slug: slug.into(), title: String::new(), body: vec![] };
        let err = refused(&mut doc, Command::AddPage { index: 0, page });
        assert_eq!(err, EditError::BadSlug(slug.into()));
        let err = refused(&mut doc, Command::EditPage { index: 1, slug: slug.into(), title: String::new() });
        assert_eq!(err, EditError::BadSlug(slug.into()));
    }
}

#[test]
fn a_page_name_used_by_another_page_is_refused() {
    let mut doc = Document::new(site());
    let page = Page { slug: "about".into(), title: String::new(), body: vec![] };
    assert_eq!(refused(&mut doc, Command::AddPage { index: 0, page }), EditError::DuplicateSlug("about".into()));
    let err = refused(&mut doc, Command::EditPage { index: 0, slug: "about".into(), title: String::new() });
    assert_eq!(err, EditError::DuplicateSlug("about".into()));
}

#[test]
fn a_page_index_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let page = Page { slug: "news".into(), title: String::new(), body: vec![] };
    assert_eq!(refused(&mut doc, Command::AddPage { index: 3, page }), EditError::NoPosition { index: 3, len: 2 });
    assert_eq!(refused(&mut doc, Command::EditPage { index: 2, slug: "x".into(), title: String::new() }), EditError::NoPage(2));
    assert_eq!(refused(&mut doc, Command::RemovePage { index: 2 }), EditError::NoPage(2));
    assert_eq!(refused(&mut doc, Command::MovePage { from: 0, to: 2 }), EditError::NoPage(2));
    assert_eq!(refused(&mut doc, Command::MovePage { from: 5, to: 0 }), EditError::NoPage(5));
}

#[test]
fn the_last_page_cannot_be_removed() {
    let only = Page { slug: "only".into(), title: String::new(), body: vec![] };
    let mut doc = Document::new(Site { name: "One".into(), lang: "en".into(), pages: vec![only], breakpoints: vec![] });
    assert_eq!(refused(&mut doc, Command::RemovePage { index: 0 }), EditError::LastPage);
}

#[test]
fn a_breakpoint_id_in_use_is_refused() {
    let mut doc = Document::new(site());
    let breakpoint = Breakpoint { id: "wide".into(), min_width: 1200.0 };
    assert_eq!(refused(&mut doc, Command::AddBreakpoint { breakpoint }), EditError::BreakpointExists("wide".into()));
}

#[test]
fn a_breakpoint_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::EditBreakpoint { id: "huge".into(), min_width: 1.0 }), EditError::NoBreakpoint("huge".into()));
    assert_eq!(refused(&mut doc, Command::RemoveBreakpoint { id: "huge".into() }), EditError::NoBreakpoint("huge".into()));
    let overrides = Some(Overrides::default());
    let err = refused(&mut doc, Command::SetOverride { path: vec![0, 0], breakpoint: "huge".into(), overrides });
    assert_eq!(err, EditError::NoBreakpoint("huge".into()));
}

#[test]
fn a_width_that_is_not_a_finite_number_of_zero_or_more_is_refused() {
    let mut doc = Document::new(site());
    for width in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let breakpoint = Breakpoint { id: "new".into(), min_width: width };
        assert_eq!(refused(&mut doc, Command::AddBreakpoint { breakpoint }), EditError::BadWidth);
        assert_eq!(refused(&mut doc, Command::EditBreakpoint { id: "wide".into(), min_width: width }), EditError::BadWidth);
    }
}

#[test]
fn removing_a_breakpoint_an_element_overrides_is_refused_naming_the_element_and_page() {
    let mut home = site();
    home.pages[0].body[0].children[1].at.insert("wide".into(), Overrides::default());
    let mut doc = Document::new(home);
    let err = refused(&mut doc, Command::RemoveBreakpoint { id: "wide".into() });
    assert_eq!(err, EditError::Overridden { breakpoint: "wide".into(), element: "Box".into(), page: "index".into() });
}

#[test]
fn the_first_overriding_element_in_document_order_is_named() {
    let mut home = site();
    home.pages[0].body[0].children[2].at.insert("wide".into(), Overrides::default());
    home.pages[0].body[0].children[0].children.push(element_with_breakpoint_override("Deep", "wide"));
    home.pages[1].body[0].at.insert("wide".into(), Overrides::default());
    let mut doc = Document::new(home);
    // Document order is Content, Title, Deep (Title's child), Box, Para, Last, so "Deep" comes
    // before "Last" even though "Last" was added to the list first.
    let err = refused(&mut doc, Command::RemoveBreakpoint { id: "wide".into() });
    assert_eq!(err, EditError::Overridden { breakpoint: "wide".into(), element: "Deep".into(), page: "index".into() });
}

#[test]
fn a_move_refused_for_its_position_leaves_the_element_in_place() {
    // The element is taken out before the position is used, so a refusal must put nothing away.
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::Move { path: vec![0, 0], parent: vec![0, 1], index: 5 });
    assert_eq!(err, EditError::NoPosition { index: 5, len: 1 });
}

#[test]
fn a_page_with_links_to_it_is_not_removed() {
    let mut s = site();
    s.pages[0].body.push(Element::new(Tag::A { href: webcraft_model::Href::Page("about".into()) }, "To about").with_text("About"));
    let mut doc = Document::new(s);
    let err = refused(&mut doc, Command::RemovePage { index: 1 });
    assert_eq!(err, EditError::Linked { page: "about".into(), element: "To about".into(), from: "index".into() });
}

#[test]
fn a_site_needs_a_name() {
    let mut doc = Document::new(site());
    for name in ["", "   ", "\t\n"] {
        assert_eq!(refused(&mut doc, Command::EditSite { name: name.into(), lang: "en".into() }), EditError::EmptySiteName);
    }
    assert_eq!(EditError::EmptySiteName.to_string(), "a site needs a name");
}

#[test]
fn a_language_that_is_not_a_plausible_tag_is_refused() {
    let mut doc = Document::new(site());
    let long = format!("a{}", "b".repeat(35));
    for lang in ["", "e", "1en", "-en", "en-", "en--GB", "en_GB", "en GB", "français", "english", "en-toolongsubtag", long.as_str()] {
        assert_eq!(refused(&mut doc, Command::EditSite { name: "Test".into(), lang: lang.into() }), EditError::BadLanguage(lang.into()), "{lang:?}");
    }
    assert_eq!(EditError::BadLanguage("english".into()).to_string(), "\"english\" isn't a language tag like en, fr-CA or zh-Hant");
}

#[test]
fn a_breakpoint_id_that_is_not_a_page_style_name_is_refused() {
    let mut doc = Document::new(site());
    for id in ["", "Wide", "two words", "tab_let", "ünï"] {
        let breakpoint = Breakpoint { id: id.into(), min_width: 600.0 };
        assert_eq!(refused(&mut doc, Command::AddBreakpoint { breakpoint }), EditError::BadBreakpointId(id.into()), "{id:?}");
    }
}
