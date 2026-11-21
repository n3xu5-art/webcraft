//! File → Export…: what to write the site as (`docs/design.md` §11.3), then where.
//!
//! Three steps, all by keyboard. The format comes first, as a list of choices with a sentence each,
//! then Next. The second step offers "A new folder" or "Into an existing project" (`docs/design.md`
//! §12.2); Choose folder… asks for the folder. A new folder is written when it is answered. For a
//! project the third step shows the plan first: what will be written, and what is left alone with
//! the new version beside it; Write the files does it. Esc or Cancel closes the dialog at any step
//! and writes nothing.

use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers, ScrollArea, Ui};
use webcraft_export::Styles;
use webcraft_export::into::{Action, Beside, Entry, Plan};
use webcraft_export::targets::Target;

use crate::App;
use crate::tr;

/// The Export dialog, while it is open.
pub struct ExportDialog {
    /// The first control of the step has not had the keyboard yet.
    fresh: bool,
    /// The format chosen so far.
    target: Target,
    /// How its classes are written.
    styles: Styles,
    step: Step,
    /// Where it goes, as chosen on the second step.
    place: Place,
}

/// Where the dialog is.
enum Step {
    /// The format and the classes.
    Format,
    /// A new folder, or an existing project.
    Place,
    /// What writing into the project would do, before it does it.
    Review(Box<Plan>),
}

/// Where the files go.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    NewFolder,
    Project,
}

/// What the person did in one frame of a step.
enum Move {
    Stay,
    Close,
    Next,
    Back,
    Choose,
    Write,
}

/// What the person reads for a place.
fn place_name(place: Place) -> &'static str {
    match place {
        Place::NewFolder => tr("A new folder"),
        Place::Project => tr("Into an existing project"),
    }
}

/// What it does, in a sentence.
fn place_sentence(place: Place) -> &'static str {
    match place {
        Place::NewFolder => tr("Writes the files into a folder you choose, creating it if it isn't there."),
        Place::Project => tr(
            "Keeps what is already in the project. Only files WebCraft wrote before and nobody has changed are rewritten; any other file is left alone, with the new version beside it as name.webcraft-new. Nothing is deleted.",
        ),
    }
}

/// Why a file is left alone, and where the new version went: the second half of its sentence.
fn beside_why(entry: &Entry, beside: Beside) -> String {
    let path = entry.beside_path();
    match beside {
        Beside::Create | Beside::Replace => format!("{} {path}", tr("the new version is beside it as")),
        Beside::Same => format!("{} {path}", tr("the new version is already in")),
        Beside::Blocked => format!("{} {path}", tr("a file that isn't WebCraft's is already called")),
    }
}

/// The sentence for a file the export leaves alone: "file: what — why". `None` for the others.
pub(crate) fn kept_sentence(entry: &Entry) -> Option<String> {
    let path = &entry.path;
    match entry.action {
        Action::KeepEdited(b) => Some(format!("{path}: {} — {}", tr("left alone, you changed it after WebCraft wrote it"), beside_why(entry, b))),
        Action::KeepExisting(b) => Some(format!("{path}: {} — {}", tr("left alone, it was in the project already"), beside_why(entry, b))),
        Action::NoLongerWritten { .. } => {
            Some(format!("{path}: {} — {}", tr("left alone, no longer written by WebCraft"), tr("remove it yourself if you don't need it")))
        }
        Action::Create | Action::Replace | Action::Same => None,
    }
}

/// The files the plan writes, one sentence each.
fn written_rows(plan: &Plan) -> Vec<String> {
    let mut rows = Vec::new();
    for entry in plan.entries() {
        let path = &entry.path;
        match entry.action {
            Action::Create => rows.push(format!("{path}: {}", tr("new file"))),
            Action::Replace => rows.push(format!("{path}: {}", tr("rewritten, WebCraft wrote it before and nobody has changed it"))),
            Action::KeepEdited(Beside::Create | Beside::Replace) | Action::KeepExisting(Beside::Create | Beside::Replace) => {
                let beside = entry.beside_path();
                rows.push(format!("{beside}: {} {path}", tr("the new version of")));
            }
            _ => {}
        }
    }
    rows
}

/// A group of one-line rows, as a list a screen reader names.
fn rows(ui: &mut Ui, name: &'static str, rows: &[String]) {
    ui.strong(name);
    ui.scope(|ui| {
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(Role::List);
            node.set_label(name);
        });
        for row in rows {
            let response = ui.label(row.as_str());
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_role(Role::ListItem);
                node.set_label(row.as_str());
            });
        }
    });
}

