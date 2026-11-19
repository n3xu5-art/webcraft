//! `resolve` gives the typed meaning of each layout and size, and refuses a bad number by name;
//! `effective_layout` picks the override that applies at a width.

use webcraft_model::{Align, Breakpoint, Direction, Element, Grid, Layout, Length, Overrides, Stack, Tag, Track};
use webcraft_style::{Display, Size, StyleError, effective_layout, effective_width, resolve};

fn stack(direction: Direction) -> Stack {
    Stack { direction, ..Stack::default() }
}

fn row_parent() -> Layout {
    Layout::Stack(stack(Direction::Row))
}

#[test]
fn flow_is_block_with_nothing_set() {
    let r = resolve(&Layout::Flow, Length::Auto, Length::Auto, None, false).unwrap();
    assert_eq!(r.display, Display::Block);
    assert_eq!(r.padding, [0.0; 4]);
    assert_eq!(r.width, Size::Auto);
    assert_eq!(r.height, Size::Auto);
}

#[test]
fn stack_is_flex_with_its_alignment_and_padding() {
    let s = Stack { direction: Direction::Row, gap: 8.0, wrap: true, padding: [1.0, 2.0, 3.0, 4.0], main: Align::Center, cross: Align::Start };
    let r = resolve(&Layout::Stack(s), Length::Auto, Length::Auto, None, false).unwrap();
    assert_eq!(r.display, Display::Flex { direction: Direction::Row, wrap: true, justify: Some(Align::Center), align: Some(Align::Start), gap: 8.0 });
    assert_eq!(r.padding, [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn start_and_stretch_along_the_main_axis_are_no_alignment() {
    for main in [Align::Start, Align::Stretch] {
        let s = Stack { main, ..Stack::default() };
        let r = resolve(&Layout::Stack(s), Length::Auto, Length::Auto, None, false).unwrap();
        assert!(matches!(r.display, Display::Flex { justify: None, .. }), "main {main:?}");
    }
    for cross in [Align::Stretch, Align::SpaceBetween] {
        let s = Stack { cross, ..Stack::default() };
        let r = resolve(&Layout::Stack(s), Length::Auto, Length::Auto, None, false).unwrap();
        assert!(matches!(r.display, Display::Flex { align: None, .. }), "cross {cross:?}");
    }
}

#[test]
fn grid_is_grid_with_its_tracks_gap_and_padding() {
    let g = Grid { columns: vec![Track::Fr(1.0), Track::Px(200.0), Track::Auto], gap: 16.0, padding: [4.0; 4] };
    let r = resolve(&Layout::Grid(g), Length::Auto, Length::Auto, None, false).unwrap();
    assert_eq!(r.display, Display::Grid { columns: vec![Track::Fr(1.0), Track::Px(200.0), Track::Auto], gap: 16.0 });
    assert_eq!(r.padding, [4.0; 4]);
}

#[test]
fn auto_size_is_auto() {
    let r = resolve(&Layout::Flow, Length::Auto, Length::Auto, Some(&row_parent()), false).unwrap();
    assert_eq!((r.width, r.height), (Size::Auto, Size::Auto));
}

#[test]
fn fill_grows_along_the_parents_main_axis_only() {
    // In a row, width is the main axis: Fill grows. Height is across it: Fill is the full height.
    let r = resolve(&Layout::Flow, Length::Fill, Length::Fill, Some(&row_parent()), false).unwrap();
    assert_eq!((r.width, r.height), (Size::Grow, Size::Full));
}

#[test]
fn fill_without_a_stack_parent_is_full() {
    let r = resolve(&Layout::Flow, Length::Fill, Length::Fill, None, false).unwrap();
    assert_eq!((r.width, r.height), (Size::Full, Size::Full));
}

#[test]
fn px_keeps_its_number() {
    let r = resolve(&Layout::Flow, Length::Px(320.0), Length::Px(0.0), None, false).unwrap();
    assert_eq!((r.width, r.height), (Size::Px(320.0), Size::Px(0.0)));
}

#[test]
fn max_keeps_its_number() {
    let r = resolve(&Layout::Flow, Length::Max(640.0), Length::Auto, None, false).unwrap();
    assert_eq!(r.width, Size::Max(640.0));
}

#[test]
fn a_negative_or_non_number_is_refused_by_name() {
    let bad = |len: Length| resolve(&Layout::Flow, len, Length::Auto, None, false);
    assert_eq!(bad(Length::Px(-1.0)), Err(StyleError::BadNumber("width".into())));
    assert_eq!(bad(Length::Max(f64::NAN)), Err(StyleError::BadNumber("max-width".into())));
    let gap = Stack { gap: f64::INFINITY, ..Stack::default() };
    assert_eq!(resolve(&Layout::Stack(gap), Length::Auto, Length::Auto, None, false), Err(StyleError::BadNumber("a gap".into())));
    let track = Grid { columns: vec![Track::Fr(-2.0)], gap: 0.0, padding: [0.0; 4] };
    assert_eq!(resolve(&Layout::Grid(track), Length::Auto, Length::Auto, None, false), Err(StyleError::BadNumber("a grid column".into())));
    let pad = Stack { padding: [0.0, 0.0, -1.0, 0.0], ..Stack::default() };
    assert_eq!(resolve(&Layout::Stack(pad), Length::Auto, Length::Auto, None, false), Err(StyleError::BadNumber("padding".into())));
}

#[test]
fn effective_layout_takes_the_last_override_at_or_below_the_width() {
    let flex = Layout::Stack(stack(Direction::Row));
    let grid = Layout::Grid(Grid { columns: vec![Track::Fr(1.0)], gap: 0.0, padding: [0.0; 4] });
    let mut el = Element::new(Tag::Div, "box");
    el.at.insert("sm".into(), Overrides { layout: Some(flex.clone()), width: None });
    el.at.insert("lg".into(), Overrides { layout: Some(grid.clone()), width: Some(Length::Fill) });
    let bps = [
        Breakpoint { id: "sm".into(), min_width: 480.0 },
        Breakpoint { id: "md".into(), min_width: 768.0 },
        Breakpoint { id: "lg".into(), min_width: 1024.0 },
    ];
    assert_eq!(effective_layout(&el, &[]), &Layout::Flow);
    assert_eq!(effective_layout(&el, &bps[..1]), &flex);
    assert_eq!(effective_layout(&el, &bps[..2]), &flex, "md has no override, so sm's applies");
    assert_eq!(effective_layout(&el, &bps), &grid);
    assert_eq!(effective_width(&el, &bps[..2]), Length::Auto);
    assert_eq!(effective_width(&el, &bps), Length::Fill);
}

#[test]
fn free_is_a_drawing_with_no_padding_and_sizes_as_for_flow() {
    let r = resolve(&Layout::Free, Length::Max(640.0), Length::Px(80.0), Some(&row_parent()), false).unwrap();
    assert_eq!(r.display, Display::Free);
    assert_eq!(r.padding, [0.0; 4]);
    assert_eq!(r.width, Size::RowMax(640.0));
    assert_eq!(r.height, Size::Px(80.0));
    let flow = resolve(&Layout::Flow, Length::Fill, Length::Fill, Some(&row_parent()), false).unwrap();
    let free = resolve(&Layout::Free, Length::Fill, Length::Fill, Some(&row_parent()), false).unwrap();
    assert_eq!((free.width, free.height), (flow.width, flow.height));
}

fn column_with(cross: Align) -> Layout {
    Layout::Stack(Stack { direction: Direction::Column, cross, ..Stack::default() })
}

#[test]
fn max_width_means_fill_up_to_by_where_the_element_sits() {
    let w =
        |layout: &Layout, parent: Option<&Layout>, replaced: bool| resolve(layout, Length::Max(200.0), Length::Auto, parent, replaced).unwrap().width;
    // Along a row's main axis nothing stretches it, so it grows to the cap.
    assert_eq!(w(&Layout::Flow, Some(&row_parent()), false), Size::RowMax(200.0));
    // Across a column whose items stretch, a block in flow, or a grid cell, the cap alone fills.
    assert_eq!(w(&Layout::Flow, Some(&column_with(Align::Stretch)), false), Size::Max(200.0));
    assert_eq!(w(&Layout::Flow, Some(&column_with(Align::SpaceBetween)), false), Size::Max(200.0));
    assert_eq!(w(&Layout::Flow, None, false), Size::Max(200.0));
    assert_eq!(w(&Layout::Flow, Some(&Layout::Grid(Grid { columns: vec![Track::Fr(1.0)], gap: 0.0, padding: [0.0; 4] })), false), Size::Max(200.0));
    // Across a column whose items are aligned otherwise, it is full width up to the cap.
    for a in [Align::Start, Align::Center, Align::End] {
        assert_eq!(w(&Layout::Flow, Some(&column_with(a)), false), Size::FullMax(200.0));
    }
    // A replaced element is never stretched, in flow or in a grid cell.
    assert_eq!(w(&Layout::Flow, None, true), Size::FullMax(200.0));
    assert_eq!(
        w(&Layout::Flow, Some(&Layout::Grid(Grid { columns: vec![Track::Fr(1.0)], gap: 0.0, padding: [0.0; 4] })), true),
        Size::FullMax(200.0)
    );
    assert_eq!(w(&Layout::Flow, Some(&column_with(Align::Stretch)), true), Size::FullMax(200.0));
    // Along a row it is still the row's rule.
    assert_eq!(w(&Layout::Flow, Some(&row_parent()), true), Size::RowMax(200.0));
}

#[test]
fn max_height_stays_max_height_alone() {
    for parent in [None, Some(row_parent()), Some(column_with(Align::Start))] {
        let r = resolve(&Layout::Flow, Length::Auto, Length::Max(90.0), parent.as_ref(), true).unwrap();
        assert_eq!(r.height, Size::Max(90.0));
    }
}

#[test]
fn only_an_image_is_replaced() {
    assert!(webcraft_style::is_replaced(&Tag::Img { src: String::new(), alt: webcraft_model::Alt::Decorative }));
    assert!(!webcraft_style::is_replaced(&Tag::P));
}
