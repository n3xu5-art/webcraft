//! The `.webcraft` file: a site round-trips through JSON, and each refusal is tested.

use webcraft_model::file::{FORMAT, FileError, MAX_FILE_BYTES, from_json, to_json};
use webcraft_model::{Align, Alt, Breakpoint, Direction, Element, Href, Layout, Overrides, Page, Site, Stack, Tag};

fn stack(direction: Direction, gap: f64) -> Layout {
    Layout::Stack(Stack { direction, gap, wrap: false, padding: [16.0; 4], main: Align::Start, cross: Align::Stretch })
}

/// A two-page site: a link between the pages, an image with alt text, a stack layout and a
/// breakpoint override.
fn site() -> Site {
    let mut menu = Element::new(Tag::Ul, "Menu").with_layout(stack(Direction::Column, 8.0)).with_children(vec![
        Element::new(Tag::Li, "Item").with_children(vec![Element::new(Tag::A { href: Href::Page("about".into()) }, "Link").with_text("About")]),
    ]);
    menu.at.insert("wide".into(), Overrides { layout: Some(stack(Direction::Row, 24.0)), width: None });
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![
            Element::new(Tag::Nav, "").with_children(vec![menu]),
            Element::new(Tag::Img { src: "hero.png".into(), alt: Alt::Text("A page being drawn".into()) }, "Hero"),
        ],
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Heading(1), "").with_text("About"), Element::new(Tag::P, "").with_text("Plain files you own.")],
    };
    Site { name: "Slice".into(), lang: "en".into(), pages: vec![home, about], breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }] }
}

fn as_value(site: &Site) -> serde_json::Value {
    serde_json::from_str(&to_json(site).expect("writes")).expect("is JSON")
}

#[test]
fn site_round_trips_equal() {
    let site = site();
    let text = to_json(&site).expect("writes");
    assert_eq!(from_json(&text), Ok(site.clone()));
    let value = as_value(&site);
    assert_eq!(value["format"], FORMAT);
    assert_eq!(value["version"], 1);
}

#[test]
fn refuses_a_file_over_the_size_limit() {
    let text = " ".repeat(MAX_FILE_BYTES + 1);
    assert_eq!(from_json(&text), Err(FileError::TooLarge(MAX_FILE_BYTES + 1)));
}

#[test]
fn refuses_a_wrong_format() {
    let mut value = as_value(&site());
    value["format"] = "figcraft".into();
    assert_eq!(from_json(&value.to_string()), Err(FileError::BadFormat));
}

#[test]
fn refuses_a_newer_version() {
    let mut value = as_value(&site());
    value["version"] = 2.into();
    assert_eq!(from_json(&value.to_string()), Err(FileError::TooNew(2)));
}

#[test]
fn a_newer_version_with_fields_it_does_not_know_is_still_too_new() {
    let mut value = as_value(&site());
    value["version"] = 2.into();
    value["somethingNew"] = true.into();
    assert_eq!(from_json(&value.to_string()), Err(FileError::TooNew(2)));
}

#[test]
fn refuses_text_that_is_not_a_site() {
    assert!(matches!(from_json("not json"), Err(FileError::Json(_))));
    assert!(matches!(from_json("{\"format\":\"webcraft\",\"version\":1}"), Err(FileError::Json(_))));
}

#[test]
fn deep_nesting_is_refused_not_recursed() {
    let text = "[".repeat(10_000);
    assert!(matches!(from_json(&text), Err(FileError::Json(_))));
}

#[test]
fn a_site_that_would_not_reopen_is_not_saved() {
    let mut s = site();
    s.breakpoints[0].min_width = f64::NAN;
    assert!(matches!(to_json(&s), Err(FileError::WouldNotReopen(_))));
}
