//! Reflow: turns the rectangles of one drawn container into a layout proposal.
//!
//! Input is the container's inner size and its children's rectangles, in the container's
//! coordinates. Output is either a [`Proposal`] or a [`CantTell`] with the reason. The function is
//! pure: the same rectangles give the same proposal, whatever order they were drawn in. See
//! `docs/reflow.md`. Cuts (§6) nest groups; when there is no cut either way the answer is
//! [`CantTell::Tangled`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use serde::{Deserialize, Serialize};
use webcraft_model::{Align, Direction, Layout, Length, Stack};

mod cut;
mod grid;

/// Tolerance in CSS pixels: edges, gaps and sizes this close count as equal, and bands must share
/// more than this to overlap. `docs/reflow.md` §2.
pub const TOL: f64 = 4.0;
/// Free space must exceed this many times the padding to make "space between". `docs/reflow.md` §4.
pub const SPREAD: f64 = 3.0;
/// Most children one container may have; more is refused as too many. `docs/reflow.md` §2.
pub const MAX_CHILDREN: usize = 500;
/// Most levels of new groups inside new groups. `docs/reflow.md` §6.
pub const MAX_DEPTH: usize = 16;

/// Free space is never smaller than this, whatever the children's size. `docs/reflow.md` §4.
const FREE_MIN: f64 = 48.0;
/// Space between is only proposed above this gap, in CSS pixels. `docs/reflow.md` §4.
const SPACE_BETWEEN_MIN: f64 = 48.0;

/// A child's rectangle, in CSS pixels from the container's top-left corner. The model's type, so
/// a drawing and its proposal use one rectangle.
pub use webcraft_model::Rect;

/// A layout for one container. Indices in `items` refer to the original `children` slice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub layout: Layout,
    /// In reading order (the stack's main-axis order).
    pub items: Vec<Item>,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Item {
    /// An existing child, with its size on each axis.
    Child { index: usize, width: Length, height: Length },
    /// A new `Div` group made by a cut (§6). `rect` is in the parent's coordinates; the indices in
    /// `proposal` refer to the original children.
    Group { name: String, rect: Rect, width: Length, height: Length, proposal: Proposal },
}

/// Something the designer should know about a guess.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Note {
    /// The gaps measured, in reading order, where they were not all within `TOL` of the median.
    UnevenGaps(Vec<f64>),
    /// Children are aligned in no common way across the cross axis.
    MixedAlignment,
    /// Reading order differs from the drawn order.
    Reordered,
    /// Fixed grid columns (grids, WC-06b).
    FixedColumns,
    /// Grid row and column gaps differ (grids, WC-06b).
    RowGapDiffers { column: f64, row: f64 },
}

/// Why no proposal can be made.
#[derive(Clone, Debug, PartialEq)]
pub enum CantTell {
    /// A child index with a bad rectangle, or `usize::MAX` for a bad container size.
    BadRect(usize),
    /// Two children overlap; the indices, `i < j`.
    Overlap(usize, usize),
    TooMany,
    /// The children interlock: not a row, a column, and (for now) not a grid or cut.
    Tangled,
}

/// Proposes a layout for a container of `inner` size (width, height) with these children.
pub fn propose(inner: (f64, f64), children: &[Rect]) -> Result<Proposal, CantTell> {
    for (i, r) in children.iter().enumerate() {
        if !is_valid(r) {
            return Err(CantTell::BadRect(i));
        }
    }
    if !(positive(inner.0) && positive(inner.1)) {
        return Err(CantTell::BadRect(usize::MAX));
    }
    if children.len() > MAX_CHILDREN {
        return Err(CantTell::TooMany);
    }
    if children.is_empty() {
        return Ok(Proposal { layout: Layout::Flow, items: Vec::new(), notes: Vec::new() });
    }
    for (i, a) in children.iter().enumerate() {
        for (j, b) in children.iter().enumerate().skip(i + 1) {
            if band_overlap(Axis::X, a, b) > TOL && band_overlap(Axis::Y, a, b) > TOL {
                return Err(CantTell::Overlap(i, j));
            }
        }
    }
    let indexed: Vec<(usize, Rect)> = children.iter().cloned().enumerate().collect();
    decide(inner, &indexed, 0)
}

/// The decision of `docs/reflow.md` §3 for one container. `rects` are children that carry their
/// original index, in ascending order of it; they never overlap (checked once, by `propose`).
/// `depth` counts the new groups above this container.
fn decide(inner: (f64, f64), rects: &[(usize, Rect)], depth: usize) -> Result<Proposal, CantTell> {
    if let [_] = rects {
        return Ok(stack(inner, rects, Axis::Y));
    }
    if is_run(rects, Axis::X) {
        return Ok(stack(inner, rects, Axis::X));
    }
    if is_run(rects, Axis::Y) {
        return Ok(stack(inner, rects, Axis::Y));
    }
    if rects.len() >= 4
        && let Some(proposal) = grid::propose_grid(inner, rects)
    {
        return Ok(proposal);
    }
    cut::propose_cuts(inner, rects, depth)
}

