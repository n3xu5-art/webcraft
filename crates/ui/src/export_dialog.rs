//! File → Export…: what to write the site as (`docs/design.md` §11.3), then where.
//!
//! Three steps, all by keyboard. The format comes first, as a list of choices with a sentence each,
//! then Next. The second step offers "A new folder" or "Into an existing project" (`docs/design.md`
//! §12.2); Choose folder… asks for the folder. A new folder is written when it is answered. For a
//! project the third step shows the plan first: what will be written, and what is left alone with
//! the new version beside it; Write the files does it. Esc or Cancel closes the dialog at any step
//! and writes nothing.

use egui::accesskit::Role;
use egui::{Context, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};
use webcraft_export::into::{Action, Beside, Entry, Plan};
use webcraft_export::targets::{KeptCode, Report, Target};
use webcraft_export::{ReviewOptions, Styles};
use webcraft_model::{Element, Site};

use crate::layers::element_at;
use crate::tips::Tip;
use crate::{App, tags, tr};

/// How wide each of the two columns of formats is.
const FORMAT_COLUMN_WIDTH: f32 = 320.0;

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
    /// What the export keeps back, as sentences (`report_sentences`); shown on the review step.
    report: Vec<String>,
    /// A review draft is chosen instead of one of the formats (`docs/design.md` §14.4).
    draft: bool,
    /// The optional fields of a review draft, on the second step.
    fields: DraftFields,
    /// Why the review draft can't be written with these fields, under them.
    error: Option<String>,
    /// The version of the site to write, for a site with mirrors (WC-34b): none is the site itself.
    version: Option<String>,
}

/// What a person types for a review draft: where notes and files go, and a shared word. Empty means none.
#[derive(Default)]
struct DraftFields {
    notes: String,
    uploads: String,
    gate: String,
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
        Target::Zola => tr("Tera templates with content files"),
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
        Target::Zola => tr("Templates and content files, with pages at about/ as Zola writes them. Builds with Zola."),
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

/// The name of the review draft among the formats.
fn draft_name() -> &'static str {
    tr("Review draft")
}

/// What a review draft is, in a sentence.
fn draft_sentence() -> &'static str {
    tr(
        "A copy of the site for a client to read and answer, with a feedback layer. Their notes go where you say, or they save them as a file to email.",
    )
}

impl ExportDialog {
    /// The third step, with the plan for the project a person chose.
    pub(crate) fn review(target: Target, styles: Styles, plan: Plan, report: Vec<String>) -> ExportDialog {
        ExportDialog {
            fresh: true,
            target,
            styles,
            step: Step::Review(Box::new(plan)),
            place: Place::Project,
            report,
            draft: false,
            fields: DraftFields::default(),
            error: None,
            version: None,
        }
    }

    /// What the fields say, with the spaces at their ends taken off and an empty field as none.
    fn options(&self) -> ReviewOptions {
        let field = |text: &str| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
        ReviewOptions { gate: field(&self.fields.gate), notes: field(&self.fields.notes), uploads: field(&self.fields.uploads) }
    }

