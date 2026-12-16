//! The question about unsaved changes, drawn in the editor's own window, for a `Files` that has no dialog of its
//! own to ask with (the web build; `Files::discard_in_window`). The desktop asks with a message box and never
//! comes here. Save is the default, Esc is Cancel, and the keyboard goes back to the area it came from.

use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers};

use crate::files::{Ask, Choice};
use crate::tips::Tip;
use crate::{App, Region, tr};

/// The question while it is open.
pub(crate) struct DiscardDialog {
    /// The question `confirm_discard` made, answered through `Files::answer_discard`.
    ask: Ask,
    /// The site's name, as the question says it.
    name: String,
    /// The Save button has not had the keyboard yet.
    fresh: bool,
    /// The area that had the keyboard when the question came up.
    back_to: Option<Region>,
}

impl DiscardDialog {
    pub(crate) fn new(ask: Ask, name: &str, back_to: Option<Region>) -> Self {
        DiscardDialog { ask, name: name.to_owned(), fresh: true, back_to }
    }
}

impl App {
    /// The question before unsaved changes are let go, while there is one: Save (the default), Don't save and
    /// Cancel. Esc is Cancel. The dialog takes the keyboard and gives it back to the area it came from.
    pub(crate) fn discard_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.discard_dialog.take() else { return };
        let mut choice = None;
        egui::Modal::new(Id::unique("webcraft-discard-dialog")).show(ctx, |ui| {
            let title = tr("Unsaved changes");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                choice = Some(Choice::Cancel);
            }
            ui.heading(title);
            ui.add_space(4.0);
            ui.label(format!("{} {} {}", tr("Save the changes to"), dialog.name, tr("before going on?")));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let save = ui.button(tr("Save")).tip(tr("Saves the site, then goes on."));
                if std::mem::take(&mut dialog.fresh) {
                    save.request_focus();
                }
                if save.clicked() {
                    choice = Some(Choice::Save);
                }
                if ui.button(tr("Don't save")).tip(tr("Goes on and throws away the changes.")).clicked() {
                    choice = Some(Choice::DontSave);
                }
                if ui.button(tr("Cancel")).tip(tr("Stops, and keeps the site open as it is.")).clicked() {
                    choice = Some(Choice::Cancel);
                }
            });
        });
        match choice {
            None => self.discard_dialog = Some(dialog),
            Some(choice) => {
                self.pending_focus = dialog.back_to.or(Some(Region::Canvas));
                self.files.answer_discard(dialog.ask, choice);
                ctx.request_repaint();
            }
        }
    }
}
