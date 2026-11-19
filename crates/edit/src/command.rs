//! Every change to a site, as data. Each command carries everything it needs. Element commands
//! act on the open page.

use webcraft_model::{Breakpoint, Element, Layout, Length, Overrides, Page, Style, Tag};

use crate::ElementPath;

/// A change to the site. Commands are short-lived (one is built, applied and dropped), so the size of
/// the largest variant does not matter; boxing `Element` would make every caller wrap it.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Inserts `element` into the children of `parent` at `index` (`index` may equal the number
    /// of children, to append). `parent` may be `[]`, the page body.
    Add {
        parent: ElementPath,
        index: usize,
        element: Element,
    },
    /// Removes the element and everything in it.
    Delete {
        path: ElementPath,
    },
    /// Inserts a copy of the element right after the original.
    Duplicate {
        path: ElementPath,
    },
    /// Moves the element into `parent` at `index`. `index` is the position in the parent's
    /// children after the element has left its old place. `parent` is given as the page is
    /// before the move. Refused when `parent` is `path` or inside it.
    Move {
        path: ElementPath,
        parent: ElementPath,
        index: usize,
    },
    SetTag {
        path: ElementPath,
        tag: Tag,
    },
    /// `group` ties together the edits of one typing session: see [`crate::Document::apply`].
    SetName {
        path: ElementPath,
        name: String,
        group: Option<u64>,
    },
    SetText {
        path: ElementPath,
        text: Option<String>,
        group: Option<u64>,
    },
    SetLayout {
        path: ElementPath,
        layout: Layout,
    },
    SetWidth {
        path: ElementPath,
        length: Length,
    },
    SetHeight {
        path: ElementPath,
        length: Length,
    },
    SetStyle {
        path: ElementPath,
        style: Style,
    },
    /// Sets the element's overrides at a breakpoint, or clears them with `None`.
    SetOverride {
        path: ElementPath,
        breakpoint: String,
        overrides: Option<Overrides>,
    },
    /// Inserts a page at `index` (`index` may equal the number of pages).
    AddPage {
        index: usize,
        page: Page,
    },
    EditPage {
        index: usize,
        slug: String,
        title: String,
    },
    RemovePage {
        index: usize,
    },
    /// Moves a page so that it ends up at index `to`.
    MovePage {
        from: usize,
        to: usize,
    },
    AddBreakpoint {
        breakpoint: Breakpoint,
    },
    /// Changes the width of a breakpoint. Its id stays the same.
    EditBreakpoint {
        id: String,
        min_width: f64,
    },
    RemoveBreakpoint {
        id: String,
    },
    /// Sets the site's name and its language tag.
    EditSite {
        name: String,
        lang: String,
    },
}
