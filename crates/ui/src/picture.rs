//! Replacing a picture (WC-16e): a dialog that asks the person to choose the new picture, then sets the image's source and
//! keeps its alt text, or takes new alt text in the same dialog. It is opened by the Replace picture button in simple mode and
//! by the agent tool `replace_picture`; either way **the person chooses the file** in their own picker, and the dialog only
//! ever learns a path from that answer. An agent never names a file: the tool takes the element's path and nothing else.

use egui::accesskit::Role;
use egui::{Button, Context, Key, Modifiers, RichText, TextEdit};
use webcraft_edit::{Command, Document, ElementPath};
use webcraft_model::{Alt, Tag};

use crate::files::{Answer, Ask};
use crate::layers::element_at;
use crate::regions::Region;
use crate::tips::Tip;
use crate::{App, tr};

/// A picture the person chose, read and waiting for Replace picture.
struct Chosen {
    name: String,
    extension: String,
    bytes: Vec<u8>,
}

/// The Replace picture dialog's state.
pub struct PictureDialog {
    page: usize,
    path: ElementPath,
    /// What the element is called, for the sentences.
    label: String,
    alt: String,
    decorative: bool,
    chosen: Option<Chosen>,
    /// The agent that asked, if one did: the dialog says so.
    by_claude: bool,
    /// The Choose button has not had the keyboard yet.
    fresh: bool,
    /// The picker is open.
    asking: Option<Ask>,
    error: Option<String>,
}

/// A file name for a new picture from the one the person chose: `a-z`, `0-9` and `-`, at most 40 characters.
fn stem_of(name: &str) -> String {
    let base = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let mut out = String::new();
    for c in base.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    // 200 characters: room in a file name's 255 bytes (POSIX NAME_MAX on common file systems) for the extension and a number that
    // keeps it apart from another. It was 40, for taste.
    let out: String = out.trim_end_matches('-').chars().take(200).collect();
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() { "picture".to_owned() } else { out }
}

impl App {
    /// Opens the Replace picture dialog for the image at `path` of the open page. `Err` is the sentence for why it can't be
    /// replaced (not a picture, or locked); nothing opens then. `by_claude` says an agent asked.
    pub(crate) fn open_picture(&mut self, path: &ElementPath, by_claude: bool) -> Result<(), String> {
        let element =
            self.doc.open_page().and_then(|p| element_at(&p.body, path)).cloned().ok_or_else(|| tr("There is no picture there.").to_owned())?;
        let Tag::Img { alt, .. } = &element.tag else {
            return Err(tr("That isn't a picture.").to_owned());
        };
        // The document judges first, on a copy: a picture that is locked says so now, before anyone chooses a file.
        let mut trial: Document = self.doc.clone();
        trial.apply(Command::SetTag { path: path.clone(), tag: element.tag.clone() }).map_err(|why| why.to_string())?;
        let (text, decorative) = match alt {
            Alt::Text(text) => (text.clone(), false),
            Alt::Decorative => (String::new(), true),
        };
        let label = if element.name.trim().is_empty() { tr("picture").to_owned() } else { element.name.trim().to_owned() };
        self.picture = Some(PictureDialog {
            page: self.doc.page(),
            path: path.clone(),
            label,
            alt: text,
            decorative,
            chosen: None,
            by_claude,
            fresh: true,
            asking: None,
            error: None,
        });
        Ok(())
    }

    /// The picker's answer: the picture is read, and waits for Replace picture.
    pub(crate) fn picture_answered(&mut self, answer: Answer) {
        let Some(mut dialog) = self.picture.take() else { return };
        dialog.asking = None;
        dialog.fresh = true;
        if let Answer::Path(file) = answer {
            match self.files.read_image(&file) {
                Ok((extension, bytes)) => {
                    let name = file.file_name().map_or_else(|| tr("picture").to_owned(), |n| n.to_string_lossy().into_owned());
                    dialog.chosen = Some(Chosen { name, extension, bytes });
                    dialog.error = None;
                }
                Err(why) => dialog.error = Some(why),
            }
        }
        self.picture = Some(dialog);
    }

