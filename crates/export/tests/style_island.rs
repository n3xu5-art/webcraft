//! Kept stylesheet code is written at the end of `style.css` for every target, and at the end of
//! Tailwind's input. The class map is of the rules written before it, so its lines do not move.

use webcraft_export::targets::{Target, export_report};
use webcraft_export::{Problem, Styles, check, export, export_with_map};
use webcraft_model::{Colour, Element, Page, Paint, Site, Tag};

const ISLAND: &str = "a:hover { color: red; }\n";

fn site() -> Site {
    let main = Element::new(Tag::Main, "Main")
        .with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Notes"), Element::new(Tag::P, "Card").with_text("Hello")]);
    Site {
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirror: None,
        mirrors: Vec::new(),
        style_island: Some(ISLAND.into()),
        name: "Notes".into(),
        lang: "en".into(),
        pages: vec![Page {
            inputs: Vec::new(),
            item: None,
            feed: None,
            slug: "index".into(),
            title: "Notes".into(),
            body: vec![main],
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

fn css_file(files: &[webcraft_export::OutFile]) -> &str {
    files.iter().find(|f| f.path.ends_with("style.css") || f.path == "tailwind.css").map(|f| f.contents.as_str()).unwrap_or("")
}

#[test]
fn every_target_writes_the_kept_text_at_the_end_of_the_stylesheet() {
    let site = site();
    for target in Target::ALL {
        let (files, report) = export_report(&site, target, Styles::Plain).unwrap_or_else(|e| panic!("{}: {e}", target.id()));
        let css = css_file(&files);
        let at = css.rfind(ISLAND).unwrap_or_else(|| panic!("{} does not write the kept text:\n{css}", target.id()));
        assert!(css[at + ISLAND.len()..].trim().is_empty(), "{} writes something after the kept text", target.id());
        assert!(!report.tailwind_style, "{}", target.id());
    }
}

#[test]
fn the_class_map_does_not_move_when_stylesheet_code_is_added() {
    let mut plain = site();
    plain.style_island = None;
    let (without, map_without) = export_with_map(&plain).expect("exports");
    let (with, map_with) = export_with_map(&site()).expect("exports");
    assert_eq!(map_with.css, map_without.css, "no line of a class rule moves");
    let css = css_file(&with);
    let before = css_file(&without);
    assert!(css.starts_with(before.trim_end()), "the sheet up to the kept text is unchanged");
    assert!(css.trim_end().ends_with(ISLAND.trim_end()));
}

#[test]
fn tailwind_appends_the_kept_text_and_says_the_class_names_will_not_match() {
    let (files, report) = export_report(&site(), Target::Html, Styles::Tailwind).expect("exports");
    let css = files.iter().find(|f| f.path == "tailwind.css").map(|f| f.contents.as_str()).unwrap_or("");
    assert!(css.trim_end().ends_with(ISLAND.trim_end()), "{css}");
    assert!(report.tailwind_style);
    let (plain, plain_report) = export_report(&site(), Target::React, Styles::Plain).expect("exports");
    assert!(css_file(&plain).contains(ISLAND));
    assert!(!plain_report.tailwind_style);
}

#[test]
fn stylesheet_code_is_reported_once_and_names_a_class_no_element_has() {
    let mut card = Element::new(Tag::P, "Card").with_text("Hello");
    card.style.color = Some(Paint::Colour(Colour::rgb(0x11, 0x11, 0x11)));
    let mut site = site();
    site.pages[0].body = vec![Element::new(Tag::Main, "Main").with_children(vec![card])];
    site.style_island = Some(".card:hover { color: red; }\n.missing:focus { outline: none; }\n".into());
    let problems = check(&site);
    assert_eq!(problems.iter().filter(|p| matches!(p, Problem::StyleIsland)).count(), 1);
    let classes: Vec<_> = problems
        .iter()
        .filter_map(|p| match p {
            Problem::StyleIslandClass { class } => Some(class.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(classes, vec!["missing"], "{problems:?}");
    assert!(!problems.iter().any(|p| matches!(p, Problem::CodeRuns { .. })), "stylesheet code runs nothing");
}

#[test]
fn stylesheet_code_that_would_fetch_is_not_exported() {
    let mut site = site();
    site.style_island = Some("@import \"https://example.com/a.css\";\n".into());
    let err = export(&site).expect_err("refuses");
    assert!(err.to_string().contains("@import"), "{err}");
}
