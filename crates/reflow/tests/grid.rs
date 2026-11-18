//! Grids, `docs/reflow.md` §5: worked examples 4, 5 and 14 of §8, plus three checks of the grid
//! rules. Expected values are worked out from the design by hand, not copied from the code's
//! output. Rectangles are built here, in each test.

use webcraft_model::{Grid, Layout, Length, Track};
use webcraft_reflow::{CantTell, Item, Note, Proposal, Rect, propose};

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

fn child(index: usize) -> Item {
    Item::Child { index, width: Length::Auto, height: Length::Auto }
}

#[test]
fn example_04_six_cards() {
    // Three columns of 320 px at x 0, 340, 680 (gaps of 20); two rows of 240 px at y 0, 260
    // (a gap of 20). Every column is 320 wide, so all three are Fr(1). The cards reach the edges
    // of the 1000 × 500 container, so padding is 0.
    let children = [
        r(0.0, 0.0, 320.0, 240.0),
        r(340.0, 0.0, 320.0, 240.0),
        r(680.0, 0.0, 320.0, 240.0),
        r(0.0, 260.0, 320.0, 240.0),
        r(340.0, 260.0, 320.0, 240.0),
        r(680.0, 260.0, 320.0, 240.0),
    ];
    let got = propose((1000.0, 500.0), &children);
    let want = Proposal {
        layout: Layout::Grid(Grid { columns: vec![Track::Fr(1.0), Track::Fr(1.0), Track::Fr(1.0)], gap: 20.0, padding: [0.0; 4] }),
        items: (0..6).map(child).collect(),
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn example_05_five_cards() {
    // Example 4 without the last card. The second row is part-filled from the left, which is
    // allowed for the last row. Columns, gaps and padding are as in example 4.
    let children = [
        r(0.0, 0.0, 320.0, 240.0),
        r(340.0, 0.0, 320.0, 240.0),
        r(680.0, 0.0, 320.0, 240.0),
        r(0.0, 260.0, 320.0, 240.0),
        r(340.0, 260.0, 320.0, 240.0),
    ];
    let got = propose((1000.0, 500.0), &children);
    let want = Proposal {
        layout: Layout::Grid(Grid { columns: vec![Track::Fr(1.0), Track::Fr(1.0), Track::Fr(1.0)], gap: 20.0, padding: [0.0; 4] }),
        items: (0..5).map(child).collect(),
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn example_14_pinwheel_is_tangled() {
    // No overlap, no row or column, and not a grid: the start of child 3 is a column and row
    // start, but its right edge (100) is 100 px short of its column's widest child (child 0, 200).
    // No cut either way either (tests/cut.rs), so the answer is Tangled.
    let children = [r(0.0, 0.0, 200.0, 100.0), r(200.0, 0.0, 100.0, 200.0), r(100.0, 200.0, 200.0, 100.0), r(0.0, 100.0, 100.0, 200.0)];
    assert_eq!(propose((300.0, 300.0), &children), Err(CantTell::Tangled));
}

#[test]
fn two_by_two_columns_200_and_400_are_fr_1_and_fr_2() {
    // Column widths 200 and 400: the ratio 400 / 200 is exactly 2, and 200 and 400 are within
    // TOL × 2 of 1 × 200 and 2 × 200. Gaps are 20 both ways, so the grid has a gap of 20.
    let children = [r(0.0, 0.0, 200.0, 100.0), r(220.0, 0.0, 400.0, 100.0), r(0.0, 120.0, 200.0, 100.0), r(220.0, 120.0, 400.0, 100.0)];
    let got = propose((620.0, 220.0), &children);
    let want = Proposal {
        layout: Layout::Grid(Grid { columns: vec![Track::Fr(1.0), Track::Fr(2.0)], gap: 20.0, padding: [0.0; 4] }),
        items: (0..4).map(child).collect(),
        notes: vec![],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn two_by_two_columns_200_and_333_are_fixed() {
    // 333 / 200 rounds to 2, but 333 is 67 px from 2 × 200, more than TOL × 2 = 8. So the columns
    // are fixed at 200 and 333 pixels, with the note that they will not reflow.
    let children = [r(0.0, 0.0, 200.0, 100.0), r(220.0, 0.0, 333.0, 100.0), r(0.0, 120.0, 200.0, 100.0), r(220.0, 120.0, 333.0, 100.0)];
    let got = propose((553.0, 220.0), &children);
    let want = Proposal {
        layout: Layout::Grid(Grid { columns: vec![Track::Px(200.0), Track::Px(333.0)], gap: 20.0, padding: [0.0; 4] }),
        items: (0..4).map(child).collect(),
        notes: vec![Note::FixedColumns],
    };
    assert_eq!(got, Ok(want));
}

#[test]
fn three_by_three_missing_middle_is_not_a_grid() {
    // Nine 100 px cells at 0, 120, 240 on each axis, with the middle cell left out. Row 1 has two
    // children, so it is not full and the grid is refused. Cuts are not built yet, so this may be
    // Tangled, or later a cut; either way it is not a grid.
    let mut children = Vec::new();
    for row in 0..3 {
        for col in 0..3 {
            if row == 1 && col == 1 {
                continue;
            }
            children.push(r(f64::from(col) * 120.0, f64::from(row) * 120.0, 100.0, 100.0));
        }
    }
    let got = propose((340.0, 340.0), &children);
    assert!(!matches!(got, Ok(Proposal { layout: Layout::Grid(_), .. })));
}
