//! Text on the canvas (WC-23a, `docs/design.md` §16.1): Enter, or a double-click, on a selected
//! element that holds text opens an editor where the layout put the text. It is egui's own text
//! field laid over the page: the caret, selection, clipboard and the text-input node for assistive
//! technology are egui's. Nothing reaches the document until the edit is finished, and then it is
//! one `SetText`, the command Properties sends, so one undo step.
//!
//! While you type, the page is laid out again from a copy of the site with the new text, so the
//! boxes around it follow. The document itself is untouched until Enter (or a click elsewhere).

use egui::text::LayoutJob;
use egui::{Frame, Id, Margin, Pos2, Rect, Response, TextEdit, Ui, UiBuilder, vec2};
use webcraft_edit::ElementPath;
use webcraft_model::{Element, Site, may_have_text};

use super::{Act, App, Laid, Page, box_id, lay_out};
use crate::layers::element_at;
use crate::tips::Tip;
use crate::tr;

/// The editor that is open: which element, the text so far and what it was.
pub(crate) struct Editing {
    pub(super) path: ElementPath,
    /// The text as typed.
    text: String,
    /// The text the element had when the editor opened: the edit changed nothing if it ends equal.
    original: String,
    /// Frames the editor has been drawn: it has the keyboard from the first.
    frames: u32,
    /// The text the page was last laid out with, to lay it out again when it changes.
    laid_for: String,
    /// Where the text was last drawn, in page CSS px (x, y, width, height): kept for when the
    /// text is empty and the preview places none.
    area: Option<[f64; 4]>,
    /// The button of the narrow layout that was pressed.
    pressed: Option<End>,
}

/// What the person finished doing.
#[derive(Clone, Copy)]
enum End {
    Commit,
    Cancel,
}

/// The element at `path`, for changing.
fn element_mut<'a>(body: &'a mut [Element], path: &[usize]) -> Option<&'a mut Element> {
    let (first, rest) = path.split_first()?;
    let mut element = body.get_mut(*first)?;
    for index in rest {
        element = element.children.get_mut(*index)?;
    }
    Some(element)
}

/// What an edit of `text` leaves in the element: nothing, for no text.
pub(super) fn kept(text: &str) -> Option<String> {
    Some(text.to_owned()).filter(|t| !t.is_empty())
}

impl App {
    /// Whether the element at `path` on the open page has text to edit: it may hold text, and
    /// holds some, as the canvas shows.
    pub(super) fn editable_text(&self, path: &[usize]) -> bool {
        self.doc.open_page().and_then(|page| element_at(&page.body, path)).is_some_and(|el| {
            el.role != webcraft_model::Role::Locked && may_have_text(&el.tag) && el.text.as_deref().is_some_and(|t| !t.trim().is_empty())
        })
    }

    /// Opens the editor on the element at `path`, if it has text.
    pub(super) fn begin_text_edit(&mut self, path: ElementPath) {
        if !self.editable_text(&path) {
            return;
        }
        let Some(text) = self.doc.open_page().and_then(|page| element_at(&page.body, &path)).and_then(|el| el.text.clone()) else { return };
        self.status = if self.narrow {
            // A phone's keyboard has no Escape.
            tr("Editing the text. Done keeps it, Cancel doesn't.")
        } else {
            tr("Editing the text. Enter finishes, Escape cancels.")
        }
        .to_owned();
        self.canvas.edit_laid = None;
        self.canvas.editing = Some(Editing { path, original: text.clone(), text, frames: 0, laid_for: String::new(), area: None, pressed: None });
    }

    /// Lays the page out again with the text as typed, when it changed; drops the editor if the
    /// document changed under it (an undo from a menu, say).
    pub(super) fn refresh_text_edit(&mut self, ctx: &egui::Context) {
        let Some(editing) = self.canvas.editing.as_ref() else {
            self.canvas.edit_laid = None;
            return;
        };
        let same = self
            .doc
            .open_page()
            .and_then(|page| element_at(&page.body, &editing.path))
            .is_some_and(|el| el.text.as_deref() == Some(editing.original.as_str()));
        if !same {
            self.canvas.editing = None;
            self.canvas.edit_laid = None;
            return;
        }
        let mode = self.canvas_mode();
        let key = (self.generation, self.doc.revision(), self.doc.page(), self.canvas.width as i64, mode == webcraft_model::Mode::Dark);
        if self.canvas.edit_laid.as_ref().is_some_and(|l| l.key == key) && editing.laid_for == editing.text {
            return;
        }
        let mut site: Site = self.doc.site().clone();
        let page = self.doc.page();
        if let Some(element) = site.pages.get_mut(page).and_then(|p| element_mut(&mut p.body, &editing.path)) {
            element.text = kept(&editing.text);
        }
        let shown = lay_out(ctx, &site, page, self.canvas.width, mode, self.canvas.version.as_deref());
        self.canvas.edit_laid = Some(Laid { key, shown });
        if let Some(editing) = self.canvas.editing.as_mut() {
            editing.laid_for = editing.text.clone();
        }
    }

