//! The areas of the window (`docs/editor.md` §4), in the order F6 visits them.

use crate::tr;

/// An area of the window. Each is a named region for assistive technology with a heading the
/// keyboard can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Pages,
    Layers,
    Canvas,
    Properties,
    Code,
    Problems,
    Notes,
    Publish,
    Files,
    Backend,
}

impl Region {
    /// In F6 order.
    pub const ALL: [Region; 10] = [
        Region::Pages,
        Region::Layers,
        Region::Canvas,
        Region::Properties,
        Region::Code,
        Region::Problems,
        Region::Notes,
        Region::Publish,
        Region::Files,
        Region::Backend,
    ];

    /// The name shown as the heading and given to assistive technology.
    pub fn name(self) -> &'static str {
        match self {
            Region::Pages => tr("Pages"),
            Region::Layers => tr("Layers"),
            Region::Canvas => tr("Canvas"),
            Region::Properties => tr("Properties"),
            Region::Code => tr("Code"),
            Region::Problems => tr("Problems"),
            Region::Notes => tr("Notes"),
            Region::Publish => tr("Publish"),
            Region::Files => tr("Files"),
            Region::Backend => tr("Backend"),
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Region::Pages => 0,
            Region::Layers => 1,
            Region::Canvas => 2,
            Region::Properties => 3,
            Region::Code => 4,
            Region::Problems => 5,
            Region::Notes => 6,
            Region::Publish => 7,
            Region::Files => 8,
            Region::Backend => 9,
        }
    }

    /// The area `step` places on from `from` among the `shown` ones, wrapping. With no area
    /// focused yet, forward starts at the first and backward at the last.
    pub fn step(from: Option<Region>, forward: bool, shown: impl Fn(Region) -> bool) -> Option<Region> {
        let visible: Vec<Region> = Region::ALL.into_iter().filter(|r| shown(*r)).collect();
        let len = visible.len();
        if len == 0 {
            return None;
        }
        let at = from.and_then(|f| visible.iter().position(|r| *r == f));
        let next = match (at, forward) {
            (Some(i), true) => (i + 1) % len,
            (Some(i), false) => (i + len - 1) % len,
            // The focused area was hidden: carry on from where it would have been.
            (None, true) => from.map_or(0, |f| visible.iter().position(|r| r.index() > f.index()).unwrap_or(0)),
            (None, false) => from.map_or(len - 1, |f| visible.iter().rposition(|r| r.index() < f.index()).unwrap_or(len - 1)),
        };
        visible.get(next).copied()
    }
}
