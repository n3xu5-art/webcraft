//! Resolves a site's layout, sizes and padding at one width into typed values.
//!
//! This is the one place that knows what the model means in CSS terms. The exporter writes these
//! values as CSS text and the preview lays them out; neither decides anything itself, so they can't
//! disagree. Nothing here is a string.
//!
//! Numbers are checked here: a size, gap, padding value or grid track that is negative or not a
//! number is refused with [`StyleError::BadNumber`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use webcraft_model::{Align, Breakpoint, Direction, Element, Grid, Layout, Length, Stack, Tag, Track};

/// The deepest element tree that is exported or laid out. Deeper trees are refused rather than
/// recursed into. Export, the preview and the page check all use this one value.
pub const MAX_DEPTH: usize = 256;

/// How an element's children are laid out at one width.
#[derive(Clone, Debug, PartialEq)]
pub enum Display {
    /// Normal flow: nothing to write.
    Block,
    /// A flex container. `justify` and `align` are `None` where the browser's default already does
    /// what the designer chose (start or stretch along the main axis, stretch or space-between across).
    Flex { direction: Direction, wrap: bool, justify: Option<Align>, align: Option<Align>, gap: f64 },
    /// A grid. An empty `columns` means the browser's own column rule.
    Grid { columns: Vec<Track>, gap: f64 },
    /// A drawing: a block whose children sit at their drawn rectangles. Export refuses it; only
    /// the preview lays it out.
    Free,
}

/// A width or height at one width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// The element's natural size.
    Auto,
    /// Shares the parent's main axis: a flex item that grows (`flex: 1 1 0`).
    Grow,
    /// The parent's full size (`100%`).
    Full,
    /// A fixed size in CSS pixels.
    Px(f64),
    /// Fills the parent up to this many CSS pixels, where the browser stretches the element anyway
    /// (a block in flow, a grid cell, a column whose items stretch): `max-width` alone.
    Max(f64),
    /// Along a row, where nothing stretches an item: this many CSS pixels wide, narrower when the
    /// row runs short (`flex: 0 1 <n>px`). Growing from 0 instead would leave the item 0 wide in a
    /// row that is only as wide as its contents (found in WC-07l's review).
    RowMax(f64),
    /// Fills the parent's full width up to this many CSS pixels: a replaced element (an image), or
    /// an item across a column whose items are not stretched (`width: 100%; max-width`).
    FullMax(f64),
}

/// An element's layout and size at one width, with its padding `[top, right, bottom, left]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub display: Display,
    pub padding: [f64; 4],
    pub width: Size,
    pub height: Size,
}

/// Why an element can't be resolved.
#[derive(Clone, Debug, PartialEq)]
pub enum StyleError {
    /// A size, gap, padding value or grid track that is negative or not a number. `what` names it.
    BadNumber(String),
}

impl std::fmt::Display for StyleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StyleError::BadNumber(what) => write!(f, "{what} must be a number of zero or more"),
        }
    }
}

impl std::error::Error for StyleError {}

/// `v` if it is a finite number of zero or more; otherwise [`StyleError::BadNumber`] naming `what`.
pub fn number(v: f64, what: &str) -> Result<f64, StyleError> {
    if v.is_finite() && v >= 0.0 { Ok(v) } else { Err(StyleError::BadNumber(what.to_owned())) }
}

