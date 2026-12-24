//! OPML outlines in the editor (#203f, `docs/design.md` §37.5): Insert › Outline from OPML… adds one as a nested list where Insert
//! would put a new element, and File › Export List as OPML… writes the selected list as one. The reading and writing are
//! `webcraft_import::opml`'s; nothing an outline names is fetched.

use std::path::Path;

use webcraft_model::{Element, Tag};

use crate::App;
use crate::app::Pending;
use crate::layers::element_at;
use crate::tr;

impl App {
    /// Insert › Outline from OPML…: asks which file.
    pub(crate) fn ask_outline(&mut self) {
        match self.files.choose_outline() {
            Some(ask) => self.pending.push((ask, Pending::Outline)),
            None => self.status = tr("Opening an outline isn't available here.").to_owned(),
        }
    }

    /// Reads the chosen outline and adds it, saying what it couldn't keep.
    pub(crate) fn outline_chosen(&mut self, file: &Path) {
        let read = self.files.read_outline(file).and_then(|bytes| webcraft_import::opml::read_opml(&bytes).map_err(|e| e.to_string()));
        let outline = match read {
            Ok(outline) => outline,
            Err(why) => {
                self.status = format!("{} {why}", tr("Couldn't read the outline:"));
                return;
            }
        };
        self.insert_element(outline.list, tr("Outline"));
        if !outline.not_kept.is_empty() && self.status.starts_with(tr("Added")) {
            let lost: Vec<String> = outline.not_kept.iter().map(|(what, _)| what.clone()).collect();
            self.status = format!("{} {} {}", self.status, tr("Not kept:"), lost.join(", "));
        }
    }

    /// The selected element, when it is a list.
    pub(crate) fn selected_list(&self) -> Option<&Element> {
        let page = self.doc.open_page()?;
        element_at(&page.body, self.doc.selection()?).filter(|el| matches!(el.tag, Tag::Ul | Tag::Ol))
    }

    /// File › Export List as OPML…: makes the outline of the selected list now, and asks where to save it.
    pub(crate) fn ask_save_outline(&mut self) {
        let title = self.doc.open_page().map(|p| p.title.clone()).unwrap_or_default();
        let Some(text) = self.selected_list().and_then(|list| webcraft_import::opml::write_opml(list, &title)) else {
            self.status = tr("Select a list to export it as an outline.").to_owned();
            return;
        };
        match self.files.save_outline("outline.opml") {
            Some(ask) => self.pending.push((ask, Pending::SaveOutline(text))),
            None => self.status = tr("Saving an outline isn't available here.").to_owned(),
        }
    }

    /// Writes the outline where the person chose.
    pub(crate) fn save_outline_to(&mut self, file: &Path, text: &str) {
        self.status = match self.files.write(file, text) {
            Ok(()) => format!("{} {}", tr("Saved the outline to"), file.display()),
            Err(why) => format!("{} {why}", tr("Couldn't save the outline:")),
        };
    }
}