    /// Done and Cancel, for the narrow layout, where the keyboard may be a phone's: it stands where the canvas's toolbar does. It is drawn
    /// before the editor, which would take a press outside it for the end of the edit.
    pub(super) fn finish_row(&mut self, ui: &mut Ui) {
        let Some(editing) = self.canvas.editing.as_mut() else { return };
        ui.horizontal(|ui| {
            if ui.button(tr("Done")).tip(tr("Keeps the new words.")).clicked() {
                editing.pressed = Some(End::Commit);
            }
            if ui.button(tr("Cancel")).tip(tr("Puts the old words back.")).clicked() {
                editing.pressed = Some(End::Cancel);
            }
        });
    }

    /// Draws the editor over the page (`page` is laid out with the text as typed), takes its keys,
    /// and pushes what finishing does onto `acts`. `surface` is the page's focus target, which
    /// gets the keyboard back.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn text_editor(&mut self, ui: &mut Ui, page: &Page, page_id: Id, surface: &Response, scale: f32, origin: Pos2, acts: &mut Vec<Act>) {
        let Some(editing) = self.canvas.editing.as_mut() else { return };
        let Some(item) = page.items.iter().find(|i| i.placed.path == editing.path) else { return };
        let Some(area) = item.placed.text.map(|t| [t.x, t.y, t.w, t.h]).or(editing.area) else { return };
        editing.area = Some(area);
        let [x, y, w, h] = area;
        let size = (item.placed.words.size as f32 * scale).max(1.0);
        let line = size * item.placed.words.line as f32;
        let rect =
            Rect::from_min_size(origin + vec2(x as f32 * scale, y as f32 * scale), vec2((w as f32 * scale).max(8.0), (h as f32 * scale).max(line)));

        // Enter finishes and Escape cancels, before the field sees them. A line break is not
        // something a text in the model can hold (HTML folds it into a space), so Shift+Enter, which
        // would make one, is taken and does nothing.
        let cancel = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter));
        let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));

        let id = page_id.with("webcraft-canvas-editor");
        if editing.frames == 0 {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
            let format = crate::measure::format(&item.placed.words, size, item.color);
            let mut job = LayoutJob::single_section(text.as_str().to_owned(), format);
            job.wrap.max_width = wrap;
            job.halign = crate::measure::side(&item.placed.words);
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let parent = box_id(page_id, &editing.path);
        let mut child = ui.new_child(UiBuilder::new().id_salt("webcraft-canvas-editor-ui").max_rect(rect).accessibility_parent(parent));
        let before = editing.text.clone();
        let output = TextEdit::multiline(&mut editing.text)
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .align(egui::Align2([crate::measure::side(&item.placed.words), egui::Align::Min]))
            .desired_width(rect.width())
            .desired_rows(1)
            .return_key(None)
            .layouter(&mut layouter)
            .show(&mut child);
        let response = output.response.response.clone().tip(tr("Type the new words for this part. Enter keeps them and Escape cancels."));
        // A pasted line break is a space.
        if editing.text.contains(['\n', '\r']) {
            editing.text = editing.text.replace(['\n', '\r'], " ");
        }
        // The node says what is being edited: its kind and name, as the label above a selection does.
        let label = if item.name.is_empty() { item.kind.to_owned() } else { format!("{}: {}", item.kind, item.name) };
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(label));
        if editing.text != before {
            ui.ctx().request_repaint();
        }

        let end = if cancel {
            Some(End::Cancel)
        } else if editing.pressed.is_some() {
            editing.pressed
        } else if enter || (editing.frames > 0 && !response.has_focus()) {
            Some(End::Commit)
        } else {
            None
        };
        editing.frames += 1;
        let Some(end) = end else { return };
        self.end_text_edit(end, acts);
        surface.request_focus();
    }

    /// Done and Cancel for a text that the page doesn't show (another version of the site shows it), so that no editor was drawn to hear of them.
    pub(super) fn finish_unseen(&mut self, acts: &mut Vec<Act>) {
        if let Some(end) = self.canvas.editing.as_ref().and_then(|editing| editing.pressed) {
            self.end_text_edit(end, acts);
            self.pending_focus = Some(crate::Region::Canvas);
        }
    }

    fn end_text_edit(&mut self, end: End, acts: &mut Vec<Act>) {
        let Some(editing) = self.canvas.editing.take() else { return };
        match end {
            End::Commit if editing.text != editing.original => acts.push(Act::Text { path: editing.path, text: kept(&editing.text) }),
            End::Commit => self.status = tr("The text is unchanged.").to_owned(),
            End::Cancel => self.status = tr("Editing cancelled; the text is unchanged.").to_owned(),
        }
    }
}