    /// The three fields of a review draft, each named by its label, with a sentence under it; a refusal under them all.
    fn draft_fields(&mut self, ui: &mut Ui) {
        ui.indent("webcraft-review-draft", |ui| {
            let label = ui.label(tr("Where notes are sent (optional)"));
            ui.add(TextEdit::singleline(&mut self.fields.notes).desired_width(360.0)).labelled_by(label.id).tip(tr("Where the draft sends the notes people write."));
            ui.label(tr("An https address, an address on this machine (localhost or 127.0.0.1), or a path on this site starting with /. Left empty, the draft saves the notes as a file to email."));
            let label = ui.label(tr("Where files are put (optional)"));
            ui.add(TextEdit::singleline(&mut self.fields.uploads).desired_width(360.0)).labelled_by(label.id).tip(tr("Where the draft sends files people attach."));
            ui.label(tr("The same kinds of address. It needs a place for notes. Left empty, a file goes inside the notes."));
            let label = ui.label(tr("Shared word (optional)"));
            ui.add(TextEdit::singleline(&mut self.fields.gate).desired_width(200.0)).labelled_by(label.id).tip(tr("A word people must type before the draft shows."));
            ui.label(tr("The draft asks for this word before it shows. It is a door, not a lock: the word is written in the page, so it keeps a draft out of the way and does not keep it private."));
            if let Some(why) = &self.error {
                crate::dialog::answer(ui, RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
            }
        });
    }

    /// The format and classes: what the first step shows.
    fn format_step(&mut self, ui: &mut Ui, versions: &[(String, String)]) -> Move {
        let mut mv = Move::Stay;
        self.version_group(ui, versions);
        let group = tr("Write the site as:");
        ui.label(group);
        ui.scope(|ui| {
            // Close together, so the list and the buttons under it fit a window of ordinary height.
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::RadioGroup);
                node.set_label(group);
            });
            // Two columns, read down the first and then the second (the order Tab takes), so the list is half as tall.
            // A phone has the width for one.
            let tight = crate::dialog::is_tight(ui.ctx());
            let (columns, width) = if tight { (1, ui.available_width()) } else { (2, FORMAT_COLUMN_WIDTH) };
            ui.horizontal_top(|ui| {
                for column in Target::ALL.chunks(Target::ALL.len().div_ceil(columns)) {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        for &target in column {
                            // An id of its own, the same in one column and in two.
                            let radio = ui
                                .push_id(name_of(target), |ui| ui.radio(self.target == target && !self.draft, name_of(target)))
                                .inner
                                .tip(tr("Chooses how the site is written out. The sentence under it says more."));
                            if radio.clicked() {
                                self.target = target;
                                self.draft = false;
                            }
                            if target == self.target && !self.draft && std::mem::take(&mut self.fresh) {
                                radio.request_focus();
                            }
                            ui.label(sentence_of(target));
                            ui.add_space(2.0);
                        }
                    });
                }
            });
            // The review draft is a choice among the formats; its fields are on the next step.
            let radio = ui.radio(self.draft, draft_name()).tip(tr("Writes a copy for people to review, with a way for them to send notes back."));
            if radio.clicked() {
                self.draft = true;
            }
            if self.draft && std::mem::take(&mut self.fresh) {
                radio.request_focus();
            }
            ui.label(draft_sentence());
            ui.add_space(2.0);
        });
        ui.add_space(6.0);
        if !self.draft {
            let styles_group = tr("Write the classes as:");
            crate::dialog::row(ui, |ui| {
                ui.label(styles_group);
                ui.scope(|ui| {
                    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                        node.set_role(Role::RadioGroup);
                        node.set_label(styles_group);
                    });
                    for styles in Styles::ALL {
                        if ui
                            .radio(self.styles == styles, styles_name(styles))
                            .tip(tr("Chooses how the style rules are named. The sentence under it says more."))
                            .clicked()
                        {
                            self.styles = styles;
                        }
                    }
                });
            });
            ui.label(styles_sentence(self.styles));
            ui.add_space(6.0);
        }
        crate::dialog::last_row(ui, |ui| {
            if ui.button(tr("Next")).tip(tr("Goes to the next step.")).clicked() {
                mv = Move::Next;
            }
            if ui.button(tr("Cancel")).tip(tr("Closes this window and writes nothing.")).clicked() {
                mv = Move::Close;
            }
        });
        mv
    }

    /// Which version of the site is written, only when it has mirrors (WC-34b): the site itself, or one mirror, each a plain site of its
    /// own that holds only what that version shows.
    fn version_group(&mut self, ui: &mut Ui, versions: &[(String, String)]) {
        if versions.is_empty() {
            self.version = None;
            return;
        }
        let group = tr("Write this version:");
        ui.label(group);
        ui.horizontal_wrapped(|ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::RadioGroup);
                node.set_label(group);
            });
            for (id, label) in versions {
                let on = self.version.as_deref().unwrap_or(webcraft_model::MAIN) == id;
                if ui.radio(on, label.as_str()).tip(tr("Chooses which version of the site is written: only what that version shows.")).clicked() {
                    self.version = (id != webcraft_model::MAIN).then(|| id.clone());
                }
            }
        });
        ui.add_space(6.0);
    }

    /// A new folder, or an existing project.
    fn place_step(&mut self, ui: &mut Ui) -> Move {
        let mut mv = Move::Stay;
        let writing = if self.draft { draft_name() } else { name_of(self.target) };
        ui.label(format!("{}: {}", tr("Writing"), writing));
        if self.draft {
            // A review draft is for reading, so it goes into a folder of its own, never into a project.
            ui.label(place_sentence(Place::NewFolder));
            ui.add_space(4.0);
            self.draft_fields(ui);
        } else {
            let group = tr("Write it into:");
            ui.label(group);
            ui.scope(|ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(Role::RadioGroup);
                    node.set_label(group);
                });
                for place in [Place::NewFolder, Place::Project] {
                    let radio =
                        ui.radio(self.place == place, place_name(place)).tip(tr("Chooses where the files go. The sentence under it says more."));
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
        }
        ui.add_space(6.0);
        crate::dialog::last_row(ui, |ui| {
            let choose = ui.button(tr("Choose folder…")).tip(tr("Opens a window to pick the folder to write into."));
            if self.draft && std::mem::take(&mut self.fresh) {
                choose.request_focus();
            }
            if choose.clicked() {
                mv = Move::Choose;
            }
            if ui.button(tr("Back")).tip(tr("Goes back to the step before.")).clicked() {
                mv = Move::Back;
            }
            if ui.button(tr("Cancel")).tip(tr("Closes this window and writes nothing.")).clicked() {
                mv = Move::Close;
            }
        });
        mv
    }
}

