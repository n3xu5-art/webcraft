//! Making what was read obey the content rules (WC-10a): the site the importer returns always
//! passes `webcraft_model::content_ok`.
//!
//! The elements are placed one by one in document order, each asked of the model's own check
//! ([`why_not_here`]), against the elements already placed:
//!
//! - an element the place it is in can't hold is moved out, to just after the element that
//!   couldn't hold it (or after the nearest one above that can hold it), as a browser moves a `div`
//!   out of a `p`; the elements it was moved out of are closed, so what comes after them in the
//!   file goes after the moved element too;
//! - a list item, table part or figure caption (what the page body itself refuses: it needs its
//!   own parent) outside that parent is left out, and what it holds stays in its place;
//! - except that an element in a list or a table row that isn't an item or a cell is first wrapped
//!   in a new `li` or `td`, so the list or row stays whole;
//! - a `details` that came without its first `summary` is given one;
//! - text on an element that holds none is left out; text of an element left out goes to what it
//!   was in, or into a new paragraph there, so it isn't lost.
//!
//! Each is listed in the report. Nothing here recurses, so a deep tree can't overflow the stack.

use webcraft_model::{Element, Place, Tag, may_have_text, tag_phrase, why_not_here};

use crate::report::Report;

/// An element that has been placed and is still taking children.
struct Frame {
    el: Element,
    /// The place of its children.
    inner: Place,
    id: u64,
}

enum Work {
    /// An element still to place, and its path in the tree as read (for the report).
    Enter(Box<Element>, Vec<usize>),
    /// The element placed as this frame is done.
    Exit(u64),
}

fn describe(el: &Element) -> String {
    let phrase = tag_phrase(&el.tag);
    if el.name.is_empty() { phrase.to_owned() } else { format!("{:?} ({phrase})", el.name) }
}

fn excerpt(text: &str) -> String {
    if text.chars().count() > 30 { format!("{}…", text.chars().take(30).collect::<String>()) } else { text.to_owned() }
}

fn attach(frames: &mut [Frame], out: &mut Vec<Element>, el: Element) {
    match frames.last_mut() {
        Some(f) => f.el.children.push(el),
        None => out.push(el),
    }
}

/// Whether the tag needs its own parent: what the page body refuses.
fn needs_parent(tag: &Tag) -> bool {
    !Place::body().holds(tag)
}

