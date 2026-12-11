//! A reader's notes in the editor (`docs/design.md` §14.4, WC-16c): File → Open Notes reads the snapshots a review
//! draft sent or saved (`webcraft_edit::notes`), and the Notes area lists what is still open as a list the keyboard
//! walks, grouped by page. A blank or a picture is a proposal: Accept applies it as an ordinary command, with undo;
//! Dismiss puts it away for the session. Answers and comments are read, then dismissed. Nothing is applied on its own,
//! and nothing is kept in the site.
//!
//! The same three actions are the agents' tools `review_notes`, `accept_note` and `dismiss_note` ([`App::control`]):
//! they list, accept and dismiss what a person opened, and open nothing by path.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui::{Button, ScrollArea, Ui};
use serde::Serialize;
use webcraft_edit::ElementPath;
use webcraft_edit::notes::{self, FileKind, Item, Kind, Proposal, State, read_snapshot};

use crate::layers::{element_at, excerpt};
use crate::listbox::{Event, ListBox};
use crate::tips::Tip;
use crate::{App, tags, tr};

/// The most notes `review_notes` lists in one answer.
const MAX_LISTED: usize = 500;
/// The most characters of a note's words `review_notes` gives for one note.
const MAX_WORDS: usize = 2000;
/// How many of the files a person opened that were left out are told one by one.
const SHOWN_SKIPPED: usize = 3;

/// The items as last worked out, for one revision of one document and one state of the open notes.
struct Cached {
    generation: u64,
    revision: u64,
    notes: u64,
    items: Rc<Vec<Item>>,
}

/// What the Notes area remembers. It is dropped when another document opens.
#[derive(Default)]
pub struct NotesState {
    cached: Option<Cached>,
    /// The row that has the ring.
    active: usize,
    /// Why accepting a note was refused, by the note's id, until it is accepted or the note changes.
    refused: BTreeMap<String, String>,
    /// The list takes the keyboard on the next frame: after Accept or Dismiss, which move on to the next note.
    focus_list: bool,
}

/// The kind of a note, in words.
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Blank => tr("Blank"),
        Kind::Answer => tr("Answer"),
        Kind::Comment => tr("Comment"),
        Kind::Photo => tr("Photo"),
        Kind::File => tr("File"),
        Kind::General => tr("General comments"),
    }
}

/// A file's size in words.
fn size_text(bytes: usize) -> String {
    if bytes >= 1_000_000 {
        format!("{}.{} {}", bytes / 1_000_000, bytes % 1_000_000 / 100_000, tr("MB"))
    } else if bytes >= 1000 {
        format!("{} {}", bytes / 1000, tr("KB"))
    } else {
        format!("{bytes} {}", tr("bytes"))
    }
}

/// `text` cut to at most `max` characters, with whether it was cut.
fn clip(text: &str, max: usize) -> (String, bool) {
    match text.char_indices().nth(max) {
        Some((at, _)) => (format!("{}…", text.get(..at).unwrap_or_default()), true),
        None => (text.to_owned(), false),
    }
}

/// The page's title, or its slug.
fn page_title(site: &webcraft_model::Site, slug: &str) -> String {
    match site.pages.iter().find(|p| p.slug == slug) {
        Some(page) if !page.title.trim().is_empty() => page.title.clone(),
        _ => slug.to_owned(),
    }
}

/// What the item is about: its layer name, or the kind of element, or the mark's own words.
fn layer_of(site: &webcraft_model::Site, item: &Item) -> String {
    if !item.layer.is_empty() {
        return item.layer.clone();
    }
    let element = item.path.as_ref().and_then(|path| site.pages.iter().find(|p| p.slug == item.page).and_then(|p| element_at(&p.body, path)));
    match element {
        Some(element) => tags::kind_name(&element.tag).map_or_else(|| crate::layers::tag_name(&element.tag), str::to_owned),
        None => String::new(),
    }
}

