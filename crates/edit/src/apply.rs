//! Applying a command: every check first, then the change, then the undo step.

use webcraft_export::MAX_DEPTH;
use webcraft_model::{Element, Href, Site, Tag};

use crate::command::Command;
use crate::path::{at, children_of, children_of_mut, missing, slot_mut};
use crate::{Document, EditError, ElementPath};

/// The kind of a typing command, for merging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    Name,
}

/// A typing command that the next one may merge with: its kind, its path and its group.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Typing {
    pub(crate) kind: Kind,
    pub(crate) path: ElementPath,
    pub(crate) group: u64,
}

impl Document {
    /// Applies a command to the open page, or refuses it and changes nothing.
    ///
    /// On success the document is dirty and its revision goes up. Unless the command merges with
    /// the one before (a `SetText` or `SetName` with the same group, path and kind), a snapshot of
    /// the site is kept first, so one undo step takes back one command.
    pub fn apply(&mut self, command: Command) -> Result<(), EditError> {
        validate(self, &command)?;
        let typing = typing_of(&command);
        let merge = typing.is_some() && typing == self.typed;
        let before = self.snapshot();
        if let Err(err) = perform(self, command) {
            // Checks run first, so this should not happen. If it does, nothing is left half changed.
            self.put(before);
            return Err(err);
        }
        if !merge {
            self.push_undo(before);
        }
        self.redo.clear();
        self.typed = typing;
        self.changed();
        Ok(())
    }
}

fn typing_of(command: &Command) -> Option<Typing> {
    match command {
        Command::SetText { path, group: Some(group), .. } => Some(Typing { kind: Kind::Text, path: path.clone(), group: *group }),
        Command::SetName { path, group: Some(group), .. } => Some(Typing { kind: Kind::Name, path: path.clone(), group: *group }),
        _ => None,
    }
}

/// Every check a command can fail. Nothing is changed here.
fn validate(doc: &Document, command: &Command) -> Result<(), EditError> {
    match command {
        Command::Add { parent, index, .. } => {
            let children = children_of(doc.body()?, parent).ok_or_else(|| missing(parent))?;
            position(*index, children.len())
        }
        Command::Delete { path }
        | Command::Duplicate { path }
        | Command::SetTag { path, .. }
        | Command::SetName { path, .. }
        | Command::SetText { path, .. }
        | Command::SetLayout { path, .. }
        | Command::SetWidth { path, .. }
        | Command::SetHeight { path, .. }
        | Command::SetStyle { path, .. } => element_exists(doc, path),
        Command::Move { path, parent, index } => {
            element_exists(doc, path)?;
            if parent.starts_with(path) {
                return Err(EditError::MoveIntoItself);
            }
            let children = children_of(doc.body()?, parent).ok_or_else(|| missing(parent))?;
            // The element leaves its old place first, so a parent that is that same list has one
            // child fewer by the time `index` is used.
            let (_, old_parents) = path.split_last().ok_or(EditError::BodyPath)?;
            let leaves = usize::from(parent.as_slice() == old_parents);
            position(*index, children.len().saturating_sub(leaves))
        }
        Command::SetOverride { path, breakpoint, .. } => {
            element_exists(doc, path)?;
            breakpoint_exists(&doc.site, breakpoint)
        }
        Command::AddPage { index, page } => {
            position(*index, doc.site.pages.len())?;
            slug_free(&doc.site, &page.slug, None)
        }
        Command::EditPage { index, slug, .. } => {
            page_exists(&doc.site, *index)?;
            slug_free(&doc.site, slug, Some(*index))
        }
        Command::RemovePage { index } => {
            page_exists(&doc.site, *index)?;
            if doc.site.pages.len() <= 1 {
                return Err(EditError::LastPage);
            }
            let slug = doc.site.pages.get(*index).map(|p| p.slug.clone()).unwrap_or_default();
            match first_link_to(&doc.site, &slug, *index) {
                Some((element, from)) => Err(EditError::Linked { page: slug, element, from }),
                None => Ok(()),
            }
        }
        Command::MovePage { from, to } => {
            page_exists(&doc.site, *from)?;
            page_exists(&doc.site, *to)
        }
        Command::AddBreakpoint { breakpoint } => {
            if !valid_slug(&breakpoint.id) {
                return Err(EditError::BadBreakpointId(breakpoint.id.clone()));
            }
            if doc.site.breakpoints.iter().any(|b| b.id == breakpoint.id) {
                return Err(EditError::BreakpointExists(breakpoint.id.clone()));
            }
            width_ok(breakpoint.min_width)
        }
        Command::EditBreakpoint { id, min_width } => {
            breakpoint_exists(&doc.site, id)?;
            width_ok(*min_width)
        }
        Command::EditSite { name, lang } => {
            if name.trim().is_empty() {
                return Err(EditError::EmptySiteName);
            }
            if !valid_language(lang) {
                return Err(EditError::BadLanguage(lang.clone()));
            }
            Ok(())
        }
        Command::RemoveBreakpoint { id } => {
            breakpoint_exists(&doc.site, id)?;
            match first_override(&doc.site, id) {
                Some((element, page)) => Err(EditError::Overridden { breakpoint: id.clone(), element, page }),
                None => Ok(()),
            }
        }
    }
}