/// The name of the element at `path` on the page `slug`: its layer name, else its kind.
fn element_words(site: &Site, slug: &str, path: &[usize]) -> String {
    let element: Option<&Element> = site.pages.iter().find(|p| p.slug == slug).and_then(|page| element_at(&page.body, path));
    match element {
        Some(element) if !element.name.trim().is_empty() => element.name.clone(),
        Some(element) => tags::kind_name(&element.tag).unwrap_or_default().to_lowercase(),
        None => String::new(),
    }
}

/// A page's title for a sentence: its title, else its page name, else the name as given.
fn page_words(site: &Site, slug: &str) -> String {
    match site.pages.iter().find(|p| p.slug == slug) {
        Some(page) if !page.title.trim().is_empty() => page.title.clone(),
        _ => slug.to_owned(),
    }
}

/// What an export keeps back, one sentence each, in words a person reads: each island written as a
/// comment ("Home, element Hero: JSX code kept in the site file"), each page's code not used, and
/// each declaration that has no utility class. Empty when the export kept nothing back.
pub(crate) fn report_sentences(site: &Site, report: &Report) -> Vec<String> {
    let mut out = Vec::new();
    for kept in &report.kept_code {
        match kept {
            KeptCode::Island { page, path, syntax } => {
                let (title, element) = (page_words(site, page), element_words(site, page, path));
                out.push(format!("{title}, {} {element}: {} {}", tr("element"), tags::syntax_label(*syntax), tr("kept in the site file")));
            }
            KeptCode::PageCode { page, syntax } => {
                let title = page_words(site, page);
                out.push(format!(
                    "{title}: {} {}",
                    tags::syntax_label(*syntax),
                    tr("around the page isn't used by this format; the page is written as usual")
                ));
            }
        }
    }
    if report.tailwind_style {
        out.push(tr("Stylesheet code is written at the end of the Tailwind input. Its class names are the source's, so they won't match the utility classes.").to_owned());
    }
    for entry in &report.unmapped {
        let place = if entry.page.is_empty() {
            tr("a shared part").to_owned()
        } else {
            format!("{}, {} {}", page_words(site, &entry.page), tr("element"), element_words(site, &entry.page, &entry.path))
        };
        let how = if entry.written { tr("written as an arbitrary property") } else { tr("not written") };
        out.push(format!("{place}: {}: {} {} ({how})", entry.property, entry.value, tr("has no utility class")));
    }
    out
}

