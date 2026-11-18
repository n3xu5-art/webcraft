//! Cuts and new groups, `docs/reflow.md` §6: worked examples 6, 9 and 14 of §8, a page of 20
//! one-child bands, and the depth limit. Expected values are worked out from the design by hand
//! (the arithmetic is in the comments), not copied from the code's output.

use webcraft_model::{Align, Direction, Layout, Length, Stack};
use webcraft_reflow::{CantTell, Item, Note, Proposal, Rect, propose};

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

fn child(index: usize) -> Item {
    Item::Child { index, width: Length::Auto, height: Length::Auto }
}

/// The deepest group nesting in a proposal (0 for none).
fn group_depth(p: &Proposal) -> usize {
    p.items
        .iter()
        .filter_map(|item| match item {
            Item::Group { proposal, .. } => Some(1 + group_depth(proposal)),
            Item::Child { .. } => None,
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn example_06_hero_is_a_column_of_two_rows() {
    // Heading [40,40,440,60] (x 40..480, y 40..100), text [40,120,440,80] (y 120..200), picture
    // [520,40,440,300] (x 520..960, y 40..340), and three cards at y 400..560 (x 40..333,
    // 353..646, 667..960).
    //
    // Top level, 1000 × 600. No overlaps. Not a row or a column (the heading and the cards share
    // no band on either axis). Not a grid: the columns at x 40, 353, 520, 667 and the rows at
    // y 40, 120, 400 are all clustered, but card 3 (x 40, right edge 333) must reach the right
    // edge of column x 40's widest child, the heading (right edge 480): 333 vs 480 is 147 px
    // out, so no grid. Cuts, horizontal first: sorted by y, the furthest end is 340 (the picture)
    // and the next start is 400, a gap of 60 > 4: one cut. Bands: A = {0, 1, 2}, B = {3, 4, 5}.
    //
    // Bounding boxes (top level): A = (40, 40, 920, 300), since x runs 40..960 and y 40..340.
    // B = (40, 400, 920, 160), since x runs 40..960 and y 400..560.
    //
    // Outer stack, main Y, on A and B. One gap: 400 - 340 = 60, so gap 60. Measured space:
    // ms = 40 (top), me = 600 - 560 = 40, cs = 40 (left), ce = 1000 - 960 = 40. All padding
    // (below FREE = max(48, 300) = 300 on the main axis, and below max(48, 920) = 920 on the
    // cross). Space between needs median gap 60 > 3 × 40 = 120: no, so Start. Cross starts
    // both 40, so cross Start. Both share the cross band (ends both 960), so no Fill: Auto.
    // Padding [top, right, bottom, left] = [40, 40, 40, 40]. Reading order A, B: no Reordered.
    //
    // Band A, a group "Row 1" with rect (40, 40, 920, 300). Its children moved by (-40, -40):
    // heading (0, 0, 440, 60), text (0, 80, 440, 80), picture (480, 0, 440, 300). Container
    // 920 × 300. Not a row (heading and text share no y band), not a column (heading and picture
    // share no x band), n = 3 so no grid. Cuts, horizontal first: sorted by y the furthest end
    // reaches 300 (the picture) before the text starts at 80, so no cut. Vertical: sorted by x,
    // the furthest end is 440 and the picture starts at 480, a gap of 40 > 4: one cut. Bands:
    // {heading, text}, bounding box (0, 0, 440, 160), a group "Column 1"; {picture}.
    //   Outer row, main X, on (0, 0, 440, 160) and (480, 0, 440, 300). One gap: 480 - 440 = 40.
    //   Measured: ms = 0, me = 920 - 920 = 0, cs = 0, ce = 300 - 300 = 0 (the picture's bottom).
    //   Space between: median 40 > 3 × 0 but not > 48, so Start. Cross starts both 0: Start.
    //   Cross ends 160 and 300 differ, so the band is not shared: Fill may apply. The content's
    //   cross end is 300 - 0 = 300. The picture spans it (end 300, start 0): height Fill. The
    //   column group ends at 160: Auto. Padding all 0. Gap 40.
    //
    //   "Column 1", rect (0, 0, 440, 160), inside 440 × 160, children moved by (0, 0): heading
    //   (0, 0, 440, 60) and text (0, 80, 440, 80). Not a row (no y band shared), but a column:
    //   they share the x band 0..440 and their y bands do not overlap (60 < 80). Column stack,
    //   main Y, gap = 80 - 60 = 20. Measured: ms = 0, me = 160 - 160 = 0, cs = 0, ce = 0. Free
    //   threshold is 80 and 440, so padding 0 everywhere. Space between: median 20 is not > 48,
    //   so Start. Cross starts 0: Start. Both share the cross band (x 0..440), so Auto.
    //
    // Band B, a group "Row 2", rect (40, 400, 920, 160), inside 920 × 160, children moved by
    // (-40, -400): card 3 (0, 0, 293, 160), card 4 (313, 0, 293, 160), card 5 (627, 0, 293, 160).
    // A row: all share y 0..160, and no two neighbours overlap on x. Gaps: 313 - 293 = 20 and
    // 627 - 606 = 21. Median (20 + 21) / 2 = 20.5, rounded half away from zero to 21 (the gap).
    // Both gaps are within 4 of 20.5, so no note. Measured: ms = 0, me = 920 - 920 = 0, cs = 0,
    // ce = 0. Space between: median 20.5 is not > 48, so Start. Cross Start. They share the cross
    // band, so all Auto. Padding 0.
    let children = [
        r(40.0, 40.0, 440.0, 60.0),
        r(40.0, 120.0, 440.0, 80.0),
        r(520.0, 40.0, 440.0, 300.0),
        r(40.0, 400.0, 293.0, 160.0),
        r(353.0, 400.0, 293.0, 160.0),
        r(667.0, 400.0, 293.0, 160.0),
    ];

    let column_1 = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 20.0,
            wrap: false,
            padding: [0.0; 4],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![child(0), child(1)],
        notes: vec![],
    };
    let row_1 = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Row,
            gap: 40.0,
            wrap: false,
            padding: [0.0; 4],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![
            Item::Group { name: "Column 1".into(), rect: r(0.0, 0.0, 440.0, 160.0), width: Length::Auto, height: Length::Auto, proposal: column_1 },
            Item::Child { index: 2, width: Length::Auto, height: Length::Fill },
        ],
        notes: vec![],
    };
    let row_2 = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Row,
            gap: 21.0,
            wrap: false,
            padding: [0.0; 4],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![child(3), child(4), child(5)],
        notes: vec![],
    };
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 60.0,
            wrap: false,
            padding: [40.0, 40.0, 40.0, 40.0],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![
            Item::Group { name: "Row 1".into(), rect: r(40.0, 40.0, 920.0, 300.0), width: Length::Auto, height: Length::Auto, proposal: row_1 },
            Item::Group { name: "Row 2".into(), rect: r(40.0, 400.0, 920.0, 160.0), width: Length::Auto, height: Length::Auto, proposal: row_2 },
        ],
        notes: vec![],
    };
    assert_eq!(propose((1000.0, 600.0), &children), Ok(want));
}

