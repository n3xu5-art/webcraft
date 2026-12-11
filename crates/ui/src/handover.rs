//! The designer's side of handing a site over (`docs/design.md` §14.6, WC-16e): who may change what, the Hand over…
//! dialog that writes the site guide, taking the design back, and the line simple mode shows at the top.
//!
//! **This is the only code that sets `designer`.** The roles, the handover, the designer's line and the note are
//! commands that carry the designer's own say-so (`Command::SetRole { designer: true, .. }` and the others). Only the
//! functions here build them, from a person's click or key in this window; no agent tool, menu id handed in from outside,
//! file or script reaches them (`App::control` has no tool that builds one, and the flag is never read from JSON).

use egui::accesskit::Role;
use egui::{Button, Context, Id, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};
use webcraft_edit::guide::{self, GUIDE_FILE};
use webcraft_edit::{Command, ElementPath};
use webcraft_model::{MAX_DESIGNER_CHARS, MAX_HANDOVER_NOTE_CHARS, Role as Who};

use crate::layers::element_at;
use crate::regions::Region;
use crate::tips::Tip;
use crate::{App, tr};

/// The most lines of what stays changeable or locked that the dialog lists; the rest are counted.
const MAX_LISTED: usize = 12;

/// The most elements one "and what is inside it" walks.
const MAX_WALK: usize = 5_000;

/// The Hand over… dialog's fields.
pub struct HandOverDialog {
    designer: String,
    note: String,
    /// The first field has not had the keyboard yet.
    fresh: bool,
    /// Why the last attempt failed.
    error: Option<String>,
}

/// The question before the design is taken back.
pub struct TakeBackDialog {
    /// The keyboard has not been put on Cancel yet.
    fresh: bool,
}

/// The names of the three choices of "Who may change this", in the order of [`who_order`].
pub(crate) fn who_names() -> [&'static str; 3] {
    [tr("Anyone"), tr("Words and pictures only"), tr("Locked")]
}

pub(crate) fn who_order() -> [Who; 3] {
    [Who::Free, Who::Content, Who::Locked]
}

/// The paths of everything inside the element at `path` of `body`, in document order, at most [`MAX_WALK`].
fn inside(body: &[webcraft_model::Element], path: &[usize]) -> Vec<ElementPath> {
    let Some(root) = element_at(body, path) else { return Vec::new() };
    let mut out = Vec::new();
    let mut stack: Vec<(ElementPath, &webcraft_model::Element)> =
        root.children.iter().enumerate().rev().map(|(i, c)| ([path, &[i][..]].concat(), c)).collect();
    while let Some((at, el)) = stack.pop() {
        if out.len() >= MAX_WALK {
            break;
        }
        stack.extend(el.children.iter().enumerate().rev().map(|(i, c)| ([at.as_slice(), &[i][..]].concat(), c)));
        out.push(at);
    }
    out
}

impl App {
    /// Sets who may change the element at `path`, and, with `with_inside`, everything inside it. The designer's say-so,
    /// given here because this is the designer's own button.
    pub(crate) fn designer_sets_role(&mut self, path: &ElementPath, role: Who, with_inside: bool) {
        let Some(body) = self.doc.open_page().map(|p| p.body.clone()) else { return };
        let mut targets = vec![path.clone()];
        if with_inside {
            targets.extend(inside(&body, path));
        }
        let mut done = 0usize;
        for at in targets {
            let same = element_at(&body, &at).is_some_and(|e| e.role == role);
            if same {
                continue;
            }
            if let Err(why) = self.apply(Command::SetRole { path: at, role, designer: true }) {
                self.status = format!("{} {why}", tr("Couldn't change who may change this:"));
                return;
            }
            done += 1;
        }
        let name = who_names()[who_order().iter().position(|w| *w == role).unwrap_or(0)];
        self.status = match (done, with_inside) {
            (0, _) => tr("Nothing to change: it was set already.").to_owned(),
            (1, _) => format!("{}: {name}", tr("Who may change this")),
            (n, _) => format!("{}: {name} ({n} {})", tr("Who may change this"), tr("parts")),
        };
    }

