//! Code islands and page code in the editor's dialogs (`docs/design.md` §12.5): Insert → Code
//! island…, which asks the syntax, and the question before a page's code is removed. The source
//! itself is edited in Properties (`properties.rs`); nothing here reads it.

use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers};
use webcraft_edit::Command;
use webcraft_model::{Element, IslandSyntax, Tag};

use crate::App;
use crate::tags;
use crate::tips::Tip;
use crate::tr;

/// The question Insert → Code island… asks: which language the code is written in.
pub(crate) struct IslandDialog {
    syntax: IslandSyntax,
    /// The chosen syntax has not had the keyboard yet.
    fresh: bool,
}

/// The question before a page's code is removed.
pub(crate) struct RemoveCodeDialog {
    page: usize,
    /// The Remove button has not had the keyboard yet.
    fresh: bool,
}

impl App {
    /// Opens the Code island dialog, when an island fits somewhere. The syntax starts as the open
    /// page's code's, else JSX.
    pub(crate) fn open_island_dialog(&mut self) {
        if let Some(Err(why)) = &self.fits().island {
            self.status = format!("{} {why}", tr("Couldn't change the page:"));
            return;
        }
        let syntax = self.doc.open_page().and_then(|page| page.code.as_ref()).map_or(IslandSyntax::Jsx, |code| code.syntax);
        self.island_dialog = Some(IslandDialog { syntax, fresh: true });
    }

    /// Asks whether to remove the code of the page at `page`.
    pub(crate) fn ask_remove_page_code(&mut self, page: usize) {
        self.remove_code_dialog = Some(RemoveCodeDialog { page, fresh: true });
    }

    /// The Code island dialog, while it is open: a radio group of the syntaxes, Insert and
    /// Cancel. Esc or Cancel closes it and gives the keyboard back to the layer tree.
    pub(crate) fn island_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.island_dialog.take() else { return };
        let mut answer = None;
        egui::Modal::new(Id::unique("webcraft-island-dialog")).show(ctx, |ui| {
            let name = tr("Insert a code island");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(false);
            }
            ui.heading(name);
            ui.add_space(4.0);
            ui.label(tr("An island keeps code WebCraft can't draw, as text. It is never run here; it runs when an exported project is built."));
            let group = tr("Written in:");
            ui.label(group);
            ui.scope(|ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(Role::RadioGroup);
                    node.set_label(group);
                });
                for syntax in IslandSyntax::ALL {
                    let radio = ui.radio(dialog.syntax == syntax, tags::syntax_name(syntax)).tip(tr("Chooses the kind of code the island holds."));
                    if radio.clicked() {
                        dialog.syntax = syntax;
                    }
                    if syntax == dialog.syntax && std::mem::take(&mut dialog.fresh) {
                        radio.request_focus();
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Insert")).tip(tr("Adds an empty code island to the page.")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            None => self.island_dialog = Some(dialog),
            Some(false) => {
                self.layers.focus = true;
                self.status = tr("Cancelled.").to_owned();
            }
            Some(true) => {
                self.layers.focus = true;
                let label = tags::island_name();
                self.insert_element(Element::new(Tag::Island { syntax: dialog.syntax, source: String::new() }, label), label);
            }
        }
    }

    /// The question before a page's code is removed, while there is one: Remove the code and
    /// Cancel. Esc or Cancel keeps the code and gives the keyboard back to the syntax box.
    pub(crate) fn remove_code_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.remove_code_dialog.take() else { return };
        let mut answer = None;
        let title = self.doc.site().pages.get(dialog.page).map(|p| p.title.clone()).unwrap_or_default();
        egui::Modal::new(Id::unique("webcraft-remove-code-dialog")).show(ctx, |ui| {
            let name = tr("Remove the page's code");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(false);
            }
            ui.heading(name);
            ui.add_space(4.0);
            ui.label(format!("{} {title} {}", tr("The code around the content of the page"), tr("will be removed. Undo brings it back.")));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let remove = ui.button(tr("Remove the code")).tip(tr("Takes the code away from the page. Undo brings it back."));
                if std::mem::take(&mut dialog.fresh) {
                    remove.request_focus();
                }
                if remove.clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            None => self.remove_code_dialog = Some(dialog),
            Some(false) => {
                self.props.focus_page_syntax();
                self.status = tr("Cancelled.").to_owned();
            }
            Some(true) => {
                self.props.focus_page_syntax();
                match self.apply(Command::SetPageCode { page: dialog.page, code: None, group: None }) {
                    Ok(()) => self.status = format!("{} {title}", tr("Removed the code of page")),
                    Err(why) => self.status = format!("{} {why}", tr("Couldn't change the page:")),
                }
            }
        }
    }
}