#[test]
fn example_09_diagonal_is_a_column_with_mixed_alignment() {
    // [0,0,100,100] and [200,200,100,100] in 300 × 300. No overlap. Not a row or a column
    // (no shared band on either axis), and n = 2, so no grid. Cuts, horizontal first: sorted by
    // y, the furthest end is 100 and the next start is 200: a gap of 100 > 4, one cut. Two bands,
    // each one child, so the outer stack is over the children themselves.
    //
    // Outer stack, main Y. One gap: 200 - 100 = 100, so gap 100 before the space-between rule.
    // Measured: ms = 0 (top), me = 300 - 300 = 0 (bottom), cs = 0 (left), ce = min(300 - 100,
    // 300 - 300) = 0. Padding everywhere 0 (FREE is max(48, 100) = 100 and every value is 0).
    // Space between: both main sides are padding and equal (0 and 0), and the median gap 100 is
    // more than 3 × 0 and more than 48, but not more than the largest child (100), so no: a
    // fixed gap of 100, main Start.
    // Cross starts 0 and 200, centres 50 and 250, ends 100 and 300: none within 4 of each other,
    // so cross Start with the note MixedAlignment. Sizes: the bands share no cross band, so Fill
    // may apply. Child 0 starts at 0 but ends at 100, not at the content's cross end 300. Child 1
    // ends at 300 but starts at 200, not at 0. Neither spans, so both Auto.
    // Padding [top, right, bottom, left] = [0, 0, 0, 0]. Reading order 0, 1: no Reordered.
    let children = [r(0.0, 0.0, 100.0, 100.0), r(200.0, 200.0, 100.0, 100.0)];
    let want = Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 100.0,
            wrap: false,
            padding: [0.0; 4],
            main: Align::Start,
            cross: Align::Start,
        }),
        items: vec![child(0), child(1)],
        notes: vec![Note::MixedAlignment],
    };
    assert_eq!(propose((300.0, 300.0), &children), Ok(want));
}

#[test]
fn example_14_pinwheel_is_tangled() {
    // Four children in a pinwheel in 300 × 300. No overlap: child 0 (x 0..200, y 0..100) and
    // child 3 (x 0..100, y 100..300) touch along y = 100 but share no area. Not a row or column.
    // Not a grid: column x 0 holds child 0 (right edge 200) and child 3 (right edge 100), and
    // 100 is not within 4 of 200. Cuts, horizontal: sorted by y, the furthest end is 100 (child
    // 0), then 200 (child 1), and each next start (100, 200) is within 4 of it: no cut. Vertical:
    // sorted by x, the furthest end is 200 (child 0), then 300 (child 2), and each next start
    // (100, 200) is within 4 of it: no cut. No cut either way, so Tangled.
    let children = [r(0.0, 0.0, 200.0, 100.0), r(200.0, 0.0, 100.0, 200.0), r(100.0, 200.0, 200.0, 100.0), r(0.0, 100.0, 100.0, 200.0)];
    assert_eq!(propose((300.0, 300.0), &children), Err(CantTell::Tangled));
}

