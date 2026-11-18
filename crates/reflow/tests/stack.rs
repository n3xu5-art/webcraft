//! The worked examples of `docs/reflow.md` §8 (rows and columns only; the others need grids or
//! cuts), plus three checks of the input rules. Expected values are worked out from the design by
//! hand, not copied from the code's output.

use webcraft_model::{Align, Direction, Layout, Length, Stack};
use webcraft_reflow::{CantTell, Item, Note, Proposal, Rect, propose};

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn example_01_menu() {
    // Three 80 px items, gaps of 20, 20 px of padding at each end; the 100 px after the last item
    // is free space, so it copies the padding on the other side.
    let children = [r(20.0, 20.0, 80.0, 24.0), r(120.0, 20.0, 80.0, 24.0), r(220.0, 20.0, 80.0, 24.0)];
    let got = propose((400.0, 64.0), &children);
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Row,
            gap: 20.0,
            wrap: false,
            padding: [20.0, 20.0, 20.0, 20.0],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![
            Item::Child { index: 0, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 1, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 2, width: Length::Auto, height: Length::Auto },
        ],
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn example_02_header() {
    // Logo at the left, menu at the right, both padded 24 px across. The gap (556) is far above
    // 3 × 24 and 48, so the row is space between with gap 0. Both centres are at y 32, so the
    // cross alignment is Center, so nothing gets Fill: the logo spans the height only because it's taller.
    let children = [r(24.0, 16.0, 120.0, 32.0), r(700.0, 22.0, 276.0, 20.0)];
    let got = propose((1000.0, 64.0), &children);
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Row,
            gap: 0.0,
            wrap: false,
            padding: [16.0, 24.0, 16.0, 24.0],
            main: Align::SpaceBetween,
            cross: Align::Center,
        }),
        items: vec![
            Item::Child { index: 0, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 1, width: Length::Auto, height: Length::Auto },
        ],
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn example_03_card() {
    // Title and text span the card's content width (16 to 284), so they get Fill across; the
    // button ends at 116 and stays Auto. Gaps are 16 and 16; padding 16 on every side.
    let children = [r(16.0, 16.0, 268.0, 32.0), r(16.0, 64.0, 268.0, 80.0), r(16.0, 160.0, 100.0, 40.0)];
    let got = propose((300.0, 216.0), &children);
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 16.0,
            wrap: false,
            padding: [16.0, 16.0, 16.0, 16.0],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![
            Item::Child { index: 0, width: Length::Fill, height: Length::Auto },
            Item::Child { index: 1, width: Length::Fill, height: Length::Auto },
            Item::Child { index: 2, width: Length::Auto, height: Length::Auto },
        ],
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn example_07_menu_moved_a_few_pixels() {
    // Example 1 with each value moved by up to 3 px. Only the kind, the order and the gap and
    // padding (within 3 px of example 1's 20) are asserted, as the brief says.
    let children = [r(23.0, 18.0, 80.0, 24.0), r(120.0, 22.0, 80.0, 25.0), r(217.0, 20.0, 80.0, 23.0)];
    let p = propose((400.0, 64.0), &children).expect("a row");
    let Layout::Stack(s) = &p.layout else {
        panic!("expected a stack, got {:?}", p.layout);
    };
    assert_eq!(s.direction, Direction::Row);
    let order: Vec<usize> = p
        .items
        .iter()
        .map(|item| match item {
            Item::Child { index, .. } => *index,
            Item::Group { .. } => usize::MAX,
        })
        .collect();
    assert_eq!(order, vec![0, 1, 2]);
    assert!((s.gap - 20.0).abs() <= 3.0, "gap {}", s.gap);
    for side in s.padding {
        assert!((side - 20.0).abs() <= 3.0, "padding {:?}", s.padding);
    }
}

#[test]
fn example_08_overlap() {
    // The second rectangle starts inside the first: they overlap on both axes by 50 px.
    let children = [r(0.0, 0.0, 100.0, 100.0), r(50.0, 50.0, 100.0, 100.0)];
    assert_eq!(propose((300.0, 300.0), &children), Err(CantTell::Overlap(0, 1)));
}

#[test]
fn example_10_card_listed_out_of_order() {
    // Example 3 with the children listed button, text, title: the same layout, with reading order
    // title (2), text (1), button (0), so the note is Reordered.
    let children = [r(16.0, 160.0, 100.0, 40.0), r(16.0, 64.0, 268.0, 80.0), r(16.0, 16.0, 268.0, 32.0)];
    let got = propose((300.0, 216.0), &children);
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 16.0,
            wrap: false,
            padding: [16.0, 16.0, 16.0, 16.0],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![
            Item::Child { index: 2, width: Length::Fill, height: Length::Auto },
            Item::Child { index: 1, width: Length::Fill, height: Length::Auto },
            Item::Child { index: 0, width: Length::Auto, height: Length::Auto },
        ],
        notes: vec![Note::Reordered],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn example_11_too_many_children() {
    // 501 children in a row: refused as too many, before any pair is compared.
    let children: Vec<Rect> = (0..501).map(|i| r(i as f64 * 100.0, 20.0, 80.0, 24.0)).collect();
    assert_eq!(propose((100_000.0, 64.0), &children), Err(CantTell::TooMany));
}

#[test]
fn example_12_uneven_gaps() {
    // Example 1's items with gaps 20, 20 and 36. The median, 20, is the gap. The last gap is 16
    // off it, so the measured gaps are noted. The 84 px after the last item is free space.
    let children = [r(20.0, 20.0, 80.0, 24.0), r(120.0, 20.0, 80.0, 24.0), r(220.0, 20.0, 80.0, 24.0), r(336.0, 20.0, 80.0, 24.0)];
    let got = propose((500.0, 64.0), &children);
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Row,
            gap: 20.0,
            wrap: false,
            padding: [20.0, 20.0, 20.0, 20.0],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![
            Item::Child { index: 0, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 1, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 2, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 3, width: Length::Auto, height: Length::Auto },
        ],
        notes: vec![Note::UnevenGaps(vec![20.0, 20.0, 36.0])],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn example_13_centred_buttons() {
    // Three buttons in a column, centred. Their centres are all at x 500, so Center. The 400 px
    // either side is free space, so the side padding is 0. Centred, so nothing gets Fill: the
    // first button spans the content width only because it is the widest.
    let children = [r(400.0, 20.0, 200.0, 40.0), r(425.0, 80.0, 150.0, 40.0), r(410.0, 140.0, 180.0, 40.0)];
    let got = propose((1000.0, 200.0), &children);
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 20.0,
            wrap: false,
            padding: [20.0, 0.0, 20.0, 0.0],
            main: Align::Start,
            cross: Align::Center,
        }),
        items: vec![
            Item::Child { index: 0, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 1, width: Length::Auto, height: Length::Auto },
            Item::Child { index: 2, width: Length::Auto, height: Length::Auto },
        ],
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn no_children_is_flow_with_no_items() {
    assert_eq!(propose((100.0, 100.0), &[]), Ok(Proposal { layout: Layout::Flow, items: vec![], notes: vec![] }));
}

#[test]
fn nan_width_is_a_bad_rectangle() {
    // The second child has a NaN width: BadRect names that child.
    let children = [r(0.0, 0.0, 100.0, 100.0), r(0.0, 0.0, f64::NAN, 10.0)];
    assert_eq!(propose((300.0, 300.0), &children), Err(CantTell::BadRect(1)));
}

#[test]
fn one_child_is_a_column() {
    // One 100 × 40 child at (50, 30) in 300 × 200. Top padding 30 (the 130 px below is free),
    // side padding 50 each (the 150 px to the right is free and copies the left side).
    let children = [r(50.0, 30.0, 100.0, 40.0)];
    let got = propose((300.0, 200.0), &children);
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 0.0,
            wrap: false,
            padding: [30.0, 50.0, 30.0, 50.0],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![Item::Child { index: 0, width: Length::Auto, height: Length::Auto }],
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn a_touching_pair_counts_as_a_zero_gap() {
    // The first two items overlap by 3 px (less than TOL, so not an overlap), then a 20 px gap.
    // Gaps are [0, 20], not [-3, 20]: the median is 10, not 8.5 (which would round to 9).
    let children = [r(20.0, 20.0, 80.0, 24.0), r(97.0, 20.0, 80.0, 24.0), r(197.0, 20.0, 80.0, 24.0)];
    let got = propose((400.0, 64.0), &children).expect("a row");
    match got.layout {
        Layout::Stack(s) => assert_eq!(s.gap, 10.0),
        other => panic!("expected a stack, got {other:?}"),
    }
    assert_eq!(got.notes, vec![Note::UnevenGaps(vec![0.0, 20.0])]);
}

#[test]
fn two_flush_cards_keep_a_fixed_gap() {
    // Two 320 px cards flush with the container's edges, 64 px apart. The gap is over 48 and over
    // 3 × 0, but not wider than a card, so this is a fixed gap, not space between (which would
    // push the cards apart on a wider page).
    let children = [r(0.0, 0.0, 320.0, 200.0), r(384.0, 0.0, 320.0, 200.0)];
    let got = propose((704.0, 200.0), &children).expect("a row");
    match got.layout {
        Layout::Stack(s) => {
            assert_eq!(s.main, Align::Start);
            assert_eq!(s.gap, 64.0);
        }
        other => panic!("expected a stack, got {other:?}"),
    }
}