/// Resolves an element's layout and size at one width. `parent` is the layout of the element's
/// parent at that width, which decides whether a `Fill` size grows along the parent's main axis.
/// `replaced` is true for an element the browser never stretches (see [`is_replaced`]); it decides
/// what a width of `Max` becomes.
///
/// Known limit: a height of `Max` is `max-height` alone, whatever the element or its parent.
pub fn resolve(layout: &Layout, width: Length, height: Length, parent: Option<&Layout>, replaced: bool) -> Result<Resolved, StyleError> {
    let (display, padding) = match layout {
        Layout::Flow => (Display::Block, [0.0; 4]),
        Layout::Free => (Display::Free, [0.0; 4]),
        Layout::Stack(s) => {
            let gap = number(s.gap, "a gap")?;
            let padding = padding_of(s.padding)?;
            let display = Display::Flex { direction: s.direction, wrap: s.wrap, justify: main_align(s.main), align: cross_align(s.cross), gap };
            (display, padding)
        }
        Layout::Grid(g) => {
            for t in &g.columns {
                if let Track::Fr(v) | Track::Px(v) = t {
                    number(*v, "a grid column")?;
                }
            }
            let gap = number(g.gap, "a gap")?;
            let padding = padding_of(g.padding)?;
            (Display::Grid { columns: g.columns.clone(), gap }, padding)
        }
    };
    let in_row = matches!(parent, Some(Layout::Stack(s)) if s.direction == Direction::Row);
    let in_column = matches!(parent, Some(Layout::Stack(s)) if s.direction == Direction::Column);
    // Across a column the items stretch unless the designer aligned them otherwise.
    let unstretched_in_column = matches!(parent, Some(Layout::Stack(s)) if s.direction == Direction::Column && cross_align(s.cross).is_some());
    let mut w = size(width, in_row, "width", "max-width")?;
    if let Size::Max(p) = w {
        if in_row {
            w = Size::RowMax(p);
        } else if replaced || unstretched_in_column {
            w = Size::FullMax(p);
        }
    }
    let h = size(height, in_column, "height", "max-height")?;
    Ok(Resolved { display, padding, width: w, height: h })
}

/// The inverse of [`resolve`]: the layout and the width and height that resolve to `r` inside a
/// parent with layout `parent`. `Err` names the part that `resolve` never makes in that place (a
/// `Grow` width outside a row, padding on normal flow).
///
/// Two layouts resolve alike and read back as one: a stack's `main` of `Stretch` is `Start`, and its
/// `cross` of `SpaceBetween` is `Stretch` (the browser's defaults, which write nothing). `unresolve`
/// doesn't know whether the element is replaced, so outside a row it reads `Max` and `FullMax` alike
/// as `Length::Max`.
pub fn unresolve(r: &Resolved, parent: Option<&Layout>) -> Result<(Layout, Length, Length), String> {
    let layout = match &r.display {
        Display::Block => {
            if r.padding.iter().any(|v| *v != 0.0) {
                return Err("padding needs a stack or a grid; normal flow has none".to_owned());
            }
            Layout::Flow
        }
        Display::Free => Layout::Free,
        Display::Flex { direction, wrap, justify, align, gap } => Layout::Stack(Stack {
            direction: *direction,
            gap: *gap,
            wrap: *wrap,
            padding: r.padding,
            main: justify.unwrap_or(Align::Start),
            cross: align.unwrap_or(Align::Stretch),
        }),
        Display::Grid { columns, gap } => Layout::Grid(Grid { columns: columns.clone(), gap: *gap, padding: r.padding }),
    };
    let in_row = matches!(parent, Some(Layout::Stack(s)) if s.direction == Direction::Row);
    let in_column = matches!(parent, Some(Layout::Stack(s)) if s.direction == Direction::Column);
    let width = unsize(r.width, in_row, true, "width")?;
    let height = unsize(r.height, in_column, false, "height")?;
    Ok((layout, width, height))
}

/// One size back to a length. `main_axis` is whether the parent's main axis runs along it.
fn unsize(s: Size, main_axis: bool, is_width: bool, prop: &str) -> Result<Length, String> {
    let wrong = |what: &str| Err(format!("{prop}: {what}"));
    match s {
        Size::Auto => Ok(Length::Auto),
        Size::Grow if main_axis => Ok(Length::Fill),
        Size::Grow => wrong("a flex-grow size only fits along the main axis of a stack"),
        Size::Full if !main_axis => Ok(Length::Fill),
        Size::Full => wrong("100% isn't how a size fills along the main axis of a stack (that is flex: 1 1 0)"),
        Size::Px(p) => Ok(Length::Px(p)),
        Size::Max(p) if !(is_width && main_axis) => Ok(Length::Max(p)),
        Size::Max(_) => wrong("a maximum along a row is written as flex: 0 1 <size>"),
        Size::RowMax(p) if is_width && main_axis => Ok(Length::Max(p)),
        Size::RowMax(_) => wrong("flex: 0 1 <size> only fits a width inside a row"),
        Size::FullMax(p) if is_width && !main_axis => Ok(Length::Max(p)),
        Size::FullMax(_) => wrong("100% with a maximum only fits a width outside a row"),
    }
}

/// True for an element the browser never stretches to fill its parent: an image.
pub fn is_replaced(tag: &Tag) -> bool {
    matches!(tag, Tag::Img { .. } | Tag::Video { load: webcraft_model::VideoLoad::Player, .. })
}

