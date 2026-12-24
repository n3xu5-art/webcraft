//! A menu's link to the page it is on: said to people who hear the page, and bold for people who see it, with one menu for every page.

use webcraft_export::targets::{Target, export_target};
use webcraft_export::{base_rules, export};
use webcraft_model::{Element, Href, Site, Tag};

mod common;
use common::slice;

const MARK: &str = " aria-current=\"page\"";

fn link(to: &str) -> Element {
    Element::new(Tag::A { href: Href::Page(to.into()) }, "Link").with_text(to)
}

/// Each page's HTML, with the same body on both pages.
fn pages(body: Vec<Element>) -> Vec<String> {
    let mut site: Site = slice::slice_site();
    for page in &mut site.pages {
        page.body = body.clone();
    }
    export(&site).expect("exports").into_iter().filter(|f| f.path.ends_with(".html")).map(|f| f.contents).collect()
}

#[test]
fn a_link_in_a_menu_to_the_page_itself_says_so_and_no_other_does() {
    let list = Element::new(Tag::Ul, "").with_children(["index", "about"].map(|to| Element::new(Tag::Li, "").with_children(vec![link(to)])).to_vec());
    let url = Element::new(Tag::A { href: Href::Url("https://example.org/index.html".into()) }, "").with_text("Elsewhere");
    let nav = Element::new(Tag::Nav, "").with_children(vec![list, url]);
    let html = pages(vec![nav, link("index"), link("about")]);
    for (page, slug) in html.iter().zip(["index", "about"]) {
        assert_eq!(page.matches(MARK).count(), 1, "one in the menu, none in the text: {page}");
        assert!(page.contains(&format!("<a href=\"{slug}.html\"{MARK}>{slug}</a>")), "{page}");
    }
}

#[test]
fn the_mark_is_bold_unless_the_designer_gives_the_link_a_weight() {
    // `:where` weighs nothing, so any class's `font-weight` wins.
    assert!(base_rules().contains(":where(nav a[aria-current=\"page\"]) {\n  font-weight: 700;\n}"));
}

#[test]
fn a_target_that_writes_the_menu_once_for_all_pages_marks_none() {
    for target in Target::ALL.into_iter().filter(|t| *t != Target::Html) {
        let files = export_target(&slice::slice_site(), target).expect("exports");
        assert!(files.iter().all(|f| !f.contents.contains(MARK)), "{target:?}");
    }
}