/// What the elements of a page become when every one of them is where it may be.
pub(crate) fn enforce(file: &str, roots: Vec<Element>, report: &mut Report) -> Vec<Element> {
    let mut out: Vec<Element> = Vec::new();
    let mut frames: Vec<Frame> = Vec::new();
    let mut work: Vec<Work> = roots.into_iter().enumerate().rev().map(|(i, el)| Work::Enter(Box::new(el), vec![i])).collect();
    let mut next_id = 0u64;
    while let Some(item) = work.pop() {
        let (mut el, path) = match item {
            Work::Exit(id) => {
                if frames.last().is_some_and(|f| f.id == id)
                    && let Some(f) = frames.pop()
                {
                    attach(&mut frames, &mut out, f.el);
                }
                continue;
            }
            Work::Enter(el, path) => (*el, path),
        };
        let mut kids = std::mem::take(&mut el.children);
        // A details starts with its summary, the label a reader sees; one that came without gets one, so what it
        // holds stays in it rather than being moved out.
        if el.tag == Tag::Details && kids.first().map(|k| &k.tag) != Some(&Tag::Summary) {
            report.add(
                file,
                &path,
                format!("{} has no summary", describe(&el)),
                "a details starts with its summary, the label a reader sees. One was added, called \"Details\"; give it the words you want."
                    .to_owned(),
            );
            kids.insert(0, Element::new(Tag::Summary, "").with_text("Details"));
        }
        let mut said = false;
        // Find where it goes: here, or after closing what can't hold it; or nowhere (left out).
        let keep = loop {
            let (inner, parent, before) = match frames.last() {
                Some(f) => (f.inner, Some(&f.el.tag), f.el.children.as_slice()),
                None => (Place::body(), None, out.as_slice()),
            };
            let Some(sentence) = why_not_here(&inner, parent, before, &el.name, &el.tag) else { break true };
            let held_by = parent.map_or("the page body", tag_phrase);
            // A list or a row keeps what it was given directly, in the item or cell it was missing;
            // not what is on its way out of something deeper.
            let wrapper = if said {
                None
            } else {
                match parent {
                    Some(Tag::Ul | Tag::Ol) => Some(Tag::Li),
                    Some(Tag::Tr) => Some(Tag::Td),
                    _ => None,
                }
            };
            if let Some(wrap) = wrapper
                && why_not_here(&inner, parent, before, "", &wrap).is_none()
                && inner.inside(&wrap).holds(&el.tag)
            {
                report.add(
                    file,
                    &path,
                    format!("{} inside {held_by}", describe(&el)),
                    format!("{sentence}. It was put in {} of its own.", tag_phrase(&wrap)),
                );
                let wrap_inner = inner.inside(&wrap);
                next_id = next_id.saturating_add(1);
                frames.push(Frame { el: Element::new(wrap, ""), inner: wrap_inner, id: next_id });
                work.push(Work::Exit(next_id));
                continue;
            }
            let what = format!("{} inside {held_by}", describe(&el));
            if needs_parent(&el.tag) || frames.is_empty() {
                report.add(file, &path, what, format!("{sentence}. It was left out and what it holds was kept in its place."));
                break false;
            }
            if !said {
                said = true;
                report.add(file, &path, what, format!("{sentence}. It was moved out of {held_by}."));
            }
            if let Some(f) = frames.pop() {
                attach(&mut frames, &mut out, f.el);
            }
        };
        if let Some(text) = el.text.as_deref()
            && !keep
        {
            // Its text goes to what it was left out of, when that is empty and can hold text.
            let (what, why) = (format!("the text {:?} of {}", excerpt(text), describe(&el)), "what it was in can't hold it".to_owned());
            let here = frames.last().map_or(Place::body(), |f| f.inner);
            let parent = frames.last().map(|f| &f.el.tag);
            let before = frames.last().map_or(out.as_slice(), |f| f.el.children.as_slice());
            let paragraph_fits = why_not_here(&here, parent, before, "", &Tag::P).is_none();
            match frames.last_mut() {
                Some(f) if may_have_text(&f.el.tag) && f.el.children.is_empty() => {
                    f.el.text = Some(match f.el.text.take() {
                        Some(own) => format!("{own} {text}"),
                        None => text.to_owned(),
                    });
                }
                // Otherwise in a paragraph of its own, where one may go.
                _ if paragraph_fits => attach(&mut frames, &mut out, Element::new(Tag::P, "").with_text(text)),
                _ => report.add(file, &path, what, why),
            }
        } else if el.text.is_some() && !may_have_text(&el.tag) {
            let text = el.text.take().unwrap_or_default();
            let what = format!("the text {:?} of {}", excerpt(&text), describe(&el));
            report.add(file, &path, what, format!("{} holds only elements, so its text wasn't kept", tag_phrase(&el.tag)));
        }
        if keep {
            let inner = frames.last().map_or(Place::body(), |f| f.inner).inside(&el.tag);
            next_id = next_id.saturating_add(1);
            frames.push(Frame { el, inner, id: next_id });
            work.push(Work::Exit(next_id));
        }
        for (i, kid) in kids.into_iter().enumerate().rev() {
            let mut p = path.clone();
            p.push(i);
            work.push(Work::Enter(Box::new(kid), p));
        }
    }
    while let Some(f) = frames.pop() {
        attach(&mut frames, &mut out, f.el);
    }
    out
}
