//! Warnings a designer should see about a site. They don't stop export: a page with a problem is
//! still written, as the designer drew it.
//!
//! The checks walk each page in document order (an element before its children), skipping
//! elements deeper than [`MAX_DEPTH`] the same way export does. Per page, `NoMain` comes first,
//! then `NoH1` or `SeveralH1`, then the rest in document order.

use webcraft_model::{Alt, Element, Page, Site, Tag};

use crate::MAX_DEPTH;

/// One thing on a page that a designer should look at. `page` is the page's slug.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The page has no `main` element.
    NoMain { page: String },
    /// The page has no `h1` heading.
    NoH1 { page: String },
    /// The page has more than one `h1` heading. It is reported once, however many there are.
    SeveralH1 { page: String },
    /// A heading is more than one level deeper than the heading before it (an `h2` then an `h4`).
    SkippedHeading { page: String, from: u8, to: u8 },
    /// A link with no text and no image with alt text inside it.
    EmptyLink { page: String },
    /// A button with no text inside it. Images don't count here.
    EmptyButton { page: String },
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::NoMain { page } => write!(f, "page {page:?} has no main element"),
            Problem::NoH1 { page } => write!(f, "page {page:?} has no h1 heading"),
            Problem::SeveralH1 { page } => write!(f, "page {page:?} has more than one h1 heading"),
            Problem::SkippedHeading { page, from, to } => {
                write!(f, "page {page:?} goes from an h{from} to an h{to}, skipping a level")
            }
            Problem::EmptyLink { page } => write!(f, "page {page:?} has a link with no text and no image alt text"),
            Problem::EmptyButton { page } => write!(f, "page {page:?} has a button with no text"),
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
    let mut walk = Walk { page: &page.slug, mains: 0, h1s: 0, previous: None, found: Vec::new() };
    for el in &page.body {
        walk.element(el, 1);
    }
    if walk.mains == 0 {
        out.push(Problem::NoMain { page: page.slug.clone() });
    }
    match walk.h1s {
        0 => out.push(Problem::NoH1 { page: page.slug.clone() }),
        1 => {}
        _ => out.push(Problem::SeveralH1 { page: page.slug.clone() }),
    }
    out.append(&mut walk.found);
}

/// The state of one page's walk.
struct Walk<'a> {
    page: &'a str,
    mains: usize,
    h1s: usize,
    /// The level of the last heading seen, clamped to 1–6.
    previous: Option<u8>,
    found: Vec<Problem>,
}

impl Walk<'_> {
    /// Visits `el` at `depth` (body children are at depth 1), then its children.
    fn element(&mut self, el: &Element, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match &el.tag {
            Tag::Main => self.mains = self.mains.saturating_add(1),
            Tag::Heading(level) => {
                let level = (*level).clamp(1, 6);
                if level == 1 {
                    self.h1s = self.h1s.saturating_add(1);
                }
                match self.previous {
                    Some(from) if level > from.saturating_add(1) => {
                        self.found.push(Problem::SkippedHeading { page: self.page.to_owned(), from, to: level });
                    }
                    _ => {}
                }
                self.previous = Some(level);
            }
            Tag::A { .. } if !has_name(el, true, depth) => {
                self.found.push(Problem::EmptyLink { page: self.page.to_owned() });
            }
            Tag::Button if !has_name(el, false, depth) => {
                self.found.push(Problem::EmptyButton { page: self.page.to_owned() });
            }
            _ => {}
        }
        for child in &el.children {
            self.element(child, depth.saturating_add(1));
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
