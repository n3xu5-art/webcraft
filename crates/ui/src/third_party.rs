//! The confirmation before another party comes into a site (`docs/design.md` §15.6, WC-17c), and the only road a video takes
//! into one. A modal alert dialog that says, before anything is added, who provides it, each origin it contacts and what each
//! is sent, what is stored on the reader's device, the rating in words and how long ago it was made, what a host's content
//! security policy will have to allow, and where the provider's terms are; then the video's own fields. Add sends
//! `AddThirdParty` with the designer's flag (the window is the one place that sets it), Change sends `SetVideo`, and Cancel
//! and Escape change nothing and give the keyboard back to where it was.
//!
//! It is opened from Insert → Widget… (a row of "From another party"), by Duplicate on a video, and by "Change the video…" in
//! Properties. Nothing here contacts anyone: the dialog shows what the catalogue says, and nothing is fetched, not even a
//! thumbnail.

use chrono::NaiveDate;
use egui::accesskit::Role;
use egui::{Button, Context, Key, Modifiers, TextEdit};
use webcraft_catalogue::{Item, get, words};
use webcraft_edit::{Command, ElementPath};
use webcraft_model::{Element, Tag, VideoHost, VideoLoad, video_error, video_id_in};

use crate::fits::Trial;
use crate::tips::Tip;
use crate::{App, tr};

/// What the confirmation is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Purpose {
    /// A new video, placed after the selection or at the end of it, as Insert places anything.
    Add,
    /// A copy of the video at this path, right after it.
    Copy(ElementPath),
    /// The fields of the video at this path.
    Change(ElementPath),
}

/// The dialog's state.
pub(crate) struct ThirdPartyDialog {
    purpose: Purpose,
    load: VideoLoad,
    /// The video's address or its id, as typed.
    address: String,
    title: String,
    /// The poster, a path in the site's folder; blank for none.
    poster: String,
    /// The address field has not had the keyboard yet.
    fresh: bool,
    /// Why the document refused it, until a field changes.
    refusal: Option<String>,
}

/// What the person asked of the dialog in one frame.
enum Answer {
    Confirm,
    Cancel,
}

/// The catalogue entry of the way a video loads.
fn entry_of(load: VideoLoad) -> Option<&'static Item> {
    get(match load {
        VideoLoad::Player => "youtube-player",
        VideoLoad::PosterFirst => "youtube-poster-first",
    })
}

/// Where the date comes from when the system clock can't be asked: the web build sets it to the browser's clock
/// (`std::time::SystemTime::now` panics on wasm32-unknown-unknown). Seconds since 1970-01-01 UTC.
static CLOCK: std::sync::OnceLock<fn() -> i64> = std::sync::OnceLock::new();

/// Gives the editor a clock to read the date from, once, in place of the system's. The desktop app never calls it.
pub fn set_clock(now_seconds: fn() -> i64) {
    // A second call changes nothing: the first clock stays.
    let _ = CLOCK.set(now_seconds);
}

/// Today, from the clock set with [`set_clock`] or else the system clock, as a date. Only the age of a rating is told from
/// it. On wasm32 with no clock set it is the day the epoch began, which tells no age, rather than a panic.
pub(crate) fn today() -> NaiveDate {
    #[cfg(not(target_arch = "wasm32"))]
    let system = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    #[cfg(target_arch = "wasm32")]
    let system = || 0;
    let seconds = CLOCK.get().map_or_else(system, |now| now());
    chrono::DateTime::from_timestamp(seconds, 0).map_or(NaiveDate::default(), |t| t.date_naive())
}

impl ThirdPartyDialog {
    fn new(purpose: Purpose, load: VideoLoad, address: String, title: String, poster: String) -> ThirdPartyDialog {
        ThirdPartyDialog { purpose, load, address, title, poster, fresh: true, refusal: None }
    }

    /// The poster as the model holds it: none when blank, and none for the plain player, which has nowhere to show one.
    fn poster_field(&self) -> Option<String> {
        let poster = self.poster.trim();
        (!poster.is_empty() && self.load == VideoLoad::PosterFirst).then(|| poster.to_owned())
    }

    /// The tag the fields make, or the sentence for what is wrong with them (nothing is said before anything is typed).
    fn tag(&self) -> Result<Tag, String> {
        let Some(id) = video_id_in(&self.address) else {
            return Err(tr("Give the video's address, or its 11-character id.").to_owned());
        };
        let title = self.title.clone();
        let poster = self.poster_field();
        match video_error(VideoHost::YouTube, &id, &title, poster.as_deref(), self.load) {
            Some(why) => Err(why),
            None => Ok(Tag::Video { host: VideoHost::YouTube, id, title, poster, load: self.load }),
        }
    }
}