/// What a person is told of one note, as the list row says it: where it is, what it is and where it stands. The kind
/// and the state are in the name, so a screen reader says them without anything else.
fn row_text(site: &webcraft_model::Site, item: &Item, refused: Option<&String>) -> String {
    let layer = layer_of(site, item);
    let what = match (&item.file, item.kind) {
        (Some(file), _) => format!("{}, {}", file.name, size_text(file.size)),
        (None, _) => excerpt(&item.words),
    };
    let words = if item.file.is_some() && !item.words.trim().is_empty() { format!("{what}: {}", excerpt(&item.words)) } else { what };
    let state = match (&item.state, refused) {
        (_, Some(why)) => format!("{}: {why}", tr("refused")),
        (State::Gone, _) => tr("no longer on the page").to_owned(),
        (State::Waiting, _) => tr("waiting for the host").to_owned(),
        (State::Unplaced(_), _) => tr("not placed").to_owned(),
        (State::Open, _) if item.proposal.is_some() => tr("proposal").to_owned(),
        (State::Open, _) => tr("to read, then dismiss").to_owned(),
    };
    let place = if layer.is_empty() { String::new() } else { format!("{layer}: ") };
    format!("{}: {}: {place}{words} ({state})", page_title(site, &item.page), kind_name(item.kind))
}

/// What accepting `item` would do, as a sentence, for the agent and the status line: "Change Headline to “…”".
fn change_sentence(site: &webcraft_model::Site, item: &Item) -> String {
    let layer = layer_of(site, item);
    match &item.proposal {
        Some(Proposal::Text { text, .. }) => format!("{} {layer} {} “{}”", tr("Change"), tr("to"), excerpt(text)),
        Some(Proposal::Photo { .. }) => format!("{} {layer}", tr("Save the picture and show it in")),
        Some(Proposal::Video { .. }) => tr("Save the video into the site's folder (it isn't placed: WebCraft has no video element)").to_owned(),
        None => String::new(),
    }
}

impl App {
    /// The open notes' items for the document as it is, kept per revision.
    pub(crate) fn note_items(&mut self) -> Rc<Vec<Item>> {
        let key = (self.generation, self.doc.revision(), self.notes.version());
        if let Some(cached) = &self.notes_state.cached
            && (cached.generation, cached.revision, cached.notes) == key
        {
            return cached.items.clone();
        }
        let items = Rc::new(self.notes.items(self.doc.site()));
        self.notes_state.cached = Some(Cached { generation: key.0, revision: key.1, notes: key.2, items: items.clone() });
        items
    }

    /// "Notes (3)": the heading of the area, which is its tab.
    pub(crate) fn notes_title(&mut self) -> String {
        format!("{} ({})", tr("Notes"), self.note_items().len())
    }

    // -----------------------------------------------------------------------------------------
    // Opening

    /// File → Open Notes… (`folder` false: one or more files) and Open Notes Folder… (`folder` true).
    pub(crate) fn ask_open_notes(&mut self, folder: bool) {
        match self.files.open_notes(folder) {
            Some(ask) => self.pending.push((ask, crate::app::Pending::OpenNotes(folder))),
            None => self.status = tr("Opening notes isn't available here.").to_owned(),
        }
    }

    /// Opens the notes in `paths`, one snapshot each.
    pub(crate) fn open_notes_files(&mut self, paths: &[PathBuf]) {
        let mut said = Said::default();
        for path in paths.iter().take(notes::MAX_FOLDER_FILES) {
            self.open_notes_file(path, &mut said);
        }
        if paths.len() > notes::MAX_FOLDER_FILES {
            said.skipped.push(format!("{} {} {}", tr("Only the first"), notes::MAX_FOLDER_FILES, tr("files were read.")));
        }
        self.finish_opening(said);
    }

    /// Opens the notes files in the folder `dir`; a file that isn't notes is skipped and said.
    pub(crate) fn open_notes_folder(&mut self, dir: &Path) {
        let folder = match self.files.read_notes_folder(dir) {
            Ok(folder) => folder,
            Err(why) => {
                self.fail(tr("Couldn't open the notes folder"), why);
                return;
            }
        };
        let mut said = Said { skipped: folder.skipped, ..Said::default() };
        for path in folder.files.iter().take(notes::MAX_FOLDER_FILES) {
            self.open_notes_file(path, &mut said);
        }
        self.finish_opening(said);
    }

    fn open_notes_file(&mut self, path: &Path, said: &mut Said) {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let text = match self.files.read(path) {
            Ok(text) => text,
            Err(why) => {
                said.skipped.push(format!("{name}: {why}"));
                return;
            }
        };
        self.open_notes_text(&name, &text, said);
    }

