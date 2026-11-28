//! Review marks and edit roles (`docs/design.md` §14.3 and §14.6).
//!
//! A designer marks what the client should fill, answer, comment on or supply ([`ReviewMark`]), and,
//! once the site is handed over, decides who may change what ([`Role`]). This module is the data and
//! the rules that bound it; who may change what is judged by `Document::apply` in `webcraft-edit`,
//! and live export writes neither marks nor roles.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Element, Site};

/// The most characters an id of a mark may have.
pub const MAX_MARK_ID_CHARS: usize = 64;
/// The most characters a label or a question may have.
pub const MAX_MARK_TEXT_CHARS: usize = 500;

/// What a designer asks of the client on one element. An element has at most one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ReviewMark {
    /// The element's text is a guess to confirm or replace.
    Fill { id: String, label: String },
    /// The element stands for a question to the client; the question is its content, so the element
    /// is never written to the live site.
    Ask { id: String, question: String },
    /// The section gets a button to comment on it.
    Note { label: String },
    /// An image or a box that asks for a picture or video, in the shape `ratio` says (width, height).
    Slot { id: String, label: String, ratio: Option<(u16, u16)> },
}

impl ReviewMark {
    /// The mark's id; a [`ReviewMark::Note`] has none.
    pub fn id(&self) -> Option<&str> {
        match self {
            ReviewMark::Fill { id, .. } | ReviewMark::Ask { id, .. } | ReviewMark::Slot { id, .. } => Some(id),
            ReviewMark::Note { .. } => None,
        }
    }

    /// The mark's own words (label or question), for people and agents to read.
    pub fn text(&self) -> &str {
        match self {
            ReviewMark::Fill { label, .. } | ReviewMark::Note { label } | ReviewMark::Slot { label, .. } => label,
            ReviewMark::Ask { question, .. } => question,
        }
    }

    /// Why this mark on its own breaks a rule (its id, its words, its ratio), as a sentence, or
    /// `None`. Where it sits and which ids a page already has are judged by [`review_ok`] and the check.
    pub fn error(&self) -> Option<String> {
        if let Some(id) = self.id()
            && !mark_id_ok(id)
        {
            return Some(format!("a review mark's id must be 1 to {MAX_MARK_ID_CHARS} characters of a-z, 0-9 and -, not {id:?}"));
        }
        let (what, newline) = match self {
            ReviewMark::Ask { .. } => ("question", true),
            _ => ("label", false),
        };
        if let Some(why) = mark_text_error(self.text(), what, newline) {
            return Some(why);
        }
        if let ReviewMark::Slot { ratio: Some((w, h)), .. } = self
            && (*w == 0 || *h == 0)
        {
            return Some("a picture slot's shape needs a width and a height above 0".to_owned());
        }
        None
    }
}

/// Whether `id` is a mark id: 1 to [`MAX_MARK_ID_CHARS`] characters of `a-z`, `0-9` and `-`.
pub fn mark_id_ok(id: &str) -> bool {
    id.len() <= MAX_MARK_ID_CHARS && crate::valid_slug(id)
}

/// Why `text` can't be a label or a question (1 to [`MAX_MARK_TEXT_CHARS`] characters of plain text,
/// not only spaces; a question may have line breaks), or `None`.
pub fn mark_text_error(text: &str, what: &str, newline: bool) -> Option<String> {
    let count = text.chars().count();
    if text.trim().is_empty() || count > MAX_MARK_TEXT_CHARS {
        return Some(format!("a review mark's {what} must be 1 to {MAX_MARK_TEXT_CHARS} characters, not only spaces"));
    }
    if text.chars().any(|c| c.is_control() && !(newline && c == '\n')) {
        return Some(format!("a review mark's {what} must be plain text, with no control characters"));
    }
    None
}

/// Who may change an element or a colour once the site is handed over ([`Site::handover`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Anyone may change it. The default, and left out of the file.
    #[default]
    Free,
    /// Its words, pictures and links may change; its look and layout may not. For a colour, which
    /// has no words, it is the same as `Locked`.
    Content,
    /// Nothing about it may change, nor what it holds.
    Locked,
}

impl Role {
    pub fn is_free(&self) -> bool {
        *self == Role::Free
    }
}

/// Which review rule a site breaks, where, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewError {
    /// The page's slug.
    pub page: String,
    /// The element's layer name.
    pub element: String,
    /// The sentence.
    pub why: String,
}

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} on page {:?}: {}", self.element, self.page, self.why)
    }
}

impl std::error::Error for ReviewError {}

/// The rule for what a mark says, in one place like [`crate::type_ok`]: every id, label, question and
/// shape is within bounds, and no page has an id twice. Where a mark sits (a blank on an element with
/// text, and so on) is the check's business, since it changes as the page is written. `file` applies
/// this to every site it reads or writes and `edit` to every command.
pub fn review_ok(site: &Site) -> Result<(), ReviewError> {
    for page in &site.pages {
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        let mut stack: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = stack.pop() {
            if let Some(mark) = &el.review {
                let fail = |why: String| ReviewError { page: page.slug.clone(), element: el.name.clone(), why };
                if let Some(why) = mark.error() {
                    return Err(fail(why));
                }
                if let Some(id) = mark.id()
                    && !ids.insert(id)
                {
                    return Err(fail(format!("another review mark on this page already has the id {id:?}")));
                }
            }
            stack.extend(el.children.iter().rev());
        }
    }
    Ok(())
}
