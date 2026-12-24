//! What "Fill up to" (`Length::Max`) is written as, by where the element sits: `style::resolve`
//! decides, export only writes it.

use webcraft_export::export;
use webcraft_model::{Align, Alt, Direction, Element, Layout, Length, Page, Site, Stack, Tag};

fn css_of(parent: Element) -> String {
    let page = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "Content").with_children(vec![parent])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let site = Site {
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
        name: "Sizes".into(),
        lang: "en".into(),
        pages: vec![page],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    let files = export(&site).expect("exports");
    files.into_iter().find(|f| f.path == "style.css").map(|f| f.contents).unwrap_or_default()
}

fn stack(direction: Direction, cross: Align) -> Layout {
    Layout::Stack(Stack { direction, gap: 0.0, wrap: false, padding: [0.0; 4], main: Align::Start, cross })
}

fn capped(tag: Tag, name: &str, max: f64) -> Element {
    let mut e = Element::new(tag, name);
    e.width = Length::Max(max);
    e
}

#[test]
fn a_row_child_starts_at_its_cap_and_shrinks() {
    let row =
        Element::new(Tag::Section, "Row").with_layout(stack(Direction::Row, Align::Stretch)).with_children(vec![capped(Tag::Div, "Box", 200.0)]);
    let css = css_of(row);
    assert!(css.contains("flex: 0 1 200px;"), "{css}");
    assert!(!css.contains("max-width: 200px"), "the basis is the cap: {css}");
}

#[test]
fn a_column_child_that_is_not_stretched_is_full_width_up_to_its_cap() {
    let col = Element::new(Tag::Section, "Col")
        .with_layout(stack(Direction::Column, Align::Start))
        .with_children(vec![capped(Tag::P, "Copy", 300.0).with_text("Words")]);
    let css = css_of(col);
    assert!(css.contains("width: 100%;\n  max-width: 300px;"), "{css}");
}

#[test]
fn a_stretched_column_child_is_only_capped() {
    let col = Element::new(Tag::Section, "Col")
        .with_layout(stack(Direction::Column, Align::Stretch))
        .with_children(vec![capped(Tag::P, "Copy", 300.0).with_text("Words")]);
    let css = css_of(col);
    assert!(css.contains(".copy {\n  max-width: 300px;\n}"), "{css}");
}

#[test]
fn an_image_in_flow_is_full_width_up_to_its_cap() {
    let holder =
        Element::new(Tag::Section, "Holder").with_children(vec![capped(Tag::Img { src: "a.png".into(), alt: Alt::Decorative }, "Pic", 375.0)]);
    let css = css_of(holder);
    assert!(css.contains("width: 100%;\n  max-width: 375px;"), "{css}");
}