#[test]
fn twenty_child_bands_make_a_column_with_no_groups() {
    // Child i is at x 0 (even i) or 500 (odd i), width 100, height 40, y = 60 i, in 600 × 1200.
    // No overlap: consecutive y bands are 20 px apart. Not a column: child 0 (x 0..100) and
    // child 1 (x 500..600) share no x band. Not a row: no two children share a y band. Not a
    // grid: the x starts make 2 columns and the y starts 20 rows, and every row holds one child,
    // so row 0 (one child, not two) is not full. Cuts, horizontal: each child's y band ends 20 px
    // before the next starts, so there are 20 one-child bands.
    // Outer column, gap 20. Measured: ms = 0, me = 1200 - 1180 = 20 (padding, below FREE = 48),
    // cs = 0, ce = min(600 - 100, 600 - 600) = 0. Space between: ms and me differ by 20 > 4, so
    // no. Start. Cross starts 0 and 500, so MixedAlignment and Start. Sizes: no child spans the
    // content (cross end 600), so Auto. Padding [top, right, bottom, left] = [0, 0, 20, 0].
    let children: Vec<Rect> = (0..20usize).map(|i| r(if i % 2 == 0 { 0.0 } else { 500.0 }, 60.0 * i as f64, 100.0, 40.0)).collect();
    let p = propose((600.0, 1200.0), &children).expect("a column of bands");
    let Layout::Stack(s) = &p.layout else {
        panic!("expected a column stack, got {:?}", p.layout);
    };
    assert_eq!(s.direction, Direction::Column);
    assert_eq!(s.gap, 20.0);
    assert_eq!(s.padding, [0.0, 0.0, 20.0, 0.0]);
    assert_eq!(p.items, (0..20usize).map(child).collect::<Vec<_>>());
    assert!(p.items.iter().all(|item| matches!(item, Item::Child { .. })), "no group expected");
    assert_eq!(p.notes, vec![Note::MixedAlignment]);
}

/// The nested drawing for the depth test, in a 1500 × 1000 container. Level k adds one child. An
/// even level is a bridge across the full width of its region, 40 high, at the top of the region
/// (region top 100 × k/2, left 160 × k/2). An odd level is a column 100 wide, at the left of its
/// region, running to the bottom (top 100 × (k+1)/2, left 160 × (k-1)/2). Each cut leaves a 60 px
/// gap, so the cut separates the child from everything below or to the right of it, and the
/// remaining children form one band, which becomes the next group. `tail` is the last group's
/// children (region left 1280, top 900).
fn nested(levels: usize, tail: &[Rect]) -> Vec<Rect> {
    let mut out: Vec<Rect> = (0..levels)
        .map(|k| {
            let m = (k / 2) as f64;
            let left = 160.0 * m;
            if k % 2 == 0 {
                r(left, 100.0 * m, 1500.0 - left, 40.0)
            } else {
                let top = 100.0 * (m + 1.0);
                r(left, top, 100.0, 1000.0 - top)
            }
        })
        .collect();
    out.extend_from_slice(tail);
    out
}

#[test]
fn depth_sixteen_groups_are_allowed() {
    // Seventeen levels of the nested drawing (levels 0 to 16) and one more child at (1280, 900):
    // 18 children. Each cut makes one group, so groups are created at depths 1 to 16, all within
    // MAX_DEPTH = 16. The group at depth 16 holds the bridge of level 16 (y 800..840) and the last
    // child (y 900..1000), which share the x band 1280..1500 and are one above the other: a
    // column, so it makes no further group. Nesting: 16 levels of groups.
    let tail = [r(1280.0, 900.0, 100.0, 100.0)];
    let drawing = nested(17, &tail);
    let p = propose((1500.0, 1000.0), &drawing).expect("16 levels of groups");
    assert_eq!(group_depth(&p), 16);
}

#[test]
fn depth_seventeen_groups_is_too_many() {
    // The same drawing with one more child in the last group, (1400, 900): the group at depth 16
    // now holds the bridge of level 16 and two children that share a y band (900..1000). Cutting
    // it along y gives a band of two, which would be the group at depth 17: refused.
    let tail = [r(1280.0, 900.0, 100.0, 100.0), r(1400.0, 900.0, 100.0, 100.0)];
    let drawing = nested(17, &tail);
    assert_eq!(propose((1500.0, 1000.0), &drawing), Err(CantTell::TooMany));
}