    /// Sets who may change the colour `id`.
    pub(crate) fn designer_sets_colour_role(&mut self, id: &str, role: Who) {
        let command = Command::SetTokenRole { id: id.to_owned(), role, designer: true };
        let name = who_names()[who_order().iter().position(|w| *w == role).unwrap_or(0)];
        self.change(command, &format!("{}: {name}", tr("Who may change this colour")));
    }

    /// The first part of what the designer wants to be asked, for the line at the top of simple mode.
    pub(crate) fn designer_name(&self) -> String {
        let site = self.doc.site();
        let who = site.designer.as_deref().map(|d| d.split(',').next().unwrap_or(d).trim()).filter(|d| !d.is_empty());
        who.map_or_else(|| tr("the designer").to_owned(), str::to_owned)
    }

    /// The line at the top of simple mode: what may be changed, and who made the design.
    pub(crate) fn simple_line(&self, ui: &mut Ui) {
        let line = format!("{} {} {}", tr("You can change words, pictures and links. The design stays as"), self.designer_name(), tr("made it."));
        ui.add(egui::Label::new(RichText::new(line).strong()).wrap());
    }

    // -----------------------------------------------------------------------------------------
    // Hand over…

    pub(crate) fn open_hand_over(&mut self) {
        let site = self.doc.site();
        self.hand_over = Some(HandOverDialog {
            designer: site.designer.clone().unwrap_or_default(),
            note: site.handover_note.clone().unwrap_or_default(),
            fresh: true,
            error: None,
        });
    }

    pub(crate) fn open_take_back(&mut self) {
        if !self.doc.site().handover {
            self.status = tr("This site hasn't been handed over.").to_owned();
            return;
        }
        self.take_back = Some(TakeBackDialog { fresh: true });
    }