/// What the plan says, before anything is written. `stays` is what the export keeps back.
fn review_step(fresh: &mut bool, plan: &Plan, stays: &[String], ui: &mut Ui) -> Move {
    let mut mv = Move::Stay;
    ui.label(format!("{} {}", tr("Into the project"), plan.project().display()));
    ui.label(will_write(plan.writes()));
    let written = written_rows(plan);
    let kept: Vec<String> = plan.entries().iter().filter_map(kept_sentence).collect();
    let same = plan.entries().iter().filter(|e| e.action == Action::Same).count();
    crate::dialog::list(ui, ScrollArea::vertical().max_height(260.0).id_salt("webcraft-export-plan"), |ui| {
        if !written.is_empty() {
            rows(ui, tr("Will be written"), &written);
        }
        if !kept.is_empty() {
            rows(ui, tr("Will be left alone"), &kept);
        }
        if !stays.is_empty() {
            rows(ui, tr("Stays behind"), stays);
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
    crate::dialog::last_row(ui, |ui| {
        let write = ui.button(tr("Write the files")).tip(tr("Writes the site into the folder you chose."));
        if std::mem::take(fresh) {
            write.request_focus();
        }
        if write.clicked() {
            mv = Move::Write;
        }
        if ui.button(tr("Cancel")).tip(tr("Closes this window and writes nothing.")).clicked() {
            mv = Move::Close;
        }
    });
    mv
}

impl App {
    /// Opens the Export dialog.
    pub(crate) fn open_export_dialog(&mut self) {
        self.export_dialog = Some(ExportDialog {
            fresh: true,
            target: Target::Html,
            styles: Styles::Plain,
            step: Step::Format,
            place: Place::NewFolder,
            report: Vec::new(),
            draft: false,
            fields: DraftFields::default(),
            error: None,
            version: None,
        });
    }

    /// The Export dialog, while it is open. Esc or Cancel closes it and gives the keyboard back to
    /// the Pages list.
    pub(crate) fn export_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.export_dialog.take() else { return };
        let mut mv = Move::Stay;
        let versions = crate::properties::versions(self.doc.site());
        crate::dialog::show(ctx, "webcraft-export-dialog", |ui| {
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
                Step::Format => dialog.format_step(ui, &versions),
                Step::Place => dialog.place_step(ui),
                Step::Review(ref plan) => review_step(&mut dialog.fresh, plan, &dialog.report, ui),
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
            (Move::Choose, Step::Place) if dialog.draft => {
                self.export_version = dialog.version.clone();
                // The fields are judged before a folder is asked for, so a refusal is read where it was typed.
                match webcraft_export::review(&crate::app::export_source(self.doc.site(), self.export_version.as_deref()), &dialog.options()) {
                    Err(why) => {
                        self.status = why.to_string();
                        dialog.error = Some(why.to_string());
                        self.export_dialog = Some(dialog);
                    }
                    Ok(_) => {
                        self.ask_export_review(dialog.options());
                        self.focus_pages();
                    }
                }
            }
            (Move::Choose, Step::Place) => {
                self.export_version = dialog.version.clone();
                match dialog.place {
                    Place::NewFolder => self.ask_export_folder(dialog.target, dialog.styles),
                    Place::Project => self.ask_export_project(dialog.target, dialog.styles),
                }
                self.focus_pages();
            }
            (Move::Write, Step::Review(_)) => {
                if let Step::Review(plan) = dialog.step {
                    self.write_export_into(&plan, &dialog.report);
                }
                self.focus_pages();
            }
            _ => self.export_dialog = Some(dialog),
        }
    }
}
