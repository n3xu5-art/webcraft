//! Parts that pages share (`docs/design.md` §40), by command: made from what is the same already, changed in one place for all of them, placed
//! again by their name, renamed, and taken apart.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Element, Href, Page, Site, Tag, parts, places};

fn text(tag: Tag, words: &str) -> Element {
    Element::new(tag, "").with_text(words)
}

fn header() -> Element {
    let link = |to: &str| Element::new(Tag::Li, "Item").with_children(vec![text(Tag::A { href: Href::Page(to.into()) }, to)]);
    let list = Element::new(Tag::Ul, "Links").with_children(vec![link("index"), link("about")]);
    Element::new(Tag::Header, "Top").with_children(vec![Element::new(Tag::Nav, "Menu").with_children(vec![list])])
}

/// Three pages, two with the same header and one with none.
fn document() -> Document {
    let page = |slug: &str, body: Vec<Element>| Page {
        body,
        ..serde_json::from_str(&format!(r#"{{"slug": "{slug}", "title": "{slug}", "body": []}}"#)).expect("a page")
    };
    let mut site: Site = serde_json::from_str(r##"{"name": "S", "lang": "en", "breakpoints": [], "pages": []}"##).expect("a site");
    let main = |words: &str| Element::new(Tag::Main, "Main").with_children(vec![text(Tag::P, words)]);
    site.pages = vec![page("index", vec![header(), main("one")]), page("about", vec![header(), main("two")]), page("last", vec![main("three")])];
    Document::new(site)
}

fn share(path: Vec<usize>, part: Option<&str>) -> Command {
    Command::SetPart { path, part: part.map(str::to_owned) }
}

/// The document with its headers shared.
fn shared() -> Document {
    let mut doc = document();
    doc.apply(share(vec![0], Some("top"))).expect("shares it");
    doc
}

fn refused(doc: &mut Document, command: Command) -> String {
    let before = doc.site().clone();
    let why = doc.apply(command).expect_err("refused");
    assert_eq!(doc.site(), &before, "a refused command changes nothing");
    assert!(matches!(why, EditError::Part(_)), "{why:?}");
    why.to_string()
}

#[test]
fn sharing_an_element_shares_every_one_that_is_the_same_in_one_step() {
    let mut doc = shared();
    assert_eq!((places(doc.site(), "top"), doc.site().pages[1].body[0].part.as_deref()), (2, Some("top")));
    assert!(doc.undo());
    assert_eq!(doc.site(), document().site());
}

#[test]
fn a_change_on_one_page_is_a_change_on_every_page_whatever_the_command() {
    let mut doc = shared();
    let link = vec![0, 0, 0, 1, 0];
    let on = |doc: &Document, page: usize| doc.site().pages[page].body[0].clone();
    for (n, command) in [
        Command::SetText { path: link.clone(), text: Some("Who we are".into()), group: Some(1) },
        Command::SetText { path: link.clone(), text: Some("Who we are now".into()), group: Some(1) },
        Command::Duplicate { path: vec![0, 0, 0, 1] },
        Command::Delete { path: vec![0, 0, 0, 0] },
        Command::SetName { path: vec![0], name: "Masthead".into(), group: None },
        // Moved out of it: the other pages lose it too.
        Command::Move { path: vec![0, 0, 0, 1], parent: vec![0, 0, 0], index: 0 },
    ]
    .into_iter()
    .enumerate()
    {
        let before = doc.site().clone();
        doc.apply(command).expect("applies");
        assert_eq!(on(&doc, 0), on(&doc, 1), "step {n}");
        assert!(n == 5 || doc.site() != &before, "step {n} changed something");
        assert_eq!(doc.site().pages[2], before.pages[2], "a page without it is left alone");
    }
    // From another page as well, and one undo takes a change back everywhere.
    doc.set_page(1).expect("opens");
    let before = doc.site().clone();
    doc.apply(Command::SetText { path: vec![0, 0, 0, 0, 0], text: Some("Us".into()), group: None }).expect("applies");
    assert_eq!(on(&doc, 0), on(&doc, 1));
    assert_ne!(doc.site(), &before);
    assert!(doc.undo());
    assert_eq!(doc.site(), &before);
    // A page's new name is followed in all of them at once.
    doc.apply(Command::EditPage { index: 1, slug: "us".into(), title: "Us".into() }).expect("applies");
    assert_eq!(on(&doc, 0), on(&doc, 1));
}

#[test]
fn a_part_is_placed_again_by_its_name_alone() {
    let mut doc = shared();
    doc.set_page(2).expect("opens");
    let place: Element = serde_json::from_str(r#"{"part": "top"}"#).expect("a place");
    doc.apply(Command::Add { parent: vec![], index: 0, element: place.clone() }).expect("places it");
    assert_eq!(doc.site().pages[2].body[0], doc.site().pages[0].body[0]);
    // A page added with one, and an element that only says it is one, become what the site has.
    let mut other = text(Tag::P, "not a header");
    other.part = Some("top".into());
    let page = Page { slug: "new".into(), body: vec![other], ..doc.site().pages[2].clone() };
    doc.apply(Command::AddPage { index: 3, page }).expect("adds it");
    assert_eq!((places(doc.site(), "top"), parts(doc.site()).len()), (4, 1));
    // Removing it from a page leaves it on the others.
    doc.apply(Command::Delete { path: vec![0] }).expect("removes it");
    assert_eq!(places(doc.site(), "top"), 3);
    let unknown: Element = serde_json::from_str(r#"{"part": "footer"}"#).expect("a place");
    let why = refused(&mut doc, Command::Add { parent: vec![], index: 0, element: unknown });
    assert!(why.contains("a place for the part \"footer\", which the site doesn't have"), "{why}");
}

#[test]
fn a_part_is_renamed_in_every_place_and_a_copy_can_be_taken_out_of_it() {
    let mut doc = shared();
    doc.apply(share(vec![0], Some("masthead"))).expect("renames it");
    assert_eq!((places(doc.site(), "masthead"), places(doc.site(), "top")), (2, 0));
    doc.apply(share(vec![0], None)).expect("takes it out");
    assert_eq!(places(doc.site(), "masthead"), 1);
    doc.apply(Command::SetName { path: vec![0], name: "Mine".into(), group: None }).expect("applies");
    assert_eq!(doc.site().pages[1].body[0].name, "Top", "the other is left alone");
    // Unlike the part now, so it can't be called that; it can be one of its own, and the two stay apart.
    let why = refused(&mut doc, share(vec![0], Some("masthead")));
    assert!(why.contains("the site has a part \"masthead\" already, and it isn't the same as this"), "{why}");
    doc.apply(share(vec![0], Some("mine"))).expect("another part");
    assert_eq!((places(doc.site(), "masthead"), places(doc.site(), "mine")), (1, 1));
}

#[test]
fn a_part_has_a_plain_name_and_holds_no_other() {
    let mut doc = shared();
    assert!(refused(&mut doc, share(vec![0], Some("Top bar"))).contains("a-z, 0-9 and -"));
    assert!(refused(&mut doc, share(vec![0, 0], Some("menu"))).contains("a part holds no other"));
}
