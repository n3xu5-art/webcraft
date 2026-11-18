//! Resolving an [`ElementPath`](crate::ElementPath) inside one page's body. Every lookup in this
//! crate goes through these functions, so a path means the same thing everywhere.

use webcraft_model::Element;

use crate::EditError;

/// The error for a path that doesn't name an element. `[]` is the page body, which is not one.
pub(crate) fn missing(path: &[usize]) -> EditError {
    if path.is_empty() { EditError::BodyPath } else { EditError::NoElement(path.to_vec()) }
}

/// The list of children that `path` names: the body for `[]`, otherwise the children of the
/// element at `path`. `None` if the path doesn't exist.
pub(crate) fn children_of<'a>(body: &'a Vec<Element>, path: &[usize]) -> Option<&'a Vec<Element>> {
    let mut list = body;
    for index in path {
        list = &list.get(*index)?.children;
    }
    Some(list)
}

/// The mutable form of [`children_of`].
pub(crate) fn children_of_mut<'a>(body: &'a mut Vec<Element>, path: &[usize]) -> Option<&'a mut Vec<Element>> {
    let mut list = body;
    for index in path {
        list = &mut list.get_mut(*index)?.children;
    }
    Some(list)
}

/// The element at `path`. `None` for `[]` and for a path that doesn't exist.
pub(crate) fn at<'a>(body: &'a Vec<Element>, path: &[usize]) -> Option<&'a Element> {
    let (last, parents) = path.split_last()?;
    children_of(body, parents)?.get(*last)
}

/// The mutable form of [`at`].
pub(crate) fn at_mut<'a>(body: &'a mut Vec<Element>, path: &[usize]) -> Option<&'a mut Element> {
    let (last, parents) = path.split_last()?;
    children_of_mut(body, parents)?.get_mut(*last)
}

/// The list that holds the element at `path`, and the element's index in that list. `None` for
/// `[]` and for a path that doesn't exist.
pub(crate) fn slot_mut<'a>(body: &'a mut Vec<Element>, path: &[usize]) -> Option<(&'a mut Vec<Element>, usize)> {
    let (last, parents) = path.split_last()?;
    let list = children_of_mut(body, parents)?;
    (*last < list.len()).then_some((list, *last))
}