    /// The Replace picture dialog, while it is open.
    pub(crate) fn picture_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.picture.take() else { return };
        #[derive(PartialEq)]
        enum Move {
            Stay,
            Cancel,
            Choose,
            Replace,
        }
        let mut mv = Move::Stay;
        let waiting = dialog.asking.is_some();
        crate::dialog::show(ctx, "webcraft-replace-picture", |ui| {
            let name = tr("Replace the picture");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) && !waiting {
                mv = Move::Cancel;
            }
            ui.heading(name);
            if dialog.by_claude {
                ui.label(format!("{} {}", tr("Claude asks you to choose a new picture for"), crate::i18n::stop(&dialog.label)));
            } else {
                ui.label(format!("{} {}", tr("Choose a new picture for"), crate::i18n::stop(&dialog.label)));
            }
            let choose = ui.add_enabled(!waiting, Button::new(tr("Choose a picture…"))).tip(tr("Opens a window to pick a picture file."));
            if std::mem::take(&mut dialog.fresh) {
                choose.request_focus();
            }
            if choose.clicked() {
                mv = Move::Choose;
            }
            match &dialog.chosen {
                Some(chosen) => ui.label(format!("{} {}", tr("Chosen:"), chosen.name)),
                None => ui.label(tr("No picture chosen yet.")),
            };
            let prompt = ui.label(tr("Alt text: what the picture shows"));
            ui.add(TextEdit::singleline(&mut dialog.alt).desired_width(360.0))
                .labelled_by(prompt.id)
                .tip(tr("Words that say what the picture shows, for people who cannot see it."));
            ui.checkbox(&mut dialog.decorative, tr("Decorative"))
                .tip(tr("Marks the picture as only decoration, so screen readers skip it and it needs no alt text."));
            ui.label(tr("The description stays as it was unless you change it here."));
            if let Some(why) = &dialog.error {
                crate::dialog::answer(ui, RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
            }
            let ready = dialog.chosen.is_some() && (dialog.decorative || !dialog.alt.trim().is_empty());
            ui.add_space(4.0);
            crate::dialog::last_row(ui, |ui| {
                if ui
                    .add_enabled(ready && !waiting, Button::new(tr("Replace picture")))
                    .tip(tr("Puts the chosen picture in place of the old one."))
                    .clicked()
                {
                    mv = Move::Replace;
                }
                if ui.add_enabled(!waiting, Button::new(tr("Cancel"))).tip(tr("Closes this window and changes nothing.")).clicked() {
                    mv = Move::Cancel;
                }
            });
        });
        match mv {
            Move::Stay => self.picture = Some(dialog),
            Move::Cancel => {
                self.pending_focus = Some(Region::Canvas);
                self.status = tr("Cancelled.").to_owned();
            }
            Move::Choose => match self.files.choose_image() {
                Some(ask) => {
                    dialog.asking = Some(ask);
                    self.pending.push((ask, crate::app::Pending::Picture));
                    self.picture = Some(dialog);
                }
                None => {
                    dialog.error = Some(tr("Choosing a picture isn't available here.").to_owned());
                    self.picture = Some(dialog);
                }
            },
            Move::Replace => match self.replace_picture_now(&dialog) {
                Ok(said) => {
                    self.pending_focus = Some(Region::Canvas);
                    self.status = said;
                }
                Err(why) => {
                    dialog.error = Some(why);
                    self.picture = Some(dialog);
                }
            },
        }
    }

    /// Saves the chosen picture into the site's folder, then sets the image's source and alt text as one ordinary change.
    /// The document judges it on a copy first, so a refusal leaves no file behind.
    fn replace_picture_now(&mut self, dialog: &PictureDialog) -> Result<String, String> {
        let Some(chosen) = &dialog.chosen else { return Err(tr("Choose a picture first.").to_owned()) };
        let dir = self
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
            .ok_or_else(|| tr("Save the site first, so it has a folder to keep the picture in.").to_owned())?;
        let alt = if dialog.decorative { Alt::Decorative } else { Alt::Text(dialog.alt.trim().to_owned()) };
        let command = |src: &str| Command::SetTag { path: dialog.path.clone(), tag: Tag::Img { src: src.to_owned(), alt: alt.clone() } };
        let stem = stem_of(&chosen.name);
        let mut trial = self.doc.clone();
        trial.set_page(dialog.page).map_err(|why| why.to_string())?;
        trial.apply(command(&format!("images/{stem}.{}", chosen.extension))).map_err(|why| why.to_string())?;
        let src = self
            .files
            .write_image(&dir, &stem, &chosen.extension, &chosen.bytes)
            .map_err(|why| format!("{} {why}", tr("Couldn't save the picture:")))?;
        if dialog.page != self.doc.page() {
            self.doc.set_page(dialog.page).map_err(|why| why.to_string())?;
            self.layers.forget_rows();
        }
        self.apply(command(&src)).map_err(|why| why.to_string())?;
        let _ = self.doc.select(Some(dialog.path.clone()));
        self.announced = (self.generation, self.doc.selection().cloned());
        Ok(format!("{} {} {} {}", tr("Replaced the picture of"), crate::i18n::stop(&dialog.label), tr("Saved as"), crate::i18n::stop(&src)))
    }
}
