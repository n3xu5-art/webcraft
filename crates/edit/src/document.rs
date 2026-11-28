//! The open document: the site, the open page, the selection, the history, and the JSON file it
//! is saved as. Changes to the site go through `apply` (in `apply.rs`).

use std::collections::VecDeque;

use webcraft_export::Problem;
use webcraft_model::file::{from_json, to_json};
use webcraft_model::{Element, Page, Site};

use crate::apply::Typing;
use crate::path::{at, at_mut, missing};
use crate::{EditError, ElementPath};

/// How many undo steps are kept. The oldest is dropped first.
pub const HISTORY_LIMIT: usize = 200;

/// What undo and redo bring back: the site, the open page and the selection.
pub(crate) type Snapshot = (Site, usize, Option<ElementPath>);

/// A site being edited. Read it through the getters; change the site only through `apply`.
#[derive(Clone, Debug)]
pub struct Document {
    pub(crate) site: Site,
    pub(crate) page: usize,
    pub(crate) selection: Option<ElementPath>,
    pub(crate) dirty: bool,
    pub(crate) revision: u64,
    pub(crate) undo: VecDeque<Snapshot>,
    pub(crate) redo: VecDeque<Snapshot>,
    /// The last applied command, if it was a typing command that can merge with the next one.
    pub(crate) typed: Option<Typing>,
}

impl Document {
    /// A document for `site`, with the first page open, nothing selected and nothing changed.
    pub fn new(site: Site) -> Self {
        Self { site, page: 0, selection: None, dirty: false, revision: 0, undo: VecDeque::new(), redo: VecDeque::new(), typed: None }
    }

    /// Opens a `.webcraft` file. The result is clean: not dirty, with no history.
    pub fn open_json(text: &str) -> Result<Self, EditError> {
        Ok(Self::new(from_json(text).map_err(EditError::File)?))
    }

    /// The `.webcraft` text for the site. Changes nothing: call [`Document::mark_saved`] once the
    /// text has really been written, so a failed write leaves the document marked as changed.
    pub fn to_json(&self) -> Result<String, EditError> {
        to_json(&self.site).map_err(EditError::File)
    }

    /// Records that the site as it is now has been saved: `dirty` is cleared; the revision is
    /// unchanged.
    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    /// Whether [`Document::undo`] would do anything.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether [`Document::redo`] would do anything.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn site(&self) -> &Site {
        &self.site
    }

    /// The index of the open page.
    pub fn page(&self) -> usize {
        self.page
    }

    /// The open page, or `None` if the site has no pages.
    pub fn open_page(&self) -> Option<&Page> {
        self.site.pages.get(self.page)
    }

    pub fn selection(&self) -> Option<&ElementPath> {
        self.selection.as_ref()
    }

    /// Whether the site has changed since it was opened or last saved.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Counts up on every change to the site, by a command, undo or redo. The app can compare it
    /// to know that something has to be redrawn.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The checks `export` makes on the site. They are warnings: they don't stop anything.
    pub fn problems(&self) -> Vec<Problem> {
        webcraft_export::check(&self.site)
    }

    /// Connects the site to a host, or disconnects it (`None`). Not a command: not undoable, and no tool of an agent
    /// reaches it; the window's Publish area does, after the person said so. The settings are judged first
    /// ([`webcraft_model::host_ref_ok`]). It marks the document as changed, since the site file holds the host.
    pub fn set_host(&mut self, host: Option<webcraft_model::HostRef>) -> Result<(), EditError> {
        if let Some(host) = &host {
            webcraft_model::host_ref_ok(host).map_err(|e| EditError::File(webcraft_model::file::FileError::BadHost(e.to_string())))?;
        }
        self.site.host = host;
        self.changed();
        Ok(())
    }

    /// Opens another page and clears the selection. Not a command: not undoable, and it doesn't
    /// make the document dirty.
    pub fn set_page(&mut self, index: usize) -> Result<(), EditError> {
        if index >= self.site.pages.len() {
            return Err(EditError::NoPage(index));
        }
        self.page = index;
        self.selection = None;
        self.typed = None;
        Ok(())
    }

    /// Selects an element of the open page, or nothing. Not a command: not undoable, and it
    /// doesn't make the document dirty.
    pub fn select(&mut self, path: Option<ElementPath>) -> Result<(), EditError> {
        if let Some(p) = &path {
            at(self.body()?, p).ok_or_else(|| missing(p))?;
        }
        self.selection = path;
        Ok(())
    }

    /// Steps back one change. Returns `false` if there was nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(snap) = self.undo.pop_back() else {
            return false;
        };
        let current = self.snapshot();
        self.redo.push_back(current);
        self.put(snap);
        self.settle();
        true
    }

    /// Steps forward again after an undo. Returns `false` if there was nothing to redo.
    pub fn redo(&mut self) -> bool {
        let Some(snap) = self.redo.pop_back() else {
            return false;
        };
        let current = self.snapshot();
        self.push_undo(current);
        self.put(snap);
        self.settle();
        true
    }

    pub(crate) fn body(&self) -> Result<&Vec<Element>, EditError> {
        self.open_page().map(|page| &page.body).ok_or(EditError::NoPage(self.page))
    }

    pub(crate) fn body_mut(&mut self) -> Result<&mut Vec<Element>, EditError> {
        let index = self.page;
        self.site.pages.get_mut(index).map(|page| &mut page.body).ok_or(EditError::NoPage(index))
    }

    pub(crate) fn element_mut(&mut self, path: &[usize]) -> Result<&mut Element, EditError> {
        at_mut(self.body_mut()?, path).ok_or_else(|| missing(path))
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        (self.site.clone(), self.page, self.selection.clone())
    }

    /// Puts a snapshot back without marking anything changed.
    pub(crate) fn put(&mut self, snap: Snapshot) {
        // Where the site is published is not a design edit: undo and redo leave it as it is.
        let host = self.site.host.take();
        self.site = snap.0;
        self.site.host = host;
        self.page = snap.1;
        self.selection = snap.2;
    }

    pub(crate) fn push_undo(&mut self, snap: Snapshot) {
        if self.undo.len() >= HISTORY_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(snap);
    }

    /// Marks a change to the site.
    pub(crate) fn changed(&mut self) {
        self.dirty = true;
        self.revision = self.revision.saturating_add(1);
    }

    /// After undo or redo: a selection that no longer points at an element is dropped, and the
    /// next command starts a new undo step.
    fn settle(&mut self) {
        let stale = match &self.selection {
            Some(path) => !self.open_page().is_some_and(|page| at(&page.body, path).is_some()),
            None => false,
        };
        if stale {
            self.selection = None;
        }
        self.typed = None;
        self.changed();
    }
}
