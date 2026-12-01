//! Insert → Widget… (`docs/design.md` §15.5, WC-17b): a list of the catalogue's widgets, each with its name, its rating and
//! the rating in words, and a details view of every check behind a rating. A dialog after the WAI-ARIA listbox and dialog
//! patterns: the arrows move, Enter inserts, Esc closes (from the details, back to the list) and gives the keyboard back to
//! the layer tree, as the other Insert dialogs do.
//!
//! Insert places the widget's fragment with its `entry` set (`webcraft_catalogue::place`), through the same `insert_element`
//! as every other Insert item, so the document judges where it goes. Third-party features are not listed here: they come
//! with their confirmation in WC-17c.

use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers, ScrollArea};
use webcraft_catalogue::Item;

use crate::App;
use crate::fits::Trial;
use crate::listbox::{Event, ListBox};
use crate::tr;
use webcraft_catalogue::words;

/// The dialog Insert → Widget… opens.
pub(crate) struct WidgetDialog {
    widgets: Vec<&'static Item>,
    /// The row that has the ring.
    active: usize,
    /// Showing the details of the active widget, not the list.
    details: bool,
    /// The row of the details that has the ring.
    check: usize,
    /// The list or the details has not had the keyboard yet.
    fresh: bool,
    /// Why the last Insert was refused, until the person chooses again.
    refusal: Option<String>,
}

/// What the person asked of the dialog in one frame.
enum Answer {
    Insert,
    Show,
    Back,
    Close,
}

impl App {
    /// Opens the Widget dialog.
    pub(crate) fn open_widget_dialog(&mut self) {
        let widgets: Vec<&'static Item> = webcraft_catalogue::widgets().collect();
        if widgets.is_empty() {
            self.status = tr("The catalogue has no widgets.").to_owned();
            return;
        }
        self.widget_dialog = Some(WidgetDialog { widgets, active: 0, details: false, check: 0, fresh: true, refusal: None });
    }

    /// The dialog, while it is open.
    pub(crate) fn widget_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.widget_dialog.take() else { return };
        let mut answer = None;
        egui::Modal::new(Id::unique("webcraft-widget-dialog")).show(ctx, |ui| {
            let name = tr("Insert a widget");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(if dialog.details { Answer::Back } else { Answer::Close });
            }
            ui.heading(name);
            ui.add_space(4.0);
            let active = dialog.active.min(dialog.widgets.len().saturating_sub(1));
            let Some(item) = dialog.widgets.get(active).copied() else { return };
            let fresh = std::mem::take(&mut dialog.fresh);
            if dialog.details {
                for line in words::details_header(item) {
                    ui.label(line);
                }
                ui.add_space(4.0);
                let rows = words::details_rows(item);
                let label = tr("Checks");
                ui.strong(label);
                let check = dialog.check.min(rows.len().saturating_sub(1));
                let events = ScrollArea::vertical()
                    .max_height(280.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ListBox::new(label, &rows, Some(check)).roles(Role::List, Role::ListItem).request_focus(fresh).reveal_active(true).show(ui)
                    })
                    .inner;
                for event in events {
                    if let Event::Move(index) = event {
                        dialog.check = index;
                    }
                }
                ui.add_space(4.0);
                if ui.button(tr("Back")).clicked() {
                    answer = Some(Answer::Back);
                }
            } else {
                ui.label(tr("Choose a widget. Arrow keys move, Enter inserts it, Escape closes."));
                let rows: Vec<String> = dialog.widgets.iter().map(|w| words::widget_row(w)).collect();
                let events = ListBox::new(tr("Widgets"), &rows, Some(active)).click_activates(false).request_focus(fresh).show(ui);
                for event in events {
                    match event {
                        Event::Move(index) => {
                            dialog.active = index;
                            dialog.refusal = None;
                        }
                        Event::Activate(_) => answer = Some(Answer::Insert),
                        Event::Delete(_) | Event::Shift(..) => {}
                    }
                }
                if let Some(why) = &dialog.refusal {
                    ui.label(format!("{} {why}", tr("Couldn't change the page:")));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Insert")).clicked() {
                        answer = Some(Answer::Insert);
                    }
                    if ui.button(tr("Details")).clicked() {
                        answer = Some(Answer::Show);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        answer = Some(Answer::Close);
                    }
                });
            }
        });
        match answer {
            None => self.widget_dialog = Some(dialog),
            Some(Answer::Show) => {
                dialog.details = true;
                dialog.check = 0;
                dialog.fresh = true;
                self.widget_dialog = Some(dialog);
            }
            Some(Answer::Back) => {
                dialog.details = false;
                dialog.fresh = true;
                self.widget_dialog = Some(dialog);
            }
            Some(Answer::Close) => {
                self.layers.focus = true;
                self.status = tr("Cancelled.").to_owned();
            }
            Some(Answer::Insert) => {
                let Some(item) = dialog.widgets.get(dialog.active).copied() else { return };
                self.insert_widget(item, dialog)
            }
        }
    }

    /// Places `item` as Insert does. When the document won't have it there, the dialog stays open and says why.
    fn insert_widget(&mut self, item: &'static Item, mut dialog: WidgetDialog) {
        let page = self.doc.page();
        let element = match webcraft_catalogue::place(item, self.doc.site(), page) {
            Ok(element) => element,
            Err(why) => {
                self.refuse_widget(dialog, why.to_string());
                return;
            }
        };
        if let Err(why) = Trial::new(self.doc.site(), page, self.doc.selection()).place(&element) {
            self.refuse_widget(dialog, why);
            return;
        }
        self.layers.focus = true;
        dialog.refusal = None;
        self.insert_element(element, &item.entry.name);
    }

    fn refuse_widget(&mut self, mut dialog: WidgetDialog, why: String) {
        self.status = format!("{} {why}", tr("Couldn't change the page:"));
        dialog.refusal = Some(why);
        self.widget_dialog = Some(dialog);
    }
}
