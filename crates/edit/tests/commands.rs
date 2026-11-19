//! Each command applies and does what it says.

use webcraft_edit::{Command, Document};
use webcraft_model::{Align, Breakpoint, Direction, Element, Layout, Length, Overrides, Page, Site, Stack, Style, Tag};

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

/// The element at `path` in the first page's body (the tests only use paths that exist).
fn find<'a>(body: &'a [Element], path: &[usize]) -> &'a Element {
    let (first, rest) = path.split_first().unwrap();
    let mut el = &body[*first];
    for i in rest {
        el = &el.children[*i];
    }
    el
}

fn names(list: &[Element]) -> Vec<&str> {
    list.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn add_inserts_at_index_and_selects_the_new_element() {
    let mut doc = Document::new(site());
    let element = Element::new(Tag::P, "New").with_text("Three");
    doc.apply(Command::Add { parent: vec![0], index: 1, element }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "New", "Box", "Last"]);
    assert_eq!(doc.selection(), Some(&vec![0, 1]));
}

#[test]
fn add_to_the_page_body_with_the_empty_path() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![], index: 1, element: Element::new(Tag::Footer, "Foot") }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body), ["Content", "Foot"]);
    assert_eq!(doc.selection(), Some(&vec![1]));
}

#[test]
fn add_appends_at_the_length() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![0], index: 3, element: Element::new(Tag::P, "End") }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Box", "Last", "End"]);
}

#[test]
fn delete_removes_the_element_and_selects_its_parent() {
    let mut doc = Document::new(site());
    doc.apply(Command::Delete { path: vec![0, 1] }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Last"]);
    assert_eq!(doc.selection(), Some(&vec![0]));
}

#[test]
fn delete_of_a_top_level_element_selects_nothing() {
    let mut doc = Document::new(site());
    doc.apply(Command::Delete { path: vec![0] }).unwrap();
    assert!(doc.site().pages[0].body.is_empty());
    assert_eq!(doc.selection(), None);
}

#[test]
fn deleting_the_last_element_of_a_page_leaves_an_empty_body() {
    let only = Page { slug: "only".into(), title: "Only".into(), body: vec![Element::new(Tag::P, "Lonely").with_text("Alone")] };
    let mut doc = Document::new(Site { name: "One".into(), lang: "en".into(), pages: vec![only], breakpoints: vec![] });
    doc.apply(Command::Delete { path: vec![0] }).unwrap();
    assert_eq!(doc.open_page().unwrap().body, Vec::<Element>::new());
}

#[test]
fn duplicate_puts_the_copy_right_after_the_original() {
    let mut doc = Document::new(site());
    doc.apply(Command::Duplicate { path: vec![0, 1] }).unwrap();
    let children = &doc.site().pages[0].body[0].children;
    assert_eq!(names(children), ["Title", "Box", "Box", "Last"]);
    assert_eq!(children[1], children[2]);
    assert_eq!(doc.selection(), Some(&vec![0, 2]));
}

#[test]
fn move_into_another_parent_selects_the_moved_element() {
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 2], parent: vec![0, 1], index: 0 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Box"]);
    assert_eq!(names(&find(&doc.site().pages[0].body, &[0, 1]).children), ["Last", "Para"]);
    assert_eq!(doc.selection(), Some(&vec![0, 1, 0]));
}

#[test]
fn move_to_the_page_body() {
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![], index: 1 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body), ["Content", "Title"]);
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Box", "Last"]);
    assert_eq!(doc.selection(), Some(&vec![1]));
}

#[test]
fn move_within_the_same_parent_counts_the_index_after_removal() {
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![0], index: 2 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Box", "Last", "Title"]);
    assert_eq!(doc.selection(), Some(&vec![0, 2]));
}