/// The change itself. Called only after `validate` has passed; it still checks each index it
/// uses, so it never panics.
fn perform(doc: &mut Document, command: Command) -> Result<(), EditError> {
    match command {
        Command::Add { parent, index, element } => {
            let children = children_of_mut(doc.body_mut()?, &parent).ok_or_else(|| missing(&parent))?;
            position(index, children.len())?;
            children.insert(index, element);
            let mut path = parent;
            path.push(index);
            doc.selection = Some(path);
        }
        Command::Delete { path } => {
            let (children, index) = slot_mut(doc.body_mut()?, &path).ok_or_else(|| missing(&path))?;
            children.remove(index);
            doc.selection = parent_of(&path);
        }
        Command::Duplicate { path } => {
            let (children, index) = slot_mut(doc.body_mut()?, &path).ok_or_else(|| missing(&path))?;
            let copy = children.get(index).cloned().ok_or_else(|| missing(&path))?;
            children.insert(index.saturating_add(1), copy);
            let mut copy_path = path;
            if let Some(last) = copy_path.last_mut() {
                *last = last.saturating_add(1);
            }
            doc.selection = Some(copy_path);
        }
        Command::Move { path, parent, index } => {
            let (old, old_index) = slot_mut(doc.body_mut()?, &path).ok_or_else(|| missing(&path))?;
            let moved = old.remove(old_index);
            let mut target = after_removal(&parent, &path);
            let children = children_of_mut(doc.body_mut()?, &target).ok_or_else(|| missing(&parent))?;
            position(index, children.len())?;
            children.insert(index, moved);
            target.push(index);
            doc.selection = Some(target);
        }
        Command::SetTag { path, tag } => {
            doc.element_mut(&path)?.tag = tag;
        }
        Command::SetName { path, name, .. } => {
            doc.element_mut(&path)?.name = name;
        }
        Command::SetText { path, text, .. } => {
            doc.element_mut(&path)?.text = text;
        }
        Command::SetLayout { path, layout } => {
            doc.element_mut(&path)?.layout = layout;
        }
        Command::SetWidth { path, length } => {
            doc.element_mut(&path)?.width = length;
        }
        Command::SetHeight { path, length } => {
            doc.element_mut(&path)?.height = length;
        }
        Command::SetStyle { path, style } => {
            doc.element_mut(&path)?.style = style;
        }
        Command::SetOverride { path, breakpoint, overrides } => {
            let element = doc.element_mut(&path)?;
            match overrides {
                Some(overrides) => {
                    element.at.insert(breakpoint, overrides);
                }
                None => {
                    element.at.remove(&breakpoint);
                }
            }
        }
        Command::AddPage { index, page } => {
            position(index, doc.site.pages.len())?;
            doc.site.pages.insert(index, page);
            if index <= doc.page {
                doc.page = doc.page.saturating_add(1);
            }
        }
        Command::EditPage { index, slug, title } => {
            let page = doc.site.pages.get_mut(index).ok_or(EditError::NoPage(index))?;
            let old = std::mem::replace(&mut page.slug, slug.clone());
            page.title = title;
            // Links to the page follow it to its new name, in the same undo step.
            if old != slug {
                for page in &mut doc.site.pages {
                    relink(&mut page.body, &old, &slug, 1);
                }
            }
        }
        Command::RemovePage { index } => {
            page_exists(&doc.site, index)?;
            doc.site.pages.remove(index);
            match index.cmp(&doc.page) {
                std::cmp::Ordering::Less => doc.page = doc.page.saturating_sub(1),
                std::cmp::Ordering::Equal => {
                    // The page before the removed one opens, or the first page if there is none.
                    doc.page = index.saturating_sub(1);
                    doc.selection = None;
                }
                std::cmp::Ordering::Greater => {}
            }
        }
        Command::MovePage { from, to } => {
            page_exists(&doc.site, from)?;
            page_exists(&doc.site, to)?;
            let page = doc.site.pages.remove(from);
            doc.site.pages.insert(to, page);
            doc.page = moved_index(doc.page, from, to);
        }
        Command::AddBreakpoint { breakpoint } => {
            doc.site.breakpoints.push(breakpoint);
        }
        Command::EditBreakpoint { id, min_width } => {
            let breakpoint = doc.site.breakpoints.iter_mut().find(|b| b.id == id).ok_or_else(|| EditError::NoBreakpoint(id.clone()))?;
            breakpoint.min_width = min_width;
        }
        Command::EditSite { name, lang } => {
            doc.site.name = name;
            doc.site.lang = lang;
        }
        Command::RemoveBreakpoint { id } => {
            let index = doc.site.breakpoints.iter().position(|b| b.id == id).ok_or_else(|| EditError::NoBreakpoint(id.clone()))?;
            doc.site.breakpoints.remove(index);
        }
    }
    Ok(())
}

