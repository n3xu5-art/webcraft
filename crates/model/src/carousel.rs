//! Carousels (issue #206, `docs/design.md` §36.3): slides seen one at a time, moved by the visitor and never by themselves. A
//! [`Tag::Carousel`]'s text is its label, which is spoken and never drawn; its children are the slides. Where one may stand (not
//! in a link or button, not in another carousel) is the content model's rule (`crate::content`); what this module judges is the
//! label and the number of slides.

use crate::{Element, Site, Tag};

/// The fewest slides a carousel has: one slide is a box, not a carousel.
pub const MIN_SLIDES: usize = 2;
/// The most slides a carousel has: past this, a list or a page of its own serves readers better.
pub const MAX_SLIDES: usize = 30;
/// The longest a carousel's label may be, in characters.
pub const MAX_CAROUSEL_LABEL_CHARS: usize = 200;

/// Whether any page of the site holds a carousel: what file version 2 and `carousel.js` depend on.
pub fn has_carousel(site: &Site) -> bool {
    site.pages.iter().any(|p| {
        let mut found = false;
        each(&p.body, |el| found |= el.tag == Tag::Carousel);
        found
    })
}

/// Why one carousel can't be used, or `None` if it can. `el` is taken to be a carousel.
pub fn carousel_error(el: &Element) -> Option<String> {
    let label = el.text.as_deref().map(str::trim).unwrap_or("");
    if label.is_empty() {
        return Some("a carousel needs a label, which screen readers say before its slides".to_owned());
    }
    if label.chars().count() > MAX_CAROUSEL_LABEL_CHARS {
        return Some(format!("a carousel's label is at most {MAX_CAROUSEL_LABEL_CHARS} characters"));
    }
    let n = el.children.len();
    if n < MIN_SLIDES {
        return Some(format!("a carousel has at least {MIN_SLIDES} slides; with fewer, remove the carousel and keep what it held"));
    }
    if n > MAX_SLIDES {
        return Some(format!("a carousel has at most {MAX_SLIDES} slides; past that, a list or a page of its own serves readers better"));
    }
    None
}

/// Checks every carousel of a site; the first break is returned as a sentence naming the page and the carousel. `file` applies this
/// to every site it reads or writes, `edit` to every command and `export` before it writes.
pub fn carousel_ok(site: &Site) -> Result<(), String> {
    for page in &site.pages {
        let mut first: Option<String> = None;
        each(&page.body, |el| {
            if first.is_none()
                && el.tag == Tag::Carousel
                && let Some(why) = carousel_error(el)
            {
                let name = if el.name.is_empty() { "a carousel" } else { el.name.as_str() };
                first = Some(format!("{name:?} on page {:?}: {why}", page.slug));
            }
        });
        if let Some(e) = first {
            return Err(e);
        }
    }
    Ok(())
}

/// Each element of `body`, in document order, with an explicit stack so a deep tree can't overflow the call stack.
fn each<'a>(body: &'a [Element], mut f: impl FnMut(&'a Element)) {
    let mut todo: Vec<&Element> = body.iter().rev().collect();
    while let Some(el) = todo.pop() {
        f(el);
        todo.extend(el.children.iter().rev());
    }
}
