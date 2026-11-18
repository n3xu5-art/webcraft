//! Cuts (`docs/reflow.md` §6): when no row, column or grid fits, split the children into bands
//! with clear gaps between them. Horizontal cuts come first and make a column of bands; vertical
//! cuts make a row of bands. A band of one child is that child; a band of several becomes a new
//! group, decided again from the top of §3.

use std::collections::BTreeMap;

use super::{Axis, CantTell, Item, MAX_DEPTH, Proposal, Rect, TOL, decide, stack};

/// What one band of a cut becomes.
enum Kind {
    Child(usize),
    Group { name: String, proposal: Proposal },
}

/// One band, with its rectangle in the container's coordinates.
struct Band {
    rect: Rect,
    kind: Kind,
}

/// The bounding box of some children, in the same coordinates.
fn bounding(members: &[(usize, Rect)]) -> Rect {
    let x0 = members.iter().map(|(_, r)| r.x).fold(f64::INFINITY, f64::min);
    let y0 = members.iter().map(|(_, r)| r.y).fold(f64::INFINITY, f64::min);
    let x1 = members.iter().map(|(_, r)| r.x + r.w).fold(f64::NEG_INFINITY, f64::max);
    let y1 = members.iter().map(|(_, r)| r.y + r.h).fold(f64::NEG_INFINITY, f64::max);
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// Splits the children into bands along `axis`, in order. A new band starts where the next start
/// is more than `TOL` past the furthest end so far (a cut, §6.1).
fn split(axis: Axis, rects: &[(usize, Rect)]) -> Vec<Vec<(usize, Rect)>> {
    let mut sorted: Vec<&(usize, Rect)> = rects.iter().collect();
    sorted.sort_by(|a, b| axis.start(&a.1).total_cmp(&axis.start(&b.1)));
    let mut bands = Vec::new();
    let mut current: Vec<(usize, Rect)> = Vec::new();
    let mut reach = f64::NEG_INFINITY;
    for (index, rect) in sorted {
        if !current.is_empty() && axis.start(rect) - reach > TOL {
            bands.push(std::mem::take(&mut current));
        }
        reach = reach.max(axis.end(rect));
        current.push((*index, rect.clone()));
    }
    if !current.is_empty() {
        bands.push(current);
    }
    bands
}

/// The cut proposal for children that are no row, column or grid. Tries horizontal cuts first
/// (bands along y, a column), then vertical ones (bands along x, a row).
pub(super) fn propose_cuts(inner: (f64, f64), rects: &[(usize, Rect)], depth: usize) -> Result<Proposal, CantTell> {
    let (axis, bands) =
        [Axis::Y, Axis::X].into_iter().map(|axis| (axis, split(axis, rects))).find(|(_, bands)| bands.len() >= 2).ok_or(CantTell::Tangled)?;

    // Each band becomes a child or a group. Groups are numbered among groups only, in reading
    // order. Each is keyed by its lowest original index, which is how the outer stack names it.
    let group_name = match axis {
        Axis::Y => "Row",
        Axis::X => "Column",
    };
    let mut groups = 0;
    let mut outer: Vec<(usize, Rect)> = Vec::with_capacity(bands.len());
    let mut by_key: BTreeMap<usize, Band> = BTreeMap::new();
    for mut members in bands {
        members.sort_by_key(|(index, _)| *index);
        let key = members.iter().map(|(index, _)| *index).min().unwrap_or(usize::MAX);
        let band = match members.as_slice() {
            [(index, rect)] => Band { rect: rect.clone(), kind: Kind::Child(*index) },
            _ => {
                if depth + 1 > MAX_DEPTH {
                    return Err(CantTell::TooMany);
                }
                groups += 1;
                let rect = bounding(&members);
                let moved: Vec<(usize, Rect)> =
                    members.iter().map(|(index, r)| (*index, Rect { x: r.x - rect.x, y: r.y - rect.y, w: r.w, h: r.h })).collect();
                let proposal = decide((rect.w, rect.h), &moved, depth + 1)?;
                Band { rect, kind: Kind::Group { name: format!("{group_name} {groups}"), proposal } }
            }
        };
        outer.push((key, band.rect.clone()));
        by_key.insert(key, band);
    }

    // The outer layout is the stack of §4 on the bands' boxes, with the cut's direction as main.
    let layout = stack(inner, &outer, axis);
    let mut items = Vec::with_capacity(layout.items.len());
    for item in layout.items {
        let Item::Child { index: key, width, height } = item else {
            return Err(CantTell::Tangled);
        };
        let band = by_key.remove(&key).ok_or(CantTell::Tangled)?;
        items.push(match band.kind {
            Kind::Child(index) => Item::Child { index, width, height },
            Kind::Group { name, proposal } => Item::Group { name, rect: band.rect, width, height, proposal },
        });
    }
    Ok(Proposal { layout: layout.layout, items, notes: layout.notes })
}
