//! Grids (`docs/reflow.md` §5): children in columns and rows, one cell each, filled in reading
//! order. Tried only after the row and column checks fail, and only with four or more children.

use webcraft_model::{Grid, Layout, Length, Track};

use super::{Axis, FREE_MIN, Item, Note, Proposal, Rect, TOL, all_within, measure, median, reordered, resolve_padding};

/// Clusters one axis's starts (§5.1): sorted, a new cluster begins when a start is more than `TOL`
/// past the current cluster's first start. Returns each child's cluster, by child index, and the
/// first start of each cluster.
fn clusters(axis: Axis, children: &[Rect]) -> (Vec<usize>, Vec<f64>) {
    let mut starts: Vec<(usize, f64)> = children.iter().enumerate().map(|(i, r)| (i, axis.start(r))).collect();
    starts.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut firsts: Vec<f64> = Vec::new();
    let mut assigned: Vec<(usize, usize)> = Vec::with_capacity(starts.len());
    for (i, s) in starts {
        match firsts.last() {
            Some(&first) if s - first <= TOL => {}
            _ => firsts.push(s),
        }
        assigned.push((i, firsts.len().saturating_sub(1)));
    }
    assigned.sort_by_key(|&(i, _)| i);
    (assigned.into_iter().map(|(_, k)| k).collect(), firsts)
}

/// The widest child of column `k` (by width), or `None` when the column is empty.
fn widest<'a>(children: &'a [Rect], col_of: &[usize], k: usize) -> Option<&'a Rect> {
    children.iter().zip(col_of).filter(|&(_, &j)| j == k).map(|(r, _)| r).fold(None, |best: Option<&Rect>, r| match best {
        Some(b) if b.w >= r.w => Some(b),
        _ => Some(r),
    })
}

/// The grid proposal for `rects` (children with their original indices), or `None` when they are
/// not a grid.
pub(super) fn propose_grid(inner: (f64, f64), rects: &[(usize, Rect)]) -> Option<Proposal> {
    let children: Vec<Rect> = rects.iter().map(|(_, r)| r.clone()).collect();
    let children = children.as_slice();
    let (col_of, col_starts) = clusters(Axis::X, children);
    let (row_of, row_starts) = clusters(Axis::Y, children);
    let cols = col_starts.len();
    let rows = row_starts.len();
    if cols < 2 || rows < 2 {
        return None;
    }

    // One cell per child: no two children share a cell.
    let mut cells: Vec<(usize, usize)> = row_of.iter().zip(&col_of).map(|(&r, &c)| (r, c)).collect();
    cells.sort();
    if cells.windows(2).any(|w| matches!(w, [a, b] if a == b)) {
        return None;
    }

    // Each column's widest child; every child's right edge must reach that child's right edge.
    let widest_per_col: Vec<&Rect> = (0..cols).map(|c| widest(children, &col_of, c)).collect::<Option<_>>()?;
    for (r, &c) in children.iter().zip(&col_of) {
        let w = widest_per_col.get(c)?;
        if (r.x + r.w - (w.x + w.w)).abs() > TOL {
            return None;
        }
    }

    // Filled in reading order: every row but the last is full; the last starts at column 0, no holes.
    let mut per_row: Vec<Vec<usize>> = vec![Vec::new(); rows];
    for &(r, c) in &cells {
        per_row.get_mut(r)?.push(c);
    }
    for (r, cs) in per_row.iter().enumerate() {
        let ok = if r + 1 == rows {
            let mut sorted = cs.clone();
            sorted.sort();
            !sorted.is_empty() && sorted.iter().enumerate().all(|(i, &c)| i == c)
        } else {
            cs.len() == cols
        };
        if !ok {
            return None;
        }
    }

    // Tracks (§5.4): each column is as wide as its widest child.
    let widths: Vec<f64> = widest_per_col.iter().map(|r| r.w).collect();
    let narrowest = widths.iter().copied().fold(f64::INFINITY, f64::min);
    let mut notes = Vec::new();
    let columns: Vec<Track> = if all_within(widths.iter().copied()) {
        vec![Track::Fr(1.0); cols]
    } else {
        let ratios: Vec<f64> = widths.iter().map(|w| (w / narrowest).round()).collect();
        let fits = widths.iter().zip(&ratios).all(|(w, r)| *r <= 4.0 && (w - r * narrowest).abs() <= TOL * cols as f64);
        if fits {
            ratios.iter().map(|&r| Track::Fr(r)).collect()
        } else {
            notes.push(Note::FixedColumns);
            widths.iter().map(|w| Track::Px(w.round())).collect()
        }
    };

    // Gaps (§5.5, §5.9): a column's start minus the previous column's widest end; a row's start
    // minus the previous row's lowest end, each at least 0. The column gap is kept; a differing
    // row gap is noted.
    let col_end: Vec<f64> = widest_per_col.iter().map(|r| r.x + r.w).collect();
    let col_gaps: Vec<f64> = col_starts.iter().skip(1).zip(&col_end).map(|(s, e)| (s - e).max(0.0)).collect();
    let row_end: Vec<f64> =
        (0..rows).map(|k| children.iter().zip(&row_of).filter(|&(_, &j)| j == k).map(|(r, _)| r.y + r.h).fold(f64::NEG_INFINITY, f64::max)).collect();
    let row_gaps: Vec<f64> = row_starts.iter().skip(1).zip(&row_end).map(|(s, e)| (s - e).max(0.0)).collect();
    let col_median = median(&col_gaps).unwrap_or(0.0);
    let row_median = median(&row_gaps).unwrap_or(0.0);
    let gap = col_median.round().max(0.0);
    if (row_median - col_median).abs() > TOL {
        notes.push(Note::RowGapDiffers { column: gap, row: row_median.round().max(0.0) });
    }

    // Padding (§5.6): as for a stack, from the outermost children.
    let min_x = children.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let max_x = children.iter().map(|r| r.x + r.w).fold(f64::NEG_INFINITY, f64::max);
    let min_y = children.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let max_y = children.iter().map(|r| r.y + r.h).fold(f64::NEG_INFINITY, f64::max);
    let largest_w = children.iter().map(|r| r.w).fold(0.0, f64::max);
    let largest_h = children.iter().map(|r| r.h).fold(0.0, f64::max);
    let (pl, pr, _, _) = resolve_padding(measure(min_x), measure(inner.0 - max_x), FREE_MIN.max(largest_w));
    let (pt, pb, _, _) = resolve_padding(measure(min_y), measure(inner.1 - max_y), FREE_MIN.max(largest_h));

    // Items in reading order: row by row, left to right within each row (§5.8).
    let mut order: Vec<(usize, usize, usize)> = row_of.iter().zip(&col_of).enumerate().map(|(i, (&r, &c))| (r, c, i)).collect();
    order.sort();
    let items: Vec<Item> = order
        .iter()
        .map(|&(_, _, pos)| rects.get(pos).map(|&(index, _)| Item::Child { index, width: Length::Auto, height: Length::Auto }))
        .collect::<Option<_>>()?;

    if reordered(&items) {
        notes.push(Note::Reordered);
    }

    let grid = Grid { columns, gap, padding: [pt, pr, pb, pl] };
    Some(Proposal { layout: Layout::Grid(grid), items, notes })
}
