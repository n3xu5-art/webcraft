//! `unresolve` is the inverse of `resolve`: every layout and length, in every parent, reads back.

use webcraft_model::{Align, Direction, Grid, Layout, Length, Stack, Track};
use webcraft_style::{Display, Resolved, Size, resolve, unresolve};

fn layouts() -> Vec<Layout> {
    let mut out = vec![Layout::Flow, Layout::Free];
    for direction in [Direction::Row, Direction::Column] {
        for wrap in [false, true] {
            // `main: Stretch` and `cross: SpaceBetween` write what `Start` and `Stretch` write, so they
            // can't be read back as themselves; see `unresolve`'s docs.
            for main in [Align::Start, Align::Center, Align::End, Align::SpaceBetween] {
                for cross in [Align::Start, Align::Center, Align::End, Align::Stretch] {
                    for padding in [[0.0; 4], [4.0; 4], [1.0, 2.0, 3.0, 4.0]] {
                        out.push(Layout::Stack(Stack { direction, gap: 8.5, wrap, padding, main, cross }));
                    }
                }
            }
        }
    }
    out.push(Layout::Stack(Stack::default()));
    out.push(Layout::Grid(Grid { columns: vec![], gap: 0.0, padding: [0.0; 4] }));
    out.push(Layout::Grid(Grid { columns: vec![Track::Fr(1.5), Track::Px(120.0), Track::Auto], gap: 16.0, padding: [8.0, 0.0, 8.0, 0.0] }));
    out
}

fn lengths() -> Vec<Length> {
    vec![Length::Auto, Length::Fill, Length::Px(120.0), Length::Max(640.0), Length::Px(0.0)]
}

fn parents() -> Vec<Option<Layout>> {
    vec![
        None,
        Some(Layout::Flow),
        Some(Layout::Stack(Stack { direction: Direction::Row, ..Stack::default() })),
        Some(Layout::Stack(Stack { direction: Direction::Column, ..Stack::default() })),
        Some(Layout::Stack(Stack { direction: Direction::Column, cross: Align::Center, ..Stack::default() })),
        Some(Layout::Grid(Grid { columns: vec![Track::Fr(1.0)], gap: 0.0, padding: [0.0; 4] })),
    ]
}

#[test]
fn unresolve_of_resolve_is_the_original_in_every_parent() {
    for parent in parents() {
        for replaced in [false, true] {
            for layout in layouts() {
                for width in lengths() {
                    for height in lengths() {
                        let r = resolve(&layout, width, height, parent.as_ref(), replaced).unwrap();
                        let back = unresolve(&r, parent.as_ref()).unwrap();
                        assert_eq!(back, (layout.clone(), width, height), "parent {parent:?}, replaced {replaced}");
                    }
                }
            }
        }
    }
}

fn block(width: Size, height: Size) -> Resolved {
    Resolved { display: Display::Block, padding: [0.0; 4], width, height }
}

#[test]
fn sizes_resolve_never_makes_in_a_place_are_refused_by_name() {
    let row = Layout::Stack(Stack { direction: Direction::Row, ..Stack::default() });
    let column = Layout::Stack(Stack { direction: Direction::Column, ..Stack::default() });
    // `flex: 1 1 0` outside the axis it grows along.
    let e = unresolve(&block(Size::Grow, Size::Auto), Some(&column)).unwrap_err();
    assert!(e.starts_with("width"), "{e}");
    let e = unresolve(&block(Size::Auto, Size::Grow), Some(&row)).unwrap_err();
    assert!(e.starts_with("height"), "{e}");
    assert!(unresolve(&block(Size::Grow, Size::Auto), None).is_err());
    // 100% where a row's item would grow.
    assert!(unresolve(&block(Size::Full, Size::Auto), Some(&row)).is_err());
    // A row-only maximum elsewhere, and neither on a height.
    assert!(unresolve(&block(Size::RowMax(5.0), Size::Auto), Some(&column)).is_err());
    assert!(unresolve(&block(Size::Auto, Size::RowMax(5.0)), Some(&row)).is_err());
    assert!(unresolve(&block(Size::Auto, Size::FullMax(5.0)), Some(&column)).is_err());
    assert!(unresolve(&block(Size::Max(5.0), Size::Auto), Some(&row)).is_err());
}

#[test]
fn padding_on_normal_flow_is_refused() {
    let r = Resolved { display: Display::Block, padding: [1.0; 4], width: Size::Auto, height: Size::Auto };
    assert!(unresolve(&r, None).unwrap_err().contains("padding"));
}

#[test]
fn the_browsers_defaults_read_back_as_start_and_stretch() {
    let l = Layout::Stack(Stack { main: Align::Stretch, cross: Align::SpaceBetween, ..Stack::default() });
    let r = resolve(&l, Length::Auto, Length::Auto, None, false).unwrap();
    let (back, _, _) = unresolve(&r, None).unwrap();
    assert_eq!(back, Layout::Stack(Stack { main: Align::Start, cross: Align::Stretch, ..Stack::default() }));
}