#[test]
fn move_resolves_a_parent_that_comes_after_the_element() {
    // The parent is [0, 2] as the page is before the move. Removing [0, 0] shifts it to [0, 1].
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![0, 2], index: 0 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Box", "Last"]);
    assert_eq!(names(&find(&doc.site().pages[0].body, &[0, 1]).children), ["Title"]);
    assert_eq!(doc.selection(), Some(&vec![0, 1, 0]));
}

#[test]
fn set_tag_changes_the_tag() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetTag { path: vec![0, 0], tag: Tag::Heading(2) }).unwrap();
    assert_eq!(find(&doc.site().pages[0].body, &[0, 0]).tag, Tag::Heading(2));
}

#[test]
fn set_name_and_set_text_change_the_element() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetName { path: vec![0, 1], name: "Card".into(), group: None }).unwrap();
    doc.apply(Command::SetText { path: vec![0, 1], text: Some("Words".into()), group: None }).unwrap();
    let el = find(&doc.site().pages[0].body, &[0, 1]);
    assert_eq!(el.name, "Card");
    assert_eq!(el.text.as_deref(), Some("Words"));
    doc.apply(Command::SetText { path: vec![0, 1], text: None, group: None }).unwrap();
    assert_eq!(find(&doc.site().pages[0].body, &[0, 1]).text, None);
}

#[test]
fn set_layout_width_height_and_style_change_the_element() {
    let mut doc = Document::new(site());
    let layout = Layout::Stack(Stack { direction: Direction::Row, gap: 8.0, wrap: true, padding: [1.0; 4], main: Align::Center, cross: Align::End });
    let style = Style { background: Some("#fff".into()), color: Some("#000".into()), font_size: Some(18.0) };
    doc.apply(Command::SetLayout { path: vec![0], layout: layout.clone() }).unwrap();
    doc.apply(Command::SetWidth { path: vec![0], length: Length::Max(640.0) }).unwrap();
    doc.apply(Command::SetHeight { path: vec![0], length: Length::Px(120.0) }).unwrap();
    doc.apply(Command::SetStyle { path: vec![0], style: style.clone() }).unwrap();
    let el = find(&doc.site().pages[0].body, &[0]);
    assert_eq!(el.layout, layout);
    assert_eq!(el.width, Length::Max(640.0));
    assert_eq!(el.height, Length::Px(120.0));
    assert_eq!(el.style, style);
}

#[test]
fn set_override_adds_and_clears_at_a_breakpoint() {
    let mut doc = Document::new(site());
    let overrides = Overrides { layout: None, width: Some(Length::Fill) };
    doc.apply(Command::SetOverride { path: vec![0, 1], breakpoint: "wide".into(), overrides: Some(overrides.clone()) }).unwrap();
    assert_eq!(find(&doc.site().pages[0].body, &[0, 1]).at.get("wide"), Some(&overrides));
    doc.apply(Command::SetOverride { path: vec![0, 1], breakpoint: "wide".into(), overrides: None }).unwrap();
    assert!(find(&doc.site().pages[0].body, &[0, 1]).at.is_empty());
}

#[test]
fn add_page_inserts_it_and_the_open_page_stays_open() {
    let mut doc = Document::new(site());
    doc.set_page(1).unwrap();
    let page = Page { slug: "news".into(), title: "News".into(), body: vec![] };
    doc.apply(Command::AddPage { index: 0, page }).unwrap();
    let slugs: Vec<&str> = doc.site().pages.iter().map(|p| p.slug.as_str()).collect();
    assert_eq!(slugs, ["news", "index", "about"]);
    assert_eq!(doc.open_page().unwrap().slug, "about");
    assert_eq!(doc.page(), 2);
}

#[test]
fn edit_page_changes_title_and_slug_and_keeps_its_own_slug() {
    let mut doc = Document::new(site());
    doc.apply(Command::EditPage { index: 1, slug: "about-us".into(), title: "About us".into() }).unwrap();
    assert_eq!(doc.site().pages[1].slug, "about-us");
    assert_eq!(doc.site().pages[1].title, "About us");
    // Keeping its own slug is not a clash.
    doc.apply(Command::EditPage { index: 1, slug: "about-us".into(), title: "Again".into() }).unwrap();
    assert_eq!(doc.site().pages[1].title, "Again");
}