    /// Opens one snapshot's text (from a file, or from a host's `notes`): one more opened, or one more skipped with its sentence.
    pub(crate) fn open_notes_text(&mut self, name: &str, text: &str, said: &mut Said) {
        match read_snapshot(text).and_then(|snapshot| self.notes.add(snapshot)) {
            Ok(notes::Added::Older) => said.older += 1,
            Ok(_) => said.opened += 1,
            Err(why) => said.skipped.push(format!("{name}: {why}")),
        }
    }

    /// Shows the Notes area and says what was opened and what wasn't.
    pub(crate) fn finish_opening(&mut self, said: Said) {
        self.notes_state.refused.clear();
        let items = self.note_items();
        let mut sentence = match said.opened {
            0 => tr("No notes were opened.").to_owned(),
            1 => tr("Opened 1 file of notes.").to_owned(),
            n => format!("{} {n} {}", tr("Opened"), tr("files of notes.")),
        };
        if said.older > 0 {
            sentence = format!("{sentence} {} {} {}", said.older, tr("older"), tr("were left out: a newer one from the same reader is open."));
        }
        sentence = format!("{sentence} {} {}", items.len(), if items.len() == 1 { tr("note is waiting.") } else { tr("notes are waiting.") });
        for why in said.skipped.iter().take(SHOWN_SKIPPED) {
            sentence = format!("{sentence} {} {why}", tr("Skipped:"));
        }
        let more = said.skipped.len().saturating_sub(SHOWN_SKIPPED);
        if more > 0 {
            sentence = format!("{sentence} {more} {}", tr("more files were skipped."));
        }
        if said.opened > 0 {
            self.show_notes = true;
            self.notes_state.active = 0;
        }
        self.status = sentence;
    }

    // -----------------------------------------------------------------------------------------
    // The area

