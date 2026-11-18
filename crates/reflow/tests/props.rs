//! Property tests of `docs/reflow.md` §8: generated rows, columns and grids, jittered and shuffled,
//! keep their kind and reading order; a non-finite value is refused as a bad rectangle; and any
//! list of rectangles gets an answer without a panic.
//!
//! The generators build the layouts the design calls rows, columns and grids, then move every value
//! by less than `TOL / 2`. The grid generator also keeps each child's right edge within `TOL / 2`
//! of its column's, because the design's grid test (§5.2) compares right edges.

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use webcraft_model::{Direction, Layout, Stack};
use webcraft_reflow::{CantTell, Item, Rect, TOL, propose};

/// Largest offset a jitter may add to one value: strictly inside `(-TOL / 2, TOL / 2)`.
const JITTER: f64 = TOL / 2.0 - 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Row,
    Column,
    Grid,
}

/// A generated container: its inner size, its children as drawn (already jittered and shuffled),
/// the kind it should come back as, and `perm`, where `perm[j]` is the original reading-order index
/// of the child at slot `j` of `rects`.
#[derive(Clone, Debug)]
struct Case {
    kind: Kind,
    inner: (f64, f64),
    rects: Vec<Rect>,
    perm: Vec<usize>,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// A row (`Kind::Row`) or, with the axes swapped, a column. Children in reading order, all starting
/// at the same cross position (the padding), sizes 20..=400, gaps 8..=64, paddings 0..=40.
fn line(kind: Kind) -> impl Strategy<Value = (Kind, (f64, f64), Vec<Rect>)> {
    (2usize..=12).prop_flat_map(move |n| {
        (vec(20.0f64..=400.0, n), vec(20.0f64..=400.0, n), vec(8.0f64..=64.0, n - 1), 0.0f64..=40.0, 0.0f64..=40.0, 0.0f64..=40.0, 0.0f64..=40.0)
            .prop_map(move |(sizes, cross, gaps, p_start, p_end, c_start, c_end)| {
                let mut main = p_start;
                let mut children = Vec::with_capacity(n);
                for i in 0..n {
                    let main_size = sizes[i];
                    let cross_size = cross[i];
                    let (x, y, w, h) = match kind {
                        Kind::Column => (c_start, main, cross_size, main_size),
                        _ => (main, c_start, main_size, cross_size),
                    };
                    children.push(rect(x, y, w, h));
                    if let Some(gap) = gaps.get(i) {
                        main += main_size + gap;
                    }
                }
                let max_cross = cross.iter().copied().fold(0.0, f64::max);
                let main_end = main + p_end;
                let cross_end = c_start + max_cross + c_end;
                let inner = match kind {
                    Kind::Column => (cross_end, main_end),
                    _ => (main_end, cross_end),
                };
                (kind, inner, children)
            })
    })
}

/// A grid: 2..=4 columns, 2..=3 rows, the last row filled from the left with 1..=columns children,
/// and at least four children (the design only tries a grid then). Each column has one width, each
/// child its own height; column gap and row gap are 8..=64; paddings 0..=40.
fn grid() -> impl Strategy<Value = (Kind, (f64, f64), Vec<Rect>)> {
    (2usize..=4, 2usize..=3)
        .prop_flat_map(|(cols, rows)| (Just(cols), Just(rows), 1usize..=cols))
        .prop_filter("a grid needs four or more children", |(cols, rows, last)| (rows - 1) * cols + last >= 4)
        .prop_flat_map(|(cols, rows, last)| {
            let total = (rows - 1) * cols + last;
            (
                vec(20.0f64..=400.0, cols),
                vec(20.0f64..=400.0, total),
                8.0f64..=64.0,
                8.0f64..=64.0,
                0.0f64..=40.0,
                0.0f64..=40.0,
                0.0f64..=40.0,
                0.0f64..=40.0,
            )
                .prop_map(move |(widths, heights, col_gap, row_gap, pl, pr, pt, pb)| {
                    // Column starts: the widest-so-far end plus a gap.
                    let mut col_x = Vec::with_capacity(cols);
                    let mut x = pl;
                    for (c, w) in widths.iter().enumerate() {
                        col_x.push(x);
                        x += w + if c + 1 < cols { col_gap } else { 0.0 };
                    }
                    let grid_right = x;
                    // Row starts: the previous row's lowest end plus a gap.
                    let mut y = pt;
                    let mut grid_bottom = pt;
                    let mut children = Vec::with_capacity(total);
                    for r in 0..rows {
                        let mut lowest = y;
                        for (c, (&x, &w)) in col_x.iter().zip(&widths).enumerate() {
                            let i = r * cols + c;
                            let Some(&h) = heights.get(i) else { break };
                            children.push(rect(x, y, w, h));
                            lowest = lowest.max(y + h);
                        }
                        grid_bottom = lowest;
                        y = lowest + row_gap;
                    }
                    let inner = (grid_right + pr, grid_bottom + pb);
                    (Kind::Grid, inner, children)
                })
        })
}

/// One jitter offset for each of a child's x, y, w and h, each strictly inside `(-TOL / 2, TOL / 2)`.
/// The right edge (x + w) moves by `dx + dw`, which is kept inside the same bound: otherwise two
/// children in one column could end up more than `TOL` apart on their right edges, and §5.2 would
/// (correctly) refuse the grid.
fn offsets() -> impl Strategy<Value = (f64, f64, f64, f64)> {
    (-JITTER..=JITTER, -JITTER..=JITTER, -JITTER..=JITTER, -JITTER..=JITTER)
        .prop_filter("right edge moves by less than TOL / 2", |(dx, _, dw, _)| (dx + dw).abs() <= JITTER)
}

/// Any of the three kinds, jittered, then shuffled.
fn layout_case() -> impl Strategy<Value = Case> {
    prop_oneof![line(Kind::Row), line(Kind::Column), grid()]
        .prop_flat_map(|(kind, inner, children)| {
            let n = children.len();
            (Just((kind, inner, children)), vec(offsets(), n), Just((0..n).collect::<Vec<usize>>()).prop_shuffle())
        })
        .prop_map(|((kind, inner, children), jitter, perm)| {
            let jittered: Vec<Rect> =
                children.iter().zip(&jitter).map(|(r, (dx, dy, dw, dh))| rect(r.x + dx, r.y + dy, r.w + dw, r.h + dh)).collect();
            let rects = perm.iter().map(|&i| jittered[i].clone()).collect();
            Case { kind, inner, rects, perm }
        })
}

/// True when `layout` is the kind the generator meant.
fn is_kind(kind: Kind, layout: &Layout) -> bool {
    matches!(
        (kind, layout),
        (Kind::Row, Layout::Stack(Stack { direction: Direction::Row, .. }))
            | (Kind::Column, Layout::Stack(Stack { direction: Direction::Column, .. }))
            | (Kind::Grid, Layout::Grid(_))
    )
}

proptest! {
    /// Property 1: the same kind comes back, and the children are in their original reading order.
    #[test]
    fn rows_columns_and_grids_keep_kind_and_order(case in layout_case()) {
        let proposal = match propose(case.inner, &case.rects) {
            Ok(p) => p,
            Err(e) => return Err(TestCaseError::fail(format!("refused with {e:?}: {case:?}"))),
        };
        prop_assert!(is_kind(case.kind, &proposal.layout), "layout {:?} for {:?}", proposal.layout, case);
        let mut order = Vec::with_capacity(proposal.items.len());
        for item in &proposal.items {
            match item {
                Item::Child { index, .. } => order.push(case.perm.get(*index).copied().unwrap_or(usize::MAX)),
                Item::Group { .. } => return Err(TestCaseError::fail(format!("a group for {case:?}"))),
            }
        }
        let want: Vec<usize> = (0..case.rects.len()).collect();
        prop_assert_eq!(order, want, "case {:?}", case);
    }

    /// Property 2: a NaN or infinite value gives `BadRect` at that child, or an earlier one; no panic.
    #[test]
    fn non_finite_value_is_a_bad_rectangle(
        case in layout_case(),
        pick in any::<prop::sample::Index>(),
        field in 0usize..4,
        nan in any::<bool>(),
    ) {
        let target = pick.index(case.rects.len());
        let bad = if nan { f64::NAN } else { f64::INFINITY };
        let mut rects = case.rects.clone();
        if let Some(r) = rects.get_mut(target) {
            match field {
                0 => r.x = bad,
                1 => r.y = bad,
                2 => r.w = bad,
                _ => r.h = bad,
            }
        }
        match propose(case.inner, &rects) {
            Err(CantTell::BadRect(i)) if i <= target => {}
            other => return Err(TestCaseError::fail(format!("got {other:?}, want BadRect at or below {target}: {rects:?}"))),
        }
    }

    /// Property 3: up to 40 rectangles, overlapping or not, get an answer and no panic.
    #[test]
    fn any_rectangles_get_an_answer(
        rects in vec((-100.0f64..=1100.0, -100.0f64..=1100.0, 1.0f64..=600.0, 1.0f64..=600.0), 0..=40),
    ) {
        let rects: Vec<Rect> = rects.into_iter().map(|(x, y, w, h)| rect(x, y, w, h)).collect();
        let _answer: Result<_, CantTell> = propose((1000.0, 1000.0), &rects);
    }
}
