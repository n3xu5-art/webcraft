//! The sizes of the three resizable areas (`docs/editor.md` §4): the left one (Pages and Layers),
//! the right one (Properties) and the bottom one (Code and Problems). Dragging a panel's edge
//! resizes it, the panel's edge also answers assistive technology's Increment and Decrement, and
//! the View menu's Larger and Smaller do the same in steps of [`STEP`], so nothing is drag-only.

use egui::{Context, Id, Pos2, Rect, vec2};

use crate::tr;

/// How much one Larger or Smaller changes an area, in points.
pub const STEP: f32 = 40.0;

/// The widest and narrowest the left area goes, in points.
const LEFT_RANGE: (f32, f32) = (160.0, 600.0);
const RIGHT_RANGE: (f32, f32) = (200.0, 600.0);
/// The tallest and shortest the bottom area goes, in points.
const BOTTOM_RANGE: (f32, f32) = (100.0, 600.0);

/// One of the three resizable areas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Left,
    Right,
    Bottom,
}

impl Area {
    pub(crate) const ALL: [Area; 3] = [Area::Left, Area::Right, Area::Bottom];

    /// The smallest and largest size, in points: a width for the left and right areas, a height
    /// for the bottom one.
    pub fn range(self) -> (f32, f32) {
        match self {
            Area::Left => LEFT_RANGE,
            Area::Right => RIGHT_RANGE,
            Area::Bottom => BOTTOM_RANGE,
        }
    }

    /// What the area holds, as the status line names it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Area::Left => tr("Pages and Layers"),
            Area::Right => tr("Properties"),
            Area::Bottom => tr("Code and Problems"),
        }
    }

    /// The panel's id in egui, as `Panel::left("webcraft-left")` and the others make it inside the
    /// window's own `Ui`, whose id is `root`.
    pub(crate) fn panel_id(self, root: Id) -> Id {
        root.with(match self {
            Area::Left => "webcraft-left",
            Area::Right => "webcraft-properties",
            Area::Bottom => "webcraft-bottom",
        })
    }

    /// Whether the panel's size is its height.
    fn is_height(self) -> bool {
        self == Area::Bottom
    }
}

/// The three sizes, in points: the left and right areas' widths and the bottom area's height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaSizes {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Default for AreaSizes {
    fn default() -> Self {
        AreaSizes { left: 260.0, right: 280.0, bottom: 260.0 }
    }
}

impl AreaSizes {
    /// Sizes as remembered: a missing value, one that isn't a number or one outside the area's
    /// limits becomes the default.
    pub fn from_saved(left: Option<f32>, right: Option<f32>, bottom: Option<f32>) -> Self {
        let default = AreaSizes::default();
        let pick = |saved: Option<f32>, area: Area, fallback: f32| match saved {
            Some(size) if in_range(size, area) => size,
            _ => fallback,
        };
        AreaSizes {
            left: pick(left, Area::Left, default.left),
            right: pick(right, Area::Right, default.right),
            bottom: pick(bottom, Area::Bottom, default.bottom),
        }
    }

    pub fn get(&self, area: Area) -> f32 {
        match area {
            Area::Left => self.left,
            Area::Right => self.right,
            Area::Bottom => self.bottom,
        }
    }

    pub(crate) fn set(&mut self, area: Area, size: f32) {
        match area {
            Area::Left => self.left = size,
            Area::Right => self.right = size,
            Area::Bottom => self.bottom = size,
        }
    }
}

fn in_range(size: f32, area: Area) -> bool {
    let (low, high) = area.range();
    size.is_finite() && size >= low && size <= high
}

/// Writes `size` as the size egui remembers for the area's panel, so that it is drawn at that size
/// from the next frame on.
pub(crate) fn store(ctx: &Context, root: Id, area: Area, size: f32) {
    let id = area.panel_id(root);
    let outer_rect = Rect::from_min_size(Pos2::ZERO, vec2(size, size));
    ctx.data_mut(|d| d.insert_persisted(id, egui::PanelState { outer_rect }));
}

/// The size egui remembers for the area's panel (what it was drawn at last frame), when it is
/// within the area's limits.
pub(crate) fn load(ctx: &Context, root: Id, area: Area) -> Option<f32> {
    let state = egui::PanelState::load(ctx, area.panel_id(root))?;
    let size = if area.is_height() { state.size().y } else { state.size().x };
    // Frame margins add a little to what the panel was asked for; only a size in range counts.
    in_range(size, area).then_some(size)
}