/// "1 file will be written", "3 files will be written".
fn will_write(count: usize) -> String {
    if count == 1 { tr("1 file will be written").to_owned() } else { format!("{count} {}", tr("files will be written")) }
}

/// What the person reads for a way of writing the classes.
fn styles_name(styles: Styles) -> &'static str {
    match styles {
        Styles::Plain => tr("Semantic classes and a stylesheet"),
        Styles::Tailwind => tr("Utility classes"),
    }
}

/// What it writes, in a sentence.
fn styles_sentence(styles: Styles) -> &'static str {
    match styles {
        Styles::Plain => tr("Each element gets a class named for what it is, and one stylesheet holds the rules."),
        Styles::Tailwind => tr(
            "Each element gets utility classes, and the stylesheet is the input a package.json builds into the real one. Builds with Tailwind CSS.",
        ),
    }
}

/// What the person reads for a format: its name.
fn name_of(target: Target) -> &'static str {
    match target {
        Target::Html => tr("Plain HTML and CSS"),
        Target::Eleventy => tr("Nunjucks templates (.njk)"),
        Target::Hugo => tr("Go templates with content files"),
        Target::Jekyll => tr("Liquid templates with front matter"),
        Target::Astro => tr("Astro components (.astro)"),
        Target::Askama => tr("Jinja-style templates for Rust"),
        Target::React => tr("JSX components (.jsx)"),
        Target::Solid => tr("Solid JSX components (.jsx)"),
        Target::Vue => tr("Vue single-file components (.vue)"),
        Target::Svelte => tr("Svelte components (.svelte)"),
        Target::WebComponents => tr("Web Components (custom elements)"),
    }
}

/// What it writes, in a sentence.
fn sentence_of(target: Target) -> &'static str {
    match target {
        Target::Html => tr("One .html file for each page and one style.css. Opens in any browser and goes on any host."),
        Target::Eleventy => tr("A layout and a partial for each part shared by every page, and a file for each page. Builds with Eleventy."),
        Target::Hugo => tr("A base layout, partials and content files, set to write about.html, not about/. Builds with Hugo."),
        Target::Jekyll => tr("A layout, includes and page files with front matter. Builds with Jekyll."),
        Target::Astro => tr("A layout, a component for each shared part and a page for each page, with a package.json. Builds with Astro."),
        Target::Askama => tr("A base template, parts and one template for each page, for a Rust site that renders them with the askama crate."),
        Target::React => {
            tr("A component for each shared part, a layout and a component for each page, in a project with a package.json. Builds with React.")
        }
        Target::Solid => {
            tr("A component for each shared part, a layout and a component for each page, in a project with a package.json. Builds with Solid.")
        }
        Target::Vue => {
            tr("A component for each shared part, a layout and a component for each page, in a project with a package.json. Builds with Vue.")
        }
        Target::Svelte => {
            tr("A component for each shared part, a layout and a component for each page, in a project with a package.json. Builds with Svelte.")
        }
        Target::WebComponents => {
            tr("One components.js with a custom element for each shared part and the layout, and a page file for each page. Needs no build.")
        }
    }
}

impl ExportDialog {
    /// The third step, with the plan for the project a person chose.
    pub(crate) fn review(target: Target, styles: Styles, plan: Plan) -> ExportDialog {
        ExportDialog { fresh: true, target, styles, step: Step::Review(Box::new(plan)), place: Place::Project }
    }