/// The lowest original child index inside an item (a child's own, a group's lowest).
fn lowest(item: &Item) -> usize {
    match item {
        Item::Child { index, .. } => *index,
        Item::Group { proposal, .. } => proposal.items.iter().map(lowest).min().unwrap_or(usize::MAX),
    }
}

/// True when the items, in reading order, are not in ascending order of their lowest original
/// index: the reading order differs from the drawn order (§7).
fn reordered(items: &[Item]) -> bool {
    items.windows(2).any(|w| matches!(w, [a, b] if lowest(a) > lowest(b)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

impl Axis {
    fn other(self) -> Axis {
        match self {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        }
    }

    fn start(self, r: &Rect) -> f64 {
        match self {
            Axis::X => r.x,
            Axis::Y => r.y,
        }
    }

    fn size(self, r: &Rect) -> f64 {
        match self {
            Axis::X => r.w,
            Axis::Y => r.h,
        }
    }

    fn end(self, r: &Rect) -> f64 {
        self.start(r) + self.size(r)
    }

    fn extent(self, inner: (f64, f64)) -> f64 {
        match self {
            Axis::X => inner.0,
            Axis::Y => inner.1,
        }
    }
}

fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

fn is_valid(r: &Rect) -> bool {
    r.x.is_finite() && r.y.is_finite() && positive(r.w) && positive(r.h)
}

/// How far two bands on `axis` overlap (negative when they are apart).
fn band_overlap(axis: Axis, a: &Rect, b: &Rect) -> f64 {
    axis.end(a).min(axis.end(b)) - axis.start(a).max(axis.start(b))
}

/// True when every pair of children shares a band on the cross axis, and no two neighbours in
/// main-axis order share a band on the main axis: the children form one row (main `X`) or column
/// (main `Y`).
fn is_run(children: &[(usize, Rect)], main: Axis) -> bool {
    let cross = main.other();
    let rects: Vec<&Rect> = children.iter().map(|(_, r)| r).collect();
    let all_share_cross = rects.iter().enumerate().all(|(i, a)| rects.iter().skip(i + 1).all(|b| band_overlap(cross, a, b) > TOL));
    if !all_share_cross {
        return false;
    }
    let mut sorted = rects;
    sorted.sort_by(|a, b| main.start(a).total_cmp(&main.start(b)));
    sorted.iter().zip(sorted.iter().skip(1)).all(|(a, b)| band_overlap(main, a, b) <= TOL)
}

/// Median of the values; `None` for none. Even counts average the two middle values.
fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    match sorted.len() {
        0 => None,
        n if n % 2 == 1 => sorted.get(n / 2).copied(),
        n => match (sorted.get(n / 2 - 1), sorted.get(n / 2)) {
            (Some(a), Some(b)) => Some((a + b) / 2.0),
            _ => None,
        },
    }
}

/// A measured space in whole pixels. Values within `TOL` of zero, and negative ones (a child
/// drawn past the edge), become zero.
fn measure(v: f64) -> f64 {
    let r = v.round();
    if r <= TOL { 0.0 } else { r }
}

/// Decides one padding side pair from its two measured spaces. Returns `(start, end, start_free,
/// end_free)`: a free side copies the other side's padding, or is 0 when both are free.
fn resolve_padding(start: f64, end: f64, limit: f64) -> (f64, f64, bool, bool) {
    let start_free = start > limit;
    let end_free = end > limit;
    match (start_free, end_free) {
        (false, false) => (start, end, false, false),
        (true, false) => (end, end, true, false),
        (false, true) => (start, start, false, true),
        (true, true) => (0.0, 0.0, true, true),
    }
}

/// True when every value lies within `TOL` of every other.
fn all_within(values: impl Iterator<Item = f64>) -> bool {
    let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    hi - lo <= TOL
}

/// The stack proposal for children already known to form a run on `main`.
fn stack(inner: (f64, f64), children: &[(usize, Rect)], main: Axis) -> Proposal {
    let cross = main.other();
    let mut ordered: Vec<(usize, &Rect)> = children.iter().map(|(index, r)| (*index, r)).collect();
    ordered.sort_by(|a, b| main.start(a.1).total_cmp(&main.start(b.1)));

    // Gaps (§4): each at least 0 (two children touching by less than TOL), then the median,
    // rounded; uneven gaps are noted.
    let gaps: Vec<f64> = ordered.iter().zip(ordered.iter().skip(1)).map(|(a, b)| (main.start(b.1) - main.end(a.1)).max(0.0)).collect();
    let gap_median = median(&gaps).unwrap_or(0.0);
    let gap = gap_median.round().max(0.0);
    let uneven = gaps.iter().any(|g| (g - gap_median).abs() > TOL);

    // Measured space (§4).
    let main_extent = main.extent(inner);
    let cross_extent = cross.extent(inner);
    let ms = measure(ordered.first().map_or(0.0, |(_, r)| main.start(r)));
    let me = measure(ordered.last().map_or(0.0, |(_, r)| main_extent - main.end(r)));
    let cs = measure(ordered.iter().map(|(_, r)| cross.start(r)).fold(f64::INFINITY, f64::min));
    let ce = measure(ordered.iter().map(|(_, r)| cross_extent - cross.end(r)).fold(f64::INFINITY, f64::min));

    // Padding or free space (§4). FREE is the larger of 48 and the largest child on that axis.
    let main_largest = ordered.iter().map(|(_, r)| main.size(r)).fold(0.0, f64::max);
    let cross_largest = ordered.iter().map(|(_, r)| cross.size(r)).fold(0.0, f64::max);
    let (mps, mpe, m_start_free, m_end_free) = resolve_padding(ms, me, FREE_MIN.max(main_largest));
    let (cps, cpe, _, _) = resolve_padding(cs, ce, FREE_MIN.max(cross_largest));

    // Space between (§4): two or more children, padding on both main sides, nearly equal, with a
    // median gap well above the padding and wider than the largest child.
    let space_between = ordered.len() >= 2
        && !m_start_free
        && !m_end_free
        && (ms - me).abs() <= TOL
        && gap_median > SPREAD * ms
        && gap_median > SPACE_BETWEEN_MIN
        && gap_median > main_largest;
    let (gap, main_align) = if space_between {
        (0.0, Align::SpaceBetween)
    } else {
        let align = match (m_start_free, m_end_free) {
            (true, false) => Align::End,
            (true, true) => Align::Center,
            _ => Align::Start,
        };
        (gap, align)
    };

    // Cross alignment (§4): starts, then centres, then ends; else Start with a note.
    let centre = |r: &Rect| cross.start(r) + cross.size(r) / 2.0;
    let (cross_align, mixed) = if all_within(ordered.iter().map(|(_, r)| cross.start(r))) {
        (Align::Start, false)
    } else if all_within(ordered.iter().map(|(_, r)| centre(r))) {
        (Align::Center, false)
    } else if all_within(ordered.iter().map(|(_, r)| cross.end(r))) {
        (Align::End, false)
    } else {
        (Align::Start, true)
    };

    // Sizes (§4): the main axis is Auto. On the cross axis, children that span from the cross
    // start to the cross end get Fill, but only when the stack lines up at the start and the
    // children don't share one band. Centred or end-aligned, the widest child spans only because
    // it is the widest, not because it was meant to stretch.
    let shares_band = all_within(ordered.iter().map(|(_, r)| cross.start(r))) && all_within(ordered.iter().map(|(_, r)| cross.end(r)));
    let may_fill = cross_align == Align::Start && !shares_band;
    let content_cross_end = cross_extent - ce;
    let items: Vec<Item> = ordered
        .iter()
        .map(|(index, r)| {
            let spans = may_fill && (cross.start(r) - cs).abs() <= TOL && (cross.end(r) - content_cross_end).abs() <= TOL;
            let cross_len = if spans { Length::Fill } else { Length::Auto };
            let (width, height) = match main {
                Axis::X => (Length::Auto, cross_len),
                Axis::Y => (cross_len, Length::Auto),
            };
            Item::Child { index: *index, width, height }
        })
        .collect();

    // [top, right, bottom, left]
    let padding = match main {
        Axis::X => [cps, mpe, cpe, mps],
        Axis::Y => [mps, cpe, mpe, cps],
    };
    let stack = Stack {
        direction: match main {
            Axis::X => Direction::Row,
            Axis::Y => Direction::Column,
        },
        gap,
        wrap: false,
        padding,
        main: main_align,
        cross: cross_align,
    };

    let mut notes = Vec::new();
    if uneven {
        notes.push(Note::UnevenGaps(gaps));
    }
    if mixed {
        notes.push(Note::MixedAlignment);
    }
    if reordered(&items) {
        notes.push(Note::Reordered);
    }
    Proposal { layout: Layout::Stack(stack), items, notes }
}
