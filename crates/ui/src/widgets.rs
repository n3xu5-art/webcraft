//! Insert → Widget… (`docs/design.md` §15.5, WC-17b): a list of the catalogue's widgets, each with its name, its rating and
//! the rating in words, and a details view of every check behind a rating. A dialog after the WAI-ARIA listbox and dialog
//! patterns: the arrows move, Enter inserts, Esc closes (from the details, back to the list) and gives the keyboard back to
//! the layer tree, as the other Insert dialogs do.
//!
//! Insert places the widget's fragment with its `entry` set (`webcraft_catalogue::place`), through the same `insert_element`
//! as every other Insert item, so the document judges where it goes. Third-party features are a second list below, "From
//! another party" (WC-17c); choosing one never inserts it, it opens the confirmation (`crate::third_party`).

use egui::accesskit::Role;
use egui::{Context, Key, Modifiers, ScrollArea};
use webcraft_catalogue::Item;

use crate::App;
use crate::fits::Trial;
use crate::listbox::{Event, ListBox};
use crate::tips::Tip;
use crate::tr;
use webcraft_catalogue::words;

/// The dialog Insert → Widget… opens.
pub(crate) struct WidgetDialog {
    widgets: Vec<&'static Item>,
    /// The third-party features, a list of their own below the widgets.
    party: Vec<&'static Item>,
    /// The row that has the ring, in the list the person is in.
    active: usize,
    /// The row that has the ring in the list of third-party features.
    party_active: usize,
    /// The person is in the list of third-party features, so Insert and Details are about its row.
    in_party: bool,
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
    /// Enter or Add on a third-party row: ask what it brings, before anything is added.
    Ask,
    Show,
    Back,
    Close,
}

impl WidgetDialog {
    /// The entry the ring is on: in the list the person is in.
    fn current(&self) -> Option<&'static Item> {
        if self.in_party {
            self.party.get(self.party_active.min(self.party.len().saturating_sub(1))).copied()
        } else {
            self.widgets.get(self.active.min(self.widgets.len().saturating_sub(1))).copied()
        }
    }
}

impl App {
    /// Opens the Widget dialog.
    pub(crate) fn open_widget_dialog(&mut self) {
        let widgets: Vec<&'static Item> = webcraft_catalogue::widgets().collect();
        if widgets.is_empty() {
            self.status = tr("The catalogue has no widgets.").to_owned();
            return;
        }
        // Poster first first: the way that sends nothing until the reader asks is offered beside the mainstream one, never after it.
        let mut party: Vec<&'static Item> = webcraft_catalogue::third_party().collect();
        party.sort_by_key(|i| i.entry.id != "youtube-poster-first");
        self.widget_dialog =
            Some(WidgetDialog { widgets, party, active: 0, party_active: 0, in_party: false, details: false, check: 0, fresh: true, refusal: None });
    }

    /// The dialog, while it is open.
    pub(crate) fn widget_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.widget_dialog.take() else { return };
        let mut answer = None;
        crate::dialog::show(ctx, "webcraft-widget-dialog", |ui| {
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
            let Some(item) = dialog.current() else { return };
            let fresh = std::mem::take(&mut dialog.fresh);
            if dialog.details {
                for line in words::details_header(item) {
                    ui.label(line);
                }
                if let Some(ago) = words::rated_ago(item, crate::third_party::today()) {
                    ui.label(ago);
                }
                ui.add_space(4.0);
                let rows = words::details_rows(item);
                let label = tr("Checks");
                ui.strong(label);
                let check = dialog.check.min(rows.len().saturating_sub(1));
                let events = crate::dialog::list(ui, ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]), |ui| {
                    ListBox::new(label, &rows, Some(check)).roles(Role::List, Role::ListItem).request_focus(fresh).reveal_active(true).show(ui)
                });
                for event in events {
                    if let Event::Move(index) = event {
                        dialog.check = index;
                    }
                }
                ui.add_space(4.0);
                crate::dialog::last_row(ui, |ui| {
                    if ui.button(tr("Back")).tip(tr("Goes back to the list of widgets.")).clicked() {
                        answer = Some(Answer::Back);
                    }
                });
            } else {
                ui.label(tr("Choose a widget. Arrow keys move, Enter inserts it, Escape closes."));
                let rows: Vec<String> = dialog.widgets.iter().map(|w| words::widget_row(w)).collect();
                let events = ui
                    .push_id("webcraft-widget-list", |ui| {
                        ListBox::new(tr("Widgets"), &rows, Some(active)).click_activates(false).request_focus(fresh).show(ui)
                    })
                    .inner;
                for event in events {
                    match event {
                        Event::Move(index) => {
                            dialog.active = index;
                            dialog.in_party = false;
                            dialog.refusal = None;
                        }
                        Event::Activate(_) => {
                            dialog.in_party = false;
                            answer = Some(Answer::Insert);
                        }
                        Event::Delete(_) | Event::Shift(..) => {}
                    }
                }
                if !dialog.party.is_empty() {
                    ui.add_space(6.0);
                    ui.strong(tr("From another party"));
                    ui.label(tr(
                        "These bring another company's code or requests into your site, so you are asked what they send before one is added.",
                    ));
                    let party_rows: Vec<String> = dialog.party.iter().map(|w| words::widget_row(w)).collect();
                    let party_active = dialog.party_active.min(dialog.party.len().saturating_sub(1));
                    let events = ui
                        .push_id("webcraft-party-list", |ui| {
                            ListBox::new(tr("From another party"), &party_rows, Some(party_active)).click_activates(false).show(ui)
                        })
                        .inner;
                    for event in events {
                        match event {
                            Event::Move(index) => {
                                dialog.party_active = index;
                                dialog.in_party = true;
                                dialog.refusal = None;
                            }
                            Event::Activate(_) => {
                                dialog.in_party = true;
                                answer = Some(Answer::Ask);
                            }
                            Event::Delete(_) | Event::Shift(..) => {}
                        }
                    }
                }
                if let Some(why) = &dialog.refusal {
                    crate::dialog::answer(ui, format!("{} {why}", tr("Couldn't change the page:")).into());
                }
                ui.add_space(4.0);
                crate::dialog::last_row(ui, |ui| {
                    let adds = dialog.in_party;
                    if ui
                        .button(if adds { tr("Add…") } else { tr("Insert") })
                        .tip(if adds { tr("Asks for the details, then adds the widget.") } else { tr("Puts the widget on the page.") })
                        .clicked()
                    {
                        answer = Some(if adds { Answer::Ask } else { Answer::Insert });
                    }
                    if ui.button(tr("Details")).tip(tr("Shows what the widget does and what it needs.")).clicked() {
                        answer = Some(Answer::Show);
                    }
                    if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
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
            Some(Answer::Ask) => {
                // The list closes and the confirmation opens; Cancel gives the keyboard back to the layer tree.
                let Some(item) = dialog.party.get(dialog.party_active).copied() else { return };
                self.open_third_party(item);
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