    /// The format and classes: what the first step shows.
    fn format_step(&mut self, ui: &mut Ui) -> Move {
        let mut mv = Move::Stay;
        let group = tr("Write the site as:");
        ui.label(group);
        ui.scope(|ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::RadioGroup);
                node.set_label(group);
            });
            for target in Target::ALL {
                let radio = ui.radio(self.target == target, name_of(target));
                if radio.clicked() {
                    self.target = target;
                }
                if target == self.target && std::mem::take(&mut self.fresh) {
                    radio.request_focus();
                }
                ui.label(sentence_of(target));
                ui.add_space(2.0);
            }
        });
        ui.add_space(6.0);
        let styles_group = tr("Write the classes as:");
        ui.horizontal(|ui| {
            ui.label(styles_group);
            ui.scope(|ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(Role::RadioGroup);
                    node.set_label(styles_group);
                });
                for styles in Styles::ALL {
                    if ui.radio(self.styles == styles, styles_name(styles)).clicked() {
                        self.styles = styles;
                    }
                }
            });
        });
        ui.label(styles_sentence(self.styles));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Next")).clicked() {
                mv = Move::Next;
            }
            if ui.button(tr("Cancel")).clicked() {
                mv = Move::Close;
            }
        });
        mv
    }

    /// A new folder, or an existing project.
    fn place_step(&mut self, ui: &mut Ui) -> Move {
        let mut mv = Move::Stay;
        ui.label(format!("{}: {}", tr("Writing"), name_of(self.target)));
        let group = tr("Write it into:");
        ui.label(group);
        ui.scope(|ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::RadioGroup);
                node.set_label(group);
            });
            for place in [Place::NewFolder, Place::Project] {
                let radio = ui.radio(self.place == place, place_name(place));
                if radio.clicked() {
                    self.place = place;
                }
                if place == self.place && std::mem::take(&mut self.fresh) {
                    radio.request_focus();
                }
                ui.label(place_sentence(place));
                ui.add_space(2.0);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Choose folder…")).clicked() {
                mv = Move::Choose;
            }
            if ui.button(tr("Back")).clicked() {
                mv = Move::Back;
            }
            if ui.button(tr("Cancel")).clicked() {
                mv = Move::Close;
            }
        });
        mv
    }
}

/// What the plan says, before anything is written.
fn review_step(fresh: &mut bool, plan: &Plan, ui: &mut Ui) -> Move {
    let mut mv = Move::Stay;
    ui.label(format!("{} {}", tr("Into the project"), plan.project().display()));
    ui.label(will_write(plan.writes()));
    let written = written_rows(plan);
    let kept: Vec<String> = plan.entries().iter().filter_map(kept_sentence).collect();
    let same = plan.entries().iter().filter(|e| e.action == Action::Same).count();
    ScrollArea::vertical().max_height(260.0).id_salt("webcraft-export-plan").show(ui, |ui| {
        if !written.is_empty() {
            rows(ui, tr("Will be written"), &written);
        }
        if !kept.is_empty() {
            rows(ui, tr("Will be left alone"), &kept);
        }
        if same > 0 {
            let note = if same == 1 {
                tr("1 file already holds exactly what would be written.").to_owned()
            } else {
                format!("{same} {}", tr("files already hold exactly what would be written."))
            };
            ui.label(note);
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let write = ui.button(tr("Write the files"));
        if std::mem::take(fresh) {
            write.request_focus();
        }
        if write.clicked() {
            mv = Move::Write;
        }
        if ui.button(tr("Cancel")).clicked() {
            mv = Move::Close;
        }
    });
    mv
}

impl App {
    /// Opens the Export dialog.
    pub(crate) fn open_export_dialog(&mut self) {
        self.export_dialog =
            Some(ExportDialog { fresh: true, target: Target::Html, styles: Styles::Plain, step: Step::Format, place: Place::NewFolder });
    }

    /// The Export dialog, while it is open. Esc or Cancel closes it and gives the keyboard back to
    /// the Pages list.
    pub(crate) fn export_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.export_dialog.take() else { return };
        let mut mv = Move::Stay;
        egui::Modal::new(Id::unique("webcraft-export-dialog")).show(ctx, |ui| {
            let name = tr("Export");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Close;
            }
            ui.heading(name);
            ui.add_space(4.0);
            let step = match dialog.step {
                Step::Format => dialog.format_step(ui),
                Step::Place => dialog.place_step(ui),
                Step::Review(ref plan) => review_step(&mut dialog.fresh, plan, ui),
            };
            if !matches!(step, Move::Stay) {
                mv = step;
            }
        });
        match (mv, &dialog.step) {
            (Move::Close, _) => {
                self.focus_pages();
                self.status = tr("Cancelled.").to_owned();
            }
            (Move::Next, Step::Format) => {
                dialog.step = Step::Place;
                dialog.fresh = true;
                self.export_dialog = Some(dialog);
            }
            (Move::Back, Step::Place) => {
                dialog.step = Step::Format;
                dialog.fresh = true;
                self.export_dialog = Some(dialog);
            }
            (Move::Choose, Step::Place) => {
                match dialog.place {
                    Place::NewFolder => self.ask_export_folder(dialog.target, dialog.styles),
                    Place::Project => self.ask_export_project(dialog.target, dialog.styles),
                }
                self.focus_pages();
            }
            (Move::Write, Step::Review(_)) => {
                if let Step::Review(plan) = dialog.step {
                    self.write_export_into(&plan);
                }
                self.focus_pages();
            }
            _ => self.export_dialog = Some(dialog),
        }
    }
}