/// True for a code island.
pub fn is_island(tag: &Tag) -> bool {
    matches!(tag, Tag::Island { .. })
}

/// `Fill` grows only along the parent's main axis; across it, it is the full size.
fn size(len: Length, main_axis: bool, prop: &str, max: &str) -> Result<Size, StyleError> {
    Ok(match len {
        Length::Auto => Size::Auto,
        Length::Fill if main_axis => Size::Grow,
        Length::Fill => Size::Full,
        Length::Px(p) => Size::Px(number(p, prop)?),
        Length::Max(p) => Size::Max(number(p, max)?),
    })
}

/// Start and stretch along the main axis are the browser's default, so they are `None`.
pub fn main_align(a: Align) -> Option<Align> {
    match a {
        Align::Start | Align::Stretch => None,
        other => Some(other),
    }
}

/// Stretch and space-between across the main axis are the browser's default, so they are `None`.
pub fn cross_align(a: Align) -> Option<Align> {
    match a {
        Align::Stretch | Align::SpaceBetween => None,
        other => Some(other),
    }
}

fn padding_of(p: [f64; 4]) -> Result<[f64; 4], StyleError> {
    for v in p {
        number(v, "padding")?;
    }
    Ok(p)
}

/// The layout that applies at the widest breakpoint in `upto` that has an override for `el`, or the
/// element's own layout if none does. `upto` is the breakpoints at or below the width being looked at.
pub fn effective_layout<'a>(el: &'a Element, upto: &[Breakpoint]) -> &'a Layout {
    upto.iter().filter_map(|b| el.at.get(&b.id).and_then(|o| o.layout.as_ref())).next_back().unwrap_or(&el.layout)
}

/// The width that applies at the widest breakpoint in `upto` that has a width override for `el`.
pub fn effective_width(el: &Element, upto: &[Breakpoint]) -> Length {
    upto.iter().filter_map(|b| el.at.get(&b.id).and_then(|o| o.width)).next_back().unwrap_or(el.width)
}

/// The indent of a list's items, in CSS pixels. The browser's own is 40; the exported stylesheet and
/// the preview both use this one.
pub const LIST_INDENT: f64 = 24.0;

/// The height of a code island's box (`Tag::Island`) when it has none of its own, in CSS pixels: the
/// island is written verbatim, so the canvas has nothing to measure and draws it this tall.
pub const ISLAND_HEIGHT: f64 = 48.0;

/// The layout an island is laid out with, whatever its own says: a block. It holds no children, so
/// no other layout means anything.
pub const ISLAND_LAYOUT: Layout = Layout::Flow;

/// The height of a one-line field and of a list of choices with none of its own, in CSS pixels: a finger's (WCAG 2.5.5), in the exported
/// stylesheet and the preview.
pub const FIELD_HEIGHT: f64 = 44.0;
/// The height of a text area with none of its own: about seven lines.
pub const AREA_HEIGHT: f64 = 140.0;
/// The room between a field's edge and its text.
pub const FIELD_PADDING: f64 = 10.0;
/// The width and height of a checkbox and a radio button (WCAG 2.5.8).
pub const MARK_SIZE: f64 = 24.0;
/// A button's padding when it has none of its own, `[top and bottom, left and right]`.
pub const BUTTON_PADDING: [f64; 2] = [12.0, 18.0];

/// The line height as a multiple of the font size, in the exported stylesheet and the preview.
pub const LINE_HEIGHT: f64 = 1.2;

/// The font weight an element has when it sets none and inherits none: 700 for headings and
/// header cells (browsers draw them bold), 400 for everything else.
pub fn default_weight(tag: &Tag) -> u16 {
    match tag {
        Tag::Heading(_) | Tag::Th { .. } => 700,
        _ => 400,
    }
}

/// The font size an element has when it sets none, in CSS pixels: the headings' sizes (`h1` to `h6`,
/// a level outside 1 to 6 is the nearest one) and 16 for everything else.
pub fn default_font_size(tag: &Tag) -> f64 {
    match tag {
        Tag::Heading(level) => match (*level).clamp(1, 6) {
            1 => 32.0,
            2 => 24.0,
            3 => 18.72,
            4 => 16.0,
            5 => 13.28,
            _ => 10.72,
        },
        _ => 16.0,
    }
}
