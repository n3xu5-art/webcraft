//! The rule for drawn elements. It lives here, once: `file` applies it to every site it reads or
//! writes, and `edit` applies it to every command, so a drawing that breaks it never gets in.
//!
//! The rule: a child has `drawn` exactly when its parent's layout is [`Layout::Free`]; every drawn
//! rectangle is finite, with `w` and `h` above 0 and every value within [`MAX_DRAWN`]; `Free`
//! never appears in an [`Overrides`](crate::Overrides), and an element whose layout is `Free` has
//! no layout overrides.

use std::fmt;

use crate::{Element, Layout, Rect, Site};

/// The largest absolute value any part of a drawn rectangle may have, in CSS pixels.
pub const MAX_DRAWN: f64 = 100_000.0;

/// Which part of the rule a site breaks, and where. Each is a sentence naming the page and the
/// element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawingError {
    /// The element has a `drawn` rectangle but its parent isn't `Free`.
    DrawnOutsideDrawing { page: String, element: String },
    /// The parent is `Free` but the element has no `drawn` rectangle.
    NotDrawn { page: String, element: String },
    /// The element's rectangle isn't finite, is empty, or is out of range.
    BadRect { page: String, element: String },
    /// `Free` is the layout of a breakpoint override of the element.
    FreeOverride { page: String, element: String },
    /// The element is `Free` and also has a layout override.
    FreeWithOverrides { page: String, element: String },
}

impl fmt::Display for DrawingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DrawingError::DrawnOutsideDrawing { page, element } => {
                write!(f, "{element:?} on page {page:?} is drawn but its parent isn't a drawing")
            }
            DrawingError::NotDrawn { page, element } => {
                write!(f, "{element:?} on page {page:?} is inside a drawing but has no drawn rectangle")
            }
            DrawingError::BadRect { page, element } => {
                write!(f, "{element:?} on page {page:?} has a drawn rectangle that isn't a size above 0 with every value within {MAX_DRAWN} pixels")
            }
            DrawingError::FreeOverride { page, element } => {
                write!(f, "{element:?} on page {page:?} has a breakpoint layout that is a drawing, which only an element's own layout can be")
            }
            DrawingError::FreeWithOverrides { page, element } => {
                write!(f, "{element:?} on page {page:?} is a drawing but also has a layout at a breakpoint")
            }
        }
    }
}

impl std::error::Error for DrawingError {}

/// Whether a drawn rectangle is allowed: finite, `w` and `h` above 0, every value within
/// [`MAX_DRAWN`].
pub fn rect_ok(r: &Rect) -> bool {
    let within = |v: f64| v.is_finite() && v.abs() <= MAX_DRAWN;
    within(r.x) && within(r.y) && within(r.w) && within(r.h) && r.w > 0.0 && r.h > 0.0
}

/// The rule for one element, not its children: `parent_free` says whether its parent's layout is
/// `Free`. `page` is the page's name, for the sentence.
pub fn element_drawing_ok(page: &str, el: &Element, parent_free: bool) -> Result<(), DrawingError> {
    let err = |make: fn(String, String) -> DrawingError| make(page.to_owned(), el.name.clone());
    match (&el.drawn, parent_free) {
        (Some(_), false) => return Err(err(|page, element| DrawingError::DrawnOutsideDrawing { page, element })),
        (None, true) => return Err(err(|page, element| DrawingError::NotDrawn { page, element })),
        (Some(r), true) if !rect_ok(r) => return Err(err(|page, element| DrawingError::BadRect { page, element })),
        _ => {}
    }
    if el.at.values().any(|o| o.layout == Some(Layout::Free)) {
        return Err(err(|page, element| DrawingError::FreeOverride { page, element }));
    }
    if el.layout == Layout::Free && el.at.values().any(|o| o.layout.is_some()) {
        return Err(err(|page, element| DrawingError::FreeWithOverrides { page, element }));
    }
    Ok(())
}

/// Checks the whole rule on a site, page by page in document order (an element before its
/// children); the first break is returned. Walks with its own stack, so a deep tree can't overflow
/// the call stack.
pub fn drawing_ok(site: &Site) -> Result<(), DrawingError> {
    for page in &site.pages {
        let mut todo: Vec<(&Element, bool)> = page.body.iter().rev().map(|el| (el, false)).collect();
        while let Some((el, parent_free)) = todo.pop() {
            element_drawing_ok(&page.slug, el, parent_free)?;
            let free = el.layout == Layout::Free;
            todo.extend(el.children.iter().rev().map(|child| (child, free)));
        }
    }
    Ok(())
}
