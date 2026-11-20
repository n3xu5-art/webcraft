//! `read_decls` is the inverse of what `css()` writes: every form export writes, the values that mean
//! "not set", and a refusal naming each declaration it can't read.

use webcraft_export::{base_rules, read_decls, read_font_size};
use webcraft_model::{Align, Direction, Layout, Stack, Track};
use webcraft_style::{Display, Size};

fn row() -> Layout {
    Layout::Stack(Stack { direction: Direction::Row, ..Stack::default() })
}

fn column() -> Layout {
    Layout::Stack(Stack { direction: Direction::Column, ..Stack::default() })
}

#[test]
fn a_flex_container_with_everything_export_writes() {
    let r = read_decls(
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("flex-wrap", "wrap"),
            ("justify-content", "space-between"),
            ("align-items", "flex-end"),
            ("gap", "8.5px"),
            ("padding", "1px 2px 3px 4px"),
        ],
        None,
    )
    .expect("reads");
    assert_eq!(
        r.display,
        Display::Flex { direction: Direction::Column, wrap: true, justify: Some(Align::SpaceBetween), align: Some(Align::End), gap: 8.5 }
    );
    assert_eq!(r.padding, [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn one_two_and_four_value_padding() {
    let p = |v: &str| read_decls(&[("padding", v)], None).expect("reads").padding;
    assert_eq!(p("16px"), [16.0; 4]);
    assert_eq!(p("0"), [0.0; 4]);
    assert_eq!(p("16px 32px"), [16.0, 32.0, 16.0, 32.0]);
    assert_eq!(p("0 8px 0 4px"), [0.0, 8.0, 0.0, 4.0]);
}

#[test]
fn grid_tracks_in_minmax_fr_and_px_forms() {
    let r = read_decls(&[("display", "grid"), ("grid-template-columns", "minmax(0, 1.5fr) 2fr 240px auto"), ("gap", "16px")], None).expect("reads");
    assert_eq!(r.display, Display::Grid { columns: vec![Track::Fr(1.5), Track::Fr(2.0), Track::Px(240.0), Track::Auto], gap: 16.0 });
}

#[test]
fn every_size_form_in_its_parent() {
    let w = |d: &[(&str, &str)], p: Option<&Layout>| read_decls(d, p).expect("reads").width;
    assert_eq!(w(&[("width", "120px")], None), Size::Px(120.0));
    assert_eq!(w(&[("width", "100%")], Some(&column())), Size::Full);
    assert_eq!(w(&[("max-width", "640px")], None), Size::Max(640.0));
    assert_eq!(w(&[("width", "100%"), ("max-width", "640px")], None), Size::FullMax(640.0));
    assert_eq!(w(&[("flex", "1 1 0")], Some(&row())), Size::Grow);
    assert_eq!(w(&[("flex", "0 1 300px")], Some(&row())), Size::RowMax(300.0));
    let h = |d: &[(&str, &str)], p: Option<&Layout>| read_decls(d, p).expect("reads").height;
    assert_eq!(h(&[("flex", "1 1 0")], Some(&column())), Size::Grow);
    assert_eq!(h(&[("height", "100%")], Some(&row())), Size::Full);
    assert_eq!(h(&[("max-height", "9px"), ("height", "auto")], None), Size::Max(9.0));
}

#[test]
fn what_initial_writes_and_css_defaults_are_not_set() {
    let r = read_decls(
        &[
            ("display", "revert"),
            ("flex-direction", "row"),
            ("flex-wrap", "nowrap"),
            ("justify-content", "normal"),
            ("align-items", "normal"),
            ("gap", "normal"),
            ("padding", "0"),
            ("grid-template-columns", "none"),
            ("max-width", "none"),
            ("max-height", "none"),
            ("width", "auto"),
            ("height", "auto"),
            ("flex", "0 1 auto"),
        ],
        Some(&row()),
    )
    .expect("reads");
    assert_eq!((r.display, r.padding, r.width, r.height), (Display::Block, [0.0; 4], Size::Auto, Size::Auto));
    assert!(read_decls(&[("display", "initial"), ("width", "revert")], None).is_ok());
}

#[test]
fn the_browsers_defaults_for_alignment_read_as_unset() {
    let r = read_decls(&[("display", "flex"), ("justify-content", "flex-start"), ("align-items", "stretch")], None).expect("reads");
    assert_eq!(r.display, Display::Flex { direction: Direction::Row, wrap: false, justify: None, align: None, gap: 0.0 });
}

#[test]
fn what_it_cannot_read_is_listed_by_declaration_with_the_value_named() {
    let errs = read_decls(&[("padding", "1em"), ("width", "50%"), ("gap", "-3px"), ("flex", "1 1 0"), ("margin", "0"), ("display", "inline")], None)
        .expect_err("refused");
    let names: Vec<&str> = errs.iter().filter_map(|e| e.split_once(": ").map(|(p, _)| p)).collect();
    for p in ["padding", "width", "gap", "flex", "margin", "display"] {
        assert!(names.contains(&p), "{p} in {errs:?}");
    }
    assert!(errs.iter().any(|e| e.starts_with("padding: ") && e.contains("`1em`")), "{errs:?}");
}

#[test]
fn flex_container_properties_on_something_that_is_not_one_are_refused() {
    assert!(read_decls(&[("flex-direction", "column")], None).is_err());
    assert!(read_decls(&[("grid-template-columns", "1fr")], None).is_err());
    assert!(read_decls(&[("gap", "4px")], None).is_err());
    assert!(read_decls(&[("width", "10px"), ("max-width", "20px")], None).is_err());
}

#[test]
fn font_sizes_are_rem_times_sixteen() {
    assert_eq!(read_font_size("2.5rem"), Ok(40.0));
    assert_eq!(read_font_size("0"), Ok(0.0));
    assert!(read_font_size("12px").is_err());
}

#[test]
fn the_base_rules_are_the_start_of_the_golden_stylesheet() {
    let golden = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/style.css")).expect("golden");
    assert!(golden.starts_with(&base_rules()));
}
