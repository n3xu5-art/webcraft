//! The site a new document starts as, and the Site settings dialog: the site's name and language
//! and its breakpoints (`docs/editor.md` §4). The dialog changes only the site, never a page's
//! content. Each change is its own command, applied on Enter or when its field loses the keyboard,
//! and a refusal is shown under the field it is about.

use std::collections::HashMap;

use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers, RichText, TextEdit, Ui};
use webcraft_edit::Command;
use webcraft_model::{Breakpoint, Element, Page, Site, Tag};

use crate::App;
use crate::properties::number_text;
use crate::tr;

/// One page, `index`, titled "Home", holding an empty `main`.
pub fn blank_site() -> Site {
    let home = Page { slug: "index".into(), title: tr("Home").into(), body: vec![Element::new(Tag::Main, "")] };
    Site {
        name: tr("Untitled").into(),
        lang: "en".into(),
        pages: vec![home],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

/// The field a refusal is about.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Lang,
    /// The width field of the breakpoint with this id.
    Width(String),
    /// The Remove button of the breakpoint with this id.
    Remove(String),
    NewId,
    NewWidth,
}

/// The Site settings dialog's state.
pub struct SiteDialog {
    name: String,
    lang: String,
    /// What is typed in each breakpoint's width field, by id. An id that isn't here shows the
    /// breakpoint's own width.
    widths: HashMap<String, String>,
    new_id: String,
    new_width: String,
    /// The Name field has not had the keyboard yet.
    fresh: bool,
    /// The last refusal and the field it is about.
    error: Option<(Field, String)>,
}

impl App {
    /// Opens the Site settings dialog on the site as it is.
    pub(crate) fn open_site_dialog(&mut self) {
        let site = self.doc.site();
        self.site_dialog = Some(SiteDialog {
            name: site.name.clone(),
            lang: site.lang.clone(),
            widths: HashMap::new(),
            new_id: String::new(),
            new_width: String::new(),
            fresh: true,
            error: None,
        });
    }

    /// Applies `command` for the dialog: a refusal goes under `field`, a success clears it.
    /// A refused width goes under `width_field` when there is one.
    fn site_change(&mut self, dialog: &mut SiteDialog, field: Field, width_field: Option<Field>, command: Command, done: &str) -> bool {
        match self.apply(command) {
            Ok(()) => {
                if dialog.error.as_ref().is_some_and(|(at, _)| *at == field) {
                    dialog.error = None;
                }
                self.status = done.to_owned();
                true
            }
            Err(why) => {
                self.status = format!("{} {why}", tr("Couldn't change the site:"));
                let field = match (&why, width_field) {
                    (webcraft_edit::EditError::BadWidth, Some(width)) => width,
                    _ => field,
                };
                dialog.error = Some((field, why.to_string()));
                false
            }
        }
    }

    /// The Site settings dialog, while it is open: Name and Language, the breakpoints smallest
    /// first with Remove, and a row to add one. Esc or Close closes it and gives the keyboard back
    /// to the Pages list.
    pub(crate) fn site_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.site_dialog.take() else { return };
        let mut close = false;
        let mut breakpoints = self.doc.site().breakpoints.clone();
        breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width).then_with(|| a.id.cmp(&b.id)));
        // What the fields commit, collected while drawing and applied after.
        let mut commits: Vec<Commit> = Vec::new();
        egui::Modal::new(Id::unique("webcraft-site-dialog")).show(ctx, |ui| {
            let name = tr("Site settings");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                close = true;
            }
            ui.heading(name);
            ui.add_space(4.0);

            let label = ui.label(tr("Site name"));
            let field = ui.add(TextEdit::singleline(&mut dialog.name).desired_width(320.0)).labelled_by(label.id);
            if std::mem::take(&mut dialog.fresh) {
                field.request_focus();
            }
            if field.lost_focus() && dialog.name.trim() != self.doc.site().name {
                commits.push(Commit::Name);
            }
            under(ui, &dialog.error, &Field::Name);

            let label = ui.label(tr("Language"));
            let field = ui.add(TextEdit::singleline(&mut dialog.lang).desired_width(120.0)).labelled_by(label.id);
            if field.lost_focus() && dialog.lang.trim() != self.doc.site().lang {
                commits.push(Commit::Lang);
            }
            under(ui, &dialog.error, &Field::Lang);

            ui.add_space(6.0);
            ui.heading(tr("Breakpoints"));
            if breakpoints.is_empty() {
                ui.label(tr("No breakpoints yet."));
            }
            for breakpoint in &breakpoints {
                let id = breakpoint.id.clone();
                ui.horizontal(|ui| {
                    let label = ui.label(format!("{} ({id})", tr("From")));
                    let shown = dialog.widths.entry(id.clone()).or_insert_with(|| number_text(breakpoint.min_width));
                    let field = ui.add(TextEdit::singleline(shown).desired_width(80.0)).labelled_by(label.id);
                    if field.lost_focus() && *shown != number_text(breakpoint.min_width) {
                        commits.push(Commit::Width(id.clone(), shown.clone()));
                    }
                    ui.label(tr("px"));
                    if ui.button(format!("{} {id}", tr("Remove"))).clicked() {
                        commits.push(Commit::Remove(id.clone()));
                    }
                });
                under(ui, &dialog.error, &Field::Width(id.clone()));
                under(ui, &dialog.error, &Field::Remove(id));
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = ui.label(tr("New breakpoint name"));
                let id = ui.add(TextEdit::singleline(&mut dialog.new_id).desired_width(100.0)).labelled_by(label.id);
                let label = ui.label(tr("New breakpoint from (px)"));
                let width = ui.add(TextEdit::singleline(&mut dialog.new_width).desired_width(80.0)).labelled_by(label.id);
                let enter = (id.lost_focus() || width.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.button(tr("Add breakpoint")).clicked() || enter {
                    commits.push(Commit::Add);
                }
            });
            under(ui, &dialog.error, &Field::NewId);
            under(ui, &dialog.error, &Field::NewWidth);

            ui.add_space(6.0);
            if ui.button(tr("Close")).clicked() {
                close = true;
            }
        });
        for commit in commits {
            self.commit_site(&mut dialog, commit);
        }
        if close {
            self.focus_pages();
            self.status = tr("Closed the site settings.").to_owned();
        } else {
            self.site_dialog = Some(dialog);
        }
    }

    /// Applies one field's change as its own command.
    fn commit_site(&mut self, dialog: &mut SiteDialog, commit: Commit) {
        let site = self.doc.site();
        let (name, lang) = (site.name.clone(), site.lang.clone());
        match commit {
            Commit::Name => {
                let command = Command::EditSite { name: dialog.name.trim().to_owned(), lang };
                self.site_change(dialog, Field::Name, None, command, tr("Renamed the site."));
            }
            Commit::Lang => {
                let command = Command::EditSite { name, lang: dialog.lang.trim().to_owned() };
                self.site_change(dialog, Field::Lang, None, command, tr("Changed the language."));
            }
            Commit::Width(id, text) => {
                let field = Field::Width(id.clone());
                match text.trim().parse::<f64>() {
                    Ok(min_width) => {
                        if self.site_change(
                            dialog,
                            field,
                            None,
                            Command::EditBreakpoint { id: id.clone(), min_width },
                            tr("Changed a breakpoint's width."),
                        ) {
                            dialog.widths.remove(&id);
                        }
                    }
                    Err(_) => dialog.error = Some((field, tr("A width is a number of pixels, like 768.").to_owned())),
                }
            }
            Commit::Remove(id) => {
                if self.site_change(
                    dialog,
                    Field::Remove(id.clone()),
                    None,
                    Command::RemoveBreakpoint { id: id.clone() },
                    tr("Removed a breakpoint."),
                ) {
                    dialog.widths.remove(&id);
                }
            }
            Commit::Add => {
                let id = dialog.new_id.trim().to_owned();
                let Ok(min_width) = dialog.new_width.trim().parse::<f64>() else {
                    dialog.error = Some((Field::NewWidth, tr("A width is a number of pixels, like 768.").to_owned()));
                    return;
                };
                let command = Command::AddBreakpoint { breakpoint: Breakpoint { id, min_width } };
                if self.site_change(dialog, Field::NewId, Some(Field::NewWidth), command, tr("Added a breakpoint.")) {
                    dialog.new_id.clear();
                    dialog.new_width.clear();
                }
            }
        }
    }
}

/// What a field of the dialog asks to apply.
enum Commit {
    Name,
    Lang,
    Width(String, String),
    Remove(String),
    Add,
}

/// The refusal under `field`, if the last one is about it.
fn under(ui: &mut Ui, error: &Option<(Field, String)>, field: &Field) {
    if let Some((at, why)) = error
        && at == field
    {
        ui.label(RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
    }
}