/// The path of a parent once the element at `path` has left its place. Only a sibling that comes
/// after the element, on the element's own level, moves; everything else is unchanged.
fn after_removal(parent: &[usize], path: &[usize]) -> ElementPath {
    let mut out = parent.to_vec();
    if let Some((last, shared)) = path.split_last() {
        let inside = parent.starts_with(shared);
        match out.get_mut(shared.len()) {
            Some(here) if inside && *here > *last => *here -= 1,
            _ => {}
        }
    }
    out
}

/// The index of a page after the page at `from` has moved to `to`.
fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        return to;
    }
    let without = if index > from { index - 1 } else { index };
    if without >= to { without + 1 } else { without }
}

/// The parent of the element at `path`, or `None` when it is on the page body's top level.
fn parent_of(path: &[usize]) -> Option<ElementPath> {
    let (_, parents) = path.split_last()?;
    (!parents.is_empty()).then(|| parents.to_vec())
}

fn element_exists(doc: &Document, path: &[usize]) -> Result<(), EditError> {
    at(doc.body()?, path).map(|_| ()).ok_or_else(|| missing(path))
}

/// `index` may be the length itself, which means "at the end".
fn position(index: usize, len: usize) -> Result<(), EditError> {
    if index <= len { Ok(()) } else { Err(EditError::NoPosition { index, len }) }
}

fn page_exists(site: &Site, index: usize) -> Result<(), EditError> {
    if index < site.pages.len() { Ok(()) } else { Err(EditError::NoPage(index)) }
}

fn breakpoint_exists(site: &Site, id: &str) -> Result<(), EditError> {
    if site.breakpoints.iter().any(|b| b.id == id) { Ok(()) } else { Err(EditError::NoBreakpoint(id.to_owned())) }
}

fn width_ok(min_width: f64) -> Result<(), EditError> {
    if min_width.is_finite() && min_width >= 0.0 { Ok(()) } else { Err(EditError::BadWidth) }
}

/// The page name rule: non-empty, and only `a-z`, `0-9` and `-`. The same rule `export` applies,
/// and the one breakpoint ids follow.
pub fn valid_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A plausible BCP 47 language tag: 2 to 35 characters, ASCII letters, digits and `-`, starting
/// with a letter, no `--`, not ending with `-`; and the way real tags are built: a language of 2
/// or 3 letters first (`en`, `fil`), then subtags of 1 to 8 letters or digits (`CA`, `Hant`,
/// `1996`). So `english` is not a tag.
pub fn valid_language(lang: &str) -> bool {
    let shaped = (2..=35).contains(&lang.len())
        && lang.starts_with(|c: char| c.is_ascii_alphabetic())
        && !lang.ends_with('-')
        && !lang.contains("--")
        && lang.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let mut subtags = lang.split('-');
    let language = subtags.next().unwrap_or_default();
    shaped && matches!(language.len(), 2 | 3) && language.bytes().all(|b| b.is_ascii_alphabetic()) && subtags.all(|s| s.len() <= 8)
}

/// Whether `slug` is a valid name and no page other than `except` already has it.
fn slug_free(site: &Site, slug: &str, except: Option<usize>) -> Result<(), EditError> {
    if !valid_slug(slug) {
        return Err(EditError::BadSlug(slug.to_owned()));
    }
    let taken = site.pages.iter().enumerate().any(|(index, page)| page.slug == slug && Some(index) != except);
    if taken { Err(EditError::DuplicateSlug(slug.to_owned())) } else { Ok(()) }
}

/// The first element, in document order, that overrides the breakpoint: its name and its page's
/// slug. Walks at most [`MAX_DEPTH`] levels, as `export` does.
fn first_override(site: &Site, id: &str) -> Option<(String, String)> {
    site.pages.iter().find_map(|page| overrider(&page.body, id, 1).map(|name| (name, page.slug.clone())))
}

fn overrider(elements: &[Element], id: &str, depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    elements.iter().find_map(|el| if el.at.contains_key(id) { Some(el.name.clone()) } else { overrider(&el.children, id, depth.saturating_add(1)) })
}

/// Points every link to page `old` at page `new`, at most [`MAX_DEPTH`] levels down (deeper
/// elements are refused by export anyway).
fn relink(elements: &mut [Element], old: &str, new: &str, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for el in elements {
        if let Tag::A { href: Href::Page(slug) } = &mut el.tag
            && slug == old
        {
            *slug = new.to_owned();
        }
        relink(&mut el.children, old, new, depth.saturating_add(1));
    }
}

/// The first element on a page other than `except` that links to page `slug`: its name and its
/// page's slug. A page's links to itself go with it.
fn first_link_to(site: &Site, slug: &str, except: usize) -> Option<(String, String)> {
    site.pages
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != except)
        .find_map(|(_, page)| linker(&page.body, slug, 1).map(|name| (name, page.slug.clone())))
}

fn linker(elements: &[Element], slug: &str, depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    elements.iter().find_map(|el| match &el.tag {
        Tag::A { href: Href::Page(to) } if to == slug => Some(el.name.clone()),
        _ => linker(&el.children, slug, depth.saturating_add(1)),
    })
}