    /// The Hand over… dialog, while it is open: what stays changeable and what is locked, who to ask, a note, and the
    /// two buttons. Esc and Cancel close it; the guide is written first, so a failure leaves the site as it was.
    pub(crate) fn hand_over_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.hand_over.take() else { return };
        let summary = guide::protected(self.doc.site());
        let saved = self.path.is_some();
        #[derive(PartialEq)]
        enum Move {
            Stay,
            Cancel,
            Go,
        }
        let mut mv = Move::Stay;
        egui::Modal::new(Id::unique("webcraft-hand-over")).show(ctx, |ui| {
            let name = tr("Hand over the site");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Cancel;
            }
            ui.set_max_width(520.0);
            ui.heading(name);
            ui.label(tr(
                "Handing over keeps the design as it is. The person who keeps the site can change what you leave open, and nothing else. WebCraft writes a guide for them and for their Claude beside the site file.",
            ));
            ScrollArea::vertical().max_height(220.0).id_salt("webcraft-hand-over-lists").show(ui, |ui| {
                listing(ui, tr("They can change the words and pictures of:"), &summary.changeable, tr("Nothing is set to words and pictures only."));
                listing(ui, tr("Locked:"), &summary.locked, tr("Nothing on a page is locked."));
                if !summary.colours.is_empty() {
                    ui.strong(tr("Locked colours:"));
                    ui.label(summary.colours.join(", "));
                }
                ui.label(tr(
                    "Everything not listed can be changed freely. The page colours, type, breakpoints and code are always the designer's once the site is handed over.",
                ));
            });
            ui.add_space(4.0);
            let label = ui.label(tr("Who to ask"));
            let field = ui
                .add(TextEdit::singleline(&mut dialog.designer).char_limit(MAX_DESIGNER_CHARS).desired_width(420.0))
                .labelled_by(label.id)
                .tip(tr("The name or address of the person to ask before changing what is locked."));
            if std::mem::take(&mut dialog.fresh) {
                field.request_focus();
            }
            let label = ui.label(tr("A note to the person who keeps the site"));
            ui.add(TextEdit::multiline(&mut dialog.note).char_limit(MAX_HANDOVER_NOTE_CHARS).desired_rows(4).desired_width(420.0))
                .labelled_by(label.id)
                .tip(tr("A message that is written into the guide for the person who keeps the site."));
            if !saved {
                ui.label(RichText::new(tr("Save the site first, so the guide can be written beside it.")).color(ui.visuals().error_fg_color));
            }
            if let Some(why) = &dialog.error {
                ui.label(RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(saved, Button::new(tr("Hand over"))).tip(tr("Hands the site over and writes the guide beside it.")).clicked() {
                    mv = Move::Go;
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    mv = Move::Cancel;
                }
            });
        });
        match mv {
            Move::Stay => self.hand_over = Some(dialog),
            Move::Cancel => {
                self.pending_focus = Some(Region::Canvas);
                self.status = tr("Cancelled.").to_owned();
            }
            Move::Go => match self.hand_over_now(&dialog) {
                Ok(()) => self.pending_focus = Some(Region::Canvas),
                Err(why) => {
                    dialog.error = Some(why);
                    self.hand_over = Some(dialog);
                }
            },
        }
    }

    /// Hands the site over: the designer's line and note, the handover, then the guide beside the site file. The three
    /// commands and the guide are tried on a copy first and the guide is written before anything changes here, so a
    /// refusal or a failed write leaves the site as it was.
    fn hand_over_now(&mut self, dialog: &HandOverDialog) -> Result<(), String> {
        let Some(path) = self.path.clone() else { return Err(tr("Save the site first, so the guide can be written beside it.").to_owned()) };
        let blank = |text: &str| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
        let commands = [
            Command::SetDesigner { who: blank(&dialog.designer), designer: true },
            Command::SetHandoverNote { note: blank(&dialog.note), designer: true },
            Command::SetHandover { on: true, designer: true },
        ];
        let mut trial = self.doc.clone();
        for command in commands.clone() {
            trial.apply(command).map_err(|why| why.to_string())?;
        }
        let written = self.files.write_guide(&path, &guide::site_guide(trial.site()))?;
        for command in commands {
            self.apply(command).map_err(|why| why.to_string())?;
        }
        let file = written.file_name().map_or_else(|| GUIDE_FILE.to_owned(), |n| n.to_string_lossy().into_owned());
        self.status = format!(
            "{} {} {} {file} {}. {}",
            tr("Handed over"),
            crate::i18n::stop(&self.doc.site().name),
            tr("Wrote"),
            tr("beside the site file"),
            tr("Save the site to keep the handover.")
        );
        Ok(())
    }

    /// The question before the design is taken back: it starts on Cancel, and Esc closes it.
    pub(crate) fn take_back_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.take_back.take() else { return };
        #[derive(PartialEq)]
        enum Move {
            Stay,
            Cancel,
            Yes,
        }
        let mut mv = Move::Stay;
        let mut fresh = std::mem::take(&mut dialog.fresh);
        egui::Modal::new(Id::unique("webcraft-take-back")).show(ctx, |ui| {
            let title = tr("Take back the design");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::AlertDialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Cancel;
            }
            ui.heading(title);
            ui.label(tr("Take the design back, so that everything can be changed again?"));
            ui.label(tr(
                "Who may change what stays as you set it, and takes effect again when you hand the site over. The guide file stays where it is.",
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let cancel = ui.add(Button::new(tr("Cancel"))).tip(tr("Closes this window and keeps the design handed over."));
                if std::mem::take(&mut fresh) {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    mv = Move::Cancel;
                }
                if ui.add(Button::new(tr("Take back"))).tip(tr("Takes the design back, so you can change everything again.")).clicked() {
                    mv = Move::Yes;
                }
            });
        });
        match mv {
            Move::Stay => self.take_back = Some(dialog),
            Move::Cancel => {
                self.pending_focus = Some(Region::Canvas);
                self.status = tr("Cancelled.").to_owned();
            }
            Move::Yes => {
                self.pending_focus = Some(Region::Canvas);
                self.change(Command::SetHandover { on: false, designer: true }, tr("Took the design back. Everything can be changed again."));
            }
        }
    }
}

/// A list of lines under a heading, per page, or `none` when empty.
fn listing(ui: &mut Ui, heading: &str, pages: &[(String, Vec<String>)], none: &str) {
    ui.strong(heading);
    if pages.is_empty() {
        ui.label(none);
        return;
    }
    let mut shown = 0usize;
    let total: usize = pages.iter().map(|(_, items)| items.len()).sum();
    for (title, items) in pages {
        for item in items {
            if shown >= MAX_LISTED {
                break;
            }
            shown += 1;
            ui.label(format!("{title}: {item}"));
        }
    }
    if total > shown {
        ui.label(format!("{} {}", total - shown, tr("more")));
    }
}