impl App {
    /// Opens the confirmation for a new video, starting with the way the chosen entry loads.
    pub(crate) fn open_third_party(&mut self, item: &'static Item) {
        let load = if item.entry.id == "youtube-player" { VideoLoad::Player } else { VideoLoad::PosterFirst };
        self.third_party_dialog = Some(ThirdPartyDialog::new(Purpose::Add, load, String::new(), String::new(), String::new()));
    }

    /// Opens the confirmation for the video at `path` of the open page, to copy it (`copy`) or to change its fields.
    pub(crate) fn open_third_party_for(&mut self, path: &ElementPath, copy: bool) {
        let Some(element) = self.doc.open_page().and_then(|page| crate::layers::element_at(&page.body, path)) else { return };
        let Tag::Video { id, title, poster, load, .. } = &element.tag else { return };
        let address = id.clone();
        let purpose = if copy { Purpose::Copy(path.clone()) } else { Purpose::Change(path.clone()) };
        self.third_party_dialog = Some(ThirdPartyDialog::new(purpose, *load, address, title.clone(), poster.clone().unwrap_or_default()));
    }

    /// The confirmation, while it is open.
    pub(crate) fn third_party_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.third_party_dialog.take() else { return };
        let mut answer = None;
        let today = today();
        crate::dialog::show(ctx, "webcraft-third-party-dialog", |ui| {
            let name = match dialog.purpose {
                Purpose::Change(_) => tr("Change a video from another party"),
                _ => tr("Add a video from another party"),
            };
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::AlertDialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(Answer::Cancel);
            }
            ui.heading(name);
            ui.add_space(4.0);
            // What it brings in takes the height the window has, less what the fields and buttons below need (a scroll area of
            // words can't be reached by keyboard, so it scrolls only when the window is too short for all of it); the fields stay
            // in view below it, so the keyboard's first stop is never out of sight. (On a phone all of the dialog scrolls, to that stop.)
            let room = (ctx.content_rect().height() - 330.0).max(160.0);
            crate::dialog::list(ui, egui::ScrollArea::vertical().max_height(room).auto_shrink([false, true]), |ui| {
                if let Some(item) = entry_of(dialog.load) {
                    what_it_does(ui, item, today);
                }
            });
            ui.separator();
            fields(ui, &mut dialog, &mut answer);
            let problem = dialog.tag().err();
            if let Some(why) = &problem {
                ui.label(why);
            }
            if let Some(why) = &dialog.refusal {
                crate::dialog::answer(ui, format!("{} {why}", tr("Couldn't change the page:")).into());
            }
            ui.add_space(4.0);
            crate::dialog::last_row(ui, |ui| {
                let label = match dialog.purpose {
                    Purpose::Change(_) => tr("Change"),
                    _ => tr("Add"),
                };
                if ui.add_enabled(problem.is_none(), Button::new(label)).tip(tr("Makes the change to the video.")).clicked() {
                    answer = Some(Answer::Confirm);
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(Answer::Cancel);
                }
            });
        });
        match answer {
            None => self.third_party_dialog = Some(dialog),
            Some(Answer::Cancel) => {
                self.give_back_third_party_keyboard(&dialog.purpose);
                self.status = tr("Cancelled.").to_owned();
            }
            Some(Answer::Confirm) => self.confirm_third_party(dialog),
        }
    }

    /// The keyboard goes back to where the question was asked from: the Tag box of the properties, or the layer tree.
    fn give_back_third_party_keyboard(&mut self, purpose: &Purpose) {
        match purpose {
            Purpose::Change(_) => self.props.focus_tag(),
            _ => self.layers.focus = true,
        }
    }

    /// Sends the designer's command. The window is the only place that sets `designer`; when the document refuses (it may:
    /// the video can't stand where it was put), the dialog stays and says why.
    fn confirm_third_party(&mut self, mut dialog: ThirdPartyDialog) {
        let Ok(tag) = dialog.tag() else {
            self.third_party_dialog = Some(dialog);
            return;
        };
        let Tag::Video { host, id, title, poster, load } = tag.clone() else { return };
        let element = Element::new(tag, tr("Video"));
        let (command, done) = match &dialog.purpose {
            Purpose::Add => {
                let mut trial = Trial::new(self.doc.site(), self.doc.page(), self.doc.selection());
                match trial.place_video(&element) {
                    Ok(command) => (command, format!("{}: {}", tr("Added"), tr("Video (YouTube)"))),
                    Err(why) => {
                        self.refuse_third_party(dialog, why);
                        return;
                    }
                }
            }
            Purpose::Copy(path) => match path.split_last() {
                Some((last, parent)) => (
                    Command::AddThirdParty { parent: parent.to_vec(), index: last.saturating_add(1), element, designer: true },
                    tr("Duplicated.").to_owned(),
                ),
                None => return,
            },
            Purpose::Change(path) => {
                (Command::SetVideo { path: path.clone(), host, id, title, poster, load, designer: true }, tr("Changed the video.").to_owned())
            }
        };
        match self.apply(command) {
            Ok(()) => {
                self.give_back_third_party_keyboard(&dialog.purpose);
                self.status = done;
            }
            Err(why) => {
                dialog.refusal = Some(why.to_string());
                self.status = format!("{} {why}", tr("Couldn't change the page:"));
                self.third_party_dialog = Some(dialog);
            }
        }
    }

    fn refuse_third_party(&mut self, mut dialog: ThirdPartyDialog, why: String) {
        self.status = format!("{} {why}", tr("Couldn't change the page:"));
        dialog.refusal = Some(why);
        self.third_party_dialog = Some(dialog);
    }
}