    /// The Notes area's contents.
    pub(crate) fn notes_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let items = self.note_items();
        if items.is_empty() {
            ui.label(if self.notes.is_empty() {
                tr("No notes open. File, Open Notes… reads the notes a reader sent or saved.")
            } else {
                tr("Nothing is left to do in the notes that are open.")
            });
            return;
        }
        let rows: Vec<String> = items.iter().map(|item| row_text(self.doc.site(), item, self.notes_state.refused.get(&item.id))).collect();
        let active = self.notes_state.active.min(rows.len().saturating_sub(1));
        self.notes_state.active = active;
        let listening = self.lists_listening(&ctx);
        let focus = std::mem::take(&mut self.notes_state.focus_list);
        let room = (ui.available_height() - 3.0 * ui.spacing().interact_size.y).max(60.0);
        let events = ScrollArea::vertical()
            .max_height(room)
            .auto_shrink([false, true])
            .id_salt("webcraft-notes-scroll")
            .show(ui, |ui| {
                // Its own id, so that two areas with a list (Problems and Notes, say) in one panel don't clash.
                ui.push_id("webcraft-notes-list", |ui| {
                    ListBox::new(tr("Notes"), &rows, Some(active)).listening(listening).request_focus(focus).reveal_active(true).show(ui)
                })
                .inner
            })
            .inner;
        // The active note in full: the list's rows are one line each.
        let mut asked = None;
        if let Some(item) = items.get(active) {
            ui.horizontal(|ui| {
                let accept = ui
                    .add_enabled(item.proposal.is_some() && matches!(item.state, State::Open), Button::new(tr("Accept")))
                    .tip(tr("Makes the change this note proposes."));
                if accept.clicked() {
                    asked = Some(true);
                }
                if ui.add(Button::new(tr("Dismiss"))).tip(tr("Closes this note and changes nothing.")).clicked() {
                    asked = Some(false);
                }
            });
            ui.label(self.detail(item));
        }
        for event in events {
            match event {
                Event::Move(index) => {
                    self.notes_state.active = index;
                    self.show_note(&items, index);
                }
                Event::Activate(index) => {
                    self.notes_state.active = index;
                    if items.get(index).is_some_and(|i| i.proposal.is_some()) {
                        asked = Some(true);
                    }
                }
                Event::Delete(index) => {
                    self.notes_state.active = index;
                    asked = Some(false);
                }
                Event::Shift(..) => {}
            }
        }
        let Some(item) = items.get(self.notes_state.active) else { return };
        match asked {
            Some(true) => self.accept_from_panel(&item.id.clone()),
            Some(false) => self.dismiss_from_panel(&item.id.clone()),
            None => {}
        }
    }

    /// Everything about the active note, which its one-line row can't hold.
    fn detail(&self, item: &Item) -> String {
        let site = self.doc.site();
        let mut parts = Vec::new();
        if !item.sender.trim().is_empty() {
            parts.push(format!("{} {}", tr("From"), item.sender));
        }
        if !item.words.trim().is_empty() {
            parts.push(clip(&item.words, MAX_WORDS).0);
        }
        if let State::Unplaced(why) = &item.state {
            parts.push(why.clone());
        }
        if let Some(warning) = &item.warning {
            parts.push(warning.clone());
        }
        if item.proposal.is_some() {
            parts.push(format!("{}: {}.", tr("Accepting will"), change_sentence(site, item)));
        }
        if let Some(why) = self.notes_state.refused.get(&item.id) {
            parts.push(format!("{}: {why}", tr("Refused")));
        }
        parts.join("\n")
    }

    /// Selects the element of note `index` (opening its page), so the person sees what it is about.
    fn show_note(&mut self, items: &[Item], index: usize) {
        let Some(item) = items.get(index) else { return };
        let Some(page) = self.doc.site().pages.iter().position(|p| p.slug == item.page) else { return };
        let Some(path) = item.path.clone() else { return };
        if page != self.doc.page() {
            if self.doc.set_page(page).is_err() {
                return;
            }
            self.layers.forget_rows();
        }
        // An element that has gone since is nothing to select.
        let _ = self.doc.select(Some(path));
    }

    /// Accept pressed in the area: the result is said in the status line, which is a live region, and the keyboard
    /// goes on to the next note.
    fn accept_from_panel(&mut self, id: &str) {
        let said = match self.accept_note(id) {
            Ok(done) => done.said,
            Err(why) => why,
        };
        self.after_note(said);
    }

    fn dismiss_from_panel(&mut self, id: &str) {
        let said = match self.dismiss_note(id) {
            Ok(said) => said,
            Err(why) => why,
        };
        self.after_note(said);
    }

    /// Says what happened and what is next, and puts the keyboard on the next note (or, with none left, on the
    /// area's heading, so it is never lost).
    fn after_note(&mut self, said: String) {
        let items = self.note_items();
        let active = self.notes_state.active.min(items.len().saturating_sub(1));
        self.notes_state.active = active;
        let next = match items.get(active) {
            Some(item) => {
                format!("{} {}", tr("Next:"), row_text(self.doc.site(), item, self.notes_state.refused.get(&item.id)))
            }
            None => tr("No notes are left.").to_owned(),
        };
        self.status = format!("{said} {next}");
        if items.is_empty() {
            self.pending_focus = Some(crate::Region::Notes);
            self.focus = Some(crate::Region::Notes);
        } else {
            self.notes_state.focus_list = true;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Accept and dismiss: the area's and the agents'

    /// Accepts the note `id`: applies its proposal as one ordinary command (after saving its picture, for a photo), so
    /// one undo takes it back. The error is one sentence, shown on the note.
    pub(crate) fn accept_note(&mut self, id: &str) -> Result<Accepted, String> {
        let result = self.accept_note_inner(id);
        match &result {
            Ok(_) => {
                self.notes_state.refused.remove(id);
            }
            Err(why) => {
                self.notes_state.refused.insert(id.to_owned(), why.clone());
            }
        }
        result
    }

    fn accept_note_inner(&mut self, id: &str) -> Result<Accepted, String> {
        let items = self.note_items();
        let item = items.iter().find(|i| i.id == id).ok_or_else(|| tr("There is no such note open.").to_owned())?;
        let proposal = item.proposal.clone().filter(|_| matches!(item.state, State::Open)).ok_or_else(|| {
            tr("That note has nothing to apply: read it, then dismiss it. A picture that isn't placed or is waiting for the host can't be accepted.")
                .to_owned()
        })?;
        let page = self
            .doc
            .site()
            .pages
            .iter()
            .position(|p| p.slug == item.page)
            .ok_or_else(|| tr("That note's page is no longer in the site.").to_owned())?;
        let layer = layer_of(self.doc.site(), item);
        // Where a picture goes: the folder the site was saved in.
        let dir = match proposal.file() {
            Some(_) => Some(
                self.path
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
                    .ok_or_else(|| tr("Save the site first, so it has a folder to keep the picture in.").to_owned())?,
            ),
            None => None,
        };
        // The document judges first, on a copy, so that a refusal (a locked element, a place a picture can't go) leaves
        // no file behind.
        let planned = proposal.file().map(|f| format!("images/{}.{}", f.stem, f.extension)).unwrap_or_default();
        if let Some(command) = proposal.command(&planned) {
            let mut trial = self.doc.clone();
            trial.set_page(page).map_err(|why| why.to_string())?;
            trial.apply(command).map_err(|why| format!("{} {why}", tr("The site wouldn't take that:")))?;
        }
        let saved = match (&dir, proposal.file()) {
            (Some(dir), Some(file)) => Some(
                self.files
                    .write_image(dir, &file.stem, file.extension, &file.bytes)
                    .map_err(|why| format!("{} {why}", tr("Couldn't save the file:")))?,
            ),
            _ => None,
        };
        let name = saved.clone().unwrap_or_default();
        let said = match &proposal {
            Proposal::Text { text, .. } => format!("{} {layer} {} “{}”.", tr("Changed"), tr("to"), excerpt(text)),
            Proposal::Photo { .. } => {
                format!("{} {} {} {}", tr("Showed the picture in"), crate::i18n::stop(&layer), tr("Saved as"), crate::i18n::stop(&name))
            }
            Proposal::Video { .. } => {
                format!("{} {} {}", tr("Saved the video as"), crate::i18n::stop(&name), tr("WebCraft has no video element, so it isn't placed."))
            }
        };
        match proposal.command(&name) {
            Some(command) => {
                if page != self.doc.page() {
                    self.doc.set_page(page).map_err(|why| why.to_string())?;
                    self.layers.forget_rows();
                }
                self.apply(command).map_err(|why| format!("{} {why}", tr("The site wouldn't take that:")))?;
                if let Some(path) = &item.path {
                    // The element it is about, if it is still where it was.
                    let _ = self.doc.select(Some(path.clone()));
                }
            }
            // A video changes nothing in the site: it is put away so it is not offered again this session.
            None => self.notes.dismiss(item),
        }
        self.announced = (self.generation, self.doc.selection().cloned());
        Ok(Accepted { said, saved, selection: self.doc.selection().cloned(), open_page: self.doc.page() })
    }

    /// Dismisses the note `id` for the session.
    pub(crate) fn dismiss_note(&mut self, id: &str) -> Result<String, String> {
        let items = self.note_items();
        let item = items.iter().find(|i| i.id == id).ok_or_else(|| tr("There is no such note open.").to_owned())?;
        self.notes.dismiss(item);
        self.notes_state.refused.remove(id);
        Ok(format!("{} {}", tr("Dismissed:"), row_text(self.doc.site(), item, None)))
    }

    // -----------------------------------------------------------------------------------------
    // The agents' tools

    /// `review_notes`: what is open, as a person opened it.
    pub(crate) fn tool_review_notes(&mut self) -> Result<serde_json::Value, String> {
        let items = self.note_items();
        let site = self.doc.site();
        let notes: Vec<NoteOut> = items
            .iter()
            .take(MAX_LISTED)
            .map(|item| {
                let (words, cut) = clip(&item.words, MAX_WORDS);
                let (state, why) = match &item.state {
                    State::Open => ("open", None),
                    State::Gone => ("gone", Some(tr("It is no longer on the page.").to_owned())),
                    State::Waiting => ("waiting", Some(tr("The host has the file; fetching it isn't built yet.").to_owned())),
                    State::Unplaced(why) => ("unplaced", Some(why.clone())),
                };
                NoteOut {
                    note_id: item.id.clone(),
                    kind: item.kind.word(),
                    page: item.page.clone(),
                    path: item.path.clone(),
                    layer: layer_of(site, item),
                    words,
                    cut,
                    sender: item.sender.clone(),
                    file: item.file.as_ref().map(|f| FileOut { name: f.name.clone(), size: f.size, kind: file_kind(f.kind) }),
                    state,
                    why: why.or_else(|| item.warning.clone()),
                    has_proposal: item.proposal.is_some() && matches!(item.state, State::Open),
                    proposal: item.proposal.as_ref().map(|_| change_sentence(site, item)),
                    refused: self.notes_state.refused.get(&item.id).cloned(),
                }
            })
            .collect();
        let said = if self.notes.is_empty() {
            tr("No notes are open. A person opens them in the window with File, Open Notes.").to_owned()
        } else {
            format!("{} {}", items.len(), if items.len() == 1 { tr("note is open.") } else { tr("notes are open.") })
        };
        serde_json::to_value(NotesOut { count: items.len(), truncated: items.len() > MAX_LISTED, said, notes }).map_err(|why| why.to_string())
    }

    /// `accept_note`.
    pub(crate) fn tool_accept_note(&mut self, params: &serde_json::Value) -> Result<serde_json::Value, String> {
        self.refuse_while_asking()?;
        let NoteArgs { note_id } = crate::control::arguments(params)?;
        // What an agent does with a reader's note is judged as all it does is: on a site that seals, not in a form (WC-35a).
        let before = self.doc.clone();
        let accepted = self.accept_note(&note_id).and_then(|done| match webcraft_edit::agent_keeps_sealing(before.site(), self.doc.site()) {
            Ok(()) => Ok(done),
            Err(why) => {
                self.doc = before;
                self.layers.forget_rows();
                Err(format!("{} {}", why, tr("Nothing was changed.")))
            }
        });
        match accepted {
            Ok(done) => {
                let said = format!("{}: {}", tr("An agent"), done.said);
                self.agent_status(said.clone());
                self.after_agent_note();
                serde_json::to_value(AcceptOut { note_id, said, saved: done.saved, selection: done.selection, open_page: done.open_page })
                    .map_err(|why| why.to_string())
            }
            Err(why) => {
                self.agent_status(format!("{}: {} {why}", tr("An agent"), tr("Couldn't accept a note:")));
                Err(why)
            }
        }
    }

    /// `dismiss_note`.
    pub(crate) fn tool_dismiss_note(&mut self, params: &serde_json::Value) -> Result<serde_json::Value, String> {
        self.refuse_while_asking()?;
        let NoteArgs { note_id } = crate::control::arguments(params)?;
        let said = self.dismiss_note(&note_id)?;
        let said = format!("{}: {said}", tr("An agent"));
        self.agent_status(said.clone());
        self.after_agent_note();
        serde_json::to_value(DismissOut { note_id, said }).map_err(|why| why.to_string())
    }

    /// An agent handled a note: the list moves on without taking the keyboard from where the person has it.
    fn after_agent_note(&mut self) {
        let items = self.note_items();
        self.notes_state.active = self.notes_state.active.min(items.len().saturating_sub(1));
    }
}

/// What opening files of notes did, for the sentence the status line says.
#[derive(Default)]
pub(crate) struct Said {
    pub(crate) opened: usize,
    pub(crate) older: usize,
    pub(crate) skipped: Vec<String>,
}

/// What accepting a note did.
pub(crate) struct Accepted {
    pub(crate) said: String,
    pub(crate) saved: Option<String>,
    pub(crate) selection: Option<ElementPath>,
    pub(crate) open_page: usize,
}

fn file_kind(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Png => "png",
        FileKind::Jpeg => "jpeg",
        FileKind::Gif => "gif",
        FileKind::Webp => "webp",
        FileKind::Avif => "avif",
        FileKind::Mp4 => "mp4",
        FileKind::Webm => "webm",
        FileKind::Other => "other",
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteArgs {
    note_id: String,
}

#[derive(Serialize)]
struct NotesOut {
    count: usize,
    /// More notes are open than are listed.
    truncated: bool,
    said: String,
    notes: Vec<NoteOut>,
}

#[derive(Serialize)]
struct NoteOut {
    note_id: String,
    /// `blank`, `answer`, `comment`, `photo`, `file` or `general`.
    kind: &'static str,
    /// The page's slug.
    page: String,
    /// The element it is about, when it is still on the page.
    path: Option<ElementPath>,
    /// The element's layer name (or its kind, or the mark's own words when it is no longer on the page).
    layer: String,
    /// The reader's words, or a file's note.
    words: String,
    /// The words were cut short.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    cut: bool,
    sender: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<FileOut>,
    /// `open`, `gone`, `waiting` or `unplaced`.
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
    /// Accepting it would apply something.
    has_proposal: bool,
    /// What accepting would do, as a sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    proposal: Option<String>,
    /// Why accepting it was refused the last time, if it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
}

#[derive(Serialize)]
struct FileOut {
    name: String,
    size: usize,
    /// What the file is by its first bytes.
    kind: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AcceptOut {
    note_id: String,
    said: String,
    /// Where a picture or video was saved, relative to the site's folder.
    saved: Option<String>,
    selection: Option<ElementPath>,
    open_page: usize,
}

#[derive(Serialize)]
struct DismissOut {
    note_id: String,
    said: String,
}
