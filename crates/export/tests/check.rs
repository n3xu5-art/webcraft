//! The page checks: each one fires on the problem it names and on nothing else, problems come in
//! the documented order, and a very deep tree is handled without a crash.

use webcraft_export::{Problem, check};
use webcraft_model::{Alt, Element, Href, Layout, Page, Rect, Site, Tag};

fn heading(level: u8, text: &str) -> Element {
    Element::new(Tag::Heading(level), "").with_text(text)
}

fn paragraph(text: &str) -> Element {
    Element::new(Tag::P, "").with_text(text)
}

fn main_with(children: Vec<Element>) -> Element {
    Element::new(Tag::Main, "Content").with_children(children)
}

fn link_to(to: &str, children: Vec<Element>) -> Element {
    Element::new(Tag::A { href: Href::Page(to.into()) }, "Link").with_children(children)
}

fn page(slug: &str, body: Vec<Element>) -> Page {
    Page { slug: slug.into(), title: slug.into(), body }
}

fn site(pages: Vec<Page>) -> Site {
    Site { name: "Check".into(), lang: "en".into(), pages, breakpoints: vec![] }
}

fn checked(body: Vec<Element>) -> Vec<Problem> {
    check(&site(vec![page("about", body)]))
}

#[test]
fn a_clean_page_has_no_problems() {
    let nav = Element::new(Tag::Nav, "")
        .with_children(vec![link_to("index", vec![Element::new(Tag::Img { src: "logo.png".into(), alt: Alt::Text("Home".into()) }, "Logo")])]);
    let body = vec![
        nav,
        main_with(vec![
            heading(1, "Title"),
            Element::new(Tag::Section, "").with_children(vec![heading(2, "Card"), paragraph("Text")]),
            Element::new(Tag::Button, "Open").with_text("Open"),
        ]),
    ];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn a_page_without_main_is_reported() {
    let body = vec![heading(1, "Title"), paragraph("No main here")];
    assert_eq!(checked(body), vec![Problem::NoMain { page: "about".into() }]);
}

#[test]
fn a_page_without_h1_is_reported() {
    assert_eq!(checked(vec![main_with(vec![paragraph("Text")])]), vec![Problem::NoH1 { page: "about".into() }]);
}

#[test]
fn a_page_with_several_h1s_is_reported_once() {
    let body = vec![main_with(vec![heading(1, "One"), heading(1, "Two"), heading(1, "Three")])];
    assert_eq!(checked(body), vec![Problem::SeveralH1 { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn an_h2_then_an_h4_is_a_skipped_heading() {
    let body = vec![main_with(vec![heading(1, "Title"), heading(2, "Part"), heading(4, "Detail")])];
    assert_eq!(checked(body), vec![Problem::SkippedHeading { page: "about".into(), path: vec![0, 2], from: 2, to: 4 }]);
}

#[test]
fn going_back_up_and_a_first_deep_heading_are_not_skips() {
    // h4 first is not a skip (there is nothing before it); h1 after it goes back up.
    let body = vec![main_with(vec![heading(4, "Detail"), heading(1, "Title"), heading(2, "Part")])];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn a_link_with_no_text_is_an_empty_link() {
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![])])];
    assert_eq!(checked(body), vec![Problem::EmptyLink { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_link_with_only_blank_text_is_an_empty_link() {
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![Element::new(Tag::P, "").with_text("  \n ")])])];
    assert_eq!(checked(body), vec![Problem::EmptyLink { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_link_with_a_decorative_image_is_an_empty_link() {
    let image = Element::new(Tag::Img { src: "rule.png".into(), alt: Alt::Decorative }, "Rule");
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![image])])];
    assert_eq!(checked(body), vec![Problem::EmptyLink { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_link_with_an_image_that_has_alt_text_is_not_empty() {
    let image = Element::new(Tag::Img { src: "home.png".into(), alt: Alt::Text("Home".into()) }, "Home");
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![image])])];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn a_button_with_no_text_is_an_empty_button() {
    let body = vec![main_with(vec![heading(1, "Title"), Element::new(Tag::Button, "")])];
    assert_eq!(checked(body), vec![Problem::EmptyButton { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_button_with_only_an_image_is_still_empty() {
    let image = Element::new(Tag::Img { src: "close.png".into(), alt: Alt::Text("Close".into()) }, "Close");
    let body = vec![main_with(vec![heading(1, "Title"), Element::new(Tag::Button, "").with_children(vec![image])])];
    assert_eq!(checked(body), vec![Problem::EmptyButton { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn page_problems_come_first_then_document_order() {
    // No main; a skip from h1 to h4; an empty link; an empty button, in that order in the body.
    let body = vec![heading(1, "Title"), link_to("index", vec![]), heading(4, "Detail"), Element::new(Tag::Button, "")];
    assert_eq!(
        checked(body),
        vec![
            Problem::NoMain { page: "about".into() },
            Problem::EmptyLink { page: "about".into(), path: vec![1] },
            Problem::SkippedHeading { page: "about".into(), path: vec![2], from: 1, to: 4 },
            Problem::EmptyButton { page: "about".into(), path: vec![3] },
        ]
    );
}

#[test]
fn a_very_deep_tree_is_skipped_not_recursed_into() {
    // The empty link sits about 300 levels down, past MAX_DEPTH, so it is not visited.
    let mut deep = Element::new(Tag::A { href: Href::Url("https://example.com/".into()) }, "Deep");
    for _ in 0..300 {
        deep = Element::new(Tag::Div, "Box").with_children(vec![deep]);
    }
    let body = vec![main_with(vec![heading(1, "Title"), deep])];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn problems_read_as_sentences() {
    let page = "about".to_owned();
    assert_eq!(Problem::NoMain { page: page.clone() }.to_string(), r#"page "about" has no main element"#);
    assert_eq!(
        Problem::SkippedHeading { page: page.clone(), path: vec![0], from: 2, to: 4 }.to_string(),
        r#"page "about" goes from an h2 to an h4, skipping a level"#
    );
    assert_eq!(Problem::EmptyButton { page, path: vec![0] }.to_string(), r#"page "about" has a button with no text"#);
}

#[test]
fn problems_point_at_their_element_by_its_path_on_the_page() {
    // body: [0] header with an empty link inside a nav at [0, 0, 0]; [1] main with h1, h1 (the
    // second is the one reported), an h4 that skips, and an empty button nested in a section.
    let nav = Element::new(Tag::Nav, "").with_children(vec![link_to("index", vec![])]);
    let header = Element::new(Tag::Header, "").with_children(vec![nav]);
    let section = Element::new(Tag::Section, "").with_children(vec![paragraph("x"), Element::new(Tag::Button, "")]);
    let body = vec![header, main_with(vec![heading(1, "One"), heading(1, "Two"), heading(4, "Deep"), section])];
    assert_eq!(
        checked(body),
        vec![
            Problem::SeveralH1 { page: "about".into(), path: vec![1, 1] },
            Problem::EmptyLink { page: "about".into(), path: vec![0, 0, 0] },
            Problem::SkippedHeading { page: "about".into(), path: vec![1, 2], from: 1, to: 4 },
            Problem::EmptyButton { page: "about".into(), path: vec![1, 3, 1] },
        ]
    );
}

#[test]
fn each_drawing_that_is_not_laid_out_is_a_problem_at_its_path() {
    let rect = Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
    let mut dot = Element::new(Tag::Div, "Dot");
    dot.drawn = Some(rect.clone());
    let mut inner = Element::new(Tag::Div, "Inner").with_layout(Layout::Free).with_children(vec![dot]);
    inner.drawn = Some(rect);
    let outer = Element::new(Tag::Section, "Outer").with_layout(Layout::Free).with_children(vec![inner]);
    let found: Vec<Problem> =
        checked(vec![main_with(vec![heading(1, "T"), outer])]).into_iter().filter(|p| matches!(p, Problem::NotLaidOut { .. })).collect();
    assert_eq!(
        found,
        vec![Problem::NotLaidOut { page: "about".into(), path: vec![0, 1] }, Problem::NotLaidOut { page: "about".into(), path: vec![0, 1, 0] },]
    );
    assert_eq!(found[0].to_string(), "page \"about\" has a drawing that isn't laid out yet");
}