/// What the video does, said before anything is added: the provider, each origin and what it receives, what is stored, the
/// rating and its age, the policy additions, and the terms.
fn what_it_does(ui: &mut egui::Ui, item: &Item, today: NaiveDate) {
    let entry = &item.entry;
    ui.strong(tr("What this brings into your site"));
    ui.label(format!("{}: {}", tr("Provided by"), entry.provider.as_deref().unwrap_or_default()));
    match item.entry.id.as_str() {
        "youtube-player" => ui.label(tr("The player is in the page as it loads: the reader's browser contacts the provider before the reader does anything.")),
        _ => ui.label(tr("Nothing leaves your site until the reader presses Play here. Until then there is a link to the video and, if you choose one, a picture of your own.")),
    };
    ui.add_space(4.0);
    ui.strong(tr("Origins contacted, and what each receives"));
    for origin in &entry.origins {
        ui.label(format!("{}: {}", origin.host, origin.receives));
    }
    ui.add_space(4.0);
    ui.strong(tr("Kept on the reader's device"));
    if entry.stores.is_empty() {
        ui.label(tr("Your page stores nothing itself. The player, once it loads, may store data on the reader's device for its own domain (cookies or local storage); what, and why, is the provider's to say."));
    } else {
        for store in &entry.stores {
            ui.label(format!("{}: {}", store.key, store.values.join(", ")));
        }
    }
    ui.add_space(4.0);
    ui.strong(tr("Rating"));
    ui.label(words::told(&item.rating()));
    if let Some(ago) = words::rated_ago(item, today) {
        ui.label(ago);
    }
    ui.add_space(4.0);
    ui.strong(tr("A host will need to allow"));
    for line in &entry.csp {
        ui.label(line);
    }
    if let Some(terms) = &entry.terms {
        ui.add_space(4.0);
        ui.hyperlink_to(format!("{} ({terms})", tr("The provider's terms")), terms).tip(tr("Opens the provider's terms in your browser."));
    }
}

/// The video's own fields.
fn fields(ui: &mut egui::Ui, dialog: &mut ThirdPartyDialog, answer: &mut Option<Answer>) {
    ui.strong(tr("The video"));
    let before = (dialog.address.clone(), dialog.title.clone(), dialog.poster.clone(), dialog.load);
    let prompt = ui.label(tr("Video address or id"));
    let address = ui
        .add(TextEdit::singleline(&mut dialog.address).desired_width(360.0))
        .labelled_by(prompt.id)
        .tip(tr("The web address or the id of the video."));
    if std::mem::take(&mut dialog.fresh) {
        address.request_focus();
    }
    let prompt = ui.label(tr("Title"));
    let title = ui
        .add(TextEdit::singleline(&mut dialog.title).desired_width(360.0))
        .labelled_by(prompt.id)
        .tip(tr("A short name for the video, which readers and screen readers see."));
    ui.label(tr("How it loads"));
    crate::dialog::row(ui, |ui| {
        ui.radio_value(&mut dialog.load, VideoLoad::PosterFirst, tr("Poster first: loads the player when the reader asks"))
            .tip(tr("Shows a picture first, so the page loads fast and nothing is fetched until the reader plays."));
        ui.radio_value(&mut dialog.load, VideoLoad::Player, tr("Plain player: loads as the page loads"))
            .tip(tr("Loads the player with the page, which tells the provider that someone visited."));
    });
    if dialog.load == VideoLoad::PosterFirst {
        let prompt = ui.label(tr("Poster: a picture in your site's folder, like images/poster.jpg (optional)"));
        ui.add(TextEdit::singleline(&mut dialog.poster).desired_width(360.0))
            .labelled_by(prompt.id)
            .tip(tr("The path of the picture shown before the video plays."));
    }
    if before != (dialog.address.clone(), dialog.title.clone(), dialog.poster.clone(), dialog.load) {
        dialog.refusal = None;
    }
    // Enter in a field adds, once it can.
    let enter = (address.lost_focus() || title.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
    if enter && dialog.tag().is_ok() {
        *answer = Some(Answer::Confirm);
    }
}
