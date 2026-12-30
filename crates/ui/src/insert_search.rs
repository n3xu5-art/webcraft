//! Insert → Insert… (Ctrl+I): a search list of everything Insert can add where the selection is, after the node library's search
//! list. Type to narrow the list, Up and Down choose, Enter adds, Escape closes and gives the keyboard back to the layer tree.
//! Only what fits is listed (the document judges it, as for the menu), so a row is never refused.

use egui::accesskit::Role;
use egui::{Context, Key, Modifiers, TextEdit};

use crate::App;
use crate::commands;
use crate::listbox::{Event, ListBox};
use crate::tags;
use crate::tips::Tip;
use crate::tr;

/// What choosing a row does.
#[derive(Clone, Copy)]
enum Pick {
    /// An entry of `tags::all`, by its index.
    Item(usize),
    /// One of Insert's dialogs, by its command.
    Dialog(&'static str),
    /// A part that pages share, by its place in `InsertDialog::shared`.
    Shared(usize),
    /// Something that shows the site's data (WC-28c), by its place in `InsertDialog::data`.
    Data(usize),
}

/// The search list, while it is open.
pub(crate) struct InsertDialog {
    text: String,
    active: usize,
    fresh: bool,
    /// The rows: what a person reads, the group, and what choosing does. Worked out once, when the list opens.
    rows: Vec<(String, &'static str, Pick)>,
    /// The shared parts among them, by name.
    shared: Vec<String>,
    /// What shows the site's data among them: its words and what is added.
    data: Vec<(String, webcraft_model::Element)>,
}

/// The rows `text` matches: by words or group.
fn matching<'a>(rows: &'a [(String, &'static str, Pick)], text: &str) -> Vec<&'a (String, &'static str, Pick)> {
    let wanted = text.trim().to_lowercase();
    rows.iter()
        .filter(|(label, group, _)| wanted.is_empty() || label.to_lowercase().contains(&wanted) || group.to_lowercase().contains(&wanted))
        .collect()
}

impl App {
    /// Opens the list.
    pub(crate) fn open_insert_search(&mut self) {
        let slug = self.doc.open_page().map(|p| p.slug.clone()).unwrap_or_default();
        let fits = self.fits();
        let mut rows: Vec<(String, &'static str, Pick)> = tags::all(&slug)
            .iter()
            .enumerate()
            .filter(|(index, _)| fits.insert_ok(*index))
            .map(|(index, (label, tag))| ((*label).to_owned(), tags::group_name(tags::group(tag)), Pick::Item(index)))
            .collect();
        rows.push((tr("Widget…").to_owned(), tr("Parts"), Pick::Dialog(commands::INSERT_WIDGET)));
        if self.drawing_of().is_some() {
            rows.push((tr("Drawn box…").to_owned(), tr("Parts"), Pick::Dialog(commands::INSERT_BOX)));
        }
        if fits.island_ok() {
            rows.push((tr("Code island…").to_owned(), tr("Parts"), Pick::Dialog(commands::INSERT_ISLAND)));
        }
        let shared = self.shared_parts_that_fit();
        rows.extend(shared.iter().enumerate().map(|(index, name)| (name.clone(), tr("Shared parts"), Pick::Shared(index))));
        let data = self.data_that_fits();
        rows.extend(data.iter().enumerate().map(|(index, (words, _))| (words.clone(), tr("Site data"), Pick::Data(index))));
        self.insert_dialog = Some(InsertDialog { text: String::new(), active: 0, fresh: true, rows, shared, data });
    }

    /// The list, while it is open.
    pub(crate) fn insert_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.insert_dialog.take() else { return };
        let mut answer: Option<Option<Pick>> = None;
        crate::dialog::show(ctx, "webcraft-insert-dialog", |ui| {
            let title = tr("Insert");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(None);
            }
            ui.heading(title);
            ui.add_space(4.0);
            // Up and Down choose in the list while the keyboard is in the search field.
            let mut shift = 0i32;
            while ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                shift += 1;
            }
            while ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                shift -= 1;
            }
            ui.label(tr("Type to search. Arrow keys choose, Enter adds it, Escape closes."));
            let prompt = ui.label(tr("Search"));
            let field = ui
                .add(TextEdit::singleline(&mut dialog.text).desired_width(320.0))
                .labelled_by(prompt.id)
                .tip(tr("Type a word to find what you can add here."));
            if std::mem::take(&mut dialog.fresh) {
                field.request_focus();
            }
            if field.changed() {
                dialog.active = 0;
            }
            let shown = matching(&dialog.rows, &dialog.text);
            let last = shown.len().saturating_sub(1) as i32;
            dialog.active = (dialog.active as i32 + shift).clamp(0, last) as usize;
            let labels: Vec<String> = shown.iter().map(|(label, group, _)| format!("{label} ({group})")).collect();
            if labels.is_empty() {
                ui.label(tr("Nothing matches, or nothing fits here."));
            }
            let mut enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let mut active = dialog.active;
            crate::dialog::list(ui, egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]), |ui| {
                for event in ListBox::new(tr("Items to insert"), &labels, Some(active)).reveal_active(true).show(ui) {
                    match event {
                        Event::Move(index) => active = index,
                        Event::Activate(index) => {
                            active = index;
                            enter = true;
                        }
                        Event::Delete(_) | Event::Shift(..) => {}
                    }
                }
            });
            dialog.active = active;
            if enter && answer.is_none() {
                answer = Some(shown.get(dialog.active).map(|(_, _, pick)| *pick));
            }
            ui.add_space(4.0);
            crate::dialog::last_row(ui, |ui| {
                if ui.button(tr("Insert")).tip(tr("Adds the chosen item to the page.")).clicked() {
                    answer = Some(shown.get(dialog.active).map(|(_, _, pick)| *pick));
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(None);
                }
            });
        });
        match answer {
            None => self.insert_dialog = Some(dialog),
            Some(None) => {
                self.layers.focus = true;
                self.status = tr("Cancelled.").to_owned();
            }
            Some(Some(pick)) => {
                self.layers.focus = true;
                match pick {
                    Pick::Item(index) => self.insert_item(index),
                    Pick::Shared(index) => self.insert_shared_part(dialog.shared.get(index).map_or("", String::as_str)),
                    Pick::Data(index) => {
                        if let Some((words, element)) = dialog.data.get(index).cloned() {
                            self.insert_element(element, &words);
                        }
                    }
                    Pick::Dialog(commands::INSERT_WIDGET) => self.open_widget_dialog(),
                    Pick::Dialog(commands::INSERT_BOX) => self.open_box_dialog(),
                    Pick::Dialog(_) => self.open_island_dialog(),
                }
            }
        }
    }
}
