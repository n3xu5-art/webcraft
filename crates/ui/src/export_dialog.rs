//! File → Export…: what to write the site as (`docs/design.md` §11.3), then the folder to write it in.
//! The format comes first, as a list of choices with a sentence each; Choose folder… asks for the
//! folder and the export happens when it is answered. Esc or Cancel closes the dialog and writes
//! nothing.

use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers};
use webcraft_export::Styles;
use webcraft_export::targets::Target;

use crate::App;
use crate::tr;

/// The Export dialog, while it is open.
pub struct ExportDialog {
    /// The first control has not had the keyboard yet.
    fresh: bool,
    /// The format chosen so far.
    target: Target,
    /// How its classes are written.
    styles: Styles,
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

impl App {
    /// Opens the Export dialog.
    pub(crate) fn open_export_dialog(&mut self) {
        self.export_dialog = Some(ExportDialog { fresh: true, target: Target::Html, styles: Styles::Plain });
    }

    /// The Export dialog, while it is open. Esc or Cancel closes it and gives the keyboard back to
    /// the Pages list.
    pub(crate) fn export_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.export_dialog.take() else { return };
        let (mut close, mut choose) = (false, false);
        egui::Modal::new(Id::unique("webcraft-export-dialog")).show(ctx, |ui| {
            let name = tr("Export");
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
            let group = tr("Write the site as:");
            ui.label(group);
            ui.scope(|ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(Role::RadioGroup);
                    node.set_label(group);
                });
                for target in Target::ALL {
                    let radio = ui.radio(dialog.target == target, name_of(target));
                    if radio.clicked() {
                        dialog.target = target;
                    }
                    if target == dialog.target && std::mem::take(&mut dialog.fresh) {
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
                        if ui.radio(dialog.styles == styles, styles_name(styles)).clicked() {
                            dialog.styles = styles;
                        }
                    }
                });
            });
            ui.label(styles_sentence(dialog.styles));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Choose folder…")).clicked() {
                    choose = true;
                }
                if ui.button(tr("Cancel")).clicked() {
                    close = true;
                }
            });
        });
        if choose {
            self.ask_export_folder(dialog.target, dialog.styles);
            self.focus_pages();
        } else if close {
            self.focus_pages();
            self.status = tr("Cancelled.").to_owned();
        } else {
            self.export_dialog = Some(dialog);
        }
    }
}
