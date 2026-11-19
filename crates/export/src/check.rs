//! Warnings a designer should see about a site. They don't stop export: a page with a problem is
//! still written, as the designer drew it.
//!
//! The checks walk each page in document order (an element before its children), skipping
//! elements deeper than [`MAX_DEPTH`] the same way export does. Per page, `NoMain` comes first,
//! then `NoH1` or `SeveralH1`, then the rest in document order.

use webcraft_model::{Alt, Element, Layout, Page, Site, Tag};

use crate::MAX_DEPTH;

/// One thing on a page that a designer should look at. `page` is the page's slug. `path` is the
/// element's place on its page, as in `webcraft-edit`: child indices from the page body down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The page has no `main` element.
    NoMain { page: String },
    /// The page has no `h1` heading.
    NoH1 { page: String },
    /// The page has more than one `h1` heading. It is reported once, however many there are; `path`
    /// is the second `h1`.
    SeveralH1 { page: String, path: Vec<usize> },
    /// A heading is more than one level deeper than the heading before it (an `h2` then an `h4`).
    SkippedHeading { page: String, path: Vec<usize>, from: u8, to: u8 },
    /// A link with no text and no image with alt text inside it.
    EmptyLink { page: String, path: Vec<usize> },
    /// A button with no text inside it. Images don't count here.
    EmptyButton { page: String, path: Vec<usize> },
    /// An element is a drawing (`Free`) that hasn't been laid out. One per such element; `path` is
    /// the drawing itself.
    NotLaidOut { page: String, path: Vec<usize> },
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::NoMain { page } => write!(f, "page {page:?} has no main element"),
            Problem::NoH1 { page } => write!(f, "page {page:?} has no h1 heading"),
            Problem::SeveralH1 { page, .. } => write!(f, "page {page:?} has more than one h1 heading"),
            Problem::SkippedHeading { page, from, to, .. } => {
                write!(f, "page {page:?} goes from an h{from} to an h{to}, skipping a level")
            }
            Problem::EmptyLink { page, .. } => write!(f, "page {page:?} has a link with no text and no image alt text"),
            Problem::EmptyButton { page, .. } => write!(f, "page {page:?} has a button with no text"),
            Problem::NotLaidOut { page, .. } => write!(f, "page {page:?} has a drawing that isn't laid out yet"),
        }
    }
}

/// Every problem in the site, page by page.
pub fn check(site: &Site) -> Vec<Problem> {
    let mut out = Vec::new();
    for page in &site.pages {
        check_page(page, &mut out);
    }
    out
}

fn check_page(page: &Page, out: &mut Vec<Problem>) {
    let mut walk = Walk { page: &page.slug, mains: 0, h1s: 0, second_h1: None, previous: None, found: Vec::new() };
    let mut path = Vec::new();
    for (index, el) in page.body.iter().enumerate() {
        path.push(index);
        walk.element(el, 1, &mut path);
        path.pop();
    }
    if walk.mains == 0 {
        out.push(Problem::NoMain { page: page.slug.clone() });
    }
    match walk.h1s {
        0 => out.push(Problem::NoH1 { page: page.slug.clone() }),
        1 => {}
        _ => out.push(Problem::SeveralH1 { page: page.slug.clone(), path: walk.second_h1.take().unwrap_or_default() }),
    }
    out.append(&mut walk.found);
}

/// The state of one page's walk.
struct Walk<'a> {
    page: &'a str,
    mains: usize,
    h1s: usize,
    /// The path of the second `h1`, once seen.
    second_h1: Option<Vec<usize>>,
    /// The level of the last heading seen, clamped to 1–6.
    previous: Option<u8>,
    found: Vec<Problem>,
}

impl Walk<'_> {
    /// Visits `el` (at `path`) at `depth` (body children are at depth 1), then its children.
    fn element(&mut self, el: &Element, depth: usize, path: &mut Vec<usize>) {
        if depth > MAX_DEPTH {
            return;
        }
        if el.layout == Layout::Free {
            self.found.push(Problem::NotLaidOut { page: self.page.to_owned(), path: path.clone() });
        }
        match &el.tag {
            Tag::Main => self.mains = self.mains.saturating_add(1),
            Tag::Heading(level) => {
                let level = (*level).clamp(1, 6);
                if level == 1 {
                    self.h1s = self.h1s.saturating_add(1);
                    if self.h1s == 2 {
                        self.second_h1 = Some(path.clone());
                    }
                }
                match self.previous {
                    Some(from) if level > from.saturating_add(1) => {
                        self.found.push(Problem::SkippedHeading { page: self.page.to_owned(), path: path.clone(), from, to: level });
                    }
                    _ => {}
                }
                self.previous = Some(level);
            }
            Tag::A { .. } if !has_name(el, true, depth) => {
                self.found.push(Problem::EmptyLink { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Button if !has_name(el, false, depth) => {
                self.found.push(Problem::EmptyButton { page: self.page.to_owned(), path: path.clone() });
            }
            _ => {}
        }
        for (index, child) in el.children.iter().enumerate() {
            path.push(index);
            self.element(child, depth.saturating_add(1), path);
            path.pop();
        }
    }
}

/// Whether `el` or anything inside it (up to [`MAX_DEPTH`]) has text, or an image with alt text
/// when `images` is true.
fn has_name(el: &Element, images: bool, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    if el.text.as_deref().is_some_and(|t| !t.trim().is_empty()) {
        return true;
    }
    match &el.tag {
        Tag::Img { alt: Alt::Text(t), .. } if images && !t.trim().is_empty() => return true,
        _ => {}
    }
    el.children.iter().any(|child| has_name(child, images, depth.saturating_add(1)))
}