#[test]
fn remove_page_removes_it() {
    let mut doc = Document::new(site());
    doc.apply(Command::RemovePage { index: 1 }).unwrap();
    assert_eq!(doc.site().pages.len(), 1);
    assert_eq!(doc.site().pages[0].slug, "index");
}

#[test]
fn move_page_puts_the_page_at_the_new_index() {
    let mut doc = Document::new(site());
    let page = Page { slug: "news".into(), title: "News".into(), body: vec![] };
    doc.apply(Command::AddPage { index: 2, page }).unwrap();
    doc.apply(Command::MovePage { from: 2, to: 0 }).unwrap();
    let slugs: Vec<&str> = doc.site().pages.iter().map(|p| p.slug.as_str()).collect();
    assert_eq!(slugs, ["news", "index", "about"]);
}

#[test]
fn add_edit_and_remove_breakpoints() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddBreakpoint { breakpoint: Breakpoint { id: "narrow".into(), min_width: 0.0 } }).unwrap();
    assert_eq!(doc.site().breakpoints.len(), 2);
    doc.apply(Command::EditBreakpoint { id: "wide".into(), min_width: 1024.0 }).unwrap();
    assert_eq!(doc.site().breakpoints[0].min_width, 1024.0);
    doc.apply(Command::RemoveBreakpoint { id: "narrow".into() }).unwrap();
    assert_eq!(doc.site().breakpoints.len(), 1);
    assert_eq!(doc.site().breakpoints[0].id, "wide");
}

#[test]
fn renaming_a_page_carries_its_links_and_undoes_in_one_step() {
    use webcraft_model::{Element, Href, Page, Site, Tag};
    let link = |to: &str| Element::new(Tag::A { href: Href::Page(to.into()) }, "Link").with_text("Go");
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Nav, "Nav").with_children(vec![link("about"), link("index")])],
    };
    let about = Page { slug: "about".into(), title: "About".into(), body: vec![link("about")] };
    let site = Site { name: "S".into(), lang: "en".into(), pages: vec![home, about], breakpoints: vec![] };
    let mut doc = webcraft_edit::Document::new(site.clone());
    doc.apply(webcraft_edit::Command::EditPage { index: 1, slug: "about-us".into(), title: "About us".into() }).expect("renamed");
    let hrefs: Vec<String> = doc
        .site()
        .pages
        .iter()
        .flat_map(|p| p.body.iter().flat_map(|e| std::iter::once(e).chain(e.children.iter())))
        .filter_map(|e| match &e.tag {
            Tag::A { href: Href::Page(to) } => Some(to.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(hrefs, ["about-us", "index", "about-us"]);
    assert!(webcraft_export::export(doc.site()).is_ok(), "the renamed site still exports");
    assert!(doc.undo());
    assert_eq!(doc.site(), &site);
}

#[test]
fn edit_site_sets_the_name_and_language_in_one_undo_step() {
    let mut doc = Document::new(site());
    for lang in ["en", "fr-CA", "zh-Hant", "de-CH-1996", "fil"] {
        doc.apply(Command::EditSite { name: "New name".into(), lang: lang.into() }).unwrap();
        assert_eq!(doc.site().lang, lang);
    }
    assert_eq!(doc.site().name, "New name");
    assert!(doc.is_dirty());
    assert!(doc.undo());
    assert_eq!(doc.site().lang, "de-CH-1996");
}

#[test]
fn a_breakpoint_id_with_digits_and_dashes_is_accepted() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddBreakpoint { breakpoint: Breakpoint { id: "tablet-2".into(), min_width: 600.0 } }).unwrap();
    assert!(doc.site().breakpoints.iter().any(|b| b.id == "tablet-2"));
}
